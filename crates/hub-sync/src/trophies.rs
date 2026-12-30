//! Achievements of games Steam doesn't keep them for: read from the files the
//! games and their Steam stand-ins write, so also the ones reached long
//! before Game Hub was here, and the ones the user marks by hand.
//!
//! Nothing is guessed: an achievement counts when a file of the game says so
//! ([`How::Detected`]) or when the user says so ([`How::Manual`]), and which
//! of the two is always kept. Nothing is written to a game or to Steam.
//!
//! Each device writes `timeline/<device>/trophies.json`, sent with the
//! history; together they are every achievement of every device, so one
//! device never takes back what another one has.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hub_discovery::machine::{LibraryGame, Machine};
use hub_discovery::manifest::normalize;
use hub_discovery::shortcuts;
use hydra_achievement_files::achievement_files::{self, AchievementFile, Folders};
use hydra_achievement_files::achievement_formats::modified_ms;
use hydra_achievement_files::achievement_game_files::{
    GameFilesQuery, LocationsCache, collect_game_files, find_nested,
    find_steam_settings_directories,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::now_ms;
use crate::model::{Result, read_json, write_json};
use crate::play::{self, Event, Kind};

const FILE: &str = "trophies.json";
const DEFINITIONS: &str = "definitions";
/// Steam's numbers of the games it only knows by a name the user gave.
pub const NUMBERS: &str = "numbers.json";
/// The same as the user or Steam's store search said; these win.
const OWN_NUMBERS: &str = "own-numbers.json";
/// How often the places are looked for again while a game runs.
const PLACES_AGE: Duration = Duration::from_secs(60);
/// As long as there is none: the first achievement makes the file.
const NO_PLACES_AGE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum How {
    #[default]
    Detected,
    Manual,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Unlock {
    /// When it was reached; 0: nobody knows.
    pub at_ms: u64,
    /// When Game Hub saw it, or the user said it.
    pub found_ms: u64,
    pub how: How,
    /// The file that says so, without its folder.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub proof: String,
    /// The user took a manual one back.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub undone: bool,
}

/// What an achievement is called and looks like.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Definition {
    pub name: String,
    pub title: String,
    pub description: String,
    pub icon: String,
    pub hidden: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub points: Option<i64>,
    /// Of all players, how many have it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percent: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct GameFile {
    title: String,
    steam: Option<u64>,
    /// Looked at before: what is found from now on is new.
    scanned: bool,
    unlocked: BTreeMap<String, Unlock>,
    /// The user's own achievements.
    own: Vec<Definition>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Cabinet {
    format: u32,
    device: play::Device,
    games: BTreeMap<String, GameFile>,
}

/// Where a game's achievement files can be.
#[derive(Clone, Debug)]
pub struct Place {
    pub title: String,
    pub steam: u64,
    pub executable: Option<PathBuf>,
    folders: Folders,
    /// The Wine prefix, for files in places nobody has a rule for.
    prefix: Option<PathBuf>,
}

/// Steam's numbers by title.
fn numbers(folder: &Path) -> BTreeMap<String, u64> {
    let read = |name: &str| -> BTreeMap<String, u64> {
        read_json(&folder.join(name))
            .ok()
            .flatten()
            .unwrap_or_default()
    };
    let mut out = read(NUMBERS);
    let own = read(OWN_NUMBERS);
    out.extend(
        own.into_iter()
            .filter(|(_, id)| *id > 0)
            .map(|(title, id)| (normalize(&title), id)),
    );
    out
}

/// The number a copy of a game carries for its Steam stand-in.
fn number_beside(executable: &Path) -> Option<u64> {
    let root = hub_discovery::machine::install_root(executable, &[])
        .filter(|d| !hub_discovery::machine::is_shared(d))?;
    let digits = |text: &str| {
        let text: String = text
            .trim()
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        text.parse::<u64>().ok().filter(|id| *id > 480)
    };
    walkdir::WalkDir::new(root)
        .max_depth(5)
        .into_iter()
        .flatten()
        .take(20_000)
        .filter(|e| e.file_type().is_file())
        .find_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            let small = || entry.metadata().is_ok_and(|m| m.len() < 256 * 1024);
            match name.as_str() {
                "steam_appid.txt" if small() => {
                    digits(&std::fs::read_to_string(entry.path()).ok()?)
                }
                "steam_emu.ini" | "steam_api.ini" | "steam_api64.ini" | "onlinefix.ini"
                | "cream_api.ini" | "valve.ini"
                    if small() =>
                {
                    let text = std::fs::read(entry.path()).ok()?;
                    let text = String::from_utf8_lossy(&text).to_lowercase();
                    let value = |key: &str| {
                        text.lines().find_map(|line| {
                            let (name, value) = line.split_once('=')?;
                            (name.trim() == key).then(|| digits(value))?
                        })
                    };
                    value("realappid").or_else(|| value("appid"))
                }
                _ => None,
            }
        })
}

