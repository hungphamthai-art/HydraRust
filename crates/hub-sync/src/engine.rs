//! Compares this device's saves with the cloud's and does what is safe.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hub_discovery::fingerprint::{hash_file, is_settled};
use hub_discovery::machine::{Environment, Install, Machine};
use hub_discovery::manifest::{Manifest, Os};
use hub_discovery::mapping::{Target, target};
use hub_discovery::process::{self, Process};
use hub_discovery::scan::{Confidence, Detection, Location, by_store_id, chosen, game_uuid, scan};
use serde::Serialize;

use crate::model::{
    FORMAT, History, Place, Result, SavedFile, State, Version, is_safe_id, is_safe_relative, keys,
    read_json, same_files, write_json,
};
use crate::place::{self, NewFile};
use crate::store::Store;

const VERSIONS: &str = "versions";
const BLOBS: &str = "blobs";
/// How long a save must stay as it is before it is read.
const QUIET: Duration = Duration::from_millis(1_500);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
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

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionInfo {
    pub id: String,
    pub device: String,
    pub created_ms: u64,
    pub files: usize,
    pub size: u64,
    pub newest: bool,
}

#[derive(Clone, Debug, Serialize)]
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
    pub message: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub games: Vec<GameStatus>,
    pub uploaded: Vec<String>,
    pub restored: Vec<String>,
    /// The cloud could not be reached; everything local is still true.
    pub offline: Option<String>,
    /// Installed games no save was found for.
    pub without_saves: Vec<Missing>,
    pub last_sync_ms: u64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Missing {
    pub game: String,
    pub title: String,
    pub steam_id: Option<u64>,
    /// Its saves are in the Windows registry, which is not supported.
    pub in_registry: bool,
}

struct Local {
    title: String,
    steam_id: Option<u64>,
    installed: bool,
    confidence: Confidence,
    locations: Vec<Location>,
    files: Vec<SavedFile>,
    paths: HashMap<(Place, String), PathBuf>,
    problem: Option<(Status, String)>,
}

