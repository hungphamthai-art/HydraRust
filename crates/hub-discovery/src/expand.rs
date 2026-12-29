//! Turns a manifest path into the files and folders it matches here.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use globset::{GlobBuilder, GlobMatcher};

/// How deep `**` looks.
const RECURSIVE_DEPTH: usize = 6;

/// The folders a manifest placeholder stands for, in one environment: this
/// Windows user, this Linux user, or one user of one Wine prefix.
#[derive(Clone, Debug, Default)]
pub struct Places {
    /// Placeholder without brackets -> folder.
    pub folders: BTreeMap<&'static str, PathBuf>,
}

impl Places {
    pub fn get(&self, placeholder: &str) -> Option<&PathBuf> {
        self.folders.get(placeholder)
    }
}

/// What a match in the file system was.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub path: PathBuf,
    /// The path with its first placeholder kept, wildcards filled in and
    /// account ids left as `<storeUserId>`: it means the same thing on
    /// another device.
    pub portable: String,
    /// The account id `<storeUserId>` stood for.
    pub user_id: Option<String>,
}

struct Listing {
    names: Vec<String>,
    lower: HashMap<String, usize>,
}

/// Folder listings, read once per scan: thousands of rules look in the same
/// few folders.
#[derive(Default)]
pub struct Folders {
    cache: RefCell<HashMap<PathBuf, Rc<Listing>>>,
}

impl Folders {
    fn list(&self, dir: &Path) -> Rc<Listing> {
        if let Some(found) = self.cache.borrow().get(dir) {
            return found.clone();
        }
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        let lower = names
            .iter()
            .enumerate()
            .rev()
            .map(|(i, n)| (n.to_lowercase(), i))
            .collect();
        let listing = Rc::new(Listing { names, lower });
        self.cache
            .borrow_mut()
            .insert(dir.to_path_buf(), listing.clone());
        listing
    }

    pub fn names(&self, dir: &Path) -> Vec<String> {
        self.list(dir).names.clone()
    }

    /// The entry as it is spelled on disk.
    fn entry(&self, dir: &Path, name: &str, ignore_case: bool) -> Option<String> {
        let listing = self.list(dir);
        if listing
            .names
            .binary_search_by(|n| n.as_str().cmp(name))
            .is_ok()
        {
            return Some(name.to_string());
        }
        if !ignore_case {
            return None;
        }
        listing
            .lower
            .get(&name.to_lowercase())
            .map(|i| listing.names[*i].clone())
    }

    /// `relative` below `dir`, whatever its case on disk.
    pub fn find(&self, dir: &Path, relative: &str, ignore_case: bool) -> Option<PathBuf> {
        let mut path = dir.to_path_buf();
        for part in relative.split('/').filter(|p| !p.is_empty() && *p != ".") {
            if part == ".." {
                return None;
            }
            path = path.join(self.entry(&path, part, ignore_case)?);
        }
        Some(path)
    }
}

/// A Steam, GOG or Epic account id: digits, hex or both with separators.
pub fn is_account_id(name: &str) -> bool {
    name.len() >= 3
        && name.chars().any(|c| c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == '_' || c == '-')
}

/// Folders many games share: a rule that stops here is too broad to use.
fn is_shared_folder(relative: &str) -> bool {
    matches!(
        relative.to_lowercase().trim_end_matches('/'),
        "" | "my games"
            | "saved games"
            | "documents"
            | "appdata"
            | "appdata/local"
            | "appdata/locallow"
            | "appdata/roaming"
            | ".config"
            | ".local/share"
            | "saves"
            | "packages"
            | "unity3d"
            | "userdata"
    )
}

enum Step {
    Name(String),
    Glob(GlobMatcher),
    UserId,
    Recursive,
}

/// The fixed values of placeholders inside a path.
pub struct Fill<'a> {
    pub places: &'a Places,
    pub store_game_id: Option<String>,
    /// The install folder's own name.
    pub game_dir: Option<String>,
    pub ignore_case: bool,
}

