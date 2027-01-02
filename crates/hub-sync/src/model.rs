//! What is stored in the cloud and on this device.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, de::DeserializeOwned};

pub type Result<T> = std::result::Result<T, String>;

pub const FORMAT: u32 = 1;

/// A folder of a save, named so that every device understands it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub portable: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFile {
    #[serde(flatten)]
    pub place: Place,
    /// Below the place, with `/`.
    pub relative: String,
    pub hash: String,
    pub size: u64,
    pub modified_ms: u64,
}

impl SavedFile {
    /// A program or a part of Proton that an earlier version took for a save.
    pub fn is_junk(&self) -> bool {
        use hub_discovery::classify::{FileKind, Tags, classify};
        if classify(&self.relative, Tags::default()) == FileKind::Program {
            return true;
        }
        // a folder the user agreed to is written as `<custom>`: only the name is left
        let name = self.relative.rsplit(['/', '\\']).next().unwrap_or_default();
        if matches!(
            name.to_lowercase().as_str(),
            "wineopenxr64.json" | "wineopenxr.json"
        ) {
            return true;
        }
        let place = &self.place.portable;
        place.strip_prefix("<winDrive>").is_some_and(|start| {
            let below = format!("{start}/{}", self.relative).to_lowercase();
            hub_discovery::learn::is_runtime(&below)
        })
    }

    fn key(&self) -> (&Place, &str) {
        (&self.place, &self.relative)
    }
}

/// One save at one moment.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    pub format: u32,
    pub id: String,
    pub game: String,
    pub title: String,
    /// `windows` or `linux`: whose files these are. A Proton save is
    /// `windows`; the two are never mixed.
    pub system: String,
    pub parents: Vec<String>,
    pub device_id: String,
    pub device_name: String,
    pub created_ms: u64,
    /// The time a game was played it was sent in. While it runs its save is
    /// sent again and again: only the last of them is a version to go back to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playing: Option<String>,
    /// From a folder the user picked: another device has to remember where
    /// it put it, since no rule names it.
    #[serde(default)]
    pub chosen: bool,
    /// The places of which only the files listed here are the save's, when
    /// the user picked files.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub only_files: BTreeSet<String>,
    /// Its files are stored compressed: many saves are mostly nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub packed: bool,
    pub files: Vec<SavedFile>,
}

impl Version {
    /// It came from outside: nothing in it may lead out of where it belongs.
    pub fn is_valid(&self) -> bool {
        self.format == FORMAT
            && is_safe_id(&self.id)
            && is_safe_id(&self.game)
            && matches!(self.system.as_str(), "windows" | "linux")
            && self.files.iter().all(|f| {
                is_safe_relative(&f.relative)
                    && f.hash.len() == 64
                    && f.hash.bytes().all(|b| b.is_ascii_hexdigit())
            })
    }

    /// What its files are called where they are stored, each once.
    pub fn stored(&self) -> Vec<String> {
        let end = if self.packed { PACKED } else { "" };
        let mut out: Vec<String> = self
            .files
            .iter()
            .map(|f| format!("{}{end}", f.hash))
            .collect();
        out.sort();
        out.dedup();
        out
    }
}

/// The ending of a compressed file.
pub const PACKED: &str = ".gz";

/// Whether a folder's name is a Steam account's number: God of War keeps a
/// folder for each inside its own. Not a date, nor a time as some games name
/// their slots.
pub fn is_account(name: &str) -> bool {
    if name.starts_with('0') || !name.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    match name.len() {
        17 => name.starts_with("7656119"),
        7 | 9 => true,
        10 => name.parse::<u64>().is_ok_and(|n| {
            n <= u64::from(u32::MAX) && !(1_500_000_000..1_900_000_000).contains(&n)
        }),
        8 => !name.starts_with("19") && !name.starts_with("20"),
        _ => false,
    }
}

/// The account a file of a save belongs to, and among which others: a rule
/// names the folder, or it is the first one in the place.
pub fn account_of(file: &SavedFile) -> Option<(String, &str)> {
    if let Some(id) = &file.place.user_id {
        return Some((file.place.portable.clone(), id));
    }
    let id = account_in(&file.relative)?;
    Some((format!("{}/", file.place.portable), id))
}

pub fn account_in(relative: &str) -> Option<&str> {
    let (first, _) = relative.split_once('/')?;
    is_account(first).then_some(first)
}