/// Files that say what was reached, wherever a game's stand-in for Steam puts
/// them. Only one whose every name is on the game's own list counts.
fn guess_files(place: &Place, list: &[Definition]) -> Vec<AchievementFile> {
    use hydra_achievement_files::achievement_files::AchievementSource as Source;
    const INI: &[Source] = &[
        Source::IniSections,
        Source::IniHaveAchieved,
        Source::IniAchieved,
        Source::IniHexState,
        Source::IniStateAndTime,
        Source::IniAtSeparated,
        Source::CreamApi,
        Source::UserStats,
        Source::Anadius,
    ];
    const JSON: &[Source] = &[Source::Goldberg, Source::Steam];
    if list.is_empty() {
        return Vec::new();
    }
    let mut roots: Vec<PathBuf> = place
        .prefix
        .iter()
        .flat_map(|p| ["drive_c/users", "drive_c/ProgramData"].map(|below| p.join(below)))
        .collect();
    roots.extend(
        place
            .executable
            .as_deref()
            .and_then(|e| hub_discovery::machine::install_root(e, &[]))
            .filter(|d| !hub_discovery::machine::is_shared(d)),
    );
    let number = place.steam.to_string();
    let mut out = Vec::new();
    let mut tried = 0;
    for root in roots {
        let walk = walkdir::WalkDir::new(&root)
            .max_depth(10)
            .into_iter()
            .flatten()
            .take(60_000);
        for entry in walk.filter(|e| e.file_type().is_file()) {
            let path = entry.path();
            let below = path
                .strip_prefix(&root)
                .unwrap_or(path)
                .to_string_lossy()
                .to_lowercase();
            let named = ["achiev", "trophy", "stats"]
                .iter()
                .any(|w| below.contains(w))
                || below.split(['/', '\\']).any(|part| part == number);
            let kinds = match path.extension().and_then(|e| e.to_str()) {
                Some(e) if e.eq_ignore_ascii_case("json") => JSON,
                Some(e)
                    if ["ini", "cfg", "txt"]
                        .iter()
                        .any(|k| e.eq_ignore_ascii_case(k)) =>
                {
                    INI
                }
                _ => continue,
            };
            let small = entry.metadata().is_ok_and(|m| m.len() < 4 * 1024 * 1024);
            if !named || !small || tried >= 400 {
                continue;
            }
            tried += 1;
            let known = |name: &str| list.iter().any(|d| d.name.eq_ignore_ascii_case(name));
            let best = kinds
                .iter()
                .filter_map(|source| {
                    let found = achievement_files::parse_checked(path, *source)?;
                    let all = !found.is_empty() && found.iter().all(|u| known(&u.name));
                    all.then_some((found.len(), *source))
                })
                .max_by_key(|(count, _)| *count);
            if let Some((_, source)) = best {
                out.push(AchievementFile {
                    source,
                    path: path.to_path_buf(),
                });
            }
        }
    }
    out
}

fn key(title: &str, steam: Option<u64>) -> String {
    steam.map_or_else(|| format!("n-{}", normalize(title)), |id| format!("s-{id}"))
}

/// The first quoted or plain word of a shortcut's command.
fn program(command: &str) -> Option<PathBuf> {
    let text = command.trim_start();
    let word = match text.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => text.split_whitespace().next()?,
    };
    word.to_lowercase()
        .ends_with(".exe")
        .then(|| PathBuf::from(word))
}

/// The prefix a program is installed in.
fn prefix_of(executable: &Path) -> Option<PathBuf> {
    executable
        .ancestors()
        .find(|a| a.file_name().is_some_and(|n| n == "drive_c"))?
        .parent()
        .map(Path::to_path_buf)
}

/// The games to look at: those Steam doesn't keep achievements for.
pub fn places(folder: &Path, machine: Option<&Machine>) -> Vec<Place> {
    let library: Vec<LibraryGame> = read_json(&folder.join("library.json"))
        .ok()
        .flatten()
        .unwrap_or_default();
    let numbers = numbers(folder);
    let number = |title: &str| numbers.get(&normalize(title)).copied();
    let own = Folders::windows().filter(|_| cfg!(windows));
    let mut out: Vec<Place> = Vec::new();
    for game in &library {
        let Some(steam) = play::steam_of(game).or_else(|| number(&game.title)) else {
            continue;
        };
        if game.executable.as_deref().is_some_and(play::in_steam) {
            continue;
        }
        let prefix = game
            .prefix
            .clone()
            .or_else(|| prefix_of(game.executable.as_deref()?));
        let folders = own
            .clone()
            .or_else(|| Some(Folders::wine(prefix.as_deref()?, "")));
        if let Some(folders) = folders {
            out.push(Place {
                title: game.title.clone(),
                steam,
                executable: game.executable.clone(),
                folders,
                prefix,
            });
        }
    }
    let Some(machine) = machine.filter(|_| cfg!(target_os = "linux")) else {
        return out;
    };
    for shortcut in shortcuts::all(&machine.steam_roots).unwrap_or_default() {
        let executable = program(&shortcut.command);
        let Some(steam) = number(&shortcut.title).or_else(|| number_beside(executable.as_deref()?))
        else {
            continue;
        };
        let prefix = machine.steam_roots.iter().find_map(|root| {
            let prefix = root.join(format!("steamapps/compatdata/{}/pfx", shortcut.id));
            prefix.join("drive_c").is_dir().then_some(prefix)
        });
        if let Some(prefix) = prefix {
            out.push(Place {
                title: shortcut.title.clone(),
                steam,
                executable,
                folders: Folders::wine(&prefix, ""),
                prefix: Some(prefix),
            });
        }
    }
    // added to Steam again, a game gets a new prefix: what was reached before
    // is in the old one
    for game in crate::session::cached(folder).outcome.games {
        let Some(steam) = game.steam_id.or_else(|| number(&game.title)) else {
            continue;
        };
        let Some(known) = out.iter().find(|p| p.steam == steam).cloned() else {
            continue;
        };
        for copy in &game.copies {
            let folders = Folders::wine(&copy.prefix, "");
            if copy.prefix.join("drive_c").is_dir() {
                out.push(Place {
                    folders,
                    prefix: Some(copy.prefix.clone()),
                    ..known.clone()
                });
            }
        }
    }
    out
}

/// A game's files, remembered between looks.
#[derive(Default)]
pub struct Watched {
    files: Vec<AchievementFile>,
    looked: Option<Instant>,
    seen: HashMap<PathBuf, i64>,
    guessed: bool,
    cache: LocationsCache,
    /// The game's own saves, which may say it too, and the names to look for.
    saves: Option<(Vec<PathBuf>, Vec<String>)>,
    /// It was written down that this game was looked at.
    scanned: bool,
}

