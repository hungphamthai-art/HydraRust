//! What was played, when, for how long and on which device, and what happened
//! to the saves: one history for every device.
//!
//! Steam counts the games that are its own; this counts all others, whoever
//! started them. Each device writes only its own files,
//! `timeline/<device>/<month>.json`, so two devices never write the same one
//! and nothing needs the network. A change to an entry (a note, a corrected
//! time, a deletion) is written beside them in `edits.json`; the latest wins.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{DateTime, Datelike, Days, FixedOffset, Local, NaiveDate, Offset, TimeZone};
use hub_discovery::machine::{self, LibraryGame, Machine};
use hub_discovery::manifest::normalize;
use hub_discovery::process::{self, Process, Role};
use hub_discovery::shortcuts;
use serde::{Deserialize, Serialize};

use crate::engine::{Outcome, Status, now_ms};
use crate::milestones;
use crate::model::{Result, State, is_safe_id, read_json, write_json};
use crate::session::computer_name;
use crate::store::Store;
use crate::support::{self, Support};
use crate::trophies::{self, News, Place, Watched};

pub const LOOK_EVERY: Duration = Duration::from_secs(5);
const MARKS_EVERY: Duration = Duration::from_secs(30);
const TROPHIES_EVERY: Duration = Duration::from_secs(1);
/// Looks without the game before it counts as closed: games start again by
/// themselves.
const GONE_LOOKS: u32 = 3;
/// Opened by mistake, or a launcher's first try.
const SHORTEST_MS: u64 = 30_000;
const REMEMBER_EVERY: Duration = Duration::from_secs(30);
/// How long the list of games is good for.
const GAMES_AGE: Duration = Duration::from_secs(60);
/// Game Hub was away this long at most (an update, Decky's restart): a game
/// that still runs is the same session.
const AWAY_MS: u64 = 10 * 60 * 1000;
pub(crate) const FOLDER: &str = "timeline";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    #[default]
    Played,
    /// Played before Game Hub counted: a total without a day.
    Earlier,
    Uploaded,
    Restored,
    Conflict,
    /// The user settled a conflict or brought a version back.
    Chosen,
    /// An achievement; `detail` is its name.
    Unlocked,
    /// Written by a newer version.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum End {
    Running,
    #[default]
    Closed,
    /// The computer or Game Hub stopped first: the end is the last moment the
    /// game was seen.
    Interrupted,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Event {
    pub id: String,
    pub kind: Kind,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub steam: Option<u64>,
    /// Its number in Steam on the device it was played on, when the user
    /// added it there by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shortcut: Option<u32>,
    /// UTC.
    pub started_ms: u64,
    pub ended_ms: u64,
    /// Without the time the computer slept: less than from start to end.
    pub played_ms: u64,
    /// The device's clock against UTC then.
    pub offset_minutes: i32,
    pub end: End,
    /// The program's file name, or what was chosen.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    #[serde(skip_serializing_if = "is_zero")]
    pub size: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Event {
    pub fn now() -> Event {
        let now = now_ms();
        Event {
            id: uuid::Uuid::new_v4().simple().to_string(),
            started_ms: now,
            ended_ms: now,
            offset_minutes: Local::now().offset().fix().local_minus_utc() / 60,
            ..Event::default()
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub system: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Month {
    format: u32,
    device: Device,
    events: Vec<Event>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Edit {
    pub at_ms: u64,
    pub deleted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub played_ms: Option<u64>,
}

/// What this device counts; both on at first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub play: bool,
    pub saves: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            play: true,
            saves: true,
        }
    }
}

pub fn settings(folder: &Path) -> Settings {
    read_json(&folder.join("timeline.json"))
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn set_settings(folder: &Path, settings: Settings) -> Result<()> {
    write_json(&folder.join("timeline.json"), &settings)
}

// ---- the files

fn system() -> &'static str {
    if cfg!(windows) { "windows" } else { "linux" }
}

/// This device, by the same id as in its saves' versions.
pub fn device(folder: &Path) -> Result<Device> {
    let state: State = read_json(&folder.join("state.json"))?.unwrap_or_default();
    let own = folder.join(FOLDER).join("device");
    let id = if is_safe_id(&state.device_id) {
        state.device_id
    } else {
        // nobody signed in yet: the sync takes this one over
        let known = std::fs::read_to_string(&own).unwrap_or_default();
        if is_safe_id(&known) {
            known
        } else {
            let id = uuid::Uuid::new_v4().simple().to_string();
            std::fs::create_dir_all(folder.join(FOLDER)).map_err(|e| e.to_string())?;
            std::fs::write(&own, &id).map_err(|e| e.to_string())?;
            id
        }
    };
    let name = Some(state.device_name)
        .filter(|n| !matches!(n.as_str(), "" | "?"))
        .unwrap_or_else(computer_name);
    Ok(Device {
        id,
        name,
        system: system().into(),
    })
}

/// A device's name for the user. An early version didn't find the names of
/// Linux devices and wrote "?".
pub(crate) fn shown_name(name: &str, system: &str) -> String {
    match name {
        "" | "?" if system == "windows" => "Windows".into(),
        "" | "?" => "Bazzite".into(),
        name => name.into(),
    }
}

/// The id a device gave itself before it was signed in.
pub(crate) fn early_device_id(folder: &Path) -> Option<String> {
    std::fs::read_to_string(folder.join(FOLDER).join("device"))
        .ok()
        .filter(|id| is_safe_id(id))
}

/// The app and the Decky plugin write the same files.
pub(crate) fn writing<T>(folder: &Path, work: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
    let base = folder.join(FOLDER);
    std::fs::create_dir_all(&base).map_err(|e| format!("{}: {e}", base.display()))?;
    let lock = std::fs::File::create(base.join("write.lock")).map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let done = work(&base)?;
    // told to the next sync
    std::fs::write(base.join("changed"), "").map_err(|e| e.to_string())?;
    Ok(done)
}

fn month_of(ms: u64) -> String {
    DateTime::from_timestamp_millis(ms as i64)
        .map_or_else(|| "1970-01".into(), |t| t.format("%Y-%m").to_string())
}

/// Adds an event, or replaces the one with its id.
pub fn note(folder: &Path, event: Event) -> Result<()> {
    let device = device(folder)?;
    writing(folder, |base| {
        let path = base
            .join(&device.id)
            .join(format!("{}.json", month_of(event.started_ms)));
        let mut month: Month = read_json(&path)?.unwrap_or_default();
        month.format = 1;
        month.device = device;
        match month.events.iter_mut().find(|e| e.id == event.id) {
            Some(old) => *old = event,
            None => month.events.push(event),
        }
        write_json(&path, &month)
    })
}

/// Changes an entry, of any device.
pub fn edit(folder: &Path, ids: &[String], change: impl Fn(&mut Edit)) -> Result<()> {
    let device = device(folder)?;
    let all = edits(folder);
    writing(folder, |base| {
        let path = base.join(&device.id).join("edits.json");
        let mut own: BTreeMap<String, Edit> = read_json(&path)?.unwrap_or_default();
        for id in ids {
            // on top of what other devices changed
            let mut edit = all.get(id).cloned().unwrap_or_default();
            change(&mut edit);
            edit.at_ms = now_ms();
            own.insert(id.clone(), edit);
        }
        write_json(&path, &own)
    })
}

pub(crate) fn device_folders(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder.join(FOLDER))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

fn edits(folder: &Path) -> HashMap<String, Edit> {
    let mut out: HashMap<String, Edit> = HashMap::new();
    for device in device_folders(folder) {
        let own: BTreeMap<String, Edit> = read_json(&device.join("edits.json"))
            .ok()
            .flatten()
            .unwrap_or_default();
        for (id, edit) in own {
            if out.get(&id).is_none_or(|known| known.at_ms < edit.at_ms) {
                out.insert(id, edit);
            }
        }
    }
    out
}

/// An event with the device it is from.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(flatten)]
    pub event: Event,
    pub device: String,
    pub device_id: String,
    pub system: String,
    /// This device's.
    pub own: bool,
}

/// Everything known here, of every device, the newest first, with what is
/// running now.
pub fn history(folder: &Path) -> Vec<Entry> {
    let own = device(folder).unwrap_or_default();
    let edits = edits(folder);
    let mut out: BTreeMap<String, Entry> = BTreeMap::new();
    let mut add = |mut event: Event, device: &Device| {
        if let Some(edit) = edits.get(&event.id) {
            if edit.deleted {
                return;
            }
            if let Some(note) = &edit.note {
                event.note.clone_from(note);
            }
            if let Some(played) = edit.played_ms {
                event.played_ms = played;
            }
        }
        out.insert(
            event.id.clone(),
            Entry {
                event,
                device: shown_name(&device.name, &device.system),
                device_id: device.id.clone(),
                system: device.system.clone(),
                own: device.id == own.id,
            },
        );
    };
    for path in device_folders(folder) {
        let mut name = String::new();
        let mut months: Vec<PathBuf> = std::fs::read_dir(&path)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| e == "json")
                    && p.file_name().is_some_and(|n| {
                        n != "edits.json" && n != "trophies.json" && n != crate::accounts::FILE
                    })
            })
            .collect();
        // the newest first: a device may have been given another name
        months.sort_by(|a, b| b.cmp(a));
        // one damaged file doesn't hide the others
        for month in months {
            if let Ok(Some(mut month)) = read_json::<Month>(&month) {
                if name.is_empty() {
                    name.clone_from(&month.device.name);
                    if month.device.id == own.id {
                        name.clone_from(&own.name);
                    }
                }
                month.device.name.clone_from(&name);
                for event in month.events {
                    add(event, &month.device);
                }
            }
        }
    }
    for event in running(folder) {
        add(event, &own);
    }
    let mut out: Vec<Entry> = out
        .into_values()
        .filter(|e| e.event.kind != Kind::Unknown)
        .collect();
    out.sort_by(|a, b| {
        b.event
            .started_ms
            .cmp(&a.event.started_ms)
            .then(a.event.id.cmp(&b.event.id))
    });
    out
}

