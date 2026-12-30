//! Finds the saves of a game nobody has a rule for: the files that changed
//! while it ran, in the places games write to.
//!
//! What a session finds is a suggestion. Only a file seen open in the game's
//! own process is known to be the game's; everything else is suspected.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;
use walkdir::WalkDir;

use crate::classify::{FileKind, Tags, classify, is_save_folder};
use crate::learned::{Decision, LearnedLocation};
use crate::machine::Environment;
use crate::manifest::{Os, normalize};
use crate::scan::Confidence;

const MAX_DEPTH: usize = 9;
/// Files looked at per session, over all roots.
pub const MAX_WATCHED: usize = 250_000;

/// Folders that change all the time and are never a game's (lowercase).
pub const NOISE: &[&str] = &[
    "microsoft",
    "google",
    "mozilla",
    "bravesoftware",
    "temp",
    "tmp",
    "nvidia",
    "nvidia corporation",
    "amd",
    "intel",
    "discord",
    "slack",
    "spotify",
    "zalo",
    "telegram desktop",
    // the browser inside another program (Spotify, Widgets, Teams)
    "webview2",
    "ebwebview",
    "claude",
    "code",
    "npm-cache",
    "pip",
    "node_modules",
    "steamapps",
    "ubuntu12_32",
    "ubuntu12_64",
    "appcache",
    "htmlcache",
    "trash",
    "flatpak",
    "containers",
    "baloo",
    "kactivitymanagerd",
    "akonadi",
    "pulse",
    "dconf",
    "chromium",
    "google-chrome",
    "thumbnails",
    "crashdumps",
    "connecteddevicesplatform",
    "package cache",
    "windowsapps",
    ".git",
    "onedrive",
    "hydralauncher",
    "hydralauncher-native",
    "gamehub",
    "hydra-neo",
    "logs",
];

/// Store apps that aren't games, by the start of their folder's name.
const STORE_APPS: &[&str] = &[
    "spotifyab.",
    "microsoft.windows",
    "microsoftwindows.",
    "microsoft.microsoftedge",
    "microsoft.win32webviewhost",
    "microsoft.bing",
    "microsoft.office",
    "microsoft.outlook",
    "microsoft.xbox",
    "microsoft.gamingapp",
    "microsoft.screensketch",
    "msteams_",
    "claude_",
    "nvidiacorp.",
    "appup.intel",
];

/// Whether `path` is where Windows or an everyday program lies, not a game.
pub fn is_everyday(path: &Path) -> bool {
    path.to_string_lossy()
        .to_lowercase()
        .split(['/', '\\'])
        .any(|part| part != "steamapps" && part != "microsoft games" && NOISE.contains(&part))
}

/// A folder nothing is looked for in; `name` in lowercase.
pub fn is_noise(root: &Root, depth: usize, name: &str) -> bool {
    NOISE.contains(&name)
        // Steam itself: its settings, recordings and lists. Prefixes are roots
        // of their own
        || root.portable == "<xdgData>" && depth == 1 && name == "steam"
        // the drive of a prefix: Wine's own part
        || root.portable == "<winDrive>" && depth == 1 && name == "windows"
        || root.portable == "<winLocalAppData>"
            && depth == 2
            && STORE_APPS.iter().any(|app| name.starts_with(app))
}

/// A folder to watch and what it is called on every device.
#[derive(Clone, Debug)]
pub struct Root {
    pub path: PathBuf,
    pub portable: String,
    pub os: Os,
    /// The game's own folder or its own prefix: what changes there is the
    /// game's.
    pub own: bool,
}

/// Where a game may write: the environment's user folders (`own` when it is
/// this game's prefix) and its install folder.
pub fn roots(environments: &[(&Environment, bool)], install: Option<&Path>) -> Vec<Root> {
    let mut out = Vec::new();
    for (environment, own) in environments {
        let places = &environment.places;
        let mut add = |place: &str, below: &str| {
            let Some(folder) = places.get(place) else {
                return;
            };
            let path = if below.is_empty() {
                folder.clone()
            } else {
                folder.join(below)
            };
            if path.is_dir() {
                out.push(Root {
                    path,
                    portable: if below.is_empty() {
                        format!("<{place}>")
                    } else {
                        format!("<{place}>/{below}")
                    },
                    os: environment.os,
                    own: *own,
                });
            }
        };
        match environment.os {
            Os::Windows => {
                add("winSavedGames", "");
                add("home", "Saved Games");
                add("home", "AppData/LocalLow");
                add("winDocuments", "");
                add("winAppData", "");
                add("winLocalAppData", "");
                add("winProgramData", "");
                add("winPublic", "Documents");
                // launchers in a prefix of the game's own keep saves by
                // their own programs
                if *own {
                    add("winDrive", "Program Files (x86)");
                    add("winDrive", "Program Files");
                    // and wherever else the game likes: nobody else is here
                    add("winDrive", "");
                }
            }
            Os::Linux => {
                add("xdgData", "");
                add("xdgConfig", "");
                add("home", "Documents");
            }
        }
    }
    if let Some(install) = install.filter(|i| i.is_dir()) {
        out.push(Root {
            path: install.to_path_buf(),
            portable: "<base>".into(),
            os: if cfg!(windows) {
                Os::Windows
            } else {
                Os::Linux
            },
            own: true,
        });
    }
    // One folder watched once, under its first name.
    let mut seen = HashSet::new();
    out.retain(|r| seen.insert(r.path.canonicalize().unwrap_or_else(|_| r.path.clone())));
    out
}

