//! One device's sync, put together: the game list, this computer with the
//! Hydra library, Google Drive, and the engine.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hub_discovery::machine::{LibraryGame, Machine};
use hub_discovery::manifest::{Manifest, normalize};
use hub_discovery::process;
use hub_discovery::scan::game_uuid;
use hub_discovery::shortcuts;

use serde::{Deserialize, Serialize};

use crate::engine::{Engine, OnLive, Outcome, now_ms};
use crate::model::{Result, read_json, write_json};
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
    manifest: Option<Manifest>,
}

const CACHED: &str = "outcome.json";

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
            if let Ok(text) = std::fs::read_to_string(&path)
                && let Ok(manifest) = Manifest::parse(&text)
            {
                return Ok(manifest);
            }
        }
        Err("the game list could not be downloaded".into())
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
        engine.watch_processes = true;
        if let Some(name) = &self.name {
            engine.state.device_name = name.clone();
        } else if matches!(engine.state.device_name.as_str(), "" | "?") {
            engine.state.device_name = computer_name();
        }
        work(&mut engine)
    }

    /// The games other devices sent something of.
    pub fn news(&mut self) -> Result<Vec<String>> {
        self.with_engine(|engine| engine.news())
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
                    if outcome.offline.is_some() || self.quick {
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
    /// games that have none here or in the cloud.
    pub fn import(&mut self, backup: &Path) -> Result<crate::import::Imported> {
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
        let done = crate::import::import(backup, &work, store.as_ref(), manifest, &has);
        let _ = std::fs::remove_dir_all(&work);
        done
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