fn running(folder: &Path) -> Vec<Event> {
    read_json(&folder.join(FOLDER).join("running.json"))
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Whether a game that is counted runs on this device now.
pub fn is_running(folder: &Path) -> bool {
    !running(folder).is_empty()
}

/// Sends this device's history and gets the others'. True when another device
/// had something new.
pub fn sync(folder: &Path, store: &dyn Store) -> Result<bool> {
    let look = |own: &str| -> Vec<(PathBuf, u64, Option<std::time::SystemTime>)> {
        let mut out: Vec<_> = device_folders(folder)
            .into_iter()
            .filter(|d| d.file_name().is_none_or(|n| n != own))
            .flat_map(|d| walkdir::WalkDir::new(d).into_iter().flatten())
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                Some((e.into_path(), meta.len(), meta.modified().ok()))
            })
            .collect();
        out.sort();
        out
    };
    let own = device(folder)?.id;
    let base = folder.join(FOLDER);
    let mark = base.join("changed");
    if mark.exists() && base.join(&own).is_dir() {
        // first: what is written meanwhile is for the next time
        let _ = std::fs::remove_file(&mark);
        if let Err(error) = store.push_changed(&base.join(&own), &format!("{FOLDER}/{own}")) {
            let _ = std::fs::write(&mark, "");
            return Err(error);
        }
    }
    let before = look(&own);
    store.pull_changed(FOLDER, &base, &own)?;
    Ok(look(&own) != before)
}