impl Watched {
    fn find(&mut self, place: &Place) {
        let age = if self.files.is_empty() {
            NO_PLACES_AGE
        } else {
            PLACES_AGE
        };
        if self.looked.is_some_and(|t| t.elapsed() < age) {
            return;
        }
        let nested = find_nested(&place.folders);
        self.files = collect_game_files(
            &GameFilesQuery {
                shop: "steam",
                object_id: &place.steam.to_string(),
                executable: place.executable.as_deref(),
                folders: &place.folders,
                steam: None,
                steam_install: None,
                static_files: None,
                nested_files: Some(&nested),
                all_profiles: false,
            },
            &mut self.cache,
        );
        self.looked = Some(Instant::now());
    }

    /// What the game's saves say that changed.
    fn read_saves(&mut self, folder: &Path, place: &Place) -> BTreeMap<String, Unlock> {
        let mut out = BTreeMap::new();
        let first = self.saves.is_none();
        let (files, list) = self.saves.get_or_insert_with(|| {
            let list: Vec<String> = definitions(folder, place.steam)
                .into_iter()
                .map(|d| d.name)
                .collect();
            let games = crate::session::cached(folder).outcome.games;
            let places: Vec<PathBuf> = games
                .into_iter()
                .filter(|g| {
                    g.steam_id == Some(place.steam)
                        || normalize(&g.title) == normalize(&place.title)
                })
                .flat_map(|g| g.places)
                .collect();
            let files = if list.is_empty() {
                Vec::new()
            } else {
                crate::told::files(&places)
            };
            (files, list)
        });
        for file in files {
            let modified = modified_ms(file);
            if self.seen.insert(file.clone(), modified) == Some(modified) {
                continue;
            }
            for name in crate::told::read(file, list) {
                out.entry(name).or_insert(Unlock {
                    // an older save doesn't say when
                    at_ms: if first {
                        0
                    } else {
                        u64::try_from(modified).unwrap_or(0)
                    },
                    found_ms: now_ms(),
                    how: How::Detected,
                    proof: file
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().to_string()),
                    undone: false,
                });
            }
        }
        out
    }

    /// What the files that changed say, by name.
    fn read(&mut self) -> BTreeMap<String, Unlock> {
        let now = now_ms();
        let mut out = BTreeMap::new();
        for file in &self.files {
            let modified = modified_ms(&file.path);
            if self.seen.get(&file.path) == Some(&modified) {
                continue;
            }
            // half written: the next look reads it
            let Some(list) = achievement_files::parse_checked(&file.path, file.source) else {
                continue;
            };
            self.seen.insert(file.path.clone(), modified);
            for unlock in list {
                let at = u64::try_from(unlock.unlock_time).unwrap_or(0);
                out.entry(unlock.name).or_insert(Unlock {
                    // a time that is "now" is the reader's, not the game's
                    at_ms: if at + 5_000 > now { 0 } else { at },
                    found_ms: now,
                    how: How::Detected,
                    proof: file
                        .path
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().to_string()),
                    undone: false,
                });
            }
        }
        out
    }
}

fn own_path(folder: &Path) -> Result<(play::Device, PathBuf)> {
    let device = play::device(folder)?;
    let path = folder.join(play::FOLDER).join(&device.id);
    Ok((device, path))
}

/// Changes this device's part.
fn change<T>(folder: &Path, work: impl FnOnce(&mut Cabinet) -> T) -> Result<T> {
    let (device, base) = own_path(folder)?;
    play::writing(folder, |_| {
        let path = base.join(FILE);
        let mut cabinet: Cabinet = read_json(&path)?.unwrap_or_default();
        cabinet.format = 1;
        cabinet.device = device;
        let done = work(&mut cabinet);
        write_json(&path, &cabinet)?;
        Ok(done)
    })
}

/// A new achievement, to tell the user.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct News {
    pub game: String,
    pub steam: u64,
    /// Reached before Game Hub looked for the first time.
    pub earlier: bool,
    pub trophies: Vec<Definition>,
}

/// Looks at one game. What wasn't known on this device is written down and
/// returned.
pub fn check(folder: &Path, place: &Place, watched: &mut Watched) -> Result<Option<News>> {
    watched.find(place);
    if watched.files.is_empty() && !watched.guessed {
        let list = definitions(folder, place.steam);
        watched.guessed = !list.is_empty();
        watched.files = guess_files(place, &list);
    }
    let mut found = watched.read();
    // the first look into the saves tells of the past
    let past = watched.saves.is_none() && found.is_empty();
    for (name, unlock) in watched.read_saves(folder, place) {
        found.entry(name).or_insert(unlock);
    }
    // looked at every second while the game runs: most times there is nothing
    if found.is_empty() && watched.scanned {
        return Ok(None);
    }
    watched.scanned = true;
    let (_, base) = own_path(folder)?;
    let known: Cabinet = read_json(&base.join(FILE))?.unwrap_or_default();
    let id = key(&place.title, Some(place.steam));
    let before = known.games.get(&id);
    let first = before.is_none_or(|g| !g.scanned);
    let new: BTreeMap<String, Unlock> = found
        .into_iter()
        .filter(|(name, _)| {
            before.is_none_or(|g| g.unlocked.get(name).is_none_or(|u| u.how == How::Manual))
        })
        .collect();
    if new.is_empty() && !first {
        return Ok(None);
    }
    keep_local_definitions(folder, place)?;
    if (first || !new.is_empty()) && definitions(folder, place.steam).is_empty() {
        // so that the message can say its name, and the game has its page
        let _ = fetch_definitions(folder, place.steam);
    }
    let names: Vec<String> = new.keys().cloned().collect();
    // another device may have had them already: no news then
    let elsewhere: Vec<String> = all(folder)
        .into_iter()
        .find(|g| g.key == id)
        .map(|g| {
            g.trophies
                .into_iter()
                .filter(|t| t.unlock.is_some())
                .map(|t| t.definition.name)
                .collect()
        })
        .unwrap_or_default();
    change(folder, |cabinet| {
        let game = cabinet.games.entry(id.clone()).or_default();
        game.title.clone_from(&place.title);
        game.steam = Some(place.steam);
        game.scanned = true;
        game.unlocked.extend(new);
    })?;
    let definitions = definitions(folder, place.steam);
    let trophies: Vec<Definition> = names
        .iter()
        .filter(|name| !elsewhere.iter().any(|e| e.eq_ignore_ascii_case(name)))
        .map(|name| describe(name, &definitions))
        .collect();
    if trophies.is_empty() {
        return Ok(None);
    }
    let earlier = first || past;
    if !earlier {
        for trophy in &trophies {
            note(folder, &place.title, Some(place.steam), trophy);
        }
    }
    Ok(Some(News {
        game: place.title.clone(),
        steam: place.steam,
        earlier,
        trophies,
    }))
}