type State = (u64, u128);

/// Size and modified time of every file in the roots.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    files: HashMap<PathBuf, State>,
    /// The limit was reached: files are missing from it.
    pub incomplete: bool,
}

impl Snapshot {
    pub fn take(roots: &[Root]) -> Snapshot {
        let mut out = Snapshot::default();
        for root in roots {
            let walk = WalkDir::new(&root.path)
                .max_depth(MAX_DEPTH)
                .into_iter()
                .filter_entry(|e| {
                    e.depth() == 0
                        || !e.file_type().is_dir()
                        || !is_noise(
                            root,
                            e.depth(),
                            &e.file_name().to_string_lossy().to_lowercase(),
                        )
                });
            for entry in walk.flatten().filter(|e| e.file_type().is_file()) {
                if out.files.len() >= MAX_WATCHED {
                    out.incomplete = true;
                    return out;
                }
                let Ok(meta) = entry.metadata() else { continue };
                let modified = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_nanos());
                out.files.insert(entry.into_path(), (meta.len(), modified));
            }
        }
        out
    }

    /// Adds folders looked at later. Files already here stay as they were.
    pub fn extend(&mut self, later: Snapshot) {
        for (path, state) in later.files {
            self.files.entry(path).or_insert(state);
        }
        self.incomplete |= later.incomplete;
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case", tag = "type", content = "from")]
pub enum ChangeKind {
    Created,
    Modified,
    /// Moved here unchanged from the path.
    Moved(PathBuf),
    Deleted,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub path: PathBuf,
    pub kind: ChangeKind,
    pub size: u64,
    pub modified_ms: u64,
}

/// What changed between two snapshots, by path.
pub fn changes(before: &Snapshot, after: &Snapshot) -> Vec<Change> {
    let mut gone: HashMap<State, Vec<&PathBuf>> = HashMap::new();
    for (path, state) in &before.files {
        if !after.files.contains_key(path) {
            gone.entry(*state).or_default().push(path);
        }
    }
    let mut moved: HashSet<PathBuf> = HashSet::new();
    let mut out = Vec::new();
    for (path, state) in &after.files {
        let kind = match before.files.get(path) {
            Some(old) if old == state => continue,
            Some(_) => ChangeKind::Modified,
            // same size and time under another name; an empty file proves
            // nothing
            None => match gone.get(state).map(Vec::as_slice) {
                Some([from]) if state.0 > 0 && !moved.contains(*from) => {
                    moved.insert((*from).clone());
                    ChangeKind::Moved((*from).clone())
                }
                _ => ChangeKind::Created,
            },
        };
        out.push(Change {
            path: path.clone(),
            kind,
            size: state.0,
            modified_ms: (state.1 / 1_000_000) as u64,
        });
    }
    if !after.incomplete {
        for (path, state) in &before.files {
            if !after.files.contains_key(path) && !moved.contains(path) {
                out.push(Change {
                    path: path.clone(),
                    kind: ChangeKind::Deleted,
                    size: state.0,
                    modified_ms: (state.1 / 1_000_000) as u64,
                });
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// Seen open for writing in the game's process.
    WrittenByGame,
    /// In the game's install folder or its own prefix.
    GamesOwnFolder,
    /// The path has the game's name.
    NamedAfterGame,
    /// The names look like saves.
    LooksLikeSave,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Candidate {
    pub path: PathBuf,
    pub portable: String,
    pub os: &'static str,
    pub files: Vec<(String, FileKind)>,
    pub patterns: BTreeSet<String>,
    pub confidence: Confidence,
    pub reasons: Vec<Reason>,
    /// No process was seen writing: the link to the game is a guess.
    pub suspected: bool,
}

impl Candidate {
    pub fn to_learned(&self, now_ms: u64) -> LearnedLocation {
        LearnedLocation {
            os: self.os.into(),
            portable: self.portable.clone(),
            patterns: self.patterns.clone(),
            confidence: self.confidence,
            decision: Decision::Suggested,
            first_seen_ms: now_ms,
            last_seen_ms: now_ms,
            times_seen: 1,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Findings {
    pub created: usize,
    pub modified: usize,
    pub moved: usize,
    pub deleted: usize,
    pub candidates: Vec<Candidate>,
    /// Changes that nothing ties to the game or that are caches, logs or
    /// settings.
    pub left_out: usize,
}

/// `save_01.dat` -> `save_*.dat`
fn pattern(file: &str) -> String {
    let mut out = String::new();
    for c in file.chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('*') {
            out.push('*');
        }
    }
    out
}

/// The folder to register for a changed file: the save folder it is in, else
/// the folder it is in, never a root shared by many games.
pub fn location(root: &Root, file: &Path) -> Option<PathBuf> {
    let below = file.parent()?.strip_prefix(&root.path).ok()?;
    let mut path = root.path.clone();
    for part in below.components() {
        path.push(part);
        if is_save_folder(&part.as_os_str().to_string_lossy()) {
            return Some(path);
        }
    }
    if below.as_os_str().is_empty() {
        // a loose file in Documents, or beside the game: the file itself
        return Some(file.to_path_buf());
    }
    Some(path)
}

/// `names`: the title, the executable's name, the install folder's name.
/// `written`: files seen open for writing in the game's processes.
pub fn analyze(
    changes: &[Change],
    roots: &[Root],
    names: &[String],
    written: &HashSet<PathBuf>,
) -> Findings {
    let names: Vec<String> = names
        .iter()
        .map(|n| normalize(n))
        .filter(|n| n.chars().count() >= 4)
        .collect();
    let mut out = Findings::default();
    type Group<'a> = (&'a Root, Vec<(&'a Change, FileKind)>);
    let mut groups: BTreeMap<PathBuf, Group> = BTreeMap::new();
    for change in changes {
        match change.kind {
            ChangeKind::Created => out.created += 1,
            ChangeKind::Modified => out.modified += 1,
            ChangeKind::Moved(_) => out.moved += 1,
            ChangeKind::Deleted => {
                out.deleted += 1;
                continue;
            }
        }
        let root = roots
            .iter()
            .filter(|r| change.path.starts_with(&r.path))
            .max_by_key(|r| r.path.components().count());
        let Some(root) = root else {
            out.left_out += 1;
            continue;
        };
        let relative = change
            .path
            .strip_prefix(&root.path)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        // "Saved Games" itself is a save folder
        let tags = Tags {
            save: root.portable.to_lowercase().contains("saved"),
            config: false,
        };
        let kind = match classify(&relative, Tags::default()) {
            FileKind::Unknown if tags.save => FileKind::Save,
            kind => kind,
        };
        match location(root, &change.path) {
            Some(place) if kind.is_progress() => {
                groups
                    .entry(place)
                    .or_insert((root, Vec::new()))
                    .1
                    .push((change, kind));
            }
            _ => out.left_out += 1,
        }
    }
    for (path, (root, files)) in groups {
        let relative = path
            .strip_prefix(&root.path)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let mut reasons = Vec::new();
        if files.iter().any(|(c, _)| written.contains(&c.path)) {
            reasons.push(Reason::WrittenByGame);
        }
        if root.own {
            reasons.push(Reason::GamesOwnFolder);
        }
        let named = relative.split('/').map(normalize).any(|part| {
            // "Cyberpunk" for "Cyberpunk 2077", but not "edge" for a long name
            let length = part.chars().count();
            length >= 4
                && names.iter().any(|n| {
                    part.contains(n)
                        || n.starts_with(&part)
                        || n.contains(&part) && length * 2 >= n.chars().count()
                })
        });
        if named {
            reasons.push(Reason::NamedAfterGame);
        }
        let shaped = files
            .iter()
            .any(|(_, k)| matches!(k, FileKind::Save | FileKind::SaveBackup));
        if shaped {
            reasons.push(Reason::LooksLikeSave);
        }
        let written_here = reasons.contains(&Reason::WrittenByGame);
        let linked = written_here || root.own || named;
        let confidence = match (shaped, linked) {
            (true, true) if written_here && (root.own || named) => Confidence::High,
            (true, true) => Confidence::Medium,
            (true, false) | (false, true) => Confidence::Low,
            (false, false) => {
                out.left_out += files.len();
                continue;
            }
        };
        let portable = if relative.is_empty() {
            root.portable.clone()
        } else {
            format!("{}/{relative}", root.portable)
        };
        out.candidates.push(Candidate {
            portable,
            os: match root.os {
                Os::Windows => "windows",
                Os::Linux => "linux",
            },
            patterns: files
                .iter()
                .filter_map(|(c, _)| Some(pattern(&c.path.file_name()?.to_string_lossy())))
                .collect(),
            files: files
                .iter()
                .map(|(c, k)| {
                    let below = c.path.strip_prefix(&path).unwrap_or(&c.path);
                    let name = if below.as_os_str().is_empty() {
                        c.path.file_name().unwrap_or_default().to_string_lossy()
                    } else {
                        below.to_string_lossy()
                    };
                    (name.replace('\\', "/"), *k)
                })
                .collect(),
            suspected: !written_here,
            confidence,
            reasons,
            path,
        });
    }
    out.candidates
        .sort_by(|a, b| b.confidence.cmp(&a.confidence).then(a.path.cmp(&b.path)));
    out
}