/// What a sync did to the saves.
pub fn note_sync(folder: &Path, outcome: &Outcome) -> Result<()> {
    if !settings(folder).saves {
        return Ok(());
    }
    let named = |kind: Kind, title: &String| {
        let game = outcome.games.iter().find(|g| g.title == *title);
        Event {
            kind,
            title: title.clone(),
            steam: game.and_then(|g| g.steam_id),
            size: game.map_or(0, |g| g.local_size),
            ..Event::now()
        }
    };
    let mut new: Vec<Event> = Vec::new();
    new.extend(outcome.uploaded.iter().map(|t| named(Kind::Uploaded, t)));
    new.extend(outcome.restored.iter().map(|t| named(Kind::Restored, t)));
    let conflicts: Vec<_> = outcome
        .games
        .iter()
        .filter(|g| g.status == Status::Conflict)
        .collect();
    if !conflicts.is_empty() {
        let known = history(folder);
        for game in conflicts {
            // once for the same two versions, whichever device saw it first
            let mut heads: Vec<&str> = game
                .versions
                .iter()
                .filter(|v| v.newest)
                .map(|v| v.id.as_str())
                .collect();
            heads.sort_unstable();
            let id = format!("conflict-{}-{}", game.game, heads.join("-"));
            if !known.iter().any(|e| e.event.id == id) {
                new.push(Event {
                    id,
                    ..named(Kind::Conflict, &game.title)
                });
            }
        }
    }
    new.into_iter().try_for_each(|event| note(folder, event))
}

/// What Steam itself counted for a game the user added to it.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SteamTime {
    pub shortcut: u32,
    pub title: String,
    pub minutes: f64,
    pub last_ms: u64,
}

/// Steam's own numbers have what was played before Game Hub was here, and
/// while it was off. What is missing here is added as time without a day, so
/// that this device's total is Steam's. True when something was added.
pub fn note_steam(folder: &Path, list: &[SteamTime]) -> Result<bool> {
    const NOTICED_MS: u64 = 5 * 60_000;
    let known = history(folder);
    let own = device(folder)?.id;
    let mut changed = false;
    for time in list {
        let of = |e: &&Entry| e.own && e.event.shortcut == Some(time.shortcut);
        // the two don't count at the same moment
        if known.iter().filter(of).any(|e| e.event.end == End::Running) {
            continue;
        }
        let id = format!("steam-{own}-{}", time.shortcut);
        let counted: u64 = known
            .iter()
            .filter(of)
            .filter(|e| e.event.kind == Kind::Played)
            .map(|e| e.event.played_ms)
            .sum();
        let before = known
            .iter()
            .find(|e| e.event.id == id)
            .map_or(0, |e| e.event.played_ms);
        let steams = (time.minutes.max(0.) * 60_000.) as u64;
        let missing = steams.saturating_sub(counted);
        if missing < before + NOTICED_MS {
            continue;
        }
        let at = if time.last_ms == 0 {
            now_ms()
        } else {
            time.last_ms
        };
        // one month's file for good: the id is looked for in it
        let at = known
            .iter()
            .find(|e| e.event.id == id)
            .map_or(at, |e| e.event.started_ms);
        note(
            folder,
            Event {
                id,
                kind: Kind::Earlier,
                title: time.title.clone(),
                shortcut: Some(time.shortcut),
                started_ms: at,
                ended_ms: at,
                played_ms: missing,
                detail: STEAM.into(),
                ..Event::now()
            },
        )?;
        changed = true;
    }
    Ok(changed)
}

/// `detail` of a time that Steam counted on one device.
const STEAM: &str = "steam";

/// The time a library game was played before Game Hub counted, once a game.
pub fn note_earlier(folder: &Path, games: &[(LibraryGame, u64, u64)]) -> Result<()> {
    let known = history(folder);
    let own = device(folder)?.id;
    for (game, played_ms, last_ms) in games {
        let is_steams = game.executable.as_deref().is_some_and(in_steam);
        let steam = steam_of(game);
        let counted = known
            .iter()
            .any(|e| e.own && same_game(&e.event, &game.title, steam));
        if *played_ms < 60_000 || is_steams || counted {
            continue;
        }
        note(
            folder,
            Event {
                id: format!("earlier-{own}-{}", normalize(&game.title)),
                kind: Kind::Earlier,
                title: game.title.clone(),
                steam,
                started_ms: *last_ms,
                ended_ms: *last_ms,
                played_ms: *played_ms,
                ..Event::now()
            },
        )?;
    }
    Ok(())
}

pub(crate) fn steam_of(game: &LibraryGame) -> Option<u64> {
    (game.shop == "steam")
        .then(|| game.object_id.parse().ok())
        .flatten()
}

fn same_game(event: &Event, title: &str, steam: Option<u64>) -> bool {
    steam.is_some() && event.steam == steam || normalize(&event.title) == normalize(title)
}

pub fn in_steam(path: &Path) -> bool {
    path.to_string_lossy()
        .to_lowercase()
        .replace('\\', "/")
        .contains("/steamapps/common/")
}

// ---- the tracker

#[derive(Clone, Debug)]
struct Known {
    title: String,
    steam: Option<u64>,
    executable: Option<PathBuf>,
    dir: Option<PathBuf>,
}