fn note(folder: &Path, title: &str, steam: Option<u64>, trophy: &Definition) {
    let _ = play::note(
        folder,
        Event {
            kind: Kind::Unlocked,
            title: title.to_string(),
            steam,
            detail: trophy.title.clone(),
            ..Event::now()
        },
    );
}

/// Looks at every game.
pub fn scan(folder: &Path, machine: Option<&Machine>) -> Result<Vec<News>> {
    let mut out = Vec::new();
    for place in places(folder, machine) {
        out.extend(check(folder, &place, &mut Watched::default())?);
    }
    Ok(out)
}

/// The user marks one as reached, or takes that back.
pub fn mark(folder: &Path, title: &str, steam: Option<u64>, name: &str, done: bool) -> Result<()> {
    change(folder, |cabinet| {
        let game = cabinet.games.entry(key(title, steam)).or_default();
        if game.title.is_empty() {
            game.title = title.into();
        }
        game.steam = game.steam.or(steam);
        // what a file of the game says isn't the user's to take back
        if game
            .unlocked
            .get(name)
            .is_some_and(|u| u.how == How::Detected)
        {
            return;
        }
        let now = now_ms();
        game.unlocked.insert(
            name.into(),
            Unlock {
                at_ms: if done { now } else { 0 },
                found_ms: now,
                how: How::Manual,
                proof: String::new(),
                undone: !done,
            },
        );
    })
}

/// The user's own achievement for a game. An empty title removes it.
pub fn set_own(
    folder: &Path,
    title: &str,
    steam: Option<u64>,
    mut trophy: Definition,
) -> Result<()> {
    if trophy.name.is_empty() {
        trophy.name = format!("own-{}", uuid::Uuid::new_v4().simple());
    }
    change(folder, |cabinet| {
        let game = cabinet.games.entry(key(title, steam)).or_default();
        if game.title.is_empty() {
            game.title = title.into();
        }
        game.steam = game.steam.or(steam);
        game.own.retain(|t| t.name != trophy.name);
        if !trophy.title.trim().is_empty() {
            game.own.push(trophy);
        }
    })
}

// ---- what they are called

fn definition(value: &Value) -> Option<Definition> {
    // Steam's own files have a text a language
    let text = |name: &str| match value.get(name) {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Object(languages)) => ["vietnamese", "english"]
            .iter()
            .find_map(|l| languages.get(*l)?.as_str())
            .or_else(|| languages.values().find_map(Value::as_str))
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    };
    let name = text("name");
    if name.is_empty() {
        return None;
    }
    let title = Some(text("displayName"))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| readable(&name));
    let hidden = value.get("hidden").is_some_and(|h| {
        h.as_bool().unwrap_or(false) || h.as_i64() == Some(1) || h.as_str() == Some("1")
    });
    Some(Definition {
        title,
        description: text("description"),
        // a file beside the game is no use on another device
        icon: Some(text("icon"))
            .filter(|i| i.starts_with("http"))
            .unwrap_or_default(),
        hidden,
        points: value
            .get("points")
            .and_then(Value::as_f64)
            .map(|p| p as i64),
        percent: value.get("globalUnlockPercentage").and_then(Value::as_f64),
        name,
    })
}