pub struct Engine<'a> {
    pub folder: PathBuf,
    pub store: &'a dyn Store,
    pub machine: &'a Machine,
    pub manifest: &'a Manifest,
    pub processes: Vec<Process>,
    pub state: State,
    _lock: std::fs::File,
}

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
            state.device_id = uuid::Uuid::new_v4().simple().to_string();
            write_json(&folder.join("state.json"), &state)?;
        }
        Ok(Engine {
            folder: folder.to_path_buf(),
            store,
            machine,
            manifest,
            processes,
            state,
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
        self.manifest
            .games
            .iter()
            .position(|g| game_uuid(g) == game)
    }

    fn is_running(&self, game: &str, steam: Option<u64>) -> bool {
        let installs = self.installs_of(game);
        self.processes.iter().any(|p| {
            process::role(&p.name) == process::Role::Other
                && (steam.is_some() && p.steam_app == steam
                    || p.executable
                        .as_deref()
                        .is_some_and(|e| installs.iter().any(|i| process::is_inside(e, &i.dir))))
        })
    }

    /// This device's saves, one per game and system.
    fn local(&self, mut detections: Vec<Detection>, only: Option<&str>) -> BTreeMap<String, Local> {
        // the user's folder replaces whatever was found
        detections.retain(|d| {
            d.game_uuid
                .as_ref()
                .is_none_or(|g| !self.state.folders.contains_key(g))
        });
        for (game, path) in &self.state.folders {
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
                locations: vec![chosen(self.machine, &self.installs_of(game), path)],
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
                    || location.portable == "<custom>")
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
                    problem: None,
                });
                entry.confidence = entry.confidence.min(location.confidence);
                entry.locations.push(location);
            }
        }
        for (key, local) in &mut out {
            let game = key.split('/').next().unwrap_or_default();
            if self.state.ignored.contains(game) {
                local.problem = Some((Status::Ignored, String::new()));
                continue;
            }
            if local.confidence != Confidence::High && !self.state.confirmed.contains(game) {
                local.problem = Some((Status::NeedsConfirmation, String::new()));
                continue;
            }
            if self.is_running(game, local.steam_id) {
                local.problem = Some((Status::Busy, "the game is running".into()));
                continue;
            }
            if let Err(problem) = self.read(local) {
                local.problem = Some(problem);
            }
        }
        out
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
                    let Ok(Some(version)) = read_json::<Version>(&file.path()) else {
                        continue;
                    };
                    let named = file
                        .path()
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string());
                    let valid = version.format == FORMAT
                        && version.game == game
                        && version.system == folder
                        && is_safe_id(&version.id)
                        && named.as_deref() == Some(&version.id)
                        && version.files.iter().all(|f| {
                            is_safe_relative(&f.relative)
                                && f.hash.len() == 64
                                && f.hash.bytes().all(|b| b.is_ascii_hexdigit())
                        });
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
        if same_files(files, &head.files) {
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
            return match base {
                Some(_) => (Status::LocalMissing, None),
                None => (Status::CloudNewer, None),
            };
        }
        match base {
            Some(base)
                if same_files(files, &base.files) && history.descends(&head.id, &base.id) =>
            {
                (Status::CloudNewer, None)
            }
            // also when the other device chose the save this one went on from
            Some(base)
                if base.id == head.id
                    || (same_files(&head.files, &base.files)
                        && history.descends(&head.id, &base.id)) =>
            {
                (Status::LocalNewer, None)
            }
            // no base: never synced here, and the two differ
            _ => (Status::Conflict, None),
        }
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
        let mut versions: Vec<&Version> = history.versions.values().collect();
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
                    device: v.device_name.clone(),
                    created_ms: v.created_ms,
                    files: v.files.len(),
                    size: v.files.iter().map(|f| f.size).sum(),
                    newest: heads.contains(&v.id.as_str()),
                })
                .collect(),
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
        let created_ms = now_ms();
        let version = Version {
            format: FORMAT,
            id: format!(
                "{created_ms}-{}-{}",
                &self.state.device_id[..8.min(self.state.device_id.len())],
                &uuid::Uuid::new_v4().simple().to_string()[..8]
            ),
            game: game.into(),
            title: local.title.clone(),
            system: system.into(),
            parents,
            device_id: self.state.device_id.clone(),
            device_name: self.state.device_name.clone(),
            created_ms,
            chosen: self.state.folders.contains_key(game),
            files: local.files.clone(),
        };
        let outbox = self.folder.join("outbox");
        let _ = std::fs::remove_dir_all(&outbox);
        let blobs = outbox.join(BLOBS);
        std::fs::create_dir_all(&blobs).map_err(|e| e.to_string())?;
        for file in &local.files {
            let path = &local.paths[&(file.place.clone(), file.relative.clone())];
            let copy = blobs.join(&file.hash);
            std::fs::copy(path, &copy).map_err(|e| format!("{}: {e}", path.display()))?;
            if hash_file(&copy).map_err(|e| e.to_string())? != file.hash {
                return Err(format!("{} changed during the upload", path.display()));
            }
        }
        self.store.push(&blobs, BLOBS)?;
        let versions = outbox.join(VERSIONS);
        let name = format!("{game}/{system}/{}.json", version.id);
        write_json(&versions.join(&name), &version)?;
        self.store.push(&versions, VERSIONS)?;
        write_json(&self.cloud_folder().join(&name), &version)?;
        let _ = std::fs::remove_dir_all(&outbox);
        self.state.base.insert(key.into(), version.id.clone());
        self.save_state()?;
        Ok(version)
    }

    /// The environment a version's files go to when no save is here yet.
    fn home_for(&self, game: &str, system: &str) -> Result<&Environment> {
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
                None => !e.is_prefix,
            })
            .collect();
        match owned.as_slice() {
            [one] => Ok(one),
            [] if system == "windows" => {
                Err("start the game once so that Proton makes its folder".into())
            }
            [] => Err("this device can't run this build".into()),
            _ => Err("several places could hold this save; start the game once".into()),
        }
    }

    fn restore(&mut self, key: &str, local: Option<&Local>, version: &Version) -> Result<()> {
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
        // where the save already is, else where the game would look
        let used = local.and_then(|l| {
            l.locations
                .iter()
                .find(|p| !p.portable.starts_with("<base>") && !p.portable.starts_with("<root>"))
                .map(|p| &self.machine.environments[p.environment_index])
        });
        let environment = match used {
            Some(environment) => environment,
            None => self.home_for(game, system)?,
        };
        let installs = self.installs_of(game);
        let base = match installs.as_slice() {
            [one] => Some(one.dir.as_path()),
            _ => None,
        };
        let known: HashMap<Place, &Path> = local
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
            .unwrap_or_default();
        let mut places: HashMap<&Place, PathBuf> = HashMap::new();
        for file in &version.files {
            if places.contains_key(&file.place) {
                continue;
            }
            let picked = self.state.folders.get(game);
            let path = if let Some(path) = known.get(&file.place) {
                path.to_path_buf()
            } else if let Some(path) = picked {
                // an empty folder the user just picked
                path.clone()
            } else if file.place.portable == "<custom>" {
                return Err("choose-folder".into());
            } else {
                match target(
                    &self.manifest.games[index],
                    &file.place.portable,
                    file.place.user_id.as_deref(),
                    environment,
                    base,
                ) {
                    Target::Exact(path) => path,
                    Target::ChooseAccount(here) => {
                        return Err(format!(
                            "the save belongs to another account (here: {})",
                            here.join(", ")
                        ));
                    }
                    Target::Confirm(_) | Target::Unknown => {
                        return Err(format!("no place here for {}", file.place.portable));
                    }
                }
            };
            places.insert(&file.place, path);
        }

        if places.len() > 1 && self.state.folders.contains_key(game) {
            return Err("this save has several folders; let the app find them".into());
        }
        let remember = (version.chosen && places.len() == 1)
            .then(|| places.values().next().cloned())
            .flatten();

        let staging = self.folder.join("inbox");
        let _ = std::fs::remove_dir_all(&staging);
        let mut names: Vec<String> = version.files.iter().map(|f| f.hash.clone()).collect();
        names.sort();
        names.dedup();
        self.store.fetch(BLOBS, &names, &staging)?;
        let files: Vec<NewFile> = version
            .files
            .iter()
            .map(|f| NewFile {
                target: f
                    .relative
                    .split('/')
                    .fold(places[&f.place].clone(), |path, part| path.join(part)),
                source: staging.join(&f.hash),
                hash: f.hash.clone(),
                modified_ms: f.modified_ms,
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
        let _ = std::fs::remove_dir_all(&staging);
        if let Some(folder) = remember {
            self.state.folders.insert(game.into(), folder);
        }
        self.state.base.insert(key.into(), version.id.clone());
        self.save_state()
    }

    /// Looks, and with `act` also uploads and restores what is safe to.
    pub fn sync(&mut self, only: Option<&str>, act: bool) -> Result<Outcome> {
        let mut outcome = Outcome::default();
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
        let report = scan(self.machine, self.manifest);
        outcome.without_saves = report
            .without_saves
            .iter()
            .map(|t| (t, false))
            .chain(report.registry_only.iter().map(|t| (t, true)))
            .filter_map(|(title, in_registry)| {
                let known = self.manifest.games.iter().find(|g| g.name == *title)?;
                Some(Missing {
                    game: game_uuid(known),
                    title: title.clone(),
                    steam_id: known.steam,
                    in_registry,
                })
            })
            .filter(|m| !self.state.folders.contains_key(&m.game))
            .collect();
        let local = self.local(report.detections, only);
        let histories = self.histories();
        let empty = History::default();
        let mut all: Vec<&String> = local.keys().chain(histories.keys()).collect();
        all.sort();
        all.dedup();
        for key in all {
            if only.is_some_and(|o| !key.starts_with(&format!("{o}/"))) {
                continue;
            }
            let here = local.get(key);
            let history = histories.get(key).unwrap_or(&empty);
            let (mut status, mut message) = self.judge(key, here, history);
            let head = history.heads().first().map(|v| (*v).clone());
            if status == Status::Synced
                && let Some(head) = &head
                && self.state.base.get(key) != Some(&head.id)
            {
                self.state.base.insert(key.clone(), head.id.clone());
            }
            if act && outcome.offline.is_none() {
                let done = match (status, here, &head) {
                    (Status::LocalNewer, Some(here), _) => {
                        let parents = head.iter().map(|h| h.id.clone()).collect();
                        self.upload(key, here, parents)
                            .map(|_| outcome.uploaded.push(here.title.clone()))
                    }
                    (Status::CloudNewer, _, Some(head)) => self
                        .restore(key, here, head)
                        .map(|()| outcome.restored.push(head.title.clone())),
                    _ => {
                        outcome
                            .games
                            .push(self.describe(key, here, history, status, message));
                        continue;
                    }
                };
                match done {
                    Ok(()) => status = Status::Synced,
                    Err(error) => {
                        status = Status::Blocked;
                        message = Some(error);
                    }
                }
            }
            outcome
                .games
                .push(self.describe(key, here, history, status, message));
        }
        if act && outcome.offline.is_none() && only.is_none() {
            self.state.last_sync_ms = now_ms();
        }
        self.save_state()?;
        outcome.last_sync_ms = self.state.last_sync_ms;
        Ok(outcome)
    }

    /// The user's choice: this device's save (`None`) or a version. Every
    /// other version stays in the cloud, and the choice becomes the newest.
    pub fn choose(&mut self, game: &str, system: &str, version: Option<&str>) -> Result<()> {
        self.store.pull(VERSIONS, &self.cloud_folder())?;
        let key = key(game, system);
        let report = scan(self.machine, self.manifest);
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
        let wanted = history.versions.get(id).ok_or("no such version")?.clone();
        // what is here now goes to the cloud first, so that it can come back
        let here = local.remove(&key);
        let mut parents = heads;
        if let Some(here) = &here
            && !here.files.is_empty()
            && !history
                .versions
                .values()
                .any(|v| same_files(&v.files, &here.files))
        {
            let base = self.state.base.get(&key).cloned().into_iter().collect();
            parents.push(self.upload(&key, here, base)?.id);
        }
        self.restore(&key, here.as_ref(), &wanted)?;
        if parents != [wanted.id.clone()] {
            let report = scan(self.machine, self.manifest);
            let mut now = self.local(report.detections, Some(game));
            let now = now.remove(&key).ok_or("the restored save was not found")?;
            if !same_files(&now.files, &wanted.files) {
                return Err("the restored save is not the chosen version".into());
            }
            self.upload(&key, &now, parents)?;
        }
        Ok(())
    }
}