/// The games of this computer that Steam doesn't count.
#[derive(Clone, Debug, Default)]
pub struct Games {
    known: Vec<Known>,
    shortcuts: Vec<shortcuts::Shortcut>,
    trophies: Vec<Place>,
    /// Steam's own, by number: only to say that they run.
    steams: HashMap<u64, String>,
    /// Steam's numbers of games it only knows by a name.
    numbers: BTreeMap<String, u64>,
}

impl Games {
    pub fn of(folder: &Path, machine: Option<Machine>) -> Games {
        let library: Vec<LibraryGame> = read_json(&folder.join("library.json"))
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut known: Vec<Known> = library
            .iter()
            .filter(|g| !g.executable.as_deref().is_some_and(in_steam))
            .filter_map(|g| {
                let executable = g.executable.clone()?;
                Some(Known {
                    title: g.title.clone(),
                    steam: steam_of(g),
                    dir: machine::install_root(&executable, &[]).filter(|d| !machine::is_shared(d)),
                    executable: Some(executable),
                })
            })
            .collect();
        let Some(machine) = machine else {
            return Games {
                known,
                trophies: trophies::places(folder, None),
                numbers: trophies::numbers(folder),
                ..Games::default()
            };
        };
        known.extend(
            machine
                .installs
                .iter()
                .filter(|i| {
                    matches!(
                        i.store,
                        machine::Store::Gog | machine::Store::Epic | machine::Store::Lutris
                    )
                })
                .filter(|i| !machine::is_shared(&i.dir) && !in_steam(&i.dir.join("x")))
                .map(|i| Known {
                    title: i.title.clone(),
                    steam: None,
                    executable: None,
                    dir: Some(i.dir.clone()),
                }),
        );
        Games {
            known,
            steams: machine
                .installs
                .iter()
                .filter(|i| i.store == machine::Store::Steam)
                .filter_map(|i| Some((i.id.as_deref()?.parse().ok()?, i.title.clone())))
                .collect(),
            trophies: trophies::places(folder, Some(&machine)),
            numbers: trophies::numbers(folder),
            shortcuts: shortcuts::all(&machine.steam_roots).unwrap_or_default(),
        }
    }

    /// The games that run, Steam's own too.
    pub fn running(&self, processes: &[Process]) -> Vec<Event> {
        let mut out: Vec<Event> = Vec::new();
        for process in &process::without_installs(processes) {
            let game = self.game(process).or_else(|| {
                let steam = process.steam_app?;
                let title = self.steams.get(&steam)?;
                (process::role(&process.name) == Role::Other).then(|| Event {
                    title: title.clone(),
                    steam: Some(steam),
                    ..Event::now()
                })
            });
            if let Some(game) = game
                && !shortcuts::NOT_GAMES.contains(&game.title.as_str())
                && !out.iter().any(|o| same_game(o, &game.title, game.steam))
            {
                out.push(game);
            }
        }
        out
    }

    /// Everything here that can be played, by name.
    pub fn names(&self) -> Vec<String> {
        let known = self.known.iter().map(|k| &k.title);
        let shortcuts = self.shortcuts.iter().map(|s| &s.title);
        let mut out: Vec<String> = known
            .chain(shortcuts)
            .chain(self.steams.values())
            .cloned()
            .collect();
        out.sort();
        out.dedup();
        out
    }

    /// Which game a program is; `None` for one of Steam's own, too.
    fn game(&self, process: &Process) -> Option<Event> {
        if process::role(&process.name) != Role::Other {
            return None;
        }
        let executable = process.executable.as_deref();
        // Wine's own programs run as long as the prefix does
        if executable.is_some_and(|e| {
            e.to_string_lossy()
                .to_lowercase()
                .contains("/drive_c/windows/")
        }) {
            return None;
        }
        let number = process.shortcut.or_else(|| {
            // …/compatdata/<number>/pfx
            let prefix = process.prefix.as_deref()?;
            let folder = if prefix.ends_with("pfx") {
                prefix.parent()?
            } else {
                prefix
            };
            folder.file_name()?.to_string_lossy().parse().ok()
        });
        let shortcut = number.and_then(|n| self.shortcuts.iter().find(|s| s.id == n));
        let library = executable.and_then(|e| {
            let is_it = |k: &&Known| {
                k.executable
                    .as_deref()
                    .is_some_and(|x| process::is_inside(e, x))
            };
            self.known.iter().find(is_it).or_else(|| {
                self.known
                    .iter()
                    .filter(|k| k.dir.as_deref().is_some_and(|d| process::is_inside(e, d)))
                    .max_by_key(|k| k.dir.as_ref().map(|d| d.components().count()))
            })
        });
        let detail = executable
            .and_then(Path::file_name)
            .map_or_else(|| process.name.clone(), |n| n.to_string_lossy().to_string());
        if let Some(shortcut) = shortcut {
            return Some(Event {
                // the library knows the game's own name and number
                title: library.map_or_else(|| shortcut.title.clone(), |k| k.title.clone()),
                steam: library.and_then(|k| k.steam),
                shortcut: Some(shortcut.id),
                detail,
                ..Event::now()
            });
        }
        library.map(|k| Event {
            title: k.title.clone(),
            steam: k.steam,
            detail,
            ..Event::now()
        })
    }
}

struct Running {
    event: Event,
    looked: Instant,
    gone: u32,
    /// From before Game Hub was away, not seen since.
    unsure: bool,
    trophies: Watched,
    /// The user heard whether its achievements are read.
    told: bool,
    marks: Option<milestones::Running>,
    marked: Instant,
}