/// `END_OF_GAME` as `End of game`.
fn readable(name: &str) -> String {
    let text = name.replace(['_', '-', '.'], " ");
    let text = text.trim().to_lowercase();
    let mut chars = text.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

fn describe(name: &str, definitions: &[Definition]) -> Definition {
    definitions
        .iter()
        .find(|d| d.name.eq_ignore_ascii_case(name))
        .cloned()
        .unwrap_or_else(|| Definition {
            name: name.into(),
            title: readable(name),
            ..Definition::default()
        })
}

/// Keeps a game's list, as the app's catalogue or the game's own folder has
/// it, for every device.
pub fn keep_definitions(folder: &Path, steam: u64, list: &[Value]) -> Result<()> {
    let new: Vec<Definition> = list.iter().filter_map(definition).collect();
    if new.is_empty() {
        return Ok(());
    }
    let known = definitions(folder, steam);
    let worth = |list: &[Definition]| {
        list.iter()
            .map(|d| 1 + usize::from(!d.icon.is_empty()) + usize::from(d.points.is_some()))
            .sum::<usize>()
    };
    if worth(&new) <= worth(&known) {
        return Ok(());
    }
    let (_, base) = own_path(folder)?;
    play::writing(folder, |_| {
        write_json(&base.join(DEFINITIONS).join(format!("{steam}.json")), &new)
    })
}

/// Many copies of a game carry the list with the achievements' names.
fn keep_local_definitions(folder: &Path, place: &Place) -> Result<()> {
    let Some(executable) = &place.executable else {
        return Ok(());
    };
    for settings in find_steam_settings_directories(executable) {
        if let Ok(Some(list)) = read_json::<Vec<Value>>(&settings.join("achievements.json")) {
            keep_definitions(folder, place.steam, &list)?;
        }
    }
    Ok(())
}

const STEAM_API: &str = "https://api.steampowered.com";
const STEAM_PICTURES: &str =
    "https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps";
const DEFINITIONS_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// A game without achievements is asked about again after this.
const NONE_AGE_MS: u64 = 3 * 24 * 60 * 60 * 1000;
const NONE: &str = "no-achievements.json";

/// A public page, through rclone: it is there on every device anyway.
fn get(folder: &Path, address: &str) -> Result<Vec<u8>> {
    let to = folder.join(format!("page-{}.tmp", uuid::Uuid::new_v4().simple()));
    let mut command = std::process::Command::new(crate::store::rclone_program());
    crate::store::without_window(&mut command);
    let done = command
        .args(["copyurl", address])
        .arg(&to)
        .args(["--contimeout", "10s", "--timeout", "20s"])
        .args(["--retries", "2", "--low-level-retries", "2"])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("rclone: {e}"));
    let bytes = std::fs::read(&to);
    let _ = std::fs::remove_file(&to);
    let done = done?;
    if !done.status.success() {
        let text = String::from_utf8_lossy(&done.stderr);
        let last = text.lines().rev().find(|l| !l.trim().is_empty());
        return Err(format!("rclone: {}", last.unwrap_or("failed")));
    }
    bytes.map_err(|e| e.to_string())
}

/// `IPlayerService/GetGameAchievements`: what Steam's own library shows.
fn from_player_service(text: &[u8], steam: u64) -> Vec<Definition> {
    let answer: Value = serde_json::from_slice(text).unwrap_or_default();
    let list = answer.pointer("/response/achievements");
    list.and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let text = |name: &str| one.get(name).and_then(Value::as_str).unwrap_or_default();
            let name = text("internal_name");
            let icon = text("icon");
            (!name.is_empty()).then(|| Definition {
                name: name.into(),
                title: Some(text("localized_name").trim())
                    .filter(|t| !t.is_empty())
                    .map_or_else(|| readable(name), str::to_string),
                description: text("localized_desc").trim().into(),
                icon: if icon.is_empty() || icon.starts_with("http") {
                    icon.into()
                } else {
                    format!("{STEAM_PICTURES}/{steam}/{icon}")
                },
                hidden: one.get("hidden").and_then(Value::as_bool) == Some(true),
                points: None,
                percent: number(one.get("player_percent_unlocked")),
            })
        })
        .collect()
}

/// Steam writes some numbers as text.
fn number(value: Option<&Value>) -> Option<f64> {
    let value = value?;
    value.as_f64().or_else(|| value.as_str()?.parse().ok())
}

fn plain_text(html: &str) -> String {
    [
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&#039;", "'"),
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&nbsp;", " "),
        ("&amp;", "&"),
    ]
    .iter()
    .fold(html.trim().to_string(), |text, (code, sign)| {
        text.replace(code, sign)
    })
}

/// The game's public achievement page, which has no internal names, with the
/// public percentages, which have nothing else. Both go from common to rare:
/// where two have the same share nobody can say which is which, and those
/// keep a name no file of the game has.
fn from_pages(page: &str, percentages: &[u8]) -> Vec<Definition> {
    let between = |text: &str, from: &str, to: &str| -> Option<String> {
        let start = text.find(from)? + from.len();
        let end = text[start..].find(to)? + start;
        Some(text[start..end].to_string())
    };
    let rows: Vec<(String, String, String, f64)> = page
        .split("class=\"achieveRow")
        .skip(1)
        .filter_map(|row| {
            let share = between(row, "class=\"achievePercent\">", "%")?;
            Some((
                plain_text(&between(row, "<h3>", "</h3>")?),
                plain_text(&between(row, "<h5>", "</h5>").unwrap_or_default()),
                between(row, "<img src=\"", "\"").unwrap_or_default(),
                share.trim().replace(',', ".").parse().ok()?,
            ))
        })
        .collect();
    let answer: Value = serde_json::from_slice(percentages).unwrap_or_default();
    let mut names: Vec<(String, f64)> = answer
        .pointer("/achievementpercentages/achievements")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|one| {
            Some((
                one.get("name")?.as_str()?.to_string(),
                number(one.get("percent"))?,
            ))
        })
        .collect();
    names.sort_by(|a, b| b.1.total_cmp(&a.1));
    let fits = names.len() == rows.len();
    let near = |a: f64, b: f64| (a - b).abs() < 0.11;
    rows.iter()
        .enumerate()
        .map(|(i, (title, description, icon, share))| {
            let alone = rows.iter().filter(|r| near(r.3, *share)).count() == 1;
            let name = names
                .get(i)
                .filter(|n| fits && alone && near(n.1, *share))
                .map_or_else(|| format!("page-{i}-{title}"), |n| n.0.clone());
            Definition {
                name,
                title: title.clone(),
                hidden: description.is_empty(),
                description: description.clone(),
                icon: icon.clone(),
                points: None,
                percent: Some(*share),
            }
        })
        .collect()
}

