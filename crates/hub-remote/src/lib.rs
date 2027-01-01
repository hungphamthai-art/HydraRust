//! Game Hub on the PC, from afar: a device the user paired sees its games,
//! starts one, and does what the user lets it do, over one encrypted line.

mod api;
pub mod desk;
mod far;
mod files;
mod http;
pub mod library;
pub mod os;
pub mod pair;
#[cfg(windows)]
mod png;
pub mod screen;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};
use std::time::{Duration, Instant};

use desk::{Desk, Device, RIGHTS};
use library::Game;

/// What the app around it knows and does.
pub struct Hooks {
    /// The games of its own library that have a program.
    pub games: Box<dyn Fn() -> Vec<Game> + Send + Sync>,
    /// None: not one of the app's.
    pub launch: Box<dyn Fn(&str) -> Option<Result<(), String>> + Send + Sync>,
    pub saving: Box<dyn Fn() -> bool + Send + Sync>,
    /// A page that shows any of this is to look again.
    pub changed: Box<dyn Fn() + Send + Sync>,
}

pub struct App {
    pub folder: PathBuf,
    pub(crate) version: String,
    pub(crate) hooks: Hooks,
    desk: RwLock<Desk>,
    pairing: Mutex<pair::Pairing>,
    games: Mutex<Option<(Instant, Vec<Game>)>>,
    done: Mutex<HashMap<String, Instant>>,
    moved: Mutex<Option<Instant>>,
    door: RwLock<Option<String>>,
}
fn held<T>(one: &Mutex<T>) -> MutexGuard<'_, T> {
    one.lock().unwrap_or_else(|e| e.into_inner())
}

/// Opens the door, once, when the app starts.
pub fn start(folder: PathBuf, version: String, hooks: Hooks) -> Arc<App> {
    let _ = std::fs::create_dir_all(&folder);
    // left over from a time that ended badly
    let _ = screen::end(&folder);
    let app = Arc::new(App {
        desk: RwLock::new(Desk::read(&folder)),
        folder,
        version,
        hooks,
        pairing: Mutex::default(),
        games: Mutex::default(),
        done: Mutex::default(),
        moved: Mutex::default(),
        door: RwLock::default(),
    });
    // a PC no device was paired with has no open door
    if !app.desk().devices.is_empty() {
        app.open();
    }
    app
}

impl App {
    /// Once; later calls change nothing when it is open already.
    pub fn open(self: &Arc<Self>) {
        if !self.once("door", Duration::from_secs(0)) || held(&self.done).contains_key("open") {
            return;
        }
        let problem = far::open(self.clone()).err();
        if problem.is_none() {
            held(&self.done).insert("open".into(), Instant::now());
        }
        *self.door.write().unwrap_or_else(|e| e.into_inner()) = problem;
    }
    pub fn desk(&self) -> Desk {
        self.desk.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn change(&self, how: impl FnOnce(&mut Desk)) {
        {
            let mut desk = self.desk.write().unwrap_or_else(|e| e.into_inner());
            how(&mut desk);
            let _ = desk.write(&self.folder);
        }
        (self.hooks.changed)();
    }
    pub fn pairing(&self) -> MutexGuard<'_, pair::Pairing> {
        held(&self.pairing)
    }
    /// The user typed the digits at this PC. `Ok(true)`: paired.
    pub fn typed(&self, code: &str) -> Result<bool, &'static str> {
        let found = self.pairing().typed(code)?;
        let Some((id, name)) = found else {
            return Ok(false);
        };
        desk::note(&self.folder, &name, "pair", "ok");
        let rights = RIGHTS.iter().map(|(right, on)| (right.to_string(), *on)).collect();
        self.change(|d| {
            d.devices.retain(|one| one.id != id);
            d.devices.push(Device { id, name, added_ms: desk::now_ms(), last_ms: desk::now_ms(), rights });
        });
        Ok(true)
    }
    /// Read anew when it is a few seconds old: every process is looked at.
    pub fn games(&self) -> Vec<Game> {
        let mut kept = held(&self.games);
        if let Some((at, games)) = &*kept
            && at.elapsed() < Duration::from_secs(3)
        {
            return games.clone();
        }
        let desk = self.desk();
        let mut games = library::games(&desk, os::steam_folder().as_deref());
        // the same game in Steam and in the app is one
        let more = (self.hooks.games)();
        games.extend(more.into_iter().filter(|m| m.steam.is_none() || !games.iter().any(|g| g.steam == m.steam)).collect::<Vec<_>>());
        let mut games = library::with_running(games);
        games.retain(|g| !desk.hidden.contains(&g.id));
        *kept = Some((Instant::now(), games.clone()));
        games
    }
    /// A second press within that time does nothing.
    pub(crate) fn once(&self, what: &str, time: Duration) -> bool {
        let mut done = held(&self.done);
        done.retain(|name, at| name == "open" || at.elapsed() < Duration::from_secs(60));
        if done.get(what).is_some_and(|at| at.elapsed() < time) {
            return false;
        }
        done.insert(what.into(), Instant::now());
        true
    }
    pub(crate) fn moves(&self) {
        *held(&self.moved) = Some(Instant::now());
    }
    pub(crate) fn moving(&self) -> Option<Instant> {
        *held(&self.moved)
    }
    pub fn name(&self) -> String {
        std::env::var("COMPUTERNAME").unwrap_or_else(|_| "PC".into())
    }
    /// None: devices can get in, or none is paired; else why not.
    pub fn door(&self) -> Option<String> {
        self.door.read().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn pause(&self, on: bool) {
        desk::note(&self.folder, &self.name(), if on { "pause" } else { "resume" }, "ok");
        self.change(|d| d.paused = on);
        if on {
            let _ = screen::end(&self.folder);
        }
    }
    /// A folder the device may use. Not a whole drive and not all of the
    /// user's own files.
    pub fn give(&self, path: PathBuf) -> Result<(), &'static str> {
        if path.parent().is_none() || dirs::home_dir().is_some_and(|h| h.starts_with(&path)) {
            return Err("too-wide");
        }
        self.change(|d| {
            if !d.folders.iter().any(|f| f.path == path) {
                d.folders.push(desk::Folder { id: uuid::Uuid::new_v4().simple().to_string(), path, write: false });
            }
        });
        Ok(())
    }
}

/// `--guard <pid> <folder>`: the app itself, as the one that gives the screen
/// back. `true`: that was it, and it is done.
pub fn guard(words: &[String]) -> bool {
    let [what, parent, folder] = words else {
        return false;
    };
    if what != "--guard" {
        return false;
    }
    screen::guard(parent.parse().unwrap_or(0), folder.as_ref());
    true
}