/// Counts while it is asked to [`look`](Tracker::look). One program a device
/// does it: the app and the Decky plugin may both run.
pub struct Tracker {
    folder: PathBuf,
    lock: Option<std::fs::File>,
    running: Vec<Running>,
    remembered: Instant,
}

impl Tracker {
    pub fn new(folder: &Path) -> Tracker {
        Tracker {
            folder: folder.to_path_buf(),
            lock: None,
            running: Vec::new(),
            remembered: Instant::now(),
        }
    }

    fn leads(&mut self) -> bool {
        if self.lock.is_some() {
            return true;
        }
        let base = self.folder.join(FOLDER);
        let lock = std::fs::create_dir_all(&base)
            .and_then(|()| std::fs::File::create(base.join("tracker.lock")));
        let Ok(lock) = lock else {
            return false;
        };
        if lock.try_lock().is_err() {
            return false;
        }
        // what ran when the last one stopped without a word
        for event in running(&self.folder) {
            if event.ended_ms + AWAY_MS > now_ms() {
                self.running.push(Running {
                    event,
                    looked: Instant::now(),
                    gone: 0,
                    unsure: true,
                    trophies: Watched::default(),
                    told: true,
                    marks: None,
                    marked: Instant::now(),
                });
            } else {
                self.keep(Event {
                    end: End::Interrupted,
                    ..event
                });
            }
        }
        let _ = std::fs::remove_file(base.join("running.json"));
        self.lock = Some(lock);
        true
    }

    fn keep(&self, event: Event) {
        if event.played_ms >= SHORTEST_MS {
            // a full disk: the next look can't do more either
            let _ = note(&self.folder, event);
        }
    }

    fn remember(&mut self) {
        let list: Vec<&Event> = self.running.iter().map(|r| &r.event).collect();
        let _ = write_json(&self.folder.join(FOLDER).join("running.json"), &list);
        self.remembered = Instant::now();
    }

    /// Looks at what runs now. True when a game was closed: the history has
    /// something new.
    pub fn look(&mut self, processes: &[Process], games: &Games) -> bool {
        if !settings(&self.folder).play || !self.leads() {
            return false;
        }
        let mut now: Vec<Event> = Vec::new();
        for event in processes.iter().filter_map(|p| games.game(p)) {
            if !now
                .iter()
                .any(|known| same_game(known, &event.title, event.steam))
            {
                now.push(event);
            }
        }
        let mut changed = false;
        for running in &mut self.running {
            let at = now
                .iter()
                .position(|e| same_game(e, &running.event.title, running.event.steam));
            if let Some(at) = at {
                now.remove(at);
                // asleep, or the clock's own jumps: one look's worth at most
                let passed = running.looked.elapsed().min(LOOK_EVERY * 3);
                running.event.played_ms += passed.as_millis() as u64;
                running.event.ended_ms = now_ms().max(running.event.started_ms);
                running.gone = 0;
                running.unsure = false;
            } else {
                running.gone += 1;
            }
            running.looked = Instant::now();
        }
        let (closed, open): (Vec<_>, Vec<_>) =
            self.running.drain(..).partition(|r| r.gone >= GONE_LOOKS);
        self.running = open;
        for running in closed {
            changed = true;
            self.keep(Event {
                end: if running.unsure {
                    End::Interrupted
                } else {
                    End::Closed
                },
                ..running.event
            });
        }
        let opened = !now.is_empty();
        self.running.extend(now.into_iter().map(|event| Running {
            event: Event {
                end: End::Running,
                ..event
            },
            looked: Instant::now(),
            gone: 0,
            unsure: false,
            trophies: Watched::default(),
            told: false,
            marks: None,
            marked: Instant::now(),
        }));
        if changed || opened || (!self.running.is_empty() && self.is_time()) {
            self.remember();
        }
        changed
    }

    /// The achievements the running games have just written down.
    pub fn trophies(&mut self, games: &Games) -> Vec<News> {
        let mut out = Vec::new();
        for running in &mut self.running {
            let place = games
                .trophies
                .iter()
                .find(|p| same_game(&running.event, &p.title, Some(p.steam)));
            if let Some(place) = place
                && let Ok(news) = trophies::check(&self.folder, place, &mut running.trophies)
            {
                out.extend(news);
            }
            let steam = running
                .event
                .steam
                .or_else(|| games.numbers.get(&normalize(&running.event.title)).copied());
            let news = trophies::check_pack(
                &self.folder,
                &running.event.title,
                steam,
                Some(&running.event),
                &mut running.trophies,
            );
            out.extend(news.ok().flatten());
            if running.marks.is_some() && running.marked.elapsed() < MARKS_EVERY {
                continue;
            }
            running.marked = Instant::now();
            let marks = running.marks.get_or_insert_with(|| {
                milestones::Running::new(
                    history(&self.folder),
                    &trophies::all(&self.folder),
                    &running.event,
                )
            });
            let reached = marks.reached(&running.event);
            if !reached.is_empty() {
                out.push(News {
                    game: running.event.title.clone(),
                    steam: running.event.steam.unwrap_or(0),
                    earlier: false,
                    from_save: true,
                    trophies: reached
                        .iter()
                        .map(milestones::Milestone::definition)
                        .collect(),
                });
            }
        }
        out
    }

    /// Whether the games that just opened have achievements that are read.
    pub fn supports(&mut self, games: &Games) -> Vec<Support> {
        let mut out = Vec::new();
        for running in self.running.iter_mut().filter(|r| !r.told) {
            running.told = true;
            let place = games
                .trophies
                .iter()
                .find(|p| same_game(&running.event, &p.title, Some(p.steam)));
            if let Some(place) = place {
                let one = support::of(&self.folder, place);
                let _ = support::keep(&self.folder, &one);
                out.push(one);
            }
        }
        out
    }