pub fn accounts(files: &[SavedFile]) -> BTreeSet<(String, &str)> {
    files.iter().filter_map(account_of).collect()
}

/// The same save as `own` says the accounts are called here: of each group
/// the files of the one played last, and what belongs to no account. A group
/// `own` doesn't know stays as it is.
pub fn for_accounts(files: &[SavedFile], own: impl Fn(&str) -> Option<String>) -> Vec<SavedFile> {
    let mut last: BTreeMap<String, (u64, &str)> = BTreeMap::new();
    for file in files {
        if let Some((group, id)) = account_of(file) {
            let found = last.entry(group).or_insert((0, id));
            *found = (*found).max((file.modified_ms, id));
        }
    }
    files
        .iter()
        .filter_map(|f| {
            let mut file = f.clone();
            if let Some((group, id)) = account_of(f)
                && let Some(to) = own(&group)
            {
                if last.get(&group).is_none_or(|(_, last)| *last != id) {
                    return None;
                }
                if file.place.user_id.is_some() {
                    file.place.user_id = Some(to);
                } else {
                    file.relative = format!("{to}{}", &f.relative[id.len()..]);
                }
            }
            Some(file)
        })
        .collect()
}

/// `slot12.sav` and `slot3.sav` are one kind of file.
pub fn kind_of(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if !c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('*') {
            out.push('*');
        }
    }
    out
}

/// Two lists of files that are the same game's save in two layouts: what
/// comes before the part they share, on each side. `None`: not the same.
pub fn alike<'a>(a: &[&'a str], b: &[&'a str]) -> Option<(String, String)> {
    let mut found: BTreeMap<(String, String), BTreeSet<&str>> = BTreeMap::new();
    for one in a {
        let left: Vec<&str> = one.split('/').collect();
        for other in b {
            let right: Vec<&str> = other.split('/').collect();
            let shared = left
                .iter()
                .rev()
                .zip(right.iter().rev())
                .take_while(|(l, r)| kind_of(l) == kind_of(r))
                .count();
            if shared == 0 {
                continue;
            }
            let before = |parts: &[&str]| -> String {
                parts[..parts.len() - shared]
                    .iter()
                    .map(|p| format!("{p}/"))
                    .collect()
            };
            found
                .entry((before(&left), before(&right)))
                .or_default()
                .insert(one);
        }
    }
    let (sides, files) = found.into_iter().max_by_key(|(sides, files)| {
        (
            files.len(),
            std::cmp::Reverse(sides.0.len() + sides.1.len()),
        )
    })?;
    (files.len() * 2 >= a.len().min(b.len())).then_some(sides)
}

/// Another copy of a game may keep its save somewhere else: `files` as they
/// are called in the one place `here` is in. Unchanged when they have a place
/// in common, or aren't alike.
pub fn fit(files: &[SavedFile], here: &[SavedFile]) -> Vec<SavedFile> {
    let places = |files: &[SavedFile]| -> BTreeSet<Place> {
        files.iter().map(|f| f.place.clone()).collect()
    };
    let (theirs, ours) = (places(files), places(here));
    if theirs.len() != 1 || ours.len() != 1 || theirs == ours {
        return files.to_vec();
    }
    let Some(to) = ours.first() else {
        return files.to_vec();
    };
    let left: Vec<&str> = files.iter().map(|f| f.relative.as_str()).collect();
    let right: Vec<&str> = here.iter().map(|f| f.relative.as_str()).collect();
    let Some((from, onto)) = alike(&left, &right) else {
        return files.to_vec();
    };
    files
        .iter()
        .filter_map(|f| {
            let below = f.relative.strip_prefix(&from)?;
            Some(SavedFile {
                place: to.clone(),
                relative: format!("{onto}{below}"),
                ..f.clone()
            })
        })
        .collect()
}

/// Whether two saves have the same files with the same bytes. The same game
/// may run as another account on another device: that is no difference.
pub fn same_files(a: &[SavedFile], b: &[SavedFile]) -> bool {
    if accounts(a) != accounts(b) {
        let plain = |files| for_accounts(files, |_| Some("0".into()));
        return same_named(&plain(a), &plain(b));
    }
    same_named(a, b)
}

fn same_named(a: &[SavedFile], b: &[SavedFile]) -> bool {
    let set = |files: &[SavedFile]| -> BTreeSet<(Place, String, String)> {
        files
            .iter()
            .map(|f| (f.place.clone(), f.relative.clone(), f.hash.clone()))
            .collect()
    };
    set(a) == set(b)
}