pub fn split_template(template: &str) -> Option<(&str, &str)> {
    let rest = template.strip_prefix('<')?;
    let (placeholder, relative) = rest.split_once('>')?;
    Some((placeholder, relative.trim_start_matches('/')))
}

/// Every existing path `template` matches. Rules without a known starting
/// folder, and rules for a folder many games share, match nothing.
pub fn expand(folders: &Folders, template: &str, fill: &Fill) -> Vec<Match> {
    let template = template.replace('\\', "/");
    let Some((placeholder, relative)) = split_template(&template) else {
        return Vec::new();
    };
    let Some(root) = fill.places.get(placeholder) else {
        return Vec::new();
    };
    if placeholder != "base" && is_shared_folder(relative) || relative.is_empty() {
        return Vec::new();
    }
    let mut steps = Vec::new();
    for part in relative.split('/').filter(|p| !p.is_empty() && *p != ".") {
        let step = match part {
            ".." => return Vec::new(),
            "**" => Step::Recursive,
            "<storeUserId>" => Step::UserId,
            _ => {
                let mut pattern = part.to_string();
                for (key, value) in [
                    ("<storeGameId>", &fill.store_game_id),
                    ("<game>", &fill.game_dir),
                ] {
                    if pattern.contains(key) {
                        let Some(value) = value else {
                            return Vec::new();
                        };
                        pattern = pattern.replace(key, &globset::escape(value));
                    }
                }
                pattern = pattern
                    .replace("<storeUserId>", "*")
                    .replace("<osUserName>", "*");
                if pattern.contains('<') {
                    return Vec::new();
                }
                if pattern.contains(['*', '?', '[', '{']) {
                    match GlobBuilder::new(&pattern)
                        .case_insensitive(fill.ignore_case)
                        .build()
                    {
                        Ok(glob) => Step::Glob(glob.compile_matcher()),
                        Err(_) => Step::Name(part.to_string()),
                    }
                } else {
                    Step::Name(pattern)
                }
            }
        };
        steps.push(step);
    }
    let start = Match {
        path: root.clone(),
        portable: format!("<{placeholder}>"),
        user_id: None,
    };
    let mut out = Vec::new();
    walk(folders, start, &steps, fill.ignore_case, &mut out);
    out
}

fn walk(folders: &Folders, at: Match, steps: &[Step], ignore_case: bool, out: &mut Vec<Match>) {
    let Some((step, rest)) = steps.split_first() else {
        out.push(at);
        return;
    };
    let next = |name: &str, user: bool| Match {
        path: at.path.join(name),
        portable: format!(
            "{}/{}",
            at.portable,
            if user { "<storeUserId>" } else { name }
        ),
        user_id: if user {
            Some(name.to_string())
        } else {
            at.user_id.clone()
        },
    };
    match step {
        Step::Name(name) => {
            if let Some(real) = folders.entry(&at.path, name, ignore_case) {
                walk(folders, next(&real, false), rest, ignore_case, out);
            }
        }
        Step::Glob(glob) => {
            for name in folders
                .names(&at.path)
                .iter()
                .filter(|n| glob.is_match(n.as_str()))
            {
                walk(folders, next(name, false), rest, ignore_case, out);
            }
        }
        Step::UserId => {
            for name in folders.names(&at.path).iter().filter(|n| is_account_id(n)) {
                walk(folders, next(name, true), rest, ignore_case, out);
            }
        }
        Step::Recursive => recurse(folders, at, rest, ignore_case, RECURSIVE_DEPTH, out),
    }
}

fn recurse(
    folders: &Folders,
    at: Match,
    rest: &[Step],
    ignore_case: bool,
    depth: usize,
    out: &mut Vec<Match>,
) {
    walk(folders, at.clone(), rest, ignore_case, out);
    if depth == 0 {
        return;
    }
    for name in folders.names(&at.path) {
        let path = at.path.join(&name);
        // symlinks are not followed: a prefix links to the whole disk
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
            let below = Match {
                portable: format!("{}/{}", at.portable, name),
                path,
                user_id: at.user_id.clone(),
            };
            recurse(folders, below, rest, ignore_case, depth - 1, out);
        }
    }
}
