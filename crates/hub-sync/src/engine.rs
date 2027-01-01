//! Compares this device's saves with the cloud's and does what is safe.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hub_discovery::classify::{FileKind, Tags, classify, is_settings};
use hub_discovery::expand::is_account_id;
use hub_discovery::fingerprint::{hash_file, is_settled};
use hub_discovery::machine::{Environment, Install, Machine, Store as Shop};
use hub_discovery::manifest::{Manifest, Os};
use hub_discovery::mapping::{Target, target};
use hub_discovery::process::{self, Process};
use hub_discovery::scan::{
    Confidence, Detection, Location, by_store_id, chosen, game_uuid, scan, scan_for,
};
use serde::{Deserialize, Serialize};

use crate::model::{
    FORMAT, History, Own, PACKED, Place, Result, SavedFile, State, Version, account_in, accounts,
    fit, for_accounts, is_account, is_safe_id, is_safe_relative, keys, read_json, same_files,
    write_json,
};
use crate::near;
use crate::pack;
use crate::pins;
use crate::place::{self, NewFile};
use crate::repair;
use crate::store::Store;
use crate::trace::{self, What};

pub(crate) const VERSIONS: &str = "versions";
pub(crate) const BLOBS: &str = "blobs";
/// Old versions wait this long to be cleared away: it is no part of a save
/// that is on its way.
const THIN_EVERY_MS: u64 = 60 * 60 * 1000;
/// How long a save must stay as it is before it is read.
const QUIET: Duration = Duration::from_millis(1_500);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    /// The same here and in the cloud.
    Synced,
    /// Changed here.
    LocalNewer,
    /// Changed on another device.
    CloudNewer,
    /// Changed on both. Nothing is written until the user chooses.
    Conflict,
    /// The save was here and is gone. The cloud's copy is kept, and only
    /// comes back when the user asks.
    LocalMissing,
    /// In the cloud, but the game isn't installed here.
    NotInstalled,
    /// Found, waiting for the user to say which game it is.
    NeedsConfirmation,
    Ignored,
    /// The game runs or is still writing.
    Busy,
    /// Something stops a sync: see the message.
    Blocked,
}

/// Where the user wants a version written, when not where it would go.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Aim {
    /// A number in the path, and the one it becomes.
    pub ids: BTreeMap<String, String>,
    /// A folder for a place of the version, by its [`Spot::at`].
    pub folders: BTreeMap<usize, PathBuf>,
    /// Files that aren't written, as `place/below/it`.
    pub skip: BTreeSet<String>,
    /// Files that get another name, below their place.
    pub names: BTreeMap<String, String>,
    /// What only lies there goes to the backup, too.
    pub clear: bool,
    /// Only this time: the game's save stays where it was known to be.
    pub once: bool,
}

impl Aim {
    fn is_empty(&self) -> bool {
        self.folders.is_empty()
            && self.skip.is_empty()
            && self.names.is_empty()
            && !self.once
            && self.ids.iter().all(|(from, to)| from == to)
    }
}

/// A version, file by file, and where it goes.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inside {
    pub spots: Vec<Spot>,
    pub ids: Vec<Number>,
    /// What is there now and not in the version, and goes to the backup.
    pub remove: Vec<PathBuf>,
    /// The same, and stays.
    pub beside: Vec<PathBuf>,
    pub running: bool,
    /// The folders of a number the user wrote.
    #[serde(skip)]
    roots: Vec<PathBuf>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Spot {
    pub at: usize,
    /// As the cloud calls it.
    pub place: String,
    /// The account it was saved under.
    pub saved_id: Option<String>,
    pub folder: Option<PathBuf>,
    pub picked: bool,
    pub error: Option<String>,
    pub files: Vec<InsideFile>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InsideFile {
    pub relative: String,
    pub size: u64,
    pub modified_ms: u64,
    #[serde(skip)]
    pub hash: String,
    pub target: Option<PathBuf>,
    /// `new`, `same` or `changed`, against what is there now.
    pub state: &'static str,
    pub skipped: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Number {
    pub id: String,
    pub to: Option<String>,
    /// The numbered folders there are where it goes.
    pub beside: Vec<crate::shift::Id>,
}

/// Where the part of a path begins that is the game's or the player's own: a
/// prefix has a number for a name too.
fn private_start(path: &Path) -> usize {
    let mut last = 0;
    for (n, part) in path.components().enumerate() {
        let name = part.as_os_str().to_string_lossy();
        if name == "drive_c" || name == "compatdata" {
            last = n + 1 + usize::from(name == "compatdata");
        }
    }
    last.max(1)
}

/// `path` with its last part called `from` called `to`.
fn with_last(path: &Path, from: &str, to: &str) -> PathBuf {
    let parts: Vec<_> = path.components().collect();
    let at = parts.iter().rposition(|p| p.as_os_str() == from);
    parts
        .iter()
        .enumerate()
        .map(|(n, part)| {
            if Some(n) == at {
                std::ffi::OsStr::new(to)
            } else {
                part.as_os_str()
            }
        })
        .collect()
}

/// A file called like the number, `4111.sav`, is called like the new one.
fn rename_stem(path: &Path, ids: &BTreeMap<String, String>) -> PathBuf {
    let new = path
        .file_stem()
        .and_then(|stem| ids.get(&*stem.to_string_lossy()));
    match (new, path.extension()) {
        (Some(new), Some(end)) => path.with_file_name(format!("{new}.{}", end.to_string_lossy())),
        _ => path.to_path_buf(),
    }
}

/// Two versions of a save, side by side: names and sizes.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Compared {
    pub added: Vec<(String, u64)>,
    pub removed: Vec<(String, u64)>,
    pub changed: Vec<(String, u64, u64)>,
    pub same: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub id: String,
    pub device: String,
    pub created_ms: u64,
    pub files: usize,
    pub size: u64,
    pub newest: bool,
    /// The user wants it kept, and why.
    #[serde(default)]
    pub pinned: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameStatus {
    pub game: String,
    pub title: String,
    pub steam_id: Option<u64>,
    /// `windows` or `linux` files.
    pub system: String,
    pub status: Status,
    pub installed: bool,
    pub confidence: Option<Confidence>,
    pub places: Vec<PathBuf>,
    pub local_files: usize,
    pub local_size: u64,
    pub local_modified_ms: u64,
    pub versions: Vec<VersionInfo>,
    /// This device's saves of the game, when several prefixes have one.
    #[serde(default)]
    pub copies: Vec<Copy>,
    /// The account it is under here.
    #[serde(default)]
    pub account: Option<String>,
    /// It was seen saving somewhere else than its rule says.
    #[serde(default)]
    pub moved: bool,
    pub message: Option<String>,
}

/// One of several saves: each time a game is added to Steam again it gets a
/// new prefix.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Copy {
    pub prefix: PathBuf,
    pub files: usize,
    pub size: u64,
    pub modified_ms: u64,
    /// The one that is synced.
    pub used: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub games: Vec<GameStatus>,
    pub uploaded: Vec<String>,
    pub restored: Vec<String>,
    /// The cloud could not be reached; everything local is still true.
    pub offline: Option<String>,
    /// Installed games no save was found for.
    pub without_saves: Vec<Missing>,
    /// Saves nobody knows the game of: the user can say.
    #[serde(default)]
    pub unknown: Vec<Unknown>,
    pub last_sync_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub game: String,
    pub title: String,
    pub steam_id: Option<u64>,
    /// Its saves are in the Windows registry, which is not supported.
    pub in_registry: bool,
    /// What changed while it ran: most likely its save.
    #[serde(default)]
    pub suggested: Vec<PathBuf>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unknown {
    pub path: PathBuf,
    pub name: String,
    pub files: usize,
    pub size: u64,
    pub modified_ms: u64,
    /// A game of a similar name.
    pub maybe: Option<String>,
}

/// What a whole sync is at. It is also in `live.json`: the page that shows it
/// may belong to another process than the sync.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Live {
    pub phase: Phase,
    /// The game that is being sent or fetched.
    pub title: String,
    pub files: usize,
    pub size: u64,
    pub done: usize,
    pub total: usize,
    /// What is known so far.
    pub outcome: Outcome,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    #[default]
    Done,
    /// Reading what the cloud has.
    Checking,
    /// Looking for saves on this device.
    Scanning,
    Uploading,
    Downloading,
}

pub const LIVE: &str = "live.json";

/// The last sync's state, and whether it still runs.
pub fn live(folder: &Path) -> (bool, Live) {
    let running = std::fs::File::open(folder.join("lock"))
        .is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)));
    let live = read_json(&folder.join(LIVE)).ok().flatten();
    (running, live.unwrap_or_default())
}

struct Local {
    title: String,
    steam_id: Option<u64>,
    installed: bool,
    confidence: Confidence,
    locations: Vec<Location>,
    files: Vec<SavedFile>,
    paths: HashMap<(Place, String), PathBuf>,
    copies: Vec<Copy>,
    /// The account the game runs as, for each folder with accounts.
    own: BTreeMap<String, String>,
    /// The Wine prefix it is in.
    prefix: Option<PathBuf>,
    problem: Option<(Status, String)>,
}

/// Why a place of a version has no folder here.
enum Miss {
    /// The numbers there are instead of its own.
    Account(Vec<String>),
    Other(String),
}

/// The folders the save on this device is in, by what they are called in the
/// cloud.
fn known_places(local: Option<&Local>) -> HashMap<Place, &Path> {
    local
        .map(|l| {
            l.locations
                .iter()
                .map(|p| {
                    let place = Place {
                        portable: p.portable.clone(),
                        user_id: p.user_id.clone(),
                    };
                    (place, p.path.as_path())
                })
                .collect()
        })
        .unwrap_or_default()
}

pub struct Engine<'a> {
    pub folder: PathBuf,
    pub store: &'a dyn Store,
    pub machine: &'a Machine,
    pub manifest: &'a Manifest,
    /// Steam's numbers of the games whose saves Steam Cloud keeps here.
    in_steam_cloud: Vec<u64>,
    pub processes: Vec<Process>,
    pub state: State,
    pub on_live: Option<OnLive>,
    /// Looks again at what runs before a save is replaced: a first sync takes
    /// minutes. Off in tests, which say what runs.
    pub watch_processes: bool,
    /// The game runs, and its save is sent all the same: nothing is put in
    /// its place.
    pub while_playing: bool,
    /// The other devices at home.
    pub near: Option<std::sync::Arc<near::Near>>,
    /// Old versions are somebody else's to clear away.
    pub keep_all: bool,
    /// When a version was made, if not now: it comes from a backup.
    pub made_ms: Option<u64>,
    /// How long a save's folder counts as just made: see
    /// [`Engine::is_new_start`].
    pub new_for: Duration,
    /// Where each game is in the manifest: asked for again and again, and
    /// there are tens of thousands.
    ids: std::sync::OnceLock<HashMap<String, usize>>,
    /// Which versions the user wants to keep.
    pins: pins::Pins,
    _lock: std::fs::File,
}

pub type OnLive = std::sync::Arc<dyn Fn(&Live) + Send + Sync>;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn system_of(os: Os) -> &'static str {
    match os {
        Os::Windows => "windows",
        Os::Linux => "linux",
    }
}

fn key(game: &str, system: &str) -> String {
    format!("{game}/{system}")
}

/// A file of the save that had something in it and now is empty, or nothing
/// but zeros: the computer went off while it was written. It is never sent
/// over a good one.
fn looks_broken(local: &Local, before: &[SavedFile]) -> bool {
    use std::io::Read;
    let is_nothing = |path: &Path| -> bool {
        let Ok(mut file) = std::fs::File::open(path) else {
            return false;
        };
        let mut part = vec![0; 64 * 1024];
        loop {
            match file.read(&mut part) {
                Ok(0) => return true,
                Ok(read) if part[..read].iter().all(|b| *b == 0) => {}
                _ => return false,
            }
        }
    };
    local.files.iter().any(|file| {
        before.iter().any(|old| {
            old.place == file.place
                && old.relative == file.relative
                && old.hash != file.hash
                && old.size > 0
        }) && local
            .paths
            .get(&(file.place.clone(), file.relative.clone()))
            .is_some_and(|path| is_nothing(path))
    })
}