pub fn keys(files: &[SavedFile]) -> HashSet<(&Place, &str)> {
    files.iter().map(SavedFile::key).collect()
}

/// A game's versions of one system.
#[derive(Clone, Debug, Default)]
pub struct History {
    pub versions: BTreeMap<String, Version>,
}

/// How many saves of a game can be gone back to.
pub const KEPT: usize = 4;

impl History {
    /// The versions whose files are kept: the last few that differ, and the
    /// newest of each side of a conflict. The others are only names, which
    /// say what came from what. Every device finds the same ones.
    pub fn kept(&self, pins: &crate::pins::Pins) -> HashSet<&str> {
        let heads: HashSet<&str> = self.heads().iter().map(|v| v.id.as_str()).collect();
        // A new session can keep autosaving a reset character. Keep the last
        // snapshot before this session, even after the rotation limit.
        let mut anchors = HashSet::new();
        for head in self.heads() {
            let mut current = head;
            let mut seen = HashSet::new();
            while current.parents.len() == 1 && seen.insert(current.id.as_str()) {
                let Some(parent) = self.versions.get(&current.parents[0]) else {
                    break;
                };
                if current.playing.is_none() || current.playing != parent.playing {
                    anchors.insert(parent.id.as_str());
                    break;
                }
                current = parent;
            }
        }
        let mut all: Vec<&Version> = self.versions.values().collect();
        all.sort_by(|a, b| b.created_ms.cmp(&a.created_ms).then(a.id.cmp(&b.id)));
        let mut saves: Vec<&Version> = Vec::new();
        let mut played: HashSet<&str> = HashSet::new();
        let mut out = HashSet::new();
        let mut counted = 0;
        for version in all {
            // the user's own: beside the others, which keep their number
            if pins.has(&version.id) {
                saves.push(version);
                out.insert(version.id.as_str());
                continue;
            }
            let head = heads.contains(version.id.as_str());
            let again = version
                .playing
                .as_deref()
                .is_some_and(|p| !played.insert(p));
            if again && !head && !anchors.contains(version.id.as_str()) {
                continue;
            }
            if saves.iter().any(|s| same_files(&s.files, &version.files)) {
                // its files are kept anyway, unless under other names
                out.insert(version.id.as_str());
            } else if head || counted < pins.count() || anchors.contains(version.id.as_str()) {
                counted += 1;
                saves.push(version);
                out.insert(version.id.as_str());
            }
        }
        out
    }

    /// The versions no other one came from. More than one: a conflict.
    pub fn heads(&self) -> Vec<&Version> {
        let parents: HashSet<&str> = self
            .versions
            .values()
            .flat_map(|v| v.parents.iter().map(String::as_str))
            .collect();
        let mut heads: Vec<&Version> = self
            .versions
            .values()
            .filter(|v| !parents.contains(v.id.as_str()))
            .collect();
        heads.sort_by(|a, b| b.created_ms.cmp(&a.created_ms).then(a.id.cmp(&b.id)));
        heads
    }

    /// Whether `id` came from `ancestor`, or is it.
    pub fn descends(&self, id: &str, ancestor: &str) -> bool {
        let mut waiting = vec![id];
        let mut seen = HashSet::new();
        while let Some(id) = waiting.pop() {
            if id == ancestor {
                return true;
            }
            if seen.insert(id)
                && let Some(version) = self.versions.get(id)
            {
                waiting.extend(version.parents.iter().map(String::as_str));
            }
        }
        false
    }

    /// Every parent is here. A version whose parent has not arrived yet must
    /// not be judged.
    pub fn is_complete(&self) -> bool {
        self.versions
            .values()
            .flat_map(|v| &v.parents)
            .all(|p| self.versions.contains_key(p))
    }
}

