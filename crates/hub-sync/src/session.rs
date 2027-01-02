//! One device's sync, put together: the game list, this computer with the
//! Hydra library, Google Drive, and the engine.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hub_discovery::machine::{LibraryGame, Machine};
use hub_discovery::manifest::{Manifest, normalize};
use hub_discovery::process;
use hub_discovery::scan::game_uuid;
use hub_discovery::shortcuts;

use serde::{Deserialize, Serialize};

use crate::engine::{BLOBS, Engine, OnLive, Outcome, Status, VERSIONS, now_ms};
use crate::guard;
use crate::model::{Result, State, read_json, write_json};
use crate::near::{self, Near};
use crate::play::{self, Event};
use crate::store::{Client, Folder, Rclone, Store, rclone_program};
use crate::trophies;

const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";
const MANIFEST_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const LIBRARY: &str = "library.json";

pub struct Session {
    pub folder: PathBuf,
    /// Another home folder than this user's (tests).
    pub home: Option<PathBuf>,
    /// A folder instead of Google Drive.
    pub store: Option<PathBuf>,
    pub name: Option<String>,
    /// See [`Rclone::quick`].
    pub quick: bool,
    /// Told how a sync goes on.
    pub on_live: Option<OnLive>,
    /// The other devices at home, see [`Near`].
    pub near: Option<Arc<Near>>,
    /// The hours are sent by the caller, after it told the user about the
    /// save.
    pub hours_later: bool,
    manifest: Option<Manifest>,
}

const CACHED: &str = "outcome.json";
const PACKED_MANIFEST: &str = "manifest.packed";

/// What the last looks found, of every game.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cached {
    /// When every game was looked at.
    pub full_ms: u64,
    pub outcome: Outcome,
}

pub fn cached(folder: &Path) -> Cached {
    read_json(&folder.join(CACHED))
        .ok()
        .flatten()
        .unwrap_or_default()
}

impl Cached {
    /// For display and launch notices only. Never persist this projection:
    /// a missing mount does not mean the user wants to delete a save.
    pub fn checked(mut self) -> Self {
        for game in &mut self.outcome.games {
            if game.local_files == 0 || game.places.is_empty() || game.status == Status::Ignored {
                continue;
            }
            let mut missing = 0;
            let mut unreadable = false;
            for path in &game.places {
                match std::fs::metadata(path) {
                    Ok(meta) if meta.is_file() => (),
                    Ok(_) => match std::fs::read_dir(path).and_then(|mut d| d.next().transpose()) {
                        Ok(None) => missing += 1,
                        Ok(Some(_)) => (),
                        Err(_) => unreadable = true,
                    },
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => missing += 1,
                    Err(_) => unreadable = true,
                }
            }
            if missing == 0 && !unreadable {
                continue;
            }
            if missing == game.places.len() {
                game.local_files = 0;
                game.local_size = 0;
                game.local_modified_ms = 0;
                game.copies.clear();
                game.together.clear();
                game.status = Status::LocalMissing;
            } else if game.status != Status::Conflict {
                game.status = Status::Blocked;
            }
        }
        self
    }
}

/// What this device is called, for the user.
pub fn computer_name() -> String {
    let read = |path: &str| std::fs::read_to_string(path).ok();
    [
        std::env::var("COMPUTERNAME").ok(),
        read("/etc/hostname"),
        // a system without that file still has a name
        read("/proc/sys/kernel/hostname"),
    ]
    .into_iter()
    .flatten()
    .map(|n| n.trim().to_string())
    .find(|n| !n.is_empty() && n != "localhost" && n != "(none)")
    .unwrap_or_else(|| system_name().into())
}

fn system_name() -> &'static str {
    if cfg!(windows) { "Windows" } else { "Linux" }
}

/// Where the app and the Decky plugin keep the sync's state: the same place,
/// so that one sign-in is enough on a device.
pub fn default_folder() -> Result<PathBuf> {
    Ok(dirs::config_dir()
        .ok_or("no config folder")?
        .join("gamehub")
        .join("sync"))
}