/// Steam's own files, which an earlier version took for saves.
fn is_steams(path: &Path) -> bool {
    let path = path.to_string_lossy().replace('\\', "/");
    path.contains("/Steam/userdata/") || path.contains("/Steam/config")
}

/// Only programs: an earlier version took Proton's folders for a save.
fn is_all_junk(version: &Version) -> bool {
    !version.files.is_empty() && version.files.iter().all(crate::model::SavedFile::is_junk)
}

impl<'a> Engine<'a> {
    /// `folder` holds this device's state. Fails while another sync runs here.
    pub fn open(
        folder: &Path,
        store: &'a dyn Store,
        machine: &'a Machine,
        manifest: &'a Manifest,
        processes: Vec<Process>,
    ) -> Result<Engine<'a>> {
        std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        let lock = std::fs::File::create(folder.join("lock")).map_err(|e| e.to_string())?;
        lock.try_lock()
            .map_err(|_| "busy: another sync is running".to_string())?;
        place::recover(&folder.join("backups"))?;
        let mut state: State = read_json(&folder.join("state.json"))?.unwrap_or_default();
        if state.device_id.is_empty() {
            state.device_id = crate::play::early_device_id(folder)
                .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());
            write_json(&folder.join("state.json"), &state)?;
        }
        repair::once(folder, &mut state)?;
        Ok(Engine {
            ids: std::sync::OnceLock::new(),
            pins: pins::all(folder),
            folder: folder.to_path_buf(),
            store,
            machine,
            manifest,
            in_steam_cloud: crate::accounts::in_steam_cloud(&machine.steam_roots),
            processes,
            state,
            on_live: None,
            watch_processes: false,
            while_playing: false,
            near: None,
            keep_all: false,
            made_ms: None,
            new_for: Duration::from_secs(3 * 60 * 60),
            _lock: lock,
        })
    }

    pub fn save_state(&self) -> Result<()> {
        write_json(&self.folder.join("state.json"), &self.state)
    }

    fn installs_of(&self, game: &str) -> Vec<&Install> {
        let index = self.index_of(game);
        self.machine
            .installs
            .iter()
            .filter(|i| {
                index.is_some()
                    && i.id
                        .as_deref()
                        .and_then(|id| by_store_id(self.manifest, i.store, id))
                        .or_else(|| self.manifest.by_name(&i.title))
                        == index
            })
            .collect()
    }

    fn index_of(&self, game: &str) -> Option<usize> {
        let ids = self.ids.get_or_init(|| {
            let mut out = HashMap::with_capacity(self.manifest.games.len());
            for (at, own) in self.manifest.games.iter().enumerate() {
                out.entry(game_uuid(own)).or_insert(at);
            }
            out
        });
        ids.get(game).copied()
    }

    fn title_of(&self, game: &str) -> String {
        self.index_of(game)
            .map(|i| self.manifest.games[i].name.clone())
            .unwrap_or_default()
    }

    fn is_running(&self, game: &str, steam: Option<u64>) -> bool {
        let index = self.index_of(game);
        self.processes.iter().any(|p| {
            if process::role(&p.name) != process::Role::Other {
                return false;
            }
            // a prefix the user's own shortcut made is that game's alone,
            // wherever its files are
            if let Some(prefix) = &p.prefix
                && let Some((title, _)) = self.machine.shortcuts.iter().find(|s| s.1 == *prefix)
            {
                return index.is_some() && self.manifest.by_name(title) == index;
            }
            if steam.is_some() && p.steam_app == steam {
                return true;
            }
            // the innermost folder says which game it is
            let install = p.executable.as_deref().and_then(|e| {
                self.machine
                    .installs
                    .iter()
                    .filter(|i| process::is_inside(e, &i.dir))
                    .max_by_key(|i| i.dir.components().count())
            });
            install.is_some_and(|i| {
                index.is_some()
                    && i.id
                        .as_deref()
                        .and_then(|id| by_store_id(self.manifest, i.store, id))
                        .or_else(|| self.manifest.by_name(&i.title))
                        == index
            })
        })
    }

    /// Where the game may keep its save, by what was seen while it ran.
    fn suggested(&self, game: &str) -> Vec<PathBuf> {
        let places = self.state.suggested.get(game).into_iter().flatten();
        places.filter(|p| !is_steams(p)).cloned().collect()
    }

    /// This device's saves, one per game and system.
    fn local(&self, mut detections: Vec<Detection>, only: Option<&str>) -> BTreeMap<String, Local> {
        // the user's folder replaces whatever was found
        detections.retain(|d| {
            d.game_uuid
                .as_ref()
                .is_none_or(|g| !self.state.folders.contains_key(g))
        });
        for (game, paths) in &self.state.folders {
            let Some(index) = self.index_of(game) else {
                continue;
            };
            let known = &self.manifest.games[index];
            detections.push(Detection {
                game_uuid: Some(game.clone()),
                title: known.name.clone(),
                steam_id: known.steam,
                gog_id: known.gog,
                installed: true,
                locations: paths
                    .iter()
                    .map(|path| chosen(self.machine, &self.installs_of(game), path))
                    .collect(),
            });
        }
        let mut out: BTreeMap<String, Local> = BTreeMap::new();
        for detection in detections {
            let Some(game) = detection.game_uuid.clone() else {
                continue;
            };
            if only.is_some_and(|o| o != game) {
                continue;
            }
            for location in detection.locations {
                if location.saves().next().is_none() {
                    continue;
                }
                let environment = &self.machine.environments[location.environment_index];
                // an install folder is looked at once for the whole computer; on
                // Linux it holds the Windows build when the game has a prefix
                let through_proton = (location.portable.starts_with("<base>")
                    || location.portable.starts_with("<custom>"))
                    && self.home_for(&game, "windows").is_ok();
                let system = if through_proton {
                    "windows"
                } else {
                    system_of(environment.os)
                };
                let entry = out.entry(key(&game, system)).or_insert_with(|| Local {
                    title: detection.title.clone(),
                    steam_id: detection.steam_id,
                    installed: detection.installed,
                    confidence: location.confidence,
                    locations: Vec::new(),
                    files: Vec::new(),
                    paths: HashMap::new(),
                    copies: Vec::new(),
                    own: BTreeMap::new(),
                    prefix: None,
                    problem: None,
                });
                entry.locations.push(location);
            }
        }
        for (key, local) in &mut out {
            let game = key.split('/').next().unwrap_or_default();
            // the user named the places: all of them count
            if !self.state.folders.contains_key(game) {
                self.pick_copy(game, local);
                self.pick_account(game, local);
                local.prefix = local.locations.iter().find_map(|l| {
                    self.machine.environments[l.environment_index]
                        .prefix()
                        .map(Path::to_path_buf)
                });
            }
            local.confidence = local
                .locations
                .iter()
                .map(|l| l.confidence)
                .min()
                .unwrap_or(local.confidence);
            if self.state.ignored.contains(game) {
                local.problem = Some((Status::Ignored, String::new()));
                continue;
            }
            if local.confidence != Confidence::High && !self.state.confirmed.contains(game) {
                local.problem = Some((Status::NeedsConfirmation, String::new()));
                continue;
            }
            if !self.while_playing && self.is_running(game, local.steam_id) {
                local.problem = Some((Status::Busy, "the game is running".into()));
                continue;
            }
            if let Err(problem) = self.read(local) {
                local.problem = Some(problem);
            }
        }
        out
    }

    /// The prefixes a game the user added to Steam runs in now. The others it
    /// has are left over from before it was added again.
    fn live_prefixes(&self, game: &str) -> Vec<PathBuf> {
        let index = self.index_of(game);
        let mut out: Vec<PathBuf> = self
            .machine
            .shortcuts
            .iter()
            .filter(|(title, _)| index.is_some() && self.manifest.by_name(title) == index)
            .map(|(_, prefix)| prefix.clone())
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Of saves in several prefixes only one is synced: the user's choice,
    /// else the one that was played last, of those the game still runs in.
    /// The others stay as they are.
    fn pick_copy(&self, game: &str, local: &mut Local) {
        let prefix_of = |l: &Location| {
            self.machine.environments[l.environment_index]
                .prefix()
                .map(Path::to_path_buf)
        };
        let mut copies: BTreeMap<PathBuf, Copy> = BTreeMap::new();
        for location in &local.locations {
            let Some(prefix) = prefix_of(location) else {
                continue;
            };
            let copy = copies.entry(prefix.clone()).or_insert(Copy {
                prefix,
                files: 0,
                size: 0,
                modified_ms: 0,
                used: false,
            });
            for file in location.saves() {
                copy.files += 1;
                copy.size += file.size;
                copy.modified_ms = copy.modified_ms.max(file.modified_ms);
            }
        }
        if copies.len() < 2 {
            return;
        }
        let live = self.live_prefixes(game);
        let any_live = copies.keys().any(|p| live.contains(p));
        let just_chosen = self.state.chosen_now.contains(game);
        let counts = |p: &PathBuf| just_chosen || !any_live || live.contains(p);
        let used = self
            .state
            .copies
            .get(game)
            .filter(|p| copies.contains_key(*p) && counts(p))
            .cloned()
            .or_else(|| {
                let last = copies
                    .values()
                    .filter(|c| !any_live || live.contains(&c.prefix))
                    .max_by_key(|c| c.modified_ms)?;
                Some(last.prefix.clone())
            });
        local
            .locations
            .retain(|l| prefix_of(l).is_none_or(|p| Some(p) == used));
        local.copies = copies.into_values().collect();
        for copy in &mut local.copies {
            copy.used = Some(&copy.prefix) == used.as_ref();
        }
        local
            .copies
            .sort_by_key(|c| (!c.used, std::cmp::Reverse(c.modified_ms)));
    }

    /// Of several accounts' saves only the one the game uses here is synced:
    /// the one it wrote last. The others stay as they are.
    fn pick_account(&self, game: &str, local: &mut Local) {
        // by group, then account
        let mut found: BTreeMap<String, BTreeMap<String, Copy>> = BTreeMap::new();
        for location in &local.locations {
            for file in location.saves() {
                let (group, id, folder) = match (&location.user_id, account_in(&file.relative)) {
                    (Some(id), _) => (location.portable.clone(), id.clone(), location.path.clone()),
                    (None, Some(id)) => (
                        format!("{}/", location.portable),
                        id.to_string(),
                        location.path.join(id),
                    ),
                    _ => continue,
                };
                let copy = found.entry(group).or_default().entry(id).or_insert(Copy {
                    prefix: folder,
                    files: 0,
                    size: 0,
                    modified_ms: 0,
                    used: false,
                });
                copy.files += 1;
                copy.size += file.size;
                copy.modified_ms = copy.modified_ms.max(file.modified_ms);
            }
        }
        let known = self.state.accounts.get(game);
        // a folder that another device sent first is here only because it was
        // put here, however new it looks
        let sent = if known.is_none() && found.values().any(|copies| copies.len() > 1) {
            self.sent_by_others(game)
        } else {
            BTreeSet::new()
        };
        for (group, copies) in &mut found {
            let before = known
                .into_iter()
                .flat_map(|k| [k.get(group), k.get("")])
                .flatten()
                .filter(|own| copies.contains_key(&own.id))
                .max_by_key(|own| own.since_ms);
            let last = copies
                .iter()
                .max_by_key(|(id, copy)| (!sent.contains(*id), copy.modified_ms));
            let own = match (before, last) {
                (Some(before), Some((_, last))) if last.modified_ms <= before.since_ms => {
                    before.id.clone()
                }
                (_, Some((id, _))) => id.clone(),
                _ => continue,
            };
            if let Some(copy) = copies.get_mut(&own) {
                copy.used = true;
            }
            local.own.insert(group.clone(), own);
        }
        let own = &local.own;
        local.locations.retain(|l| {
            l.user_id
                .as_ref()
                .is_none_or(|id| own.get(&l.portable).is_none_or(|own| own == id))
        });
        for location in &mut local.locations {
            let own = own.get(&format!("{}/", location.portable));
            if location.user_id.is_none()
                && let Some(own) = own
            {
                location
                    .files
                    .retain(|f| account_in(&f.relative).is_none_or(|a| a == own));
            }
        }
        // which prefix comes first
        if local.copies.is_empty()
            && let Some(several) = found.into_values().find(|copies| copies.len() > 1)
        {
            local.copies = several.into_values().collect();
            local
                .copies
                .sort_by_key(|c| (!c.used, std::cmp::Reverse(c.modified_ms)));
        }
    }

    /// The accounts whose save came from another device first.
    fn sent_by_others(&self, game: &str) -> BTreeSet<String> {
        let of_game = format!("{game}/");
        let mut versions: Vec<Version> = self
            .histories()
            .into_iter()
            .filter(|(key, _)| key.starts_with(&of_game))
            .flat_map(|(_, history)| history.versions.into_values())
            .collect();
        versions.sort_by_key(|v| v.created_ms);
        let mut first: BTreeMap<String, bool> = BTreeMap::new();
        for version in &versions {
            for (_, id) in accounts(&version.files) {
                first
                    .entry(id.to_string())
                    .or_insert(version.device_id != self.state.device_id);
            }
        }
        first
            .into_iter()
            .filter(|(_, others)| *others)
            .map(|(id, _)| id)
            .collect()
    }

    /// The game was the account's that `local` says when both were the same.
    fn note_accounts(&mut self, key: &str, own: &BTreeMap<String, String>) {
        if own.is_empty() {
            return;
        }
        let game = key.split('/').next().unwrap_or_default();
        let title = self.title_of(game);
        let known = self.state.accounts.entry(game.into()).or_default();
        for (group, id) in own {
            if let Some(before) = known.get(group).filter(|before| before.id != *id) {
                let entry = trace::Entry {
                    from: before.id.clone(),
                    to: id.clone(),
                    ..trace::entry(game, &title, What::NewId)
                };
                trace::note(&self.folder, entry);
            }
            let own = Own {
                id: id.clone(),
                since_ms: now_ms(),
            };
            known.insert(group.clone(), own);
        }
    }

    /// The game was seen saving in `folder`, and not where its save was: from
    /// now on it is there, and what was saved before is brought there.
    pub fn move_place(&mut self, game: &str, from: &[PathBuf], folder: &Path) -> Result<()> {
        trace::note(
            &self.folder,
            trace::Entry {
                from: from
                    .first()
                    .map_or_else(String::new, |p| p.display().to_string()),
                to: folder.display().to_string(),
                ..trace::entry(game, &self.title_of(game), What::NewPlace)
            },
        );
        self.state
            .folders
            .insert(game.into(), vec![folder.to_path_buf()]);
        self.state.suggested.remove(game);
        self.state.moved.insert(game.into());
        self.state.moved_now.insert(game.into());
        self.save_state()
    }

    /// Whether the game runs now.
    pub(crate) fn runs(&self, game: &str) -> bool {
        let steam = self
            .index_of(game)
            .and_then(|i| self.manifest.games[i].steam);
        self.is_running(game, steam)
    }

    pub(crate) fn name_of(&self, game: &str) -> String {
        self.title_of(game).to_string()
    }

    /// See [`trace::take_back`]. The save it makes is this device's choice.
    pub fn take_back(&mut self, game: &str, backup: &str) -> Result<()> {
        let steam = self
            .index_of(game)
            .and_then(|i| self.manifest.games[i].steam);
        if self.is_running(game, steam) {
            return Err("the game is running".into());
        }
        trace::take_back(&self.folder, game, backup)?;
        trace::note(
            &self.folder,
            trace::Entry {
                to: backup.into(),
                ..trace::entry(game, &self.title_of(game), What::TakenBack)
            },
        );
        for system in ["windows", "linux"] {
            if self.state.base.contains_key(&key(game, system)) {
                self.choose(game, system, None)?;
            }
        }
        Ok(())
    }

    /// The user says which account the game runs as here.
    pub fn use_account(&mut self, game: &str, account: &str) -> Result<()> {
        let own = Own {
            id: account.into(),
            since_ms: now_ms(),
        };
        self.state
            .accounts
            .insert(game.into(), BTreeMap::from([(String::new(), own)]));
        self.state.confirmed.insert(game.into());
        self.state.ignored.remove(game);
        // what was synced may have been the other one's: a save that differs
        // from the cloud's is asked about, not sent over it
        let of_game = format!("{game}/");
        self.state.base.retain(|key, _| !key.starts_with(&of_game));
        self.save_state()
    }

    /// The game runs as another account than when it was last synced, or as
    /// one of several and nobody knows which: a new start is no later part of
    /// the old save.
    fn is_another_account(&self, game: &str, local: &Local) -> bool {
        let known = self.state.accounts.get(game);
        local.own.iter().any(|(group, id)| {
            match known.and_then(|k| k.get(group).or_else(|| k.get(""))) {
                Some(known) => known.id != *id,
                None => local.copies.iter().any(|c| c.prefix.ends_with(id)),
            }
        })
    }

    /// Folders the user picked that a rule names too, or an account's folder
    /// in one: with the rule every device means the same place.
    fn forget_known_folders(&mut self, detections: &[Detection]) {
        let known = |game: &String, path: &PathBuf| {
            detections
                .iter()
                .filter(|d| d.game_uuid.as_ref() == Some(game))
                .flat_map(|d| &d.locations)
                .any(|l| {
                    l.only.is_none()
                        && !l.portable.starts_with("<custom>")
                        && (l.path == *path
                            || path.parent() == Some(&l.path)
                                && path
                                    .file_name()
                                    .is_some_and(|n| is_account(&n.to_string_lossy())))
                })
        };
        let games: Vec<String> = self
            .state
            .folders
            .iter()
            .filter(|(game, _)| !self.state.moved.contains(*game))
            .filter(|(game, paths)| !paths.is_empty() && paths.iter().all(|p| known(game, p)))
            .map(|(game, _)| game.clone())
            .collect();
        for game in games {
            let paths = self.state.folders.remove(&game).unwrap_or_default();
            if let [one] = paths.as_slice()
                && let Some(name) = one.file_name().map(|n| n.to_string_lossy().to_string())
                && is_account(&name)
            {
                let own = Own {
                    id: name,
                    since_ms: now_ms(),
                };
                let own = BTreeMap::from([(String::new(), own)]);
                self.state.accounts.insert(game.clone(), own);
            }
            self.state.confirmed.insert(game);
        }
    }

    /// The game was removed and another copy of it installed, which made a
    /// save of its own as another account or in another prefix: the user goes
    /// on with the old one. Only while that folder is new, so that nobody has
    /// got far in it; what it holds goes to the cloud as a version first.
    fn is_new_start(&self, key: &str, local: &Local, message: Option<&str>) -> bool {
        let game = key.split('/').next().unwrap_or_default();
        let before = self
            .state
            .accounts
            .get(game)
            .is_some_and(|known| !known.is_empty());
        let another = before && self.is_another_account(game, local);
        if self.state.asked.contains(game) {
            return false;
        }
        let moved = self.state.moved_now.contains(game);
        if !moved && !self.state.base.contains_key(key)
            || !another && message != Some("new-install")
        {
            return false;
        }
        let made = |folder: &Path| {
            std::fs::metadata(folder)
                .and_then(|m| m.created())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|age| age < self.new_for)
        };
        !local.locations.is_empty()
            && local.locations.iter().all(|l| {
                let own = local.own.get(&format!("{}/", l.portable));
                made(&own.map_or_else(|| l.path.clone(), |id| l.path.join(id)))
            })
    }

    /// The files of `version` as they belong here: under the account the game
    /// runs as on this device.
    fn as_here(&self, game: &str, local: Option<&Local>, version: &Version) -> Vec<SavedFile> {
        let known = self.state.accounts.get(game);
        let files = for_accounts(&version.files, |group| {
            local.and_then(|l| l.own.get(group).cloned()).or_else(|| {
                let known = known?;
                let own = known.get(group).or_else(|| known.get(""))?;
                Some(own.id.clone())
            })
        });
        match local {
            Some(local) if !local.files.is_empty() => fit(&files, &local.files),
            _ => files,
        }
    }

    /// Makes sure every save in `prefix` is in the cloud, as an older version
    /// of its game: what is the newest stays the newest. The titles.
    pub fn archive(&mut self, prefix: &Path) -> Result<Vec<String>> {
        let report = scan(self.machine, self.manifest);
        let mut detections = report.detections;
        for detection in &mut detections {
            detection.locations.retain(|l| {
                self.machine.environments[l.environment_index].prefix() == Some(prefix)
                    && !l.portable.starts_with("<base>")
                    && l.confidence > Confidence::Low
            });
        }
        // the user's own folders and choices are about the synced save
        let (folders, copies) = (
            std::mem::take(&mut self.state.folders),
            std::mem::take(&mut self.state.copies),
        );
        let mut local = self.local(detections, None);
        (self.state.folders, self.state.copies) = (folders, copies);
        if local.is_empty() {
            return Ok(Vec::new());
        }
        self.store.pull(VERSIONS, &self.cloud_folder())?;
        let histories = self.histories();
        let mut titles = Vec::new();
        for (key, here) in &mut local {
            // the synced save stays where it is
            here.prefix = None;
            // also a save the user doesn't sync, or never confirmed
            if here.files.is_empty() {
                self.read(here).map_err(|(_, message)| message)?;
            }
            titles.push(here.title.clone());
            let empty = History::default();
            let history = histories.get(key).unwrap_or(&empty);
            let kept = history.kept(&self.pins);
            if here.files.is_empty()
                || history.versions.values().any(|v| {
                    kept.contains(v.id.as_str())
                        && same_files(&fit(&v.files, &here.files), &here.files)
                })
            {
                continue;
            }
            let base = self.state.base.get(key).cloned();
            let newest = history.heads().first().map(|v| (*v).clone());
            let old = self.upload(key, here, newest.iter().map(|v| v.id.clone()).collect())?;
            if let Some(newest) = newest {
                let again = Version {
                    id: self.new_id(),
                    parents: vec![old.id],
                    created_ms: now_ms(),
                    playing: None,
                    ..newest.clone()
                };
                self.publish(&again)?;
                // this device's save is what it was
                match base {
                    Some(base) if base == newest.id => {
                        self.state.base.insert(key.clone(), again.id);
                    }
                    Some(base) => {
                        self.state.base.insert(key.clone(), base);
                    }
                    None => {
                        self.state.base.remove(key);
                    }
                }
                self.save_state()?;
            }
        }
        Ok(titles)
    }

    fn new_id(&self) -> String {
        format!(
            "{}-{}-{}",
            now_ms(),
            &self.state.device_id[..8.min(self.state.device_id.len())],
            &uuid::Uuid::new_v4().simple().to_string()[..8]
        )
    }

    /// Hashes a save's files, once they have stopped changing.
    fn read(&self, local: &mut Local) -> std::result::Result<(), (Status, String)> {
        let blocked = |text: String| (Status::Blocked, text);
        let mut seen: HashMap<Place, PathBuf> = HashMap::new();
        let mut wanted = Vec::new();
        for location in &local.locations {
            if location
                .evidence
                .contains(&hub_discovery::scan::Evidence::Truncated)
            {
                return Err(blocked(format!(
                    "too many files in {}",
                    location.path.display()
                )));
            }
            let place = Place {
                portable: location.portable.clone(),
                user_id: location.user_id.clone(),
            };
            // two prefixes with the same game: which one is the save?
            if let Some(other) = seen.insert(place.clone(), location.path.clone())
                && other != location.path
            {
                return Err(blocked(format!(
                    "two saves of this game: {} and {}",
                    other.display(),
                    location.path.display()
                )));
            }
            for file in location.saves() {
                if !is_safe_relative(&file.relative) {
                    return Err(blocked(format!("unsupported name: {}", file.relative)));
                }
                wanted.push((place.clone(), file.clone()));
            }
        }
        let paths: Vec<PathBuf> = wanted.iter().map(|(_, f)| f.path.clone()).collect();
        // a save written long ago is not being written now
        let recent = wanted
            .iter()
            .any(|(_, f)| f.modified_ms + 60_000 > now_ms());
        if recent && !is_settled(&paths, QUIET) {
            return Err((Status::Busy, "the save is still being written".into()));
        }
        for (place, file) in wanted {
            // a picked file in a picked folder
            if local
                .paths
                .contains_key(&(place.clone(), file.relative.clone()))
            {
                continue;
            }
            let hash = hash_file(&file.path)
                .map_err(|e| (Status::Busy, format!("{}: {e}", file.path.display())))?;
            local
                .paths
                .insert((place.clone(), file.relative.clone()), file.path);
            local.files.push(SavedFile {
                place,
                relative: file.relative,
                hash,
                size: file.size,
                modified_ms: file.modified_ms,
            });
        }
        local
            .files
            .sort_by(|a, b| (&a.place, &a.relative).cmp(&(&b.place, &b.relative)));
        Ok(())
    }

    fn cloud_folder(&self) -> PathBuf {
        self.folder.join("cloud").join(VERSIONS)
    }

    /// The versions already on this device, checked: they came from outside.
    fn histories(&self) -> BTreeMap<String, History> {
        let mut out: BTreeMap<String, History> = BTreeMap::new();
        let read = |path: &Path| std::fs::read_dir(path).into_iter().flatten().flatten();
        for game in read(&self.cloud_folder()) {
            for system in read(&game.path()) {
                let (game, folder) = (
                    game.file_name().to_string_lossy().to_string(),
                    system.file_name().to_string_lossy().to_string(),
                );
                for file in read(&system.path()) {
                    let Ok(Some(mut version)) = read_json::<Version>(&file.path()) else {
                        continue;
                    };
                    // an early version sent settings that lay among the saves
                    if version.only_files.is_empty()
                        && version.files.iter().any(|f| !is_settings(&f.relative))
                    {
                        version.files.retain(|f| !is_settings(&f.relative));
                    }
                    // and Proton's own libraries; one with nothing else stays
                    // as it is, the versions after it name it
                    if version.files.iter().any(|f| !f.is_junk()) {
                        version.files.retain(|f| !f.is_junk());
                    }
                    let named = file
                        .path()
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string());
                    let valid = version.is_valid()
                        && version.game == game
                        && version.system == folder
                        && named.as_deref() == Some(&version.id);
                    if valid {
                        out.entry(key(&game, &folder))
                            .or_default()
                            .versions
                            .insert(version.id.clone(), version);
                    }
                }
            }
        }
        out
    }

    fn judge(
        &self,
        key: &str,
        local: Option<&Local>,
        history: &History,
    ) -> (Status, Option<String>) {
        if let Some((status, message)) = local.and_then(|l| l.problem.clone()) {
            return (status, Some(message).filter(|m| !m.is_empty()));
        }
        let game = key.split('/').next().unwrap_or_default();
        if self.state.ignored.contains(game) {
            return (Status::Ignored, None);
        }
        let heads = history.heads();
        let files = local.map_or(&[][..], |l| &l.files);
        if heads.is_empty() {
            return (Status::LocalNewer, None);
        }
        if !history.is_complete() {
            return (
                Status::Blocked,
                Some("part of the history has not arrived yet".into()),
            );
        }
        if heads.len() > 1 {
            return (Status::Conflict, None);
        }
        let head = heads[0];
        // never a save: what is here goes on from it, whatever is known
        if is_all_junk(head) {
            return if files.is_empty() {
                (Status::NotInstalled, None)
            } else {
                (Status::LocalNewer, None)
            };
        }
        if same_files(files, &fit(&head.files, files)) {
            return (Status::Synced, None);
        }
        let base = self
            .state
            .base
            .get(key)
            .and_then(|id| history.versions.get(id));
        if files.is_empty() {
            if self.installs_of(game).is_empty() {
                return (Status::NotInstalled, None);
            }
            // installed anew: the save isn't lost, it was never here
            let elsewhere = self.state.prefixes.get(key).is_some_and(|last| {
                let live = self.live_prefixes(game);
                !live.is_empty() && !live.contains(last)
            });
            // removed and downloaded again since the save was last here
            let again = base.is_some_and(|base| {
                self.installs_of(game).iter().any(|install| {
                    std::fs::metadata(&install.dir)
                        .and_then(|m| m.created())
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .is_some_and(|t| t.as_millis() as u64 > base.created_ms)
                })
            });
            return match base {
                Some(_) if !elsewhere && !again => (Status::LocalMissing, None),
                _ => (Status::CloudNewer, None),
            };
        }
        let base_files = base.map_or_else(Vec::new, |b| fit(&b.files, files));
        if local.is_some_and(|l| looks_broken(l, &base_files)) {
            return (Status::Conflict, Some("broken-save".into()));
        }
        // it saves somewhere else since another copy of it is installed
        if self.state.moved_now.contains(game) {
            return (Status::Conflict, Some("new-install".into()));
        }
        // a new start in a new prefix is no later part of the old save
        let prefix = local.and_then(|l| l.prefix.as_ref());
        if let (Some(_), Some(last), Some(prefix)) = (base, self.state.prefixes.get(key), prefix)
            && last != prefix
            && !self.state.chosen_now.contains(game)
            && !same_files(files, &base_files)
        {
            return (Status::Conflict, Some("new-install".into()));
        }
        if let (Some(_), Some(local)) = (base, local)
            && self.is_another_account(game, local)
            && !same_files(files, &base_files)
        {
            return (Status::Conflict, None);
        }
        match base {
            Some(base)
                if same_files(files, &base_files) && history.descends(&head.id, &base.id) =>
            {
                (Status::CloudNewer, None)
            }
            // also when the other device chose the save this one went on from
            Some(base)
                if base.id == head.id
                    || (same_files(&head.files, &base_files)
                        && history.descends(&head.id, &base.id)) =>
            {
                (Status::LocalNewer, None)
            }
            // no base: never synced here, and the two differ. Mostly the game
            // was started once before the old save could be put there
            None if history
                .versions
                .values()
                .all(|v| v.device_id != self.state.device_id) =>
            {
                (Status::Conflict, Some("first-start".into()))
            }
            _ => (Status::Conflict, None),
        }
    }

    /// Steam Cloud brings this game's save itself: two that write the same
    /// files would undo each other. Only of the copy Steam installed: one
    /// the user added by hand has nobody else.
    fn is_steams_to_write(&self, key: &str, local: Option<&Local>) -> bool {
        let game = key.split('/').next().unwrap_or_default();
        self.installs_of(game)
            .iter()
            .filter(|i| i.store == Shop::Steam)
            .filter_map(|i| i.id.as_deref())
            .filter(|id| id.parse().is_ok_and(|n| self.in_steam_cloud.contains(&n)))
            .any(|id| {
                local.and_then(|l| l.prefix.as_ref()).is_none_or(|p| {
                    p.components()
                        .any(|c| c.as_os_str().to_string_lossy() == *id)
                })
            })
    }

    /// The same for a save that is only sent. It goes on from what this
    /// device sent last, so another device that has something else is asked,
    /// and nothing is written here. With the version it goes on from.
    fn judge_to_send(
        &self,
        key: &str,
        local: Option<&Local>,
        history: &History,
    ) -> (Status, Option<String>, Option<Version>) {
        if let Some((status, message)) = local.and_then(|l| l.problem.clone()) {
            return (status, Some(message).filter(|m| !m.is_empty()), None);
        }
        let game = key.split('/').next().unwrap_or_default();
        if self.state.ignored.contains(game) {
            return (Status::Ignored, None, None);
        }
        let heads = history.heads();
        let Some(local) = local.filter(|l| !l.files.is_empty()) else {
            return (Status::CloudNewer, Some("steam-cloud".into()), None);
        };
        let files = &local.files;
        if heads.is_empty() {
            return (Status::LocalNewer, None, None);
        }
        if !history.is_complete() {
            let message = "part of the history has not arrived yet";
            return (Status::Blocked, Some(message.into()), None);
        }
        let kept = history.kept(&self.pins);
        let same = |v: &Version| same_files(files, &fit(&v.files, files));
        // a head first: the next one goes on from it
        let sent = heads.iter().copied().find(|v| same(v)).or_else(|| {
            let mut all = history.versions.values();
            all.find(|v| kept.contains(v.id.as_str()) && same(v))
        });
        if let Some(sent) = sent {
            return (
                Status::Synced,
                Some("steam-cloud".into()),
                Some(sent.clone()),
            );
        }
        let base = self
            .state
            .base
            .get(key)
            .and_then(|id| history.versions.get(id));
        let base_files = base.map_or_else(Vec::new, |b| fit(&b.files, files));
        if looks_broken(local, &base_files) {
            return (Status::Conflict, Some("broken-save".into()), None);
        }
        let from = base.map(|base| {
            let again = |v: &&&Version| {
                same_files(&fit(&v.files, files), &base_files) && history.descends(&v.id, &base.id)
            };
            (*heads.iter().find(again).unwrap_or(&base)).clone()
        });
        (Status::LocalNewer, None, from)
    }

    fn describe(
        &self,
        key: &str,
        local: Option<&Local>,
        history: &History,
        status: Status,
        message: Option<String>,
    ) -> GameStatus {
        let (game, system) = key.split_once('/').unwrap_or((key, ""));
        let heads: Vec<&str> = history.heads().iter().map(|v| v.id.as_str()).collect();
        let kept = history.kept(&self.pins);
        let mut versions: Vec<&Version> = history
            .versions
            .values()
            .filter(|v| kept.contains(v.id.as_str()))
            .collect();
        versions.sort_by_key(|v| std::cmp::Reverse(v.created_ms));
        let index = self.index_of(game);
        GameStatus {
            game: game.into(),
            system: system.into(),
            title: local
                .map(|l| l.title.clone())
                .or_else(|| index.map(|i| self.manifest.games[i].name.clone()))
                .or_else(|| versions.first().map(|v| v.title.clone()))
                .unwrap_or_default(),
            steam_id: index.and_then(|i| self.manifest.games[i].steam),
            status,
            installed: local.is_some_and(|l| l.installed) || !self.installs_of(game).is_empty(),
            confidence: local.map(|l| l.confidence),
            places: local.map_or_else(Vec::new, |l| {
                l.locations.iter().map(|p| p.path.clone()).collect()
            }),
            local_files: local.map_or(0, |l| l.locations.iter().map(|p| p.saves().count()).sum()),
            local_size: local.map_or(0, |l| {
                l.locations
                    .iter()
                    .flat_map(Location::saves)
                    .map(|f| f.size)
                    .sum()
            }),
            local_modified_ms: local
                .and_then(|l| {
                    l.locations
                        .iter()
                        .flat_map(Location::saves)
                        .map(|f| f.modified_ms)
                        .max()
                })
                .unwrap_or(0),
            versions: versions
                .iter()
                .map(|v| VersionInfo {
                    id: v.id.clone(),
                    device: if v.device_id == self.state.device_id {
                        crate::play::shown_name(&self.state.device_name, "linux")
                    } else {
                        crate::play::shown_name(&v.device_name, "linux")
                    },
                    created_ms: v.created_ms,
                    files: v.files.len(),
                    size: v.files.iter().map(|f| f.size).sum(),
                    newest: heads.contains(&v.id.as_str()),
                    pinned: self.pins.has(&v.id),
                    note: self.pins.note(&v.id).map(String::from),
                })
                .collect(),
            copies: local.map_or_else(Vec::new, |l| l.copies.clone()),
            account: local.and_then(|l| l.own.values().next().cloned()),
            moved: self.state.moved.contains(game),
            message,
        }
    }

    /// Uploads the local save as a new version. The bytes go first: a version
    /// in the cloud always has all of its files.
    fn upload(&mut self, key: &str, local: &Local, parents: Vec<String>) -> Result<Version> {
        let (game, system) = key.split_once('/').ok_or("bad key")?;
        if local.files.is_empty() {
            return Err("there is no save to upload".into());
        }
        let created_ms = self.made_ms.unwrap_or_else(now_ms);
        let version = Version {
            format: FORMAT,
            id: self.new_id(),
            game: game.into(),
            title: local.title.clone(),
            system: system.into(),
            parents,
            device_id: self.state.device_id.clone(),
            device_name: self.state.device_name.clone(),
            created_ms,
            playing: self.state.playing.get(game).cloned(),
            chosen: self.state.folders.contains_key(game),
            only_files: local
                .locations
                .iter()
                .filter(|l| {
                    self.state.folders.contains_key(game)
                        && l.only.is_some()
                        // the whole folder was picked too
                        && !local
                            .locations
                            .iter()
                            .any(|o| o.only.is_none() && o.portable == l.portable)
                })
                .map(|l| l.portable.clone())
                .collect(),
            packed: true,
            files: local.files.clone(),
        };
        let outbox = self.folder.join("outbox");
        let _ = std::fs::remove_dir_all(&outbox);
        let blobs = outbox.join(BLOBS);
        std::fs::create_dir_all(&blobs).map_err(|e| e.to_string())?;
        // what a version in the cloud has is there already
        let there: BTreeSet<String> = self
            .histories()
            .get(key)
            .map(|history| {
                let kept = history.kept(&self.pins);
                history
                    .versions
                    .values()
                    .filter(|v| kept.contains(v.id.as_str()))
                    .filter(|v| !self.state.thinned.contains(&v.id))
                    .flat_map(Version::stored)
                    .collect()
            })
            .unwrap_or_default();
        let new = outbox.join("new");
        std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
        for file in &local.files {
            let path = &local.paths[&(file.place.clone(), file.relative.clone())];
            let name = format!("{}{PACKED}", file.hash);
            let copy = blobs.join(&name);
            if copy.exists() {
                continue;
            }
            // hashed again as it is read: the game may be writing
            if pack::pack(path, &copy).map_err(|e| format!("{}: {e}", path.display()))? != file.hash
            {
                return Err(format!("{} changed during the upload", path.display()));
            }
            if !there.contains(&name) {
                std::fs::copy(&copy, new.join(&name)).map_err(|e| e.to_string())?;
            }
        }
        let sent = std::thread::scope(|scope| {
            // to the other device at home at the same time: it goes on with
            // it if this one is switched off now
            if let Some(near) = &self.near {
                let (version, blobs) = (&version, &blobs);
                scope.spawn(move || near.offer(version, blobs));
            }
            self.store.push_new(&new, BLOBS)
        });
        sent?;
        self.publish(&version)?;
        self.state.base.insert(key.into(), version.id.clone());
        self.settle(key, local.prefix.clone());
        self.note_accounts(key, &local.own);
        self.state.moved_now.remove(game);
        self.state.asked.remove(game);
        self.save_state()?;
        Ok(version)
    }

    /// Takes the files of versions nobody goes back to out of the cloud, and
    /// this device's old backups away.
    fn thin(&mut self) -> Result<()> {
        // what the others sent may use the same files
        self.store.pull(VERSIONS, &self.cloud_folder())?;
        // and what the user said on another device stays
        let base = self.folder.join(crate::play::FOLDER);
        self.store
            .pull_changed(crate::play::FOLDER, &base, &self.state.device_id)?;
        self.pins = pins::all(&self.folder);
        let histories = self.histories();
        let (mut needed, mut old) = (BTreeSet::new(), BTreeSet::new());
        let mut done = Vec::new();
        for history in histories.values() {
            // a part that is still on its way may change what counts
            let kept = history.is_complete().then(|| history.kept(&self.pins));
            for version in history.versions.values() {
                let hashes = version.stored();
                if kept
                    .as_ref()
                    .is_none_or(|k| k.contains(version.id.as_str()))
                {
                    needed.extend(hashes);
                } else if !self.state.thinned.contains(&version.id) {
                    old.extend(hashes);
                    done.push(version.id.clone());
                }
            }
        }
        let gone: Vec<String> = old.difference(&needed).cloned().collect();
        self.store.bin(BLOBS, &gone)?;
        self.state.thinned.extend(done);
        self.state.thinned_ms = now_ms();
        let backups = std::fs::read_dir(self.folder.join("backups"));
        for game in backups.into_iter().flatten().flatten() {
            place::keep_last(&game.path(), self.pins.count());
        }
        Ok(())
    }

    /// Remembers where the save was when it was last the same as the cloud's.
    fn settle(&mut self, key: &str, prefix: Option<PathBuf>) {
        let Some(prefix) = prefix else {
            return;
        };
        let game = key.split('/').next().unwrap_or_default();
        let live = self.live_prefixes(game);
        if live.is_empty() || live.contains(&prefix) {
            self.state.chosen_now.remove(game);
        }
        self.state.prefixes.insert(key.into(), prefix);
    }

    /// The game was added to Steam again and runs in a new prefix, while the
    /// save is in the old one: it is put into the new one too. Not over a
    /// save that is there, unless the user just chose this one. True when it
    /// was done.
    fn move_in(&mut self, key: &str, here: &Local, head: &Version) -> Result<bool> {
        let (game, system) = key.split_once('/').ok_or("bad key")?;
        let live = self.live_prefixes(game);
        let (Some(from), [to]) = (&here.prefix, live.as_slice()) else {
            return Ok(false);
        };
        let occupied = here.copies.iter().any(|c| c.prefix == *to);
        let chosen = self.state.chosen_now.contains(game);
        if from == to || occupied && !chosen {
            return Ok(false);
        }
        let before = self.state.copies.insert(game.into(), to.clone());
        self.state.chosen_now.remove(game);
        let done = if occupied {
            // what is there goes to the cloud first
            self.choose(game, system, Some(&head.id))
        } else {
            self.restore(key, None, head)
        };
        if let Err(error) = done {
            match before {
                Some(before) => self.state.copies.insert(game.into(), before),
                None => self.state.copies.remove(game),
            };
            if chosen {
                self.state.chosen_now.insert(game.into());
            }
            return Err(error);
        }
        self.settle(key, Some(to.clone()));
        Ok(true)
    }

    /// Writes a version whose files are all in the cloud.
    fn publish(&self, version: &Version) -> Result<()> {
        let outbox = self.folder.join("outbox");
        let _ = std::fs::remove_dir_all(&outbox);
        let versions = outbox.join(VERSIONS);
        let name = format!("{}/{}/{}.json", version.game, version.system, version.id);
        write_json(&versions.join(&name), version)?;
        self.store.push_new(&versions, VERSIONS)?;
        write_json(&self.cloud_folder().join(&name), version)?;
        let _ = std::fs::remove_dir_all(&outbox);
        Ok(())
    }

    /// The environment a version's files go to when no save is here yet.
    fn home_for(&self, game: &str, system: &str) -> Result<&'a Environment> {
        let index = self.index_of(game);
        let owned: Vec<&Environment> = self
            .machine
            .environments
            .iter()
            .filter(|e| system_of(e.os) == system)
            .filter(|e| match &e.owner {
                Some((store, id, title)) => {
                    index.is_some()
                        && by_store_id(self.manifest, *store, id)
                            .or_else(|| self.manifest.by_name(title))
                            == index
                }
                // the user's own name for a game the list doesn't have
                None if e.is_prefix => index.is_some_and(|i| {
                    let name = &self.manifest.games[i].name;
                    let shortcuts = &self.machine.shortcuts;
                    shortcuts
                        .iter()
                        .any(|(title, prefix)| title == name && e.prefix() == Some(prefix))
                }),
                None => true,
            })
            .collect();
        if let Some(chosen) = self.state.copies.get(game)
            && let Some(one) = owned.iter().find(|e| e.prefix() == Some(chosen))
        {
            return Ok(one);
        }
        // the others are left over from before it was added again
        if let [live] = self.live_prefixes(game).as_slice()
            && let Some(one) = owned.iter().find(|e| e.prefix() == Some(live))
        {
            return Ok(one);
        }
        match owned.as_slice() {
            [one] => Ok(one),
            [] if system == "windows" => {
                Err("start the game once so that Proton makes its folder".into())
            }
            [] => Err("this device can't run this build".into()),
            _ => Err("several places could hold this save; start the game once".into()),
        }
    }

    /// The folder the user picked on this device for a version's place.
    fn picked(&self, game: &str, version: &Version, place: &Place) -> Option<PathBuf> {
        let paths = self.state.folders.get(game)?;
        let installs = self.installs_of(game);
        let folder = |path: &PathBuf| {
            if path.is_file() {
                path.parent().map(Path::to_path_buf)
            } else {
                Some(path.clone())
            }
        };
        let same = paths
            .iter()
            .find(|p| chosen(self.machine, &installs, p).portable == place.portable);
        if let Some(path) = same {
            return folder(path);
        }
        // one here and one there: that is the one, whatever it is called
        let one_place = version.files.iter().all(|f| f.place == *place);
        match paths.as_slice() {
            [only] if one_place => folder(only),
            _ => None,
        }
    }

    /// Where the save already is, else where the game would look.
    fn environment_of(
        &self,
        game: &str,
        system: &str,
        local: Option<&Local>,
    ) -> Result<&'a Environment> {
        let used = local.and_then(|l| {
            l.locations
                .iter()
                .find(|p| !p.portable.starts_with("<base>") && !p.portable.starts_with("<root>"))
                .map(|p| &self.machine.environments[p.environment_index])
        });
        match used {
            Some(environment) => Ok(environment),
            None => self.home_for(game, system),
        }
    }

    /// The folder on this device for a place of a version.
    fn place_here(
        &self,
        (game, index): (&str, usize),
        known: &HashMap<Place, &Path>,
        version: &Version,
        place: &Place,
        (environment, base): (&Environment, Option<&Path>),
    ) -> std::result::Result<PathBuf, Miss> {
        if let Some(path) = known.get(place) {
            return Ok(path.to_path_buf());
        }
        if let Some(path) = self.picked(game, version, place) {
            return Ok(path);
        }
        if place.portable.starts_with("<custom>") {
            return Err(Miss::Other("choose-folder".into()));
        }
        match target(
            &self.manifest.games[index],
            &place.portable,
            place.user_id.as_deref(),
            environment,
            base,
            false,
        ) {
            Target::Exact(path) => Ok(path),
            Target::EveryAccount(paths) => paths
                .into_iter()
                .next()
                .ok_or_else(|| Miss::Other("no place here".into())),
            Target::ChooseAccount(here) => Err(Miss::Account(here)),
            Target::Confirm(_) | Target::Unknown => {
                Err(Miss::Other(format!("no place here for {}", place.portable)))
            }
        }
    }

    /// Every folder a place maps to here. One, except a save kept per account
    /// id: then every id folder, so one save serves them all.
    fn folders_for(
        &self,
        (game, index): (&str, usize),
        known: &HashMap<Place, &Path>,
        version: &Version,
        place: &Place,
        (environment, base): (&Environment, Option<&Path>),
    ) -> std::result::Result<Vec<PathBuf>, Miss> {
        if let Some(path) = known.get(place) {
            return Ok(vec![path.to_path_buf()]);
        }
        if let Some(path) = self.picked(game, version, place) {
            return Ok(vec![path]);
        }
        if place.portable.starts_with("<custom>") {
            return Err(Miss::Other("choose-folder".into()));
        }
        match target(
            &self.manifest.games[index],
            &place.portable,
            place.user_id.as_deref(),
            environment,
            base,
            // one save for every account id: the "share across all IDs" the
            // user asked for
            true,
        ) {
            Target::Exact(path) => Ok(vec![path]),
            Target::EveryAccount(paths) => Ok(paths),
            Target::ChooseAccount(here) => Err(Miss::Account(here)),
            Target::Confirm(_) | Target::Unknown => {
                Err(Miss::Other(format!("no place here for {}", place.portable)))
            }
        }
    }

    fn restore(&mut self, key: &str, local: Option<&Local>, version: &Version) -> Result<()> {
        if self.watch_processes {
            self.processes = process::list()?;
        }
        let (game, system) = key.split_once('/').ok_or("bad key")?;
        let index = self
            .index_of(game)
            .ok_or("this game is not in the manifest")?;
        if self.is_running(game, self.manifest.games[index].steam) {
            return Err("the game is running".into());
        }
        if version.files.is_empty() {
            return Err("this version has no files".into());
        }
        if is_all_junk(version) {
            return Err("this version has programs in it and no save".into());
        }
        let mut version = version.clone();
        let files = self.as_here(game, local, &version);
        let mapped = files
            .iter()
            .zip(&version.files)
            .any(|(here, there)| (&here.place, &here.relative) != (&there.place, &there.relative));
        version.files = files;
        let version = &version;
        let environment = self.environment_of(game, system, local)?;
        let prefix = environment.prefix().map(Path::to_path_buf);
        let installs = self.installs_of(game);
        let base = match installs.as_slice() {
            [one] => Some(one.dir.as_path()),
            _ => None,
        };
        let known = known_places(local);
        let mut places: HashMap<&Place, Vec<PathBuf>> = HashMap::new();
        for file in &version.files {
            if places.contains_key(&file.place) {
                continue;
            }
            let paths = match self.folders_for(
                (game, index),
                &known,
                version,
                &file.place,
                (environment, base),
            ) {
                Ok(paths) => paths,
                Err(Miss::Account(here)) => {
                    return Err(format!(
                        "the save belongs to another account (here: {})",
                        here.join(", ")
                    ));
                }
                Err(Miss::Other(error)) => return Err(error),
            };
            places.insert(&file.place, paths);
        }

        // no rule names these places: this device has to know them too
        let remember: Vec<PathBuf> = if version.chosen {
            let mut all: BTreeSet<PathBuf> = BTreeSet::new();
            for file in &version.files {
                for folder in &places[&file.place] {
                    all.insert(if version.only_files.contains(&file.place.portable) {
                        folder.join(&file.relative)
                    } else {
                        folder.clone()
                    });
                }
            }
            all.into_iter().collect()
        } else {
            Vec::new()
        };

        let staging = self.folder.join("inbox");
        let _ = std::fs::remove_dir_all(&staging);
        self.fetch(version, &staging)?;
        let files: Vec<NewFile> = version
            .files
            .iter()
            .flat_map(|f| {
                let (hash, relative, modified_ms) =
                    (f.hash.clone(), f.relative.clone(), f.modified_ms);
                let source = staging.join(&hash);
                places[&f.place].iter().map(move |folder| NewFile {
                    target: relative
                        .split('/')
                        .fold(folder.clone(), |path, part| path.join(part)),
                    source: source.clone(),
                    hash: hash.clone(),
                    modified_ms,
                })
            })
            .collect();
        // files the version doesn't have would mix two saves
        let kept = keys(&version.files);
        let remove: Vec<PathBuf> = local
            .map(|l| {
                l.files
                    .iter()
                    .filter(|f| !kept.contains(&(&f.place, f.relative.as_str())))
                    .map(|f| l.paths[&(f.place.clone(), f.relative.clone())].clone())
                    // the same file under a place of another name
                    .filter(|path| !files.iter().any(|f| f.target == *path))
                    .collect()
            })
            .unwrap_or_default();
        // the game may have saved since the files were read
        if let Some(local) = local {
            for file in &local.files {
                let path = &local.paths[&(file.place.clone(), file.relative.clone())];
                if hash_file(path).ok().as_deref() != Some(&file.hash) {
                    return Err("the save changed while it was being replaced".into());
                }
            }
        }
        let backup = self
            .folder
            .join("backups")
            .join(game)
            .join(format!("{}-{system}", now_ms()));
        place::replace(&files, &remove, &backup)?;
        let first = files.first().and_then(|f| f.target.parent());
        trace::note(
            &self.folder,
            trace::Entry {
                from: crate::play::shown_name(&version.device_name, "linux"),
                to: first.map_or_else(String::new, |p| p.display().to_string()),
                backup: backup
                    .file_name()
                    .filter(|_| local.is_some_and(|l| !l.files.is_empty()))
                    .map(|n| n.to_string_lossy().to_string()),
                ..trace::entry(
                    game,
                    &version.title,
                    if mapped { What::Mapped } else { What::Restored },
                )
            },
        );
        let _ = std::fs::remove_dir_all(&staging);
        if !remember.is_empty() {
            self.state.folders.insert(game.into(), remember);
        }
        self.state.base.insert(key.into(), version.id.clone());
        self.settle(key, prefix);
        if let Some(local) = local {
            self.note_accounts(key, &local.own);
        }
        self.state.moved_now.remove(game);
        self.state.asked.remove(game);
        self.save_state()
    }

    /// A version's files, by hash, in `to`: from the other device at home when
    /// it has sent them, else from the cloud.
    fn fetch(&self, version: &Version, to: &Path) -> Result<()> {
        std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
        let mut names = version.stored();
        let near = near::blobs(&self.folder);
        names.retain(|name| std::fs::copy(near.join(name), to.join(name)).is_err());
        if !names.is_empty() {
            self.store.fetch(BLOBS, &names, to)?;
        }
        if version.packed {
            for file in &version.files {
                let target = to.join(&file.hash);
                if !target.exists() {
                    pack::unpack(
                        &to.join(format!("{}{PACKED}", file.hash)),
                        &target,
                        file.size,
                    )
                    .map_err(|e| format!("damaged download: {e}"))?;
                }
            }
        }
        Ok(())
    }

    /// Every version whose files are still kept, with its game's name and
    /// Steam's number. Reads what is on this device already.
    pub(crate) fn kept_versions(&self) -> Vec<(String, Option<u64>, Version)> {
        let mut out = Vec::new();
        for (key, history) in self.histories() {
            let game = key.split('/').next().unwrap_or_default();
            let steam = self
                .index_of(game)
                .and_then(|i| self.manifest.games[i].steam);
            let kept = history.kept(&self.pins);
            for version in history.versions.values() {
                if kept.contains(version.id.as_str()) && !self.state.thinned.contains(&version.id) {
                    out.push((version.title.clone(), steam, version.clone()));
                }
            }
        }
        out.sort_by_key(|(_, _, v)| std::cmp::Reverse(v.created_ms));
        out
    }

    /// A version's files in an empty folder that is no game's, only to be
    /// read.
    pub(crate) fn lay_out(&self, version: &Version, to: &Path) -> Result<()> {
        let blobs = tempfile::tempdir().map_err(|e| e.to_string())?;
        self.fetch(version, blobs.path())?;
        for (at, file) in version.files.iter().enumerate() {
            // two places may have a file of the same name
            let target = to.join(at.to_string()).join(&file.relative);
            if let Some(dir) = target.parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            std::fs::copy(blobs.path().join(&file.hash), &target).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    fn tell(&self, live: &Live) {
        // only a help to the page: a failure to write it is no failure
        let _ = write_json(&self.folder.join(LIVE), live);
        if let Some(on_live) = &self.on_live {
            on_live(live);
        }
    }

    /// Looks, and with `act` also uploads and restores what is safe to.
    pub fn sync(&mut self, only: Option<&str>, act: bool) -> Result<Outcome> {
        let mut outcome = Outcome {
            last_sync_ms: self.state.last_sync_ms,
            ..Outcome::default()
        };
        let mut live = Live {
            phase: Phase::Checking,
            ..Live::default()
        };
        // one game before it starts is quick, and not the page's list
        let shown = only.is_none();
        if shown {
            self.tell(&live);
        }
        // before one game starts, only its own versions matter
        let pulled = match only {
            Some(game) if is_safe_id(game) => self.store.pull(
                &format!("{VERSIONS}/{game}"),
                &self.cloud_folder().join(game),
            ),
            _ => self.store.pull(VERSIONS, &self.cloud_folder()),
        };
        if let Err(error) = pulled {
            outcome.offline = Some(error);
        }
        if shown {
            live.phase = Phase::Scanning;
            self.tell(&live);
        }
        // one game's own places: the others were looked at before
        let index = match only {
            Some(game) => Some(self.index_of(game).ok_or("unknown game")?),
            None => None,
        };
        let report = scan_for(self.machine, self.manifest, index);
        self.forget_known_folders(&report.detections);
        // a shortcut whose prefix has a known game's save is that game under
        // the user's own name
        let explained: Vec<&str> = self
            .machine
            .shortcuts
            .iter()
            .filter(|(_, prefix)| {
                report
                    .detections
                    .iter()
                    .filter(|d| d.game_uuid.is_some())
                    .flat_map(|d| &d.locations)
                    .any(|l| {
                        self.machine.environments[l.environment_index].prefix() == Some(prefix)
                    })
            })
            .map(|(title, _)| title.as_str())
            .collect();
        outcome.unknown = report
            .detections
            .iter()
            .filter(|d| d.game_uuid.is_none())
            .flat_map(|d| d.locations.iter().map(move |l| (d, l)))
            .filter(|(_, l)| {
                !self
                    .state
                    .folders
                    .values()
                    .flatten()
                    .any(|p| p.starts_with(&l.path) || l.path.starts_with(p))
            })
            .map(|(d, l)| Unknown {
                path: l.path.clone(),
                name: d.title.clone(),
                files: l.saves().count(),
                size: l.saves().map(|f| f.size).sum(),
                modified_ms: l.saves().map(|f| f.modified_ms).max().unwrap_or(0),
                maybe: l.alternatives.first().cloned(),
            })
            .filter(|u| u.files > 0)
            .collect();
        outcome
            .unknown
            .sort_by_key(|u| std::cmp::Reverse(u.modified_ms));
        outcome.without_saves = report
            .without_saves
            .iter()
            .map(|t| (t, false))
            .chain(report.registry_only.iter().map(|t| (t, true)))
            .filter(|(title, _)| !explained.contains(&title.as_str()))
            .filter_map(|(title, in_registry)| {
                let known = self.manifest.games.iter().find(|g| g.name == *title)?;
                let game = game_uuid(known);
                Some(Missing {
                    suggested: self.suggested(&game),
                    game,
                    title: title.clone(),
                    steam_id: known.steam,
                    in_registry,
                })
            })
            .filter(|m| !self.state.folders.contains_key(&m.game))
            .collect();
        // a game without an install folder has its question too
        for (game, places) in &self.state.suggested {
            if places.iter().all(|p| is_steams(p))
                || self.state.folders.contains_key(game)
                || outcome.without_saves.iter().any(|m| m.game == *game)
            {
                continue;
            }
            if let Some(known) = self.manifest.games.iter().find(|g| game_uuid(g) == *game) {
                outcome.without_saves.push(Missing {
                    game: game.clone(),
                    title: known.name.clone(),
                    steam_id: known.steam,
                    in_registry: false,
                    suggested: self.suggested(game),
                });
            }
        }
        let local = self.local(report.detections, only);
        let histories = self.histories();
        let empty = History::default();
        let mut all: Vec<&String> = local.keys().chain(histories.keys()).collect();
        all.sort();
        all.dedup();
        let mut work: Vec<(usize, &String, Option<Version>)> = Vec::new();
        let mut starts: Vec<(usize, String)> = Vec::new();
        let mut kept_by_steam: Vec<String> = Vec::new();
        for key in all {
            if only.is_some_and(|o| !key.starts_with(&format!("{o}/"))) {
                continue;
            }
            let here = local.get(key);
            let history = histories.get(key).unwrap_or(&empty);
            // nothing here, and in the cloud only what never was a save
            let heads = history.heads();
            if here.is_none() && !heads.is_empty() && heads.iter().all(|v| is_all_junk(v)) {
                continue;
            }
            let steams = self.is_steams_to_write(key, here);
            let (status, message, head) = if steams {
                self.judge_to_send(key, here, history)
            } else {
                let (status, message) = self.judge(key, here, history);
                let head = history.heads().first().map(|v| (*v).clone());
                (status, message, head)
            };
            // the same game saves here in its other way, as a copy of it for
            // Windows does beside Steam's own: nothing is lost, and there is
            // nothing for the user to do
            let game = key.split('/').next().unwrap_or_default();
            let beside = local.iter().any(|(other, one)| {
                other != key && other.split('/').next() == Some(game) && !one.files.is_empty()
            });
            let (status, message) = if status == Status::LocalMissing && beside {
                (Status::NotInstalled, Some("other-kind".to_string()))
            } else {
                (status, message)
            };
            if steams {
                kept_by_steam.push(key.clone());
            }
            if act
                && status == Status::Conflict
                && let (Some(here), Some(head)) = (here, &head)
            {
                let game = key.split('/').next().unwrap_or_default();
                trace::note(
                    &self.folder,
                    trace::Entry {
                        from: crate::play::shown_name(&head.device_name, "linux"),
                        to: head.id.clone(),
                        ..trace::entry(game, &here.title, What::Conflict)
                    },
                );
            }
            if status == Status::Synced {
                self.settle(key, here.and_then(|h| h.prefix.clone()));
                if let Some(here) = here {
                    self.note_accounts(key, &here.own);
                }
            }
            if status == Status::Synced
                && let Some(head) = &head
                && self.state.base.get(key) != Some(&head.id)
            {
                self.state.base.insert(key.clone(), head.id.clone());
            }
            if act && outcome.offline.is_none() {
                if status == Status::Conflict
                    && !self.while_playing
                    && !steams
                    && let Some(here) = here
                    && let [head] = history.heads()[..]
                    && self.is_new_start(key, here, message.as_deref())
                {
                    starts.push((outcome.games.len(), head.id.clone()));
                }
                match (status, here, head) {
                    (Status::LocalNewer, Some(_), head) => {
                        work.push((outcome.games.len(), key, head));
                    }
                    (Status::CloudNewer, _, Some(head)) if !self.while_playing && !steams => {
                        work.push((outcome.games.len(), key, Some(head)));
                    }
                    _ => {}
                }
            }
            outcome
                .games
                .push(self.describe(key, here, history, status, message));
        }
        // all is known before the first byte moves
        live.total = work.len();
        let mut changed: Vec<(usize, &String)> = Vec::new();
        for (done, (at, key, head)) in work.into_iter().enumerate() {
            let here = local.get(key);
            let up = outcome.games[at].status == Status::LocalNewer;
            let files: Vec<u64> = match (&head, here) {
                (_, Some(here)) if up => here.files.iter().map(|f| f.size).collect(),
                (Some(head), _) => head.files.iter().map(|f| f.size).collect(),
                _ => Vec::new(),
            };
            if shown {
                live.phase = if up {
                    Phase::Uploading
                } else {
                    Phase::Downloading
                };
                live.title.clone_from(&outcome.games[at].title);
                (live.files, live.size) = (files.len(), files.iter().sum());
                live.done = done;
                live.outcome = outcome.clone();
                self.tell(&live);
            }
            let result = match (up, here, head) {
                (true, Some(here), head) => {
                    let parents = head.map(|h| h.id).into_iter().collect();
                    self.upload(key, here, parents)
                        .map(|_| outcome.uploaded.push(here.title.clone()))
                }
                (_, here, Some(head)) => self
                    .restore(key, here, &head)
                    .map(|()| outcome.restored.push(head.title.clone())),
                _ => Ok(()),
            };
            changed.push((at, key));
            let game = &mut outcome.games[at];
            match result {
                Ok(()) => game.status = Status::Synced,
                Err(error) => {
                    game.status = Status::Blocked;
                    game.message = Some(error);
                }
            }
        }
        for (at, version) in starts {
            let (game, system) = (
                outcome.games[at].game.clone(),
                outcome.games[at].system.clone(),
            );
            match self.choose(&game, &system, Some(&version)) {
                Ok(()) => {
                    outcome.games[at].status = Status::Synced;
                    outcome.games[at].message = None;
                    outcome.restored.push(outcome.games[at].title.clone());
                }
                // the user is asked, as before
                Err(error) => eprintln!("a new start: {error}"),
            }
        }
        if act && outcome.offline.is_none() && !self.while_playing {
            let histories = self.histories();
            for at in 0..outcome.games.len() {
                let game = &outcome.games[at];
                let key = key(&game.game, &game.system);
                let (Some(here), Some(history)) = (local.get(&key), histories.get(&key)) else {
                    continue;
                };
                if game.status != Status::Synced
                    || here.files.is_empty()
                    || kept_by_steam.contains(&key)
                {
                    continue;
                }
                let [head] = history.heads()[..] else {
                    continue;
                };
                let head = head.clone();
                match self.move_in(&key, here, &head) {
                    Ok(true) => outcome.restored.push(here.title.clone()),
                    Ok(false) => {}
                    // the old one is safe; the next sync tries again
                    Err(error) => outcome.games[at].message = Some(error),
                }
            }
        }
        if !changed.is_empty() {
            // with the versions made just now
            let histories = self.histories();
            for (at, key) in changed {
                let GameStatus {
                    status, message, ..
                } = outcome.games[at].clone();
                let history = histories.get(key).unwrap_or(&empty);
                outcome.games[at] = self.describe(key, local.get(key), history, status, message);
            }
        }
        if act && !self.while_playing {
            // it was closed, and what it wrote last is sent
            let done = |game: &str| {
                let of_game = |g: &&GameStatus| g.game == game;
                outcome
                    .games
                    .iter()
                    .find(of_game)
                    .is_none_or(|g| g.status == Status::Synced)
            };
            self.state
                .playing
                .retain(|game, _| only.is_some_and(|o| o != game) || !done(game));
        }
        if act
            && !self.keep_all
            && !self.while_playing
            && outcome.offline.is_none()
            && (only.is_none() || self.state.thinned_ms + THIN_EVERY_MS < now_ms())
        {
            // the saves are safe: this can wait for the next time
            if let Err(error) = self.thin() {
                eprintln!("old versions: {error}");
            }
        }
        if act && outcome.offline.is_none() && only.is_none() {
            self.state.last_sync_ms = now_ms();
        }
        self.save_state()?;
        outcome.last_sync_ms = self.state.last_sync_ms;
        if shown {
            live.phase = Phase::Done;
            live.done = live.total;
            live.outcome = outcome.clone();
            self.tell(&live);
        }
        Ok(outcome)
    }

    /// The games other devices have sent something of since the last look.
    /// Reads no folder of a game.
    pub fn news(&self) -> Result<Vec<String>> {
        let known = |game: &std::fs::DirEntry| {
            walkdir::WalkDir::new(game.path())
                .into_iter()
                .flatten()
                .filter(|e| e.file_type().is_file())
                .count()
        };
        let count = || -> BTreeMap<String, usize> {
            std::fs::read_dir(self.cloud_folder())
                .into_iter()
                .flatten()
                .flatten()
                .map(|g| (g.file_name().to_string_lossy().to_string(), known(&g)))
                .collect()
        };
        let before = count();
        self.store.pull(VERSIONS, &self.cloud_folder())?;
        Ok(count()
            .into_iter()
            .filter(|(game, files)| before.get(game) != Some(files))
            .map(|(game, _)| game)
            .collect())
    }

    /// This device's save beside what the cloud has, which it neither came
    /// from nor replaces: the user chooses between them. Whether it is new.
    pub fn add_beside(&mut self, game: &str, system: &str) -> Result<bool> {
        let key = key(game, system);
        let report = scan(self.machine, self.manifest);
        self.forget_known_folders(&report.detections);
        let mut local = self.local(report.detections, Some(game));
        let here = local.remove(&key).ok_or("there is no save in it")?;
        let histories = self.histories();
        let known = histories.get(&key).is_some_and(|history| {
            let kept = history.kept(&self.pins);
            history.versions.values().any(|v| {
                kept.contains(v.id.as_str()) && same_files(&fit(&v.files, &here.files), &here.files)
            })
        });
        if known {
            return Ok(false);
        }
        self.upload(&key, &here, Vec::new()).map(|_| true)
    }

    /// What is in `newer` that isn't in `older`, file by file, by their
    /// content. Reads nothing but the lists.
    pub fn compare(&self, game: &str, system: &str, older: &str, newer: &str) -> Result<Compared> {
        let histories = self.histories();
        let history = histories.get(&key(game, system)).ok_or("unknown game")?;
        let of = |id: &str| {
            let version = history.versions.get(id).ok_or("unknown version")?;
            let files: BTreeMap<String, (&str, u64)> = version
                .files
                .iter()
                .map(|f| (f.relative.clone(), (f.hash.as_str(), f.size)))
                .collect();
            Ok::<_, String>(files)
        };
        let (before, after) = (of(older)?, of(newer)?);
        let mut out = Compared::default();
        for (name, (hash, size)) in &after {
            match before.get(name) {
                None => out.added.push((name.clone(), *size)),
                Some((old, _)) if old == hash => out.same += 1,
                Some((_, old)) => out.changed.push((name.clone(), *old, *size)),
            }
        }
        out.removed = before
            .iter()
            .filter(|(name, _)| !after.contains_key(*name))
            .map(|(name, (_, size))| (name.clone(), *size))
            .collect();
        Ok(out)
    }

    /// What is in a version, and where each of its files would go on this
    /// device. Writes nothing.
    pub fn look_into(&self, game: &str, system: &str, id: &str, aim: &Aim) -> Result<Inside> {
        let key = key(game, system);
        let histories = self.histories();
        let version = histories
            .get(&key)
            .and_then(|h| h.versions.get(id))
            .ok_or("no such version")?;
        let report = scan(self.machine, self.manifest);
        let mut local = self.local(report.detections, Some(game));
        let mut inside = self.aimed(&key, local.remove(&key).as_ref(), version, aim)?;
        inside.running = self.runs(game);
        for spot in &mut inside.spots {
            for file in &mut spot.files {
                file.state = match &file.target {
                    None => "",
                    Some(path) if !path.is_file() => "new",
                    Some(path)
                        if std::fs::metadata(path).is_ok_and(|m| m.len() == file.size)
                            && hash_file(path).ok().as_deref() == Some(&file.hash) =>
                    {
                        "same"
                    }
                    Some(_) => "changed",
                };
            }
        }
        Ok(inside)
    }

    fn aimed(
        &self,
        key: &str,
        local: Option<&Local>,
        version: &Version,
        aim: &Aim,
    ) -> Result<Inside> {
        let (game, system) = key.split_once('/').ok_or("bad key")?;
        let index = self
            .index_of(game)
            .ok_or("this game is not in the manifest")?;
        for id in aim.ids.values() {
            if id.len() > 40 || !is_safe_id(id) {
                return Err("bad-id".into());
            }
        }
        for path in aim.folders.values() {
            let shared = self
                .machine
                .environments
                .iter()
                .flat_map(|e| e.places.folders.values())
                .any(|place| place.starts_with(path));
            if !path.is_absolute()
                || !path.is_dir()
                || path.components().count() < 3
                || path.components().any(|c| c.as_os_str() == "..")
                || path.starts_with(&self.folder)
                || shared
            {
                return Err("this folder can't be a save folder".into());
            }
        }
        for name in aim.names.values() {
            if !is_safe_relative(name) {
                return Err("file-name".into());
            }
        }
        let steam = self.manifest.games[index].steam.map(|n| n.to_string());
        let mut here = version.clone();
        here.files = self.as_here(game, local, version);
        let environment = self.environment_of(game, system, local);
        let installs = self.installs_of(game);
        let base = match installs.as_slice() {
            [one] => Some(one.dir.as_path()),
            _ => None,
        };
        let known = known_places(local);
        let mut out = Inside::default();
        let mut order: Vec<&Place> = Vec::new();
        for (file, was) in here.files.iter().zip(&version.files) {
            let at = if let Some(at) = order.iter().position(|p| **p == file.place) {
                at
            } else {
                order.push(&file.place);
                let at = order.len() - 1;
                let mut spot = Spot {
                    at,
                    place: was.place.portable.clone(),
                    saved_id: was.place.user_id.clone(),
                    picked: aim.folders.contains_key(&at),
                    ..Spot::default()
                };
                let found = match (aim.folders.get(&at), &environment) {
                    (Some(path), _) => Ok(path.clone()),
                    (None, Err(error)) => Err(Miss::Other(error.clone())),
                    (None, Ok(environment)) => self.place_here(
                        (game, index),
                        &known,
                        &here,
                        &file.place,
                        (environment, base),
                    ),
                };
                match found {
                    Ok(path) => spot.folder = Some(path),
                    Err(Miss::Other(error)) => spot.error = Some(error),
                    // as if its own number were here: the user says which one
                    // it becomes
                    Err(Miss::Account(others)) => {
                        let own = file.place.user_id.clone();
                        let other = others.first().cloned();
                        let as_other = other.clone().and_then(|other| {
                            let place = Place {
                                portable: file.place.portable.clone(),
                                user_id: Some(other),
                            };
                            let environment = environment.as_ref().ok()?;
                            self.place_here(
                                (game, index),
                                &known,
                                &here,
                                &place,
                                (environment, base),
                            )
                            .ok()
                        });
                        let own = own.or_else(|| other.clone());
                        if let (Some(path), Some(own), Some(other)) = (as_other, own, other) {
                            if !aim.ids.contains_key(&own) {
                                spot.error = Some("choose-id".into());
                            }
                            spot.folder = Some(with_last(&path, &other, &own));
                        } else {
                            spot.error = Some("choose-id".into());
                        }
                    }
                }
                if let Some(folder) = &mut spot.folder {
                    let start = private_start(folder);
                    *folder = self.numbers(folder, start, steam.as_deref(), aim, &mut out);
                }
                out.spots.push(spot);
                at
            };
            let target = match out.spots[at].folder.clone() {
                Some(folder) => {
                    let start = folder.components().count();
                    // the user picked the folder of a number itself: not one
                    // number in the other
                    let relative = aim
                        .names
                        .get(&format!("{at}/{}", file.relative))
                        .unwrap_or(&file.relative);
                    let below = match relative.split_once('/') {
                        Some((first, rest))
                            if out.spots[at].picked
                                && is_account_id(first)
                                && folder
                                    .file_name()
                                    .is_some_and(|n| is_account_id(&n.to_string_lossy())) =>
                        {
                            rest
                        }
                        _ => relative.as_str(),
                    };
                    let path = below.split('/').fold(folder, |path, part| path.join(part));
                    let path = self.numbers(&path, start, steam.as_deref(), aim, &mut out);
                    Some(rename_stem(&path, &aim.ids))
                }
                None => None,
            };
            out.spots[at].files.push(InsideFile {
                relative: file.relative.clone(),
                size: file.size,
                modified_ms: file.modified_ms,
                hash: file.hash.clone(),
                target,
                state: "",
                skipped: aim.skip.contains(&format!("{at}/{}", file.relative)),
            });
        }
        let targets: Vec<&PathBuf> = out
            .spots
            .iter()
            .flat_map(|s| s.files.iter().filter(|f| !f.skipped))
            .filter_map(|f| f.target.as_ref())
            .collect();
        if targets.iter().collect::<BTreeSet<_>>().len() != targets.len() {
            return Err("two-in-one".into());
        }
        // what only the other one had would mix two saves
        let mut remove: BTreeSet<PathBuf> = BTreeSet::new();
        for root in &out.roots {
            for file in walkdir::WalkDir::new(root)
                .follow_links(false)
                .into_iter()
                .flatten()
                .filter(|e| e.file_type().is_file())
                .take(5_000)
            {
                let below = file.path().strip_prefix(root).unwrap_or(file.path());
                let kind = classify(&below.to_string_lossy(), Tags::default());
                if matches!(
                    kind,
                    FileKind::Save | FileKind::SaveBackup | FileKind::Unknown
                ) && !targets.contains(&&file.path().to_path_buf())
                {
                    remove.insert(file.into_path());
                }
            }
        }
        // under another number, or in another folder, this device's own files
        // aren't touched
        if aim.folders.is_empty()
            && aim.ids.iter().all(|(from, to)| from == to)
            && let Some(local) = local
        {
            remove.extend(
                local
                    .paths
                    .values()
                    .filter(|p| !targets.contains(p))
                    .cloned(),
            );
        }
        // as a whole it takes the place of what was there; what the user puts
        // together by hand takes nothing away unless told to
        if aim.is_empty() || aim.clear {
            out.remove = remove.into_iter().collect();
        } else {
            out.beside = remove.into_iter().collect();
        }
        Ok(out)
    }

    /// The numbers of accounts in a path, from its `start`th part on: each is
    /// noted with the ones beside it, and written as the user wants it.
    fn numbers(
        &self,
        path: &Path,
        start: usize,
        steam: Option<&str>,
        aim: &Aim,
        out: &mut Inside,
    ) -> PathBuf {
        let mut now = PathBuf::new();
        let parts: Vec<_> = path.components().collect();
        for (n, part) in parts.iter().enumerate() {
            let name = part.as_os_str().to_string_lossy();
            let is_file = start > 0 && n + 1 == parts.len() && !path.is_dir() && name.contains('.');
            let is_number = n >= start
                && !is_file
                && is_account_id(&name)
                && !name.starts_with('0')
                && name.bytes().filter(u8::is_ascii_digit).count() >= 3
                && steam != Some(&*name);
            if !is_number {
                now.push(part);
                continue;
            }
            if !out.ids.iter().any(|one| one.id == name) {
                out.ids.push(Number {
                    id: name.to_string(),
                    to: aim.ids.get(&*name).cloned(),
                    beside: crate::shift::beside(&now),
                });
            }
            match aim.ids.get(&*name) {
                Some(new) => {
                    now.push(new);
                    if *new != name && !out.roots.contains(&now) {
                        out.roots.push(now.clone());
                    }
                }
                None => now.push(part),
            }
        }
        now
    }

    /// A version written where the user says: under another number, or in
    /// another folder. What lay there goes to a backup that can be taken
    /// back; the save under the old number stays as it is.
    pub fn choose_into(&mut self, game: &str, system: &str, id: &str, aim: &Aim) -> Result<()> {
        if aim.is_empty() {
            return self.choose(game, system, Some(id));
        }
        self.store.pull(VERSIONS, &self.cloud_folder())?;
        let key = key(game, system);
        if self.runs(game) {
            return Err("the game is running".into());
        }
        let report = scan(self.machine, self.manifest);
        let mut local = self.local(report.detections, Some(game));
        let here = local.remove(&key);
        let histories = self.histories();
        let history = histories.get(&key).cloned().unwrap_or_default();
        let kept = history.kept(&self.pins);
        let version = history
            .versions
            .get(id)
            .filter(|v| kept.contains(v.id.as_str()))
            .ok_or("no such version")?
            .clone();
        if version.files.is_empty() {
            return Err("this version has no files".into());
        }
        if is_all_junk(&version) {
            return Err("this version has programs in it and no save".into());
        }
        let inside = self.aimed(&key, here.as_ref(), &version, aim)?;
        if let Some(error) = inside.spots.iter().find_map(|s| s.error.clone()) {
            return Err(error);
        }
        // what is here now goes to the cloud first, so that it can come back
        if let Some(here) = &here
            && !here.files.is_empty()
            && !history.versions.values().any(|v| {
                kept.contains(v.id.as_str()) && same_files(&fit(&v.files, &here.files), &here.files)
            })
        {
            let base = self.state.base.get(&key).cloned().into_iter().collect();
            self.upload(&key, here, base)?;
        }
        let staging = self.folder.join("inbox");
        let _ = std::fs::remove_dir_all(&staging);
        self.fetch(&version, &staging)?;
        let owner = aim
            .ids
            .values()
            .find(|id| id.len() == 17)
            .and_then(|id| id.parse::<u64>().ok());
        let mut files = Vec::new();
        for (n, file) in inside
            .spots
            .iter()
            .flat_map(|s| &s.files)
            .filter(|f| !f.skipped)
            .enumerate()
        {
            let target = file.target.clone().ok_or("choose-folder")?;
            let mut source = staging.join(&file.hash);
            let mut hash = file.hash.clone();
            if !aim.ids.is_empty() && crate::inside::may(&file.relative) {
                let mut bytes = std::fs::read(&source).map_err(|e| e.to_string())?;
                if crate::inside::owner(&bytes).is_some() {
                    let owner = owner.ok_or("id-inside: the folder has no account's number")?;
                    crate::inside::give(&mut bytes, owner)?;
                    source = staging.join(format!("given-{n}"));
                    std::fs::write(&source, &bytes).map_err(|e| e.to_string())?;
                    hash = hash_file(&source).map_err(|e| e.to_string())?;
                }
            }
            files.push(NewFile {
                target,
                source,
                hash,
                modified_ms: now_ms(),
            });
        }
        if files.is_empty() {
            return Err("nothing-chosen".into());
        }
        let had = files.iter().any(|f| f.target.is_file()) || !inside.remove.is_empty();
        let backup = self
            .folder
            .join("backups")
            .join(game)
            .join(format!("{}-into", now_ms()));
        place::replace(&files, &inside.remove, &backup)?;
        let _ = std::fs::remove_dir_all(&staging);
        trace::note(
            &self.folder,
            trace::Entry {
                from: crate::play::shown_name(&version.device_name, "linux"),
                to: files
                    .first()
                    .and_then(|f| f.target.parent())
                    .map_or_else(String::new, |p| p.display().to_string()),
                backup: backup
                    .file_name()
                    .filter(|_| had)
                    .map(|n| n.to_string_lossy().to_string()),
                ..trace::entry(game, &version.title, What::Mapped)
            },
        );
        if aim.once {
            return Ok(());
        }
        if let Some(account) = aim.ids.values().find(|id| is_account(id)) {
            self.use_account(game, account)?;
        }
        if !aim.folders.is_empty() {
            // no rule names it: from now on the save is looked for there
            let folders: BTreeSet<PathBuf> = inside
                .spots
                .iter()
                .filter_map(|s| s.folder.clone())
                .collect();
            self.state
                .folders
                .insert(game.into(), folders.into_iter().collect());
            self.state.confirmed.insert(game.into());
            self.state.ignored.remove(game);
            self.state.suggested.remove(game);
            self.state.learned.remove(game);
        }
        self.state.asked.remove(game);
        self.state.moved.remove(game);
        self.state.moved_now.remove(game);
        self.save_state()?;
        // the user's choice; without a network it is asked about later
        if let Err(error) = self.choose(game, system, None) {
            eprintln!("{game}: {error}");
        }
        Ok(())
    }

    /// The user's choice: this device's save (`None`) or a version. Every
    /// other version stays in the cloud, and the choice becomes the newest.
    pub fn choose(&mut self, game: &str, system: &str, version: Option<&str>) -> Result<()> {
        self.store.pull(VERSIONS, &self.cloud_folder())?;
        let key = key(game, system);
        let report = scan(self.machine, self.manifest);
        self.forget_known_folders(&report.detections);
        let mut local = self.local(report.detections, Some(game));
        if let Some((_, message)) = local.get(&key).and_then(|l| l.problem.clone()) {
            return Err(if message.is_empty() {
                "link this save to its game first".into()
            } else {
                message
            });
        }
        let histories = self.histories();
        let history = histories.get(&key).cloned().unwrap_or_default();
        let heads: Vec<String> = history.heads().iter().map(|v| v.id.clone()).collect();
        let Some(id) = version else {
            let here = local
                .remove(&key)
                .ok_or("there is no save on this device")?;
            return self.upload(&key, &here, heads).map(|_| ());
        };
        let kept = history.kept(&self.pins);
        let wanted = history
            .versions
            .get(id)
            .filter(|v| kept.contains(v.id.as_str()))
            .ok_or("no such version")?
            .clone();
        // what is here now goes to the cloud first, so that it can come back
        let here = local.remove(&key);
        let mut parents = heads;
        if let Some(here) = &here
            && !here.files.is_empty()
            && !history.versions.values().any(|v| {
                kept.contains(v.id.as_str()) && same_files(&fit(&v.files, &here.files), &here.files)
            })
        {
            let base = self.state.base.get(&key).cloned().into_iter().collect();
            parents.push(self.upload(&key, here, base)?.id);
        }
        self.restore(&key, here.as_ref(), &wanted)?;
        if parents != [wanted.id.clone()] {
            let report = scan(self.machine, self.manifest);
            let mut now = self.local(report.detections, Some(game));
            let now = now.remove(&key).ok_or("the restored save was not found")?;
            if !same_files(&now.files, &fit(&wanted.files, &now.files)) {
                return Err("the restored save is not the chosen version".into());
            }
            self.upload(&key, &now, parents)?;
        }
        Ok(())
    }
}