    fn is_time(&self) -> bool {
        self.remembered.elapsed() >= REMEMBER_EVERY
    }

    /// Looks until the program ends. `closed` hears of every game's end,
    /// `reached` of every new achievement, `opened` of every game that opened
    /// and whether its achievements are read.
    pub fn follow(
        mut self,
        machine: impl Fn() -> Option<Machine>,
        closed: impl Fn(),
        reached: impl Fn(News),
        opened: impl Fn(Support),
    ) {
        let mut games = Games::default();
        let mut read: Option<Instant> = None;
        loop {
            if read.is_none_or(|t| t.elapsed() > GAMES_AGE) {
                games = Games::of(&self.folder, machine());
                read = Some(Instant::now());
            }
            // an error is not "the game closed"
            if let Ok(processes) = process::list() {
                // before a game that closed is forgotten
                self.trophies(&games).into_iter().for_each(&reached);
                if self.look(&processes, &games) {
                    closed();
                }
            }
            // an achievement is news for a moment only
            let until = Instant::now() + LOOK_EVERY;
            while Instant::now() < until {
                std::thread::sleep(TROPHIES_EVERY);
                self.trophies(&games).into_iter().for_each(&reached);
                // once its list was asked for
                self.supports(&games).into_iter().for_each(&opened);
            }
        }
    }
}

// ---- the numbers

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub name: String,
    pub played_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamePlay {
    pub title: String,
    pub steam: Option<u64>,
    /// Its numbers in this device's Steam.
    pub shortcuts: Vec<u32>,
    pub total_ms: u64,
    pub today_ms: u64,
    pub week_ms: u64,
    pub month_ms: u64,
    pub sessions: usize,
    pub first_ms: u64,
    pub last_ms: u64,
    pub running: bool,
    pub devices: Vec<Part>,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub total_ms: u64,
    pub today_ms: u64,
    pub week_ms: u64,
    pub month_ms: u64,
    pub year_ms: u64,
    pub sessions: usize,
    pub average_ms: u64,
    /// The last days, the oldest first, as `2026-12-30`.
    pub days: Vec<Part>,
    /// The last twelve months, as `2026-12`.
    pub months: Vec<Part>,
    /// Half a year of days that were played on, the oldest first.
    pub calendar: Vec<Part>,
    /// Days in a row that were played on: until now, and the most ever.
    pub streak: usize,
    pub longest: usize,
    /// The day with the most hours.
    pub best: Option<Part>,
    /// What was played on, by the system.
    pub systems: Vec<Part>,
    pub devices: Vec<Part>,
    /// The one played last first.
    pub games: Vec<GamePlay>,
}

fn add(parts: &mut Vec<Part>, name: &str, played_ms: u64) {
    match parts.iter_mut().find(|p| p.name == name) {
        Some(part) => part.played_ms += played_ms,
        None => parts.push(Part {
            name: name.into(),
            played_ms,
        }),
    }
}

/// A session's day here.
pub fn day_of(ms: u64, zone: FixedOffset) -> NaiveDate {
    zone.timestamp_millis_opt(ms as i64)
        .single()
        .map_or(NaiveDate::MIN, |t| t.date_naive())
}

pub fn summary(entries: &[Entry]) -> Summary {
    let now = Local::now();
    summary_at(entries, now.date_naive(), now.offset().fix())
}