impl Session {
    pub fn new(folder: PathBuf) -> Result<Session> {
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        Ok(Session {
            folder,
            home: None,
            store: None,
            name: None,
            quick: false,
            on_live: None,
            near: None,
            hours_later: false,
            manifest: None,
        })
    }

    pub fn drive(&self) -> Rclone {
        Rclone {
            quick: self.quick,
            ..Rclone::drive(self.folder.join("rclone.conf"))
        }
    }

    pub fn is_connected(&self) -> bool {
        self.store.is_some() || self.drive().is_connected()
    }

    pub fn open_store(&self) -> Result<Box<dyn Store>> {
        if let Some(folder) = &self.store {
            return Ok(Box::new(Folder(folder.clone())));
        }
        let drive = self.drive();
        if !drive.is_connected() {
            return Err("not-connected: sign in to Google Drive first".into());
        }
        Ok(Box::new(drive))
    }

    /// The Hydra library, written by the app: its database is the app's
    /// alone while it runs, and the Decky plugin needs the games too.
    pub fn set_library(&self, games: &[LibraryGame]) -> Result<()> {
        write_json(&self.folder.join(LIBRARY), &games)
    }

    /// Ludusavi's list: the downloaded one, else the one in the package.
    fn load_manifest(&self) -> Result<Manifest> {
        let own = self.folder.join("manifest.yaml");
        let fresh = std::fs::metadata(&own)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < MANIFEST_MAX_AGE));
        if !fresh && self.store.is_none() {
            let new = self.folder.join("manifest.new");
            let mut command = std::process::Command::new(rclone_program());
            crate::store::without_window(&mut command);
            let done = command
                .args([
                    "copyurl",
                    MANIFEST_URL,
                    "--contimeout",
                    "10s",
                    "--retries",
                    "1",
                ])
                .arg(&new)
                .output();
            // only a list that reads replaces the old one
            if done.is_ok_and(|o| o.status.success())
                && let Ok(text) = std::fs::read_to_string(&new)
                && let Ok(manifest) = Manifest::parse(&text)
                && manifest.games.len() > 1_000
            {
                let _ = std::fs::rename(&new, &own);
                return Ok(manifest);
            }
            let _ = std::fs::remove_file(&new);
        }
        let packaged = std::env::current_exe()
            .ok()
            .and_then(|e| Some(e.parent()?.join("manifest.yaml")));
        for path in [Some(own), packaged].into_iter().flatten() {
            if let Some(manifest) = self.read_manifest(&path) {
                return Ok(manifest);
            }
        }
        Err("the game list could not be downloaded".into())
    }

    /// A list from its file, or from what an earlier look made of the same
    /// file: every command needs it, and reading the text takes seconds.
    fn read_manifest(&self, path: &Path) -> Option<Manifest> {
        let about = std::fs::metadata(path).ok()?;
        let modified = about.modified().ok()?;
        let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
        let of = format!("{} {} {}", path.display(), about.len(), since.as_nanos());
        let packed = self.folder.join(PACKED_MANIFEST);
        if let Ok(bytes) = std::fs::read(&packed)
            && let Some(manifest) = Manifest::unpack(&bytes, &of)
        {
            return Some(manifest);
        }
        let manifest = Manifest::parse(&std::fs::read_to_string(path).ok()?).ok()?;
        // without it the next look takes longer, nothing else; two that write
        // at once must not mix
        if let Ok(bytes) = manifest.pack(&of) {
            let new = self
                .folder
                .join(format!("{PACKED_MANIFEST}.{}", std::process::id()));
            if std::fs::write(&new, bytes).is_err() || std::fs::rename(&new, &packed).is_err() {
                let _ = std::fs::remove_file(&new);
            }
        }
        Some(manifest)
    }

    /// Lets go of the list of all games, the biggest thing here: it is there
    /// again when it is needed. True when there was one.
    pub fn rest(&mut self) -> bool {
        self.manifest.take().is_some()
    }

    /// This computer with the library, and the game list with the library's
    /// own games.
    pub fn machine(&mut self) -> Result<Machine> {
        if self.manifest.is_none() {
            self.manifest = Some(self.load_manifest()?);
        }
        let mut machine = match &self.home {
            Some(home) => Some(Machine::linux(home)),
            None => Machine::current(),
        }
        .ok_or("no home folder")?;
        let games: Vec<LibraryGame> = read_json(&self.folder.join(LIBRARY))
            .ok()
            .flatten()
            .unwrap_or_default();
        if let Some(manifest) = &mut self.manifest {
            machine.add_library(&games, manifest);
            let mut names: Vec<String> = games.iter().map(|g| g.title.clone()).collect();
            if cfg!(target_os = "linux")
                && let Some(mut list) = shortcuts::all(&machine.steam_roots)
            {
                crate::epic::rename(&mut list);
                list.retain(|s| !shortcuts::NOT_GAMES.contains(&s.title.as_str()));
                names.extend(list.iter().map(|s| s.title.clone()));
                machine.add_shortcuts(&list, manifest);
            }
            // for what runs without the list of all games
            let numbers: BTreeMap<String, u64> = names
                .iter()
                .filter_map(|n| {
                    let at = manifest.by_name(n)?;
                    Some((normalize(n), manifest.games[at].steam?))
                })
                .collect();
            let path = self.folder.join(trophies::NUMBERS);
            if read_json(&path).ok().flatten().as_ref() != Some(&numbers) {
                write_json(&path, &numbers)?;
            }
        }
        Ok(machine)
    }

    /// The sync's id of a library game.
    pub fn game_id(&mut self, shop: &str, object_id: &str, title: &str) -> Result<String> {
        self.machine()?;
        let manifest = self.manifest.as_ref().ok_or("no game list")?;
        let steam = object_id.parse().ok().filter(|_| shop == "steam");
        steam
            .and_then(|id| manifest.by_steam(id))
            .or_else(|| manifest.by_name(title))
            .map(|at| game_uuid(&manifest.games[at]))
            .ok_or_else(|| "unknown game".into())
    }

    /// A game's title and Steam number, by the sync's id.
    pub fn game(&self, id: &str) -> Option<(String, Option<u64>)> {
        let games = &self.manifest.as_ref()?.games;
        let game = games.iter().find(|g| game_uuid(g) == id)?;
        Some((game.name.clone(), game.steam))
    }

    pub fn with_engine<T>(&mut self, work: impl FnOnce(&mut Engine) -> Result<T>) -> Result<T> {
        let store = self.open_store()?;
        let machine = self.machine()?;
        let manifest = self.manifest.as_ref().ok_or("no game list")?;
        let mut engine = Engine::open(
            &self.folder,
            store.as_ref(),
            &machine,
            manifest,
            process::list()?,
        )?;
        engine.on_live.clone_from(&self.on_live);
        engine.near.clone_from(&self.near);
        engine.watch_processes = true;
        if let Some(name) = &self.name {
            engine.state.device_name = name.clone();
        } else if matches!(engine.state.device_name.as_str(), "" | "?") {
            engine.state.device_name = computer_name();
        }
        work(&mut engine)
    }

    /// Every place a save is in on this device, also of a game that isn't
    /// synced: nothing there may be thrown away.
    pub fn save_places(&mut self) -> Result<Vec<PathBuf>> {
        let machine = self.machine()?;
        let manifest = self.manifest.as_ref().ok_or("no game list")?;
        let state: State = read_json(&self.folder.join("state.json"))?.unwrap_or_default();
        let mut out: Vec<PathBuf> = hub_discovery::scan::scan(&machine, manifest)
            .detections
            .into_iter()
            .flat_map(|d| d.locations)
            .map(|l| l.path)
            .collect();
        for places in [&state.folders, &state.suggested] {
            out.extend(places.values().flatten().cloned());
        }
        let seen = cached(&self.folder).outcome;
        out.extend(seen.games.into_iter().flat_map(|g| g.places));
        out.sort();
        out.dedup();
        Ok(out)
    }

    /// The games other devices sent something of.
    pub fn news(&mut self) -> Result<Vec<String>> {
        near::relay(&self.folder, self.open_store()?.as_ref())?;
        self.with_engine(|engine| engine.news())
    }

    /// Finds the user's other devices at home, and is found by them. `key`:
    /// see [`near::key`]; without the internet the one known from before.
    pub fn meet(&mut self, listen: bool) -> Result<Arc<Near>> {
        let key = near::key(&self.folder, self.open_store()?.as_ref())
            .or_else(|e| near::known_key(&self.folder).ok_or(e))?;
        if let Some(near) = &self.near {
            near.set_key(key);
            return Ok(near.clone());
        }
        let device = play::early_device_id(&self.folder)
            .or_else(|| {
                let state: Option<State> = read_json(&self.folder.join("state.json")).ok()?;
                state.map(|s| s.device_id).filter(|id| !id.is_empty())
            })
            .ok_or("this device has no name yet")?;
        let near = Near::start(&self.folder, &device, key, listen, near::PORT);
        self.near = Some(near.clone());
        Ok(near)
    }

    /// The computer goes off, or this program does: what was played goes out
    /// now. What doesn't make it is sent at the next start.
    pub fn send_unsent(&mut self) -> Vec<String> {
        self.quick = true;
        let begun = std::time::Instant::now();
        let mut sent = Vec::new();
        for game in guard::unsent(&self.folder) {
            loop {
                let outcome = self.with_engine(|engine| {
                    engine.while_playing = true;
                    engine.sync(Some(&game), true)
                });
                match outcome {
                    // another sync is at it, and may be done in a moment
                    Err(error)
                        if error.starts_with("busy:")
                            && begun.elapsed() < Duration::from_secs(4) =>
                    {
                        std::thread::sleep(Duration::from_millis(150));
                    }
                    Err(_) => break,
                    Ok(outcome) => {
                        sent.extend(outcome.uploaded.iter().cloned());
                        break;
                    }
                }
            }
        }
        self.quick = false;
        sent
    }

    /// Remembers what was found, so that no page has to look again.
    fn remember(&self, outcome: &Outcome, only: Option<&str>) -> Result<()> {
        let mut cached = cached(&self.folder);
        match only {
            None => {
                cached = Cached {
                    full_ms: now_ms(),
                    outcome: outcome.clone(),
                }
            }
            Some(game) => {
                let all = &mut cached.outcome;
                all.games.retain(|g| g.game != game);
                all.games.extend(outcome.games.iter().cloned());
                all.without_saves.retain(|m| m.game != game);
                all.without_saves.extend(
                    outcome
                        .without_saves
                        .iter()
                        .filter(|m| m.game == game)
                        .cloned(),
                );
                let places: Vec<&PathBuf> = outcome.games.iter().flat_map(|g| &g.places).collect();
                all.unknown.retain(|u| {
                    !places
                        .iter()
                        .any(|p| p.starts_with(&u.path) || u.path.starts_with(p))
                });
                all.offline.clone_from(&outcome.offline);
                if outcome.offline.is_none() {
                    all.last_sync_ms = now_ms();
                }
            }
        }
        cached.outcome.uploaded.clear();
        cached.outcome.restored.clear();
        write_json(&self.folder.join(CACHED), &cached)
    }

    pub fn sync(&mut self, only: Option<&str>, act: bool) -> Result<Outcome> {
        let outcome = self.with_engine(|engine| engine.sync(only, act))?;
        self.remember(&outcome, only)?;
        for game in outcome.games.iter().filter(|_| act) {
            if game.status == Status::Synced {
                guard::settled(&self.folder, &game.game);
            }
        }
        if act {
            // the history is worth less than the saves: it never fails a sync
            // its numbers were just written
            let machine = match &self.home {
                Some(home) => Some(Machine::linux(home)),
                None => Machine::current(),
            };
            let scanned = if self.quick || only.is_some() {
                Ok(Vec::new())
            } else {
                trophies::scan(&self.folder, machine.as_ref())
            };
            if !self.quick && only.is_none() && self.store.is_none() {
                // no network: the next look tries again
                let _ = trophies::learn_all(&self.folder, machine.as_ref());
            }
            let noted = scanned
                .and_then(|_| play::note_sync(&self.folder, &outcome))
                .and_then(|()| {
                    if outcome.offline.is_some() || self.quick || self.hours_later {
                        return Ok(());
                    }
                    play::sync(&self.folder, self.open_store()?.as_ref()).map(|_| ())
                });
            if let Err(error) = noted {
                let _ = std::fs::write(self.folder.join("timeline.error"), error);
            }
        }
        Ok(outcome)
    }

    /// Sends the save of a game that runs: the computer may be switched off
    /// or put to sleep without the game being closed. `since`: when it was
    /// started. True when there was something new.
    pub fn send_playing(&mut self, game: &str, since: u64) -> Result<bool> {
        let outcome = self.with_engine(|engine| {
            let time = format!("{since}-{}", engine.state.device_id);
            engine.state.playing.insert(game.into(), time);
            engine.while_playing = true;
            engine.sync(Some(game), true)
        })?;
        self.remember(&outcome, Some(game))?;
        match outcome.offline {
            Some(error) => Err(error),
            None => Ok(!outcome.uploaded.is_empty()),
        }
    }

    /// Takes the saves of a Ludusavi backup, unpacked in `backup`, for the
    /// games that have none here or in the cloud; or `only` this game's.
    pub fn import(&mut self, backup: &Path, only: Option<&str>) -> Result<crate::import::Imported> {
        let store = self.open_store()?;
        // what is here now, also what isn't synced
        let here = self.sync(None, false)?;
        if let Some(error) = here.offline {
            return Err(format!("offline: {error}"));
        }
        let has = |game: &str| {
            here.games
                .iter()
                .any(|g| g.game == game && (g.local_files > 0 || !g.versions.is_empty()))
        };
        let work = self.folder.join("import");
        let _ = std::fs::remove_dir_all(&work);
        let manifest = self.manifest.as_ref().ok_or("no game list")?;
        // all of it here first, and then to the cloud in one go: one game
        // after the other takes minutes
        let cloud = work.join("cloud");
        std::fs::create_dir_all(&cloud).map_err(|e| e.to_string())?;
        let known = Folder(self.folder.join("cloud"));
        // nothing was ever sent: nothing is known
        std::fs::create_dir_all(&known.0).map_err(|e| e.to_string())?;
        known.pull(VERSIONS, &cloud.join(VERSIONS))?;
        let before = versions_in(&cloud.join(VERSIONS));
        let here = Folder(cloud.clone());
        let done = crate::import::import(backup, &work.join("games"), &here, manifest, &has, only)?;
        let new = work.join("new");
        for name in versions_in(&cloud.join(VERSIONS)).difference(&before) {
            let to = new.join(name);
            if let Some(folder) = to.parent() {
                std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            }
            std::fs::copy(cloud.join(VERSIONS).join(name), to).map_err(|e| e.to_string())?;
        }
        if !done.added.is_empty() {
            store.push_new(&cloud.join(BLOBS), BLOBS)?;
            store.push_new(&new, VERSIONS)?;
        }
        let _ = std::fs::remove_dir_all(&work);
        Ok(done)
    }

    /// The user takes a change back: what the save was before `backup` was
    /// made is there again, and becomes the newest.
    pub fn take_back(&mut self, game: &str, backup: &str) -> Result<()> {
        self.with_engine(|engine| {
            engine.take_back(game, backup)?;
            Ok(())
        })
    }

    /// Only what was played: right after a game.
    pub fn sync_history(&self) -> Result<bool> {
        play::sync(&self.folder, self.open_store()?.as_ref())
    }

    /// The user settles a conflict, or brings a version back.
    pub fn choose(&mut self, game: &str, system: &str, version: Option<&str>) -> Result<()> {
        self.with_engine(|engine| engine.choose(game, system, version))?;
        if let Some((title, steam)) = self.game(game) {
            let _ = play::note(
                &self.folder,
                Event {
                    kind: play::Kind::Chosen,
                    title,
                    steam,
                    detail: if version.is_some() {
                        "version"
                    } else {
                        "local"
                    }
                    .into(),
                    ..Event::now()
                },
            );
        }
        Ok(())
    }

    /// The user says what a found save is: this game's, or not to be synced.
    pub fn link(&mut self, game: &str, wanted: bool) -> Result<()> {
        self.with_engine(|engine| {
            let state = &mut engine.state;
            let (to, from) = if wanted {
                (&mut state.confirmed, &mut state.ignored)
            } else {
                (&mut state.ignored, &mut state.confirmed)
            };
            from.remove(game);
            to.insert(game.to_string());
            engine.save_state()
        })
    }

    /// Which prefix's save is this game's, when several have one.
    pub fn use_copy(&mut self, game: &str, prefix: &Path) -> Result<()> {
        self.with_engine(|engine| {
            if let Some(name) = prefix.file_name().map(|n| n.to_string_lossy())
                && hub_discovery::expand::is_account_id(&name)
                && !prefix.join("drive_c").is_dir()
            {
                return engine.use_account(game, &name);
            }
            engine.state.copies.insert(game.into(), prefix.into());
            engine.state.chosen_now.insert(game.into());
            engine.state.confirmed.insert(game.into());
            engine.state.ignored.remove(game);
            engine.save_state()
        })
    }

    /// Where a game's save was found the last time.
    fn places_of(&self, game: &str) -> Vec<PathBuf> {
        let mut out = Vec::new();
        for one in cached(&self.folder).outcome.games {
            if one.game == game {
                out.extend(one.places);
                out.extend(
                    one.copies
                        .into_iter()
                        .map(|c| c.prefix)
                        .filter(|p| !p.join("drive_c").is_dir()),
                );
            }
        }
        out
    }

    /// The numbered folders of a game's save that one can be brought from
    /// and to, see [`crate::shift`].
    pub fn ids(&self, game: &str) -> Vec<Vec<crate::shift::Id>> {
        crate::shift::ids(&self.places_of(game))
    }

    pub fn carry(&mut self, game: &str, from: &Path, to: &Path) -> Result<()> {
        let places = self.places_of(game);
        self.with_engine(|engine| crate::shift::carry(engine, game, &places, from, to))
    }

    /// See [`Engine::share`].
    pub fn share(&mut self, game: &str) -> Result<usize> {
        self.machine()?;
        self.with_engine(|engine| engine.share(game))
    }

    /// The folders and files that are a game's save; none goes back to what is
    /// found.
    pub fn set_folders(&mut self, game: &str, paths: Vec<PathBuf>) -> Result<()> {
        self.with_engine(|engine| {
            for path in &paths {
                if !path.exists() {
                    return Err(format!("{}: it is not there", path.display()));
                }
                // whole drives and folders every game shares
                let shared = engine
                    .machine
                    .environments
                    .iter()
                    .flat_map(|e| e.places.folders.values())
                    .any(|place| place.starts_with(path));
                if path.components().count() < 3 || (path.is_dir() && shared) {
                    return Err("this folder can't be a save folder".into());
                }
            }
            // it was seen while playing, and left for the user to say: which
            // of the two saves goes on is the next question
            if let [one] = paths.as_slice()
                && crate::trace::was_unsure(&engine.folder, game, one)
            {
                engine.state.asked.insert(game.into());
                return engine.move_place(game, &[], one);
            }
            engine.state.suggested.remove(game);
            engine.state.learned.remove(game);
            engine.state.asked.remove(game);
            engine.state.moved.remove(game);
            engine.state.moved_now.remove(game);
            if paths.is_empty() {
                engine.state.folders.remove(game);
            } else {
                engine.state.folders.insert(game.into(), paths);
                engine.state.ignored.remove(game);
            }
            engine.save_state()
        })
    }

    /// The Google client file in the Downloads folder.
    pub fn find_client() -> Option<PathBuf> {
        dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
            .and_then(|d| Client::find(&d))
    }

    pub fn connect(&self, client: &Path, open: impl FnOnce(&str)) -> Result<()> {
        self.drive().connect(&Client::read(client)?, open)
    }
}

/// The versions below `folder`, by name.
fn versions_in(folder: &Path) -> BTreeSet<PathBuf> {
    walkdir::WalkDir::new(folder)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| Some(e.path().strip_prefix(folder).ok()?.to_path_buf()))
        .collect()
}