/// This device, what the user decided, and what each game was last synced to.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub device_id: String,
    pub device_name: String,
    /// Games the user linked by hand (Medium and Low finds).
    pub confirmed: BTreeSet<String>,
    pub ignored: BTreeSet<String>,
    /// The folders and files the user picked as a game's save, instead of
    /// what was found.
    #[serde(deserialize_with = "one_or_more")]
    pub folders: BTreeMap<String, Vec<PathBuf>>,
    /// What changed while a game ran that no rule knows, for the user to say
    /// yes to.
    #[serde(default)]
    pub suggested: BTreeMap<String, Vec<PathBuf>>,
    /// Games whose `folders` the app found itself: the user picked the others.
    #[serde(default)]
    pub learned: BTreeSet<String>,
    /// The Wine prefix whose save is the game's, when several have one;
    /// without a choice, the one played last.
    #[serde(default)]
    pub copies: BTreeMap<String, PathBuf>,
    /// `<game>` -> the account it runs as here, for each folder with accounts
    /// ("": the user said so, for all of them).
    #[serde(default)]
    pub accounts: BTreeMap<String, BTreeMap<String, Own>>,
    /// Games that were seen saving somewhere else than their rule says: the
    /// folder in `folders` is that place.
    #[serde(default)]
    pub moved: BTreeSet<String>,
    /// Those of them whose save is still to be brought there.
    #[serde(default)]
    pub moved_now: BTreeSet<String>,
    /// Those of them where the user says which save it is.
    #[serde(default)]
    pub asked: BTreeSet<String>,
    /// Games whose copy the user chose just now: it goes where the game is
    /// played, over what is there.
    #[serde(default)]
    pub chosen_now: BTreeSet<String>,
    /// `<game>/<system>` -> the prefix its save was last synced in. The game
    /// added to Steam again has another one.
    #[serde(default)]
    pub prefixes: BTreeMap<String, PathBuf>,
    /// `<game>/<system>` -> the version the files here were last equal to.
    pub base: BTreeMap<String, String>,
    pub last_sync_ms: u64,
    /// `<game>/<system>` -> the places here that have the same save.
    #[serde(default)]
    pub together: BTreeMap<String, Together>,
    /// `<game>` -> the time it is being played, see [`Version::playing`].
    #[serde(default)]
    pub playing: BTreeMap<String, String>,
    /// The versions whose files were taken out of the cloud.
    #[serde(default)]
    pub thinned: BTreeSet<String>,
    #[serde(default)]
    pub thinned_ms: u64,
}

/// Where the copies of a game on this device keep its save.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Together {
    /// The place that is synced.
    pub root: PathBuf,
    /// What all of them had last: name -> hash.
    pub files: BTreeMap<String, String>,
    pub others: Vec<PathBuf>,
    /// Those with a save of their own: nothing was put there.
    pub parted: Vec<PathBuf>,
}

/// An account, and since when it is known to be the one: when the game writes
/// as another one later, that is it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Own {
    pub id: String,
    pub since_ms: u64,
}

/// The first version kept one folder a game.
fn one_or_more<'de, D: Deserializer<'de>>(
    from: D,
) -> std::result::Result<BTreeMap<String, Vec<PathBuf>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Picked {
        One(PathBuf),
        More(Vec<PathBuf>),
    }
    let all: BTreeMap<String, Picked> = Deserialize::deserialize(from)?;
    Ok(all
        .into_iter()
        .map(|(game, picked)| match picked {
            Picked::One(path) => (game, vec![path]),
            Picked::More(paths) => (game, paths),
        })
        .collect())
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Written beside and moved over: never half a file.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    use std::io::Write;
    let at = |e: std::io::Error| format!("{}: {e}", path.display());
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(at)?;
    }
    let new = path.with_extension("new");
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let mut file = std::fs::File::create(&new).map_err(at)?;
    file.write_all(&bytes).map_err(at)?;
    file.sync_all().map_err(at)?;
    drop(file);
    std::fs::rename(&new, path).map_err(at)
}

/// An id from the cloud becomes part of a path here.
pub fn is_safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// A file name from the cloud must stay inside its place on both systems.
pub fn is_safe_relative(relative: &str) -> bool {
    !relative.is_empty()
        && !relative.contains(['\\', ':', '\0'])
        && relative
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_proton_brought_is_no_save_in_a_folder_the_user_agreed_to() {
        let file = |portable: &str, relative: &str| -> SavedFile {
            serde_json::from_value(serde_json::json!({
                "portable": portable,
                "relative": relative,
                "hash": "0", "size": 1, "modifiedMs": 0
            }))
            .unwrap()
        };
        assert!(file("<custom>", "wineopenxr64.json").is_junk());
        assert!(file("<custom>", "bin/vrclient_x64.dll").is_junk());
        assert!(file("<winDrive>c", "x.dll").is_junk());
        assert!(!file("<custom>", "slot1.json").is_junk());
    }
}