fn summary_at(entries: &[Entry], today: NaiveDate, zone: FixedOffset) -> Summary {
    let monday = today - Days::new(u64::from(today.weekday().num_days_from_monday()));
    let mut out = Summary::default();
    for back in (0..14).rev() {
        add(&mut out.days, &(today - Days::new(back)).to_string(), 0);
    }
    for back in (0..12).rev() {
        let month = today.year() * 12 + today.month0() as i32 - back;
        let name = format!(
            "{:04}-{:02}",
            month.div_euclid(12),
            month.rem_euclid(12) + 1
        );
        add(&mut out.months, &name, 0);
    }
    // two devices may have the same earlier total, from the same account
    let mut earlier: HashMap<usize, (u64, String)> = HashMap::new();
    let mut by_day: BTreeMap<NaiveDate, u64> = BTreeMap::new();
    for entry in entries.iter().rev() {
        let event = &entry.event;
        if !matches!(event.kind, Kind::Played | Kind::Earlier) {
            continue;
        }
        let at = out
            .games
            .iter()
            .position(|g| {
                event.steam.is_some() && g.steam == event.steam
                    || normalize(&g.title) == normalize(&event.title)
            })
            .unwrap_or_else(|| {
                out.games.push(GamePlay {
                    title: event.title.clone(),
                    ..GamePlay::default()
                });
                out.games.len() - 1
            });
        let game = &mut out.games[at];
        game.steam = game.steam.or(event.steam);
        game.last_ms = game.last_ms.max(event.ended_ms);
        if let Some(id) = event.shortcut.filter(|_| entry.own)
            && !game.shortcuts.contains(&id)
        {
            game.shortcuts.push(id);
        }
        if event.kind == Kind::Earlier && event.detail == STEAM {
            // that device's own count: nobody else has it
            game.total_ms += event.played_ms;
            out.total_ms += event.played_ms;
            add(&mut game.devices, &entry.device, event.played_ms);
            add(&mut out.devices, &entry.device, event.played_ms);
            continue;
        }
        if event.kind == Kind::Earlier {
            let known = earlier.entry(at).or_default();
            if event.played_ms > known.0 {
                *known = (event.played_ms, entry.device.clone());
            }
            continue;
        }
        if game.first_ms == 0 || event.started_ms < game.first_ms {
            game.first_ms = event.started_ms;
        }
        game.running |= event.end == End::Running;
        game.sessions += 1;
        out.sessions += 1;
        let played = event.played_ms;
        let day = day_of(event.started_ms, zone);
        game.total_ms += played;
        out.total_ms += played;
        add(&mut game.devices, &entry.device, played);
        add(&mut out.devices, &entry.device, played);
        if day == today {
            game.today_ms += played;
            out.today_ms += played;
        }
        if day >= monday {
            game.week_ms += played;
            out.week_ms += played;
        }
        if (day.year(), day.month()) == (today.year(), today.month()) {
            game.month_ms += played;
            out.month_ms += played;
        }
        if day.year() == today.year() {
            out.year_ms += played;
        }
        *by_day.entry(day).or_default() += played;
        add(&mut out.systems, &entry.system, played);
        let day_name = day.to_string();
        if let Some(part) = out.days.iter_mut().find(|p| p.name == day_name) {
            part.played_ms += played;
        }
        if let Some(part) = out
            .months
            .iter_mut()
            .find(|p| day_name.starts_with(&p.name))
        {
            part.played_ms += played;
        }
    }
    let counted: u64 = entries
        .iter()
        .filter(|e| e.event.kind == Kind::Played)
        .map(|e| e.event.played_ms)
        .sum();
    let first = today - Days::new(26 * 7 - 1);
    let part = |(day, played): (&NaiveDate, &u64)| Part {
        name: day.to_string(),
        played_ms: *played,
    };
    out.calendar = by_day.range(first..).map(part).collect();
    out.best = by_day.iter().max_by_key(|d| *d.1).map(part);
    let mut run = 0;
    let mut before: Option<NaiveDate> = None;
    for day in by_day.keys() {
        run = if before.is_some_and(|b| b + Days::new(1) == *day) {
            run + 1
        } else {
            1
        };
        before = Some(*day);
        out.longest = out.longest.max(run);
    }
    // today isn't over: yesterday's row still stands
    out.streak = before
        .filter(|b| *b + Days::new(1) >= today)
        .map_or(0, |_| run);
    out.average_ms = counted / out.sessions.max(1) as u64;
    for (at, (played, device)) in earlier {
        out.games[at].total_ms += played;
        out.total_ms += played;
        add(&mut out.games[at].devices, &device, played);
        add(&mut out.devices, &device, played);
    }
    for game in &mut out.games {
        game.devices.sort_by_key(|p| std::cmp::Reverse(p.played_ms));
    }
    out.devices.sort_by_key(|p| std::cmp::Reverse(p.played_ms));
    out.games
        .sort_by_key(|g| std::cmp::Reverse((g.running, g.last_ms)));
    out
}

