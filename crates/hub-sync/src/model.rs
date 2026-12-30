//! What is stored in the cloud and on this device.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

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
    /// From a folder the user picked: another device has to remember where
    /// it put it, since no rule names it.
    #[serde(default)]
    pub chosen: bool,
    pub files: Vec<SavedFile>,
}

/// Whether two saves have the same files with the same bytes.
pub fn same_files(a: &[SavedFile], b: &[SavedFile]) -> bool {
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

impl History {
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
    /// The save folder the user picked for a game, instead of what was found.
    pub folders: BTreeMap<String, PathBuf>,
    /// `<game>/<system>` -> the version the files here were last equal to.
    pub base: BTreeMap<String, String>,
    pub last_sync_ms: u64,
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