/// Asks Steam's public pages for a game's achievements: names, pictures, and
/// how many players have them. Only the game's number is sent.
pub fn fetch_definitions(folder: &Path, steam: u64) -> Result<usize> {
    let known = definitions(folder, steam);
    let first = get(
        folder,
        &format!(
            "{STEAM_API}/IPlayerService/GetGameAchievements/v1/?appid={steam}&language=vietnamese"
        ),
    );
    let mut list = first
        .as_deref()
        .map(|text| from_player_service(text, steam))
        .unwrap_or_default();
    if list.is_empty() {
        let page = get(
            folder,
            &format!("https://steamcommunity.com/stats/{steam}/achievements/?l=vietnamese"),
        );
        let shares = get(
            folder,
            &format!(
                "{STEAM_API}/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={steam}"
            ),
        );
        if let (Ok(page), Ok(shares)) = (&page, &shares) {
            list = from_pages(&String::from_utf8_lossy(page), shares);
        }
        if list.is_empty() && first.is_err() {
            // nobody answered: that says nothing about the game
            return first.map(|_| 0);
        }
    }
    if list.is_empty() {
        let mut none: BTreeMap<u64, u64> = read_json(&folder.join(NONE))?.unwrap_or_default();
        none.insert(steam, now_ms());
        write_json(&folder.join(NONE), &none)?;
        return Ok(known.len());
    }
    for one in &mut list {
        // Hydra's list has points
        one.points = known
            .iter()
            .find(|k| k.name.eq_ignore_ascii_case(&one.name))
            .and_then(|k| k.points);
    }
    let count = list.len();
    if count >= known.len() {
        let (_, base) = own_path(folder)?;
        play::writing(folder, |_| {
            write_json(&base.join(DEFINITIONS).join(format!("{steam}.json")), &list)
        })?;
    }
    Ok(count)
}

/// Makes sure the game is on the page, with its whole list, also when
/// nothing of it was reached or no file says so.
pub fn learn(folder: &Path, title: &str, steam: u64) -> Result<usize> {
    let count = fetch_definitions(folder, steam)?;
    let id = key(title, Some(steam));
    if count > 0 && !all(folder).iter().any(|g| g.key == id) {
        change(folder, |cabinet| {
            let game = cabinet.games.entry(id.clone()).or_default();
            game.title = title.into();
            game.steam = Some(steam);
        })?;
    }
    Ok(count)
}

/// The same, and what of it was reached before.
pub fn learn_and_scan(
    folder: &Path,
    machine: Option<&Machine>,
    title: &str,
    steam: u64,
) -> Result<(usize, usize)> {
    let count = learn(folder, title, steam)?;
    let mut reached = 0;
    for place in places(folder, machine).iter().filter(|p| p.steam == steam) {
        if let Some(news) = check(folder, place, &mut Watched::default())? {
            reached += news.trophies.len();
        }
    }
    Ok((count, reached))
}

/// Gets the lists that are missing or old, of every game here. Stops at the
/// first one nobody answers for: there is no network then.
pub fn learn_all(folder: &Path, machine: Option<&Machine>) -> Result<()> {
    let none: BTreeMap<u64, u64> = read_json(&folder.join(NONE))?.unwrap_or_default();
    let (_, base) = own_path(folder)?;
    let mut games: BTreeMap<u64, String> = places(folder, machine)
        .into_iter()
        .map(|p| (p.steam, p.title))
        .collect();
    for path in play::device_folders(folder) {
        let cabinet: Cabinet = read_json(&path.join(FILE))
            .ok()
            .flatten()
            .unwrap_or_default();
        for game in cabinet.games.into_values() {
            if let Some(steam) = game.steam {
                games.entry(steam).or_insert(game.title);
            }
        }
    }
    for (steam, title) in games {
        let fresh = std::fs::metadata(base.join(DEFINITIONS).join(format!("{steam}.json")))
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < DEFINITIONS_AGE));
        let has_none = none
            .get(&steam)
            .is_some_and(|at| now_ms().saturating_sub(*at) < NONE_AGE_MS);
        // a list from the game's own folder has neither pictures nor shares
        let rich = definitions(folder, steam)
            .iter()
            .any(|d| d.percent.is_some());
        if (!fresh || !rich) && !has_none {
            learn(folder, &title, steam)?;
        }
    }
    Ok(())
}

fn definitions(folder: &Path, steam: u64) -> Vec<Definition> {
    play::device_folders(folder)
        .iter()
        .filter_map(|d| {
            read_json::<Vec<Definition>>(&d.join(DEFINITIONS).join(format!("{steam}.json")))
                .ok()
                .flatten()
        })
        .max_by_key(|list| {
            (
                list.len(),
                list.iter().filter(|d| !d.icon.is_empty()).count(),
                list.iter().filter(|d| d.percent.is_some()).count(),
            )
        })
        .unwrap_or_default()
}

// ---- together

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trophy {
    #[serde(flatten)]
    pub definition: Definition,
    pub unlock: Option<Unlock>,
    /// Where it was reached.
    pub device: String,
    /// The user made it.
    pub own: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTrophies {
    pub key: String,
    pub title: String,
    pub steam: Option<u64>,
    pub unlocked: usize,
    pub points: i64,
    /// The whole list is known, not only what was reached.
    pub complete: bool,
    pub trophies: Vec<Trophy>,
}

/// Which of two devices' words about one achievement holds.
fn better(new: &Unlock, old: &Unlock) -> bool {
    match (new.how, old.how) {
        (How::Detected, How::Manual) => true,
        (How::Manual, How::Detected) => false,
        // the user's last word
        (How::Manual, How::Manual) => new.found_ms > old.found_ms,
        // the first time it was reached; a known time before an unknown one
        (How::Detected, How::Detected) => {
            let at = |u: &Unlock| if u.at_ms == 0 { u64::MAX } else { u.at_ms };
            at(new) < at(old)
        }
    }
}

/// How far the user has come: 20 for an hour played, 10 to 50 for an
/// achievement by how rare it is. The plugin's `level` counts the same.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Level {
    pub at: u64,
    pub have: u64,
    pub need: u64,
}