/// The history as a table, for a spreadsheet.
pub fn csv(entries: &[Entry]) -> String {
    let cell = |text: &str| {
        // a name that starts like a formula stays a name
        let safe = if text.starts_with(['=', '+', '-', '@']) {
            format!("'{text}")
        } else {
            text.to_string()
        };
        format!("\"{}\"", safe.replace('"', "\"\""))
    };
    let time = |ms: u64| {
        DateTime::from_timestamp_millis(ms as i64)
            .map_or_else(String::new, |t| t.format("%Y-%m-%dT%H:%M:%SZ").to_string())
    };
    let mut out = String::from("\u{feff}kind,game,device,system,start,end,minutes,state,note\r\n");
    for entry in entries {
        let e = &entry.event;
        let word = |v: serde_json::Value| v.as_str().unwrap_or_default().to_string();
        out.push_str(
            &[
                word(serde_json::json!(e.kind)),
                cell(&e.title),
                cell(&entry.device),
                entry.system.clone(),
                time(e.started_ms),
                time(e.ended_ms),
                format!("{:.1}", e.played_ms as f64 / 60_000.0),
                word(serde_json::json!(e.end)),
                cell(&e.note),
            ]
            .join(","),
        );
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Folder;

    fn session(id: &str, title: &str, day: &str, minutes: u64) -> Event {
        let start = DateTime::parse_from_rfc3339(&format!("{day}:00+07:00"))
            .map_or(0, |t| t.timestamp_millis() as u64);
        Event {
            id: id.into(),
            title: title.into(),
            started_ms: start,
            ended_ms: start + minutes * 60_000,
            played_ms: minutes * 60_000,
            ..Event::now()
        }
    }

    #[test]
    fn two_devices_share_one_history() {
        let root = tempfile::tempdir().unwrap();
        let (a, b, cloud) = (
            root.path().join("a"),
            root.path().join("b"),
            root.path().join("cloud"),
        );
        std::fs::create_dir_all(&cloud).unwrap();
        let store = Folder(cloud);
        note(&a, session("1", "God of War", "2026-12-30T12:00", 45)).unwrap();
        note(&b, session("2", "God Of War™", "2026-12-30T18:05", 85)).unwrap();
        note(&b, session("3", "Hades", "2026-12-28T20:00", 30)).unwrap();
        note(&b, session("4", "Hades", "2026-11-30T20:00", 10)).unwrap();
        for folder in [&a, &b, &a] {
            sync(folder, &store).unwrap();
        }
        let zone = FixedOffset::east_opt(7 * 3600).unwrap();
        let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        for folder in [&a, &b] {
            let entries = history(folder);
            assert_eq!(
                entries
                    .iter()
                    .map(|e| e.event.id.as_str())
                    .collect::<Vec<_>>(),
                ["2", "1", "3", "4"]
            );
            let sum = summary_at(&entries, today, zone);
            let minutes = |ms: u64| ms / 60_000;
            assert_eq!(minutes(sum.today_ms), 130);
            assert_eq!(minutes(sum.week_ms), 160);
            assert_eq!(minutes(sum.month_ms), 160);
            assert_eq!(minutes(sum.total_ms), 170);
            assert_eq!(sum.games.len(), 2);
            assert_eq!(minutes(sum.games[0].total_ms), 130);
            assert_eq!(minutes(sum.months.last().unwrap().played_ms), 160);
        }
        // one device deletes and corrects what the other one played
        edit(&a, &["3".into()], |e| e.deleted = true).unwrap();
        edit(&a, &["2".into()], |e| e.played_ms = Some(60_000)).unwrap();
        edit(&a, &["2".into()], |e| e.note = Some("chương 3".into())).unwrap();
        for folder in [&a, &b] {
            sync(folder, &store).unwrap();
        }
        let entries = history(&b);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].event.played_ms, 60_000);
        assert_eq!(entries[0].event.note, "chương 3");
        assert!(csv(&entries).contains("\"God Of War™\""));
    }

    #[test]
    fn the_same_earlier_time_counts_once() {
        let root = tempfile::tempdir().unwrap();
        let (a, b, cloud) = (
            root.path().join("a"),
            root.path().join("b"),
            root.path().join("cloud"),
        );
        std::fs::create_dir_all(&cloud).unwrap();
        let store = Folder(cloud);
        let game = LibraryGame {
            shop: "steam".into(),
            object_id: "1145360".into(),
            title: "Hades".into(),
            ..LibraryGame::default()
        };
        for folder in [&a, &b] {
            for _ in 0..2 {
                note_earlier(folder, &[(game.clone(), 3_600_000, 1_700_000_000_000)]).unwrap();
            }
            sync(folder, &store).unwrap();
        }
        let sum = summary(&history(&b));
        assert_eq!(sum.total_ms, 3_600_000);
        assert_eq!(sum.sessions, 0);
    }

    #[test]
    fn steams_own_count_fills_what_is_missing() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path();
        let mut played = session("1", "Shadows", "2026-12-30T12:00", 120);
        played.shortcut = Some(77);
        note(folder, played).unwrap();
        let time = |minutes| SteamTime {
            shortcut: 77,
            title: "Shadows".into(),
            minutes,
            last_ms: 1_798_600_000_000,
        };
        // 52 hours in Steam, 2 of them were counted here too
        assert!(note_steam(folder, &[time(52. * 60.)]).unwrap());
        let total = || summary(&history(folder)).games[0].total_ms / 60_000;
        assert_eq!(total(), 52 * 60);
        assert!(!note_steam(folder, &[time(52. * 60. + 1.)]).unwrap());
        // played while Game Hub was off
        assert!(note_steam(folder, &[time(53. * 60.)]).unwrap());
        assert_eq!(total(), 53 * 60);
        assert_eq!(summary(&history(folder)).games[0].sessions, 1);
    }

    #[test]
    fn counts_games_that_are_not_steams() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path();
        let games = Games {
            known: vec![Known {
                title: "Hades".into(),
                steam: Some(1145360),
                executable: Some("/games/Hades/x64/Hades.exe".into()),
                dir: Some("/games/Hades".into()),
            }],
            shortcuts: vec![shortcuts::Shortcut {
                id: 2835922808,
                title: "God of War".into(),
                command: String::new(),
            }],
            ..Games::default()
        };
        let library = Process {
            pid: 10,
            name: "Hades.exe".into(),
            executable: Some("/games/Hades/x64/Hades.exe".into()),
            ..Process::default()
        };
        let shortcut = Process {
            pid: 11,
            name: "GoW.exe".into(),
            executable: Some("/other/GoW.exe".into()),
            prefix: Some("/s/compatdata/2835922808/pfx".into()),
            ..Process::default()
        };
        let steams = Process {
            pid: 12,
            name: "dota2".into(),
            executable: Some("/s/steamapps/common/dota/dota2".into()),
            steam_app: Some(570),
            ..Process::default()
        };
        let mut tracker = Tracker::new(folder);
        tracker.look(&[library.clone(), shortcut, steams], &games);
        let now: Vec<String> = history(folder).into_iter().map(|e| e.event.title).collect();
        assert_eq!(now.len(), 2, "{now:?}");
        // another program doesn't count the same games
        assert!(!Tracker::new(folder).look(std::slice::from_ref(&library), &games));
        for running in &mut tracker.running {
            running.event.played_ms = 120_000;
        }
        // one is closed; the other one goes on
        for look in 1..=GONE_LOOKS {
            let changed = tracker.look(std::slice::from_ref(&library), &games);
            assert_eq!(changed, look == GONE_LOOKS);
        }
        let ended: Vec<Entry> = history(folder);
        let of = |title: &str| ended.iter().find(|e| e.event.title == title).unwrap();
        assert_eq!(of("God of War").event.end, End::Closed);
        assert_eq!(of("God of War").event.shortcut, Some(2835922808));
        assert_eq!(of("Hades").event.end, End::Running);
        // the power goes; the next start finishes it
        drop(tracker);
        let mut next = Tracker::new(folder);
        for _ in 0..GONE_LOOKS {
            next.look(&[], &games);
        }
        let ended = history(folder);
        assert_eq!(ended.len(), 2);
        assert!(ended.iter().any(|e| e.event.end == End::Interrupted));
    }
}