pub fn level(games: &[GameTrophies], played_ms: u64) -> Level {
    let worth = |percent: Option<f64>| match percent {
        None => 15,
        Some(p) if p < 5. => 50,
        Some(p) if p < 15. => 30,
        Some(p) if p < 40. => 20,
        Some(_) => 10,
    };
    let reached: u64 = games
        .iter()
        .flat_map(|g| &g.trophies)
        .filter(|t| t.unlock.is_some())
        .map(|t| worth(t.definition.percent))
        .sum();
    let mut have = (played_ms + 90_000) / 180_000 + reached;
    let mut at = 1;
    while have >= 100 + at * 50 {
        have -= 100 + at * 50;
        at += 1;
    }
    Level {
        at,
        have,
        need: 100 + at * 50,
    }
}

/// Every game's achievements, of every device; the games with the most
/// reached first.
pub fn all(folder: &Path) -> Vec<GameTrophies> {
    struct Merged {
        file: GameFile,
        by: HashMap<String, String>,
    }
    let mut games: BTreeMap<String, Merged> = BTreeMap::new();
    for path in play::device_folders(folder) {
        let Ok(Some(cabinet)) = read_json::<Cabinet>(&path.join(FILE)) else {
            continue;
        };
        for (id, file) in cabinet.games {
            let merged = games.entry(id).or_insert_with(|| Merged {
                file: GameFile {
                    title: file.title.clone(),
                    steam: file.steam,
                    ..GameFile::default()
                },
                by: HashMap::new(),
            });
            for (name, unlock) in file.unlocked {
                // the readers don't agree on the case of names
                let name = merged
                    .file
                    .unlocked
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(&name))
                    .cloned()
                    .unwrap_or(name);
                let old = merged.file.unlocked.get(&name);
                if old.is_none_or(|old| better(&unlock, old)) {
                    let device = play::shown_name(&cabinet.device.name, &cabinet.device.system);
                    merged.by.insert(name.clone(), device);
                    merged.file.unlocked.insert(name, unlock);
                }
            }
            for trophy in file.own {
                if !merged.file.own.iter().any(|t| t.name == trophy.name) {
                    merged.file.own.push(trophy);
                }
            }
        }
    }
    let mut out: Vec<GameTrophies> = games
        .into_iter()
        .map(|(key, Merged { mut file, by })| {
            file.unlocked.retain(|_, u| !u.undone);
            let list = file.steam.map_or_else(Vec::new, |s| definitions(folder, s));
            let complete = !list.is_empty();
            let mut trophies: Vec<Trophy> = Vec::new();
            let take = |definition: Definition, own: bool, unlocked: &mut BTreeMap<_, _>| {
                let name = unlocked
                    .keys()
                    .find(|k: &&String| k.eq_ignore_ascii_case(&definition.name))
                    .cloned();
                Trophy {
                    device: name
                        .as_ref()
                        .and_then(|n| by.get(n).cloned())
                        .unwrap_or_default(),
                    unlock: name.and_then(|n| unlocked.remove(&n)),
                    definition,
                    own,
                }
            };
            for definition in list {
                trophies.push(take(definition, false, &mut file.unlocked));
            }
            for definition in file.own {
                trophies.push(take(definition, true, &mut file.unlocked));
            }
            // reached, but on no list; an own one that was removed is gone
            let rest: Vec<String> = file
                .unlocked
                .keys()
                .filter(|n| !n.starts_with("own-"))
                .cloned()
                .collect();
            for name in rest {
                let definition = describe(&name, &[]);
                trophies.push(take(definition, false, &mut file.unlocked));
            }
            trophies.sort_by_key(|t| {
                let at = t.unlock.as_ref().map(|u| u.at_ms.max(1));
                (at.is_none(), std::cmp::Reverse(at))
            });
            let reached = trophies.iter().filter(|t| t.unlock.is_some());
            GameTrophies {
                key,
                title: file.title,
                steam: file.steam,
                unlocked: reached.clone().count(),
                points: reached.filter_map(|t| t.definition.points).sum(),
                complete,
                trophies,
            }
        })
        .filter(|g| !g.trophies.is_empty())
        .collect();
    out.sort_by_key(|g| std::cmp::Reverse(g.unlocked));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Folder;

    /// A copy of a game in a prefix, with a Goldberg file.
    fn place(root: &Path) -> Place {
        let prefix = root.join("pfx");
        let game = prefix.join("drive_c/Games/Hades");
        std::fs::create_dir_all(game.join("steam_settings")).unwrap();
        std::fs::create_dir_all(prefix.join("drive_c/users/steamuser")).unwrap();
        std::fs::write(game.join("Hades.exe"), "").unwrap();
        std::fs::write(game.join("steam_settings/steam_appid.txt"), "1145360").unwrap();
        std::fs::write(
            game.join("steam_settings/achievements.json"),
            r#"[{"name":"AchFirstRun","displayName":{"english":"Escaped"},"description":"Get out","hidden":"0","icon":"x.jpg"},
                {"name":"AchTen","displayName":"Ten times","description":"","hidden":1}]"#,
        )
        .unwrap();
        Place {
            title: "Hades".into(),
            steam: 1145360,
            executable: Some(game.join("Hades.exe")),
            folders: Folders::wine(&prefix, ""),
            prefix: Some(prefix),
        }
    }

    #[test]
    fn a_file_in_an_unknown_place_counts_when_every_name_is_the_games() {
        let root = tempfile::tempdir().unwrap();
        let place = place(root.path());
        let list = |names: &[&str]| -> Vec<Definition> {
            names
                .iter()
                .map(|n| Definition {
                    name: (*n).into(),
                    ..Definition::default()
                })
                .collect()
        };
        let odd = place
            .prefix
            .as_ref()
            .unwrap()
            .join("drive_c/users/steamuser/AppData/Roaming/XyzEmu/1145360");
        std::fs::create_dir_all(&odd).unwrap();
        std::fs::write(
            odd.join("achievements.ini"),
            "[AchFirstRun]\nAchieved=1\nUnlockTime=1700000000\n",
        )
        .unwrap();
        std::fs::write(odd.join("stats.ini"), "[Other]\nAchieved=1\n").unwrap();
        let found = guess_files(&place, &list(&["AchFirstRun", "AchTen"]));
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with("achievements.ini"));
        assert!(guess_files(&place, &list(&["Something"])).is_empty());
        let exe = place.executable.clone().unwrap();
        assert_eq!(number_beside(&exe), Some(1145360));
    }

    fn earn(place: &Place, text: &str) {
        let file = place
            .folders
            .app_data
            .join("Goldberg SteamEmu Saves/1145360/achievements.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        // two writes in one moment
        let later = std::time::SystemTime::now() + Duration::from_secs(text.len() as u64);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
    }

    #[test]
    fn steams_lists_are_read() {
        let text = br#"{"response":{"achievements":[
            {"internal_name":"new_achievement_1_48","localized_name":"First Contact","localized_desc":"Meet it","icon":"ab.jpg","hidden":false,"player_percent_unlocked":"61.3"},
            {"internal_name":"B","localized_name":"","localized_desc":"","icon":"","hidden":true}]}}"#;
        let list = from_player_service(text, 7);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].title, "First Contact");
        assert_eq!(list[0].percent, Some(61.3));
        assert!(list[0].icon.ends_with("/7/ab.jpg"));
        assert!(list[1].hidden && list[1].title == "B");
        assert!(from_player_service(b"<html>", 7).is_empty());

        let row = |icon: &str, share: &str, title: &str, text: &str| {
            format!(
                "<div class=\"achieveRow \"><div class=\"achieveImgHolder\"><img src=\"{icon}\" \
                 width=\"64\"></div><div class=\"achievePercent\">{share}%</div>\
                 <div class=\"achieveTxt\"><h3>{title}</h3><h5>{text}</h5></div></div>"
            )
        };
        let page = [
            row("https://a/1.jpg", "72.2", "Tom &amp; Co", "Do it"),
            row("https://a/2.jpg", "10.0", "Twin", "One"),
            row("https://a/3.jpg", "10.0", "Other twin", "Two"),
            row("https://a/4.jpg", "1.5", "Last", ""),
        ]
        .concat();
        let shares = br#"{"achievementpercentages":{"achievements":[
            {"name":"A1","percent":"72.2"},{"name":"T1","percent":"10.0"},
            {"name":"T2","percent":"10.0"},{"name":"Z","percent":1.5}]}}"#;
        let list = from_pages(&page, shares);
        assert_eq!(list[0].name, "A1");
        assert_eq!(list[0].title, "Tom & Co");
        assert!(list[1].name.starts_with("page-") && list[2].name.starts_with("page-"));
        assert_eq!((list[3].name.as_str(), list[3].hidden), ("Z", true));
    }

    #[test]
    fn finds_old_and_new_ones_and_shares_them() {
        let root = tempfile::tempdir().unwrap();
        let (a, b, cloud) = (
            root.path().join("a"),
            root.path().join("b"),
            root.path().join("cloud"),
        );
        std::fs::create_dir_all(&cloud).unwrap();
        let store = Folder(cloud);
        let hades = place(root.path());
        earn(
            &hades,
            r#"{"ACHFIRSTRUN":{"earned":true,"earned_time":1700000000}}"#,
        );

        // reached long before Game Hub: no news of today, its own date
        let mut watched = Watched::default();
        let news = check(&a, &hades, &mut watched).unwrap().unwrap();
        assert!(news.earlier);
        assert_eq!(news.trophies[0].title, "Escaped");
        assert!(play::history(&a).is_empty());
        assert!(check(&a, &hades, &mut watched).unwrap().is_none());
        let games = all(&a);
        assert_eq!((games[0].unlocked, games[0].trophies.len()), (1, 2));
        let first = games[0].trophies[0].unlock.clone().unwrap();
        assert_eq!(first.at_ms, 1_700_000_000_000);
        assert_eq!(
            (first.how, first.proof.as_str()),
            (How::Detected, "achievements.json")
        );

        // one more while playing
        earn(
            &hades,
            r#"{"ACHFIRSTRUN":{"earned":true,"earned_time":1700000000},"AchTen":{"earned":true,"earned_time":1700000100}}"#,
        );
        let news = check(&a, &hades, &mut watched).unwrap().unwrap();
        assert!(!news.earlier);
        assert_eq!(news.trophies.len(), 1);
        assert_eq!(play::history(&a)[0].event.kind, Kind::Unlocked);

        // the other device knows them, with their names, and marks its own
        play::sync(&a, &store).unwrap();
        play::sync(&b, &store).unwrap();
        assert_eq!(all(&b)[0].unlocked, 2);
        let own = Definition {
            title: "No hit".into(),
            ..Definition::default()
        };
        set_own(&b, "Hades", Some(1145360), own).unwrap();
        let id = all(&b)[0].trophies[2].definition.name.clone();
        mark(&b, "Hades", Some(1145360), &id, true).unwrap();
        // what the game says can't be taken back by hand
        mark(&b, "Hades", Some(1145360), "ACHFIRSTRUN", false).unwrap();
        play::sync(&b, &store).unwrap();
        play::sync(&a, &store).unwrap();
        let games = all(&a);
        assert_eq!(games[0].unlocked, 3);
        let marked = games[0].trophies.iter().find(|t| t.own).unwrap();
        assert_eq!(marked.unlock.as_ref().unwrap().how, How::Manual);
        mark(&b, "Hades", Some(1145360), &id, false).unwrap();
        assert_eq!(all(&b)[0].unlocked, 2);
    }
}
