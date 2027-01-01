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

use hub_discovery::machine::{LibraryGame, Machine, Store};
use hub_discovery::manifest::normalize;
use hub_discovery::shortcuts;
use hydra_achievement_files::achievement_files::{self, AchievementFile, Folders};
use hydra_achievement_files::achievement_formats::modified_ms;
use hydra_achievement_files::achievement_game_files::{
    GameFilesQuery, LocationsCache, collect_game_files, find_nested,
    find_steam_settings_directories,
};
use hydra_achievement_files::uplay;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::accounts;
use crate::engine::now_ms;
use crate::model::{Result, read_json, write_json};
use crate::outside::Outside;
use crate::packs::{self, Pack};
use crate::play::{self, Event, Kind};

const FILE: &str = "trophies.json";
/// 1 had what every Steam account on the device reached.
/// 2 also accepted another account when playing times overlapped.
const FORMAT: u32 = 3;
const STEAM: &str = "Steam";
pub(crate) const DEFINITIONS: &str = "definitions";
/// What Steam's store calls the games; their own files have names nobody
/// outside the studio knows.
const NAMES: &str = "steam-names.json";
/// Steam's numbers of the games it only knows by a name the user gave.
pub const NUMBERS: &str = "numbers.json";
/// The same as the user or Steam's store search said; these win.
const OWN_NUMBERS: &str = "own-numbers.json";
/// How often the places are looked for again while a game runs.
const PLACES_AGE: Duration = Duration::from_secs(60);
/// As long as there is none: the first achievement makes the file.
const NO_PLACES_AGE: Duration = Duration::from_secs(10);
const EVERYWHERE_AGE: Duration = Duration::from_secs(5 * 60);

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
    /// `platinum`, `gold`, `silver`, `bronze`: as its maker said, where
    /// nobody counts players.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub rarity: String,
    /// `story`, `combat`, `explore`, `collect`, `challenge`, `time`.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub category: String,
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
    /// The whole list, of a game that isn't Steam's.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    list: Vec<Definition>,
    /// Who keeps them: `Steam`, `RPCS3`, …
    #[serde(skip_serializing_if = "String::is_empty")]
    source: String,
    /// How far those with a rule are: have, need.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    far: BTreeMap<String, (f64, f64)>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Cabinet {
    format: u32,
    device: play::Device,
    games: BTreeMap<String, GameFile>,
}

impl Cabinet {
    /// Takes out what Steam said: whose it is isn't known any more, and
    /// Steam says it again.
    fn forget_steam(&mut self) {
        for game in self.games.values_mut() {
            game.unlocked
                .retain(|_, u| u.how == How::Manual || u.proof != STEAM);
            if game.source == STEAM {
                game.source.clear();
            }
        }
        self.games.retain(|_, g| {
            g.scanned
                || !(g.unlocked.is_empty()
                    && g.own.is_empty()
                    && g.list.is_empty()
                    && g.far.is_empty())
        });
    }

    fn renew(&mut self) {
        if self.format < FORMAT {
            self.forget_steam();
            self.format = FORMAT;
        }
    }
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

impl Place {
    /// `AppData/Roaming` of the prefix it runs in.
    pub fn app_data(&self) -> &Path {
        &self.folders.app_data
    }
}

/// Steam's numbers by title.
pub(crate) fn numbers(folder: &Path) -> BTreeMap<String, u64> {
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
fn guess_files(place: &Place, list: &[Definition], whole: bool) -> Vec<AchievementFile> {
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
        Source::Sovereign,
    ];
    const JSON: &[Source] = &[Source::Goldberg, Source::Steam];
    if list.is_empty() {
        return Vec::new();
    }
    let mut roots: Vec<PathBuf> = crate::elsewhere::folders(
        place.steam,
        place.executable.as_deref(),
        &place.folders,
        place.prefix.as_deref(),
    );
    let sure = roots.len();
    let prefix = place.prefix.iter().filter(|_| whole);
    roots.extend(
        prefix.flat_map(|p| ["drive_c/users", "drive_c/ProgramData"].map(|below| p.join(below))),
    );
    roots.extend(
        place
            .executable
            .as_deref()
            .filter(|_| whole)
            .and_then(|e| hub_discovery::machine::install_root(e, &[]))
            .filter(|d| !hub_discovery::machine::is_shared(d)),
    );
    let number = place.steam.to_string();
    let mut out = Vec::new();
    let mut tried = 0;
    for (at, root) in roots.into_iter().enumerate() {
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
            if [
                "password",
                "secret",
                "token",
                "credential",
                "steam_settings",
                "loginusers",
            ]
            .iter()
            .any(|s| below.contains(s))
            {
                continue;
            }
            // Never infer an unlock from another game's numeric folder.
            if at >= sure
                && !below.split(['/', '\\']).any(|part| part == number)
                && (root.ends_with("users") || root.ends_with("ProgramData"))
            {
                continue;
            }
            let named = at < sure
                || ["achiev", "trophy", "stats", "sovereign"]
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
                // ALI213's is a text, whatever its ending says
                Some(e) if e.eq_ignore_ascii_case("bin") && below.ends_with("achievements.bin") => {
                    &[Source::IniHaveAchieved]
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
pub(crate) fn program(command: &str) -> Option<PathBuf> {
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
        if game
            .executable
            .as_deref()
            .is_some_and(|e| play::in_steam(e) || crate::epic::of(e).is_some())
        {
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
        if executable.as_deref().and_then(crate::epic::of).is_some() {
            continue;
        }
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

/// Goldberg's file also says how far the ones with several steps are.
fn steps_in(file: &Path) -> BTreeMap<String, (f64, f64)> {
    if file.extension().is_none_or(|e| e != "json") {
        return BTreeMap::new();
    }
    let all: BTreeMap<String, Value> = read_json(file).ok().flatten().unwrap_or_default();
    all.into_iter()
        .filter_map(|(name, one)| {
            let need = one.get("max_progress")?.as_f64().filter(|n| *n > 1.)?;
            Some((name, (one.get("progress")?.as_f64()?.min(need), need)))
        })
        .collect()
}

/// Files that call an achievement by Ubisoft's number.
fn is_ubisofts(source: achievement_files::AchievementSource) -> bool {
    use achievement_files::AchievementSource::{UplayCfg, UplayJson, UplaySpool};
    matches!(source, UplayJson | UplayCfg | UplaySpool)
}

/// A game's files, remembered between looks.
#[derive(Default)]
pub struct Watched {
    files: Vec<AchievementFile>,
    looked: Option<Instant>,
    seen: HashMap<PathBuf, i64>,
    /// When it was looked for everywhere, and in the likely folders.
    guessed: Option<Instant>,
    guessed_near: Option<Instant>,
    cache: LocationsCache,
    /// The game's own saves, which may say it too, and the names to look for.
    saves: Option<(Vec<PathBuf>, Vec<String>)>,
    saves_checked: Option<Instant>,
    found_unlock: bool,
    /// It was written down that this game was looked at.
    scanned: bool,
    /// How far the ones with several steps are, when that was just read.
    steps: Option<BTreeMap<String, (f64, f64)>>,
    pack: Option<PackLook>,
}

/// A game's pack while it is looked at.
struct PackLook {
    pack: Option<Pack>,
    since: Instant,
    places: Vec<PathBuf>,
    saves: packs::Saves,
    before: Vec<Event>,
    counted: Option<Instant>,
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
        let found = collect_game_files(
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
        // one found by its content stays
        // (another player's doesn't, once the user chose)
        self.files.retain(|f| {
            f.path.is_file()
                && (!is_ubisofts(f.source) || found.iter().any(|new| new.path == f.path))
        });
        for file in found {
            if !self.files.iter().any(|old| old.path == file.path) {
                self.files.push(file);
            }
        }
        self.looked = Some(Instant::now());
    }

    /// What the game's saves say that changed.
    fn read_saves(&mut self, folder: &Path, place: &Place) -> BTreeMap<String, Unlock> {
        let mut out = BTreeMap::new();
        let first = self.saves.is_none();
        if self.saves_checked.is_none_or(|t| t.elapsed() >= PLACES_AGE) {
            self.saves = None;
            self.saves_checked = Some(Instant::now());
        }
        let (files, list) = self.saves.get_or_insert_with(|| {
            let list: Vec<String> = definitions(folder, place.steam)
                .into_iter()
                .map(|d| d.name)
                .collect();
            let games = crate::session::cached(folder).outcome.games;
            let places: Vec<PathBuf> = games
                .into_iter()
                .filter(|g| {
                    g.steam_id.map_or_else(
                        || normalize(&g.title) == normalize(&place.title),
                        |id| id == place.steam,
                    )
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
                        .map_or_else(String::new, |n| format!("save:{}", n.to_string_lossy())),
                    undone: false,
                });
            }
        }
        out
    }

    /// What the files that changed say, by name.
    /// `known`: the names of the game's own list, for files that only have
    /// Ubisoft's numbers.
    fn read(&mut self, known: impl Fn() -> Vec<String>) -> BTreeMap<String, Unlock> {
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
            let list = if is_ubisofts(file.source) {
                let names = known();
                let count = list.len();
                let named: Vec<_> = list
                    .into_iter()
                    .filter_map(|mut one| {
                        one.name = uplay::steams_name(&one.name, &names)?.to_string();
                        Some(one)
                    })
                    .collect();
                // what has no name yet isn't lost: it is read again until the
                // list is there
                if named.len() == count {
                    self.seen.insert(file.path.clone(), modified);
                }
                named
            } else {
                self.seen.insert(file.path.clone(), modified);
                list
            };
            let steps = steps_in(&file.path);
            if !steps.is_empty() {
                self.steps.get_or_insert_default().extend(steps);
            }
            for unlock in list {
                if unlock.name.trim().is_empty() {
                    continue;
                }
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

const BACKUPS: &str = "trophy-backups";
const BACKUPS_KEPT: usize = 7;

/// This device's part, after a copy of it was put away once a day. One that
/// a full disk or a crash broke comes back from the last copy.
fn open_cabinet(folder: &Path, path: &Path) -> Result<Cabinet> {
    let store = folder.join(BACKUPS);
    let mut copies: Vec<PathBuf> = std::fs::read_dir(&store)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    copies.sort();
    let broken = match read_json::<Cabinet>(path) {
        Ok(None) => return Ok(Cabinet::default()),
        Ok(Some(cabinet)) => {
            let day = chrono::Local::now().format("%Y-%m-%d");
            let copy = store.join(format!("{day}.json"));
            if !copy.is_file() && !cabinet.games.is_empty() {
                std::fs::create_dir_all(&store)
                    .and_then(|()| std::fs::copy(path, &copy))
                    .map_err(|e| e.to_string())?;
                copies.push(copy);
                let old = copies.len().saturating_sub(BACKUPS_KEPT);
                for one in &copies[..old] {
                    let _ = std::fs::remove_file(one);
                }
            }
            return Ok(cabinet);
        }
        Err(error) => error,
    };
    copies
        .iter()
        .rev()
        .find_map(|c| read_json(c).ok().flatten())
        .ok_or(broken)
}

/// Changes this device's part.
fn change<T>(folder: &Path, work: impl FnOnce(&mut Cabinet) -> T) -> Result<T> {
    let (device, base) = own_path(folder)?;
    play::writing(folder, |_| {
        let path = base.join(FILE);
        let mut cabinet = open_cabinet(folder, &path)?;
        cabinet.renew();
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
    /// Only the game's save says it: nothing else will have told the user.
    pub from_save: bool,
    pub trophies: Vec<Definition>,
}

/// What a rehearsal found: which achievement was seen, and how long after its
/// file was written.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rehearsal {
    pub seen: bool,
    /// The same file written once more told nothing new.
    pub once: bool,
    /// One more was seen after the file was replaced by another of its name.
    pub replaced: bool,
    pub ms: u64,
    pub trophy: Definition,
}

/// Goes the whole way an achievement takes from a file to the user, in a
/// folder of its own that is thrown away: a file as `writer` makes it, first
/// empty, then with one reached. The game and its files aren't touched, so
/// this says nothing of whether the game writes.
pub fn rehearse(folder: &Path, title: &str, steam: u64, writer: &str) -> Result<Rehearsal> {
    let list = definitions(folder, steam);
    let one = list
        .iter()
        .find(|d| !d.hidden && !d.name.starts_with("page-"))
        .or_else(|| list.first())
        .cloned()
        .ok_or("no list")?;
    let second = list
        .iter()
        .find(|d| d.name != one.name && !d.name.starts_with("page-"))
        .cloned();
    let root = tempfile::tempdir().map_err(|e| e.to_string())?;
    let (state, prefix) = (root.path().join("state"), root.path().join("pfx"));
    std::fs::create_dir_all(&state).map_err(|e| e.to_string())?;
    let (_, base) = own_path(&state)?;
    write_json(&base.join(DEFINITIONS).join(format!("{steam}.json")), &list)?;
    let folders = Folders::wine(&prefix, "");
    let id = steam.to_string();
    let text = |names: &[&str]| -> String {
        let at = now_ms() / 1000;
        if matches!(writer, "RUNE" | "CODEX") {
            let mut out = String::from("[SteamAchievements]\n");
            for (n, name) in names.iter().enumerate() {
                out += &format!("{n:05}={name}\n");
            }
            out += &format!("Count={}\n", names.len());
            for name in names {
                out += &format!(
                    "\n[{name}]\nAchieved=1\nCurProgress=0\nMaxProgress=0\nUnlockTime={at}\n"
                );
            }
            out
        } else {
            let all: serde_json::Map<String, serde_json::Value> = [Some(&one), second.as_ref()]
                .into_iter()
                .flatten()
                .map(|d| {
                    let earned = names.contains(&d.name.as_str());
                    let time = if earned { at } else { 0 };
                    let row = serde_json::json!({ "earned": earned, "earned_time": time });
                    (d.name.clone(), row)
                })
                .collect();
            serde_json::Value::Object(all).to_string()
        }
    };
    let file = match writer {
        "RUNE" | "CODEX" => folders
            .public_documents
            .join("Steam")
            .join(writer)
            .join(&id)
            .join("achievements.ini"),
        _ => folders
            .app_data
            .join("GSE Saves")
            .join(&id)
            .join("achievements.json"),
    };
    let put = |text: &str| -> Result<()> {
        std::fs::create_dir_all(file.parent().unwrap_or(&prefix)).map_err(|e| e.to_string())?;
        std::fs::write(&file, text).map_err(|e| e.to_string())
    };
    put(&text(&[]))?;
    let place = Place {
        title: title.into(),
        steam,
        executable: None,
        folders,
        prefix: Some(prefix.clone()),
    };
    let mut watched = Watched::default();
    if check(&state, &place, &mut watched)?.is_some() {
        return Err("an empty file was taken for one that was reached".into());
    }
    // as a game would, a moment later
    std::thread::sleep(Duration::from_millis(60));
    put(&text(&[&one.name]))?;
    let begun = Instant::now();
    let mut wait_for = |name: &str, most: Duration| -> Result<(bool, usize)> {
        let from = Instant::now();
        let mut told = 0;
        while from.elapsed() < most {
            if let Some(news) = check(&state, &place, &mut watched)? {
                told += news.trophies.len();
                if !news.earlier && news.trophies.iter().any(|t| t.name == name) {
                    return Ok((true, told));
                }
            }
            std::thread::sleep(Duration::from_millis(60));
        }
        Ok((false, told))
    };
    let (seen, _) = wait_for(&one.name, Duration::from_secs(4))?;
    let ms = begun.elapsed().as_millis() as u64;
    std::thread::sleep(Duration::from_millis(60));
    put(&text(&[&one.name]))?;
    let (_, again) = wait_for("", Duration::from_millis(300))?;
    let mut replaced = false;
    if let Some(second) = &second {
        // as an editor or a game does it: a new file takes the old one's name
        let new = file.with_extension("new");
        std::fs::write(&new, text(&[&one.name, &second.name])).map_err(|e| e.to_string())?;
        std::fs::rename(&new, &file).map_err(|e| e.to_string())?;
        let (found, told) = wait_for(&second.name, Duration::from_secs(4))?;
        replaced = found && told == 1;
    }
    Ok(Rehearsal {
        seen,
        once: seen && again == 0,
        replaced: replaced || second.is_none(),
        ms,
        trophy: one.clone(),
    })
}

/// The player's files the user chose, where several players have one.
fn use_chosen(folder: &Path) {
    let files: Vec<PathBuf> = std::fs::read(folder.join("achievement-sources.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    uplay::choose(files);
}

/// Looks at one game. What wasn't known on this device is written down and
/// returned.
pub fn check(folder: &Path, place: &Place, watched: &mut Watched) -> Result<Option<News>> {
    use_chosen(folder);
    watched.find(place);
    // the first achievement makes the file: it may come while playing
    let due = |at: Option<Instant>, age| at.is_none_or(|t| t.elapsed() > age);
    if (watched.files.is_empty() || !watched.found_unlock)
        && due(watched.guessed_near, NO_PLACES_AGE)
    {
        watched.guessed_near = Some(Instant::now());
        let mut list = definitions(folder, place.steam);
        if list.is_empty() && !watched.scanned {
            keep_local_definitions(folder, place)?;
            list = definitions(folder, place.steam);
        }
        let whole = due(watched.guessed, EVERYWHERE_AGE);
        if !list.is_empty() && whole {
            watched.guessed = Some(Instant::now());
        }
        for candidate in guess_files(place, &list, whole) {
            if !watched.files.iter().any(|f| f.path == candidate.path) {
                watched.files.push(candidate);
            }
        }
    }
    let mut found = watched.read(|| {
        let list = definitions(folder, place.steam);
        list.into_iter().map(|d| d.name).collect()
    });
    watched.found_unlock |= !found.is_empty();
    // the first look into the saves tells of the past
    let initial_saves = watched.saves.is_none();
    let direct: std::collections::BTreeSet<_> = found.keys().cloned().collect();
    let from_save = found.is_empty();
    for (name, unlock) in watched.read_saves(folder, place) {
        found.entry(name).or_insert(unlock);
    }
    // looked at every second while the game runs: most times there is nothing
    if found.is_empty() && watched.scanned && watched.steps.is_none() {
        return Ok(None);
    }
    let steps = watched.steps.take().unwrap_or_default();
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
    let further = steps
        .iter()
        .any(|(n, f)| before.is_none_or(|g| g.far.get(n) != Some(f)));
    if new.is_empty() && !first && !further {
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
        game.far.extend(steps);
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
    // An old save can arrive alongside an unchanged emulator record.
    let earlier = first || (initial_saves && names.iter().all(|id| !direct.contains(id)));
    if !earlier {
        for trophy in &trophies {
            note(folder, &place.title, Some(place.steam), trophy);
        }
    }
    Ok(Some(News {
        game: place.title.clone(),
        steam: place.steam,
        earlier,
        from_save,
        trophies,
    }))
}

/// A pack may have come meanwhile, and a save place been found.
const PACK_AGE: Duration = Duration::from_secs(60);
const COUNT_EVERY: Duration = Duration::from_secs(30);

fn save_places(folder: &Path, title: &str, steam: Option<u64>) -> Vec<PathBuf> {
    crate::session::cached(folder)
        .outcome
        .games
        .into_iter()
        .filter(|g| {
            steam.is_some() && g.steam_id == steam || normalize(&g.title) == normalize(title)
        })
        .flat_map(|g| g.places)
        .collect()
}

/// Where a game is installed, and the user's folder it knows: the one in its
/// prefix, or the real one.
fn homes(
    folder: &Path,
    title: &str,
    steam: Option<u64>,
    saves: &[PathBuf],
) -> (Option<PathBuf>, Option<PathBuf>) {
    let library: Vec<LibraryGame> = read_json(&folder.join("library.json"))
        .ok()
        .flatten()
        .unwrap_or_default();
    let install = library
        .iter()
        .find(|g| {
            steam.is_some() && play::steam_of(g) == steam || normalize(&g.title) == normalize(title)
        })
        .and_then(|g| hub_discovery::machine::install_root(g.executable.as_deref()?, &[]))
        .filter(|d| !hub_discovery::machine::is_shared(d));
    let user = saves
        .iter()
        .find_map(|save| {
            save.ancestors()
                .find(|a| {
                    a.parent()
                        .and_then(Path::file_name)
                        .is_some_and(|n| n.eq_ignore_ascii_case("users"))
                })
                .map(Path::to_path_buf)
        })
        .or_else(|| dirs::home_dir().filter(|_| cfg!(windows)));
    (install, user)
}

/// The user's achievements of every game, for other programs or safekeeping.
pub fn export(folder: &Path, to: &Path) -> Result<PathBuf> {
    let day = chrono::Local::now().format("%Y-%m-%d");
    let file = to.join(format!("gamehub-achievements-{day}.json"));
    let whole = serde_json::json!({
        "format": 1,
        "atMs": now_ms(),
        "games": all(folder),
    });
    write_json(&file, &whole)?;
    Ok(file)
}

/// Looks whether a game's pack has something new. `now`: the session that
/// runs, which the history doesn't have yet.
pub fn check_pack(
    folder: &Path,
    title: &str,
    steam: Option<u64>,
    now: Option<&Event>,
    watched: &mut Watched,
) -> Result<Option<News>> {
    if watched
        .pack
        .as_ref()
        .is_none_or(|l| l.since.elapsed() > PACK_AGE)
    {
        let pack = packs::of(folder, title, steam);
        let old = watched.pack.take();
        let same = old.as_ref().is_some_and(|o| o.pack == pack);
        let old = old.filter(|_| same);
        let before = if pack.is_none() {
            Vec::new()
        } else {
            play::history(folder)
                .into_iter()
                .map(|e| e.event)
                .filter(|e| {
                    now.is_none_or(|n| n.id != e.id)
                        && (steam.is_some() && e.steam == steam
                            || normalize(&e.title) == normalize(title))
                })
                .collect()
        };
        let (saves, counted) = old.map_or_else(Default::default, |o| (o.saves, o.counted));
        watched.pack = Some(PackLook {
            places: match &pack {
                None => Vec::new(),
                Some(pack) => {
                    let mut all = save_places(folder, title, steam);
                    if !pack.places.is_empty() {
                        let (install, user) = homes(folder, title, steam, &all);
                        packs::more_places(pack, install.as_deref(), user.as_deref(), &mut all);
                    }
                    all
                }
            },
            pack,
            since: Instant::now(),
            saves,
            before,
            counted,
        });
    }
    let Some(look) = watched.pack.as_mut() else {
        return Ok(None);
    };
    let Some(pack) = &look.pack else {
        return Ok(None);
    };
    let changed = look.saves.look(pack, &look.places);
    if !changed && look.counted.is_some_and(|t| t.elapsed() < COUNT_EVERY) {
        return Ok(None);
    }
    look.counted = Some(Instant::now());
    let id = key(title, steam);
    let (_, base) = own_path(folder)?;
    let mut known: Cabinet = read_json(&base.join(FILE))?.unwrap_or_default();
    let own = known.games.remove(&id).unwrap_or_default();
    let reached = |name: &str| own.unlocked.get(name).is_some_and(|u| !u.undone);
    let events: Vec<&Event> = look.before.iter().chain(now).collect();
    let far = packs::far(pack, &look.saves, packs::Counted::of(&events), &reached);
    // the first look tells of the past, also after new goals came
    let seen = |name: &str| own.far.contains_key(name) || reached(name);
    let found_ms = now_ms();
    let mut new = BTreeMap::new();
    let mut past = BTreeMap::new();
    for (name, (one, at)) in &far {
        let old = own.unlocked.get(name);
        if !one.done || old.is_some_and(|u| u.how == How::Detected) {
            continue;
        }
        let earlier = !seen(name);
        let unlock = Unlock {
            // an older save doesn't say when
            at_ms: match (earlier, *at) {
                (true, _) => 0,
                (false, 0) => found_ms,
                (false, at) => at,
            },
            found_ms,
            how: How::Detected,
            proof: if one.proof.is_empty() {
                "giờ chơi".into()
            } else {
                one.proof.clone()
            },
            undone: false,
        };
        if earlier { &mut past } else { &mut new }.insert(name.clone(), unlock);
    }
    let ways: BTreeMap<String, (f64, f64)> = far
        .iter()
        .map(|(name, (one, _))| (name.clone(), (one.have.min(one.need), one.need)))
        .collect();
    if new.is_empty() && past.is_empty() && ways.iter().all(|(n, f)| own.far.get(n) == Some(f)) {
        return Ok(None);
    }
    let earlier = new.is_empty();
    let told: Vec<String> = if earlier { &past } else { &new }.keys().cloned().collect();
    let elsewhere = reached_of(folder, &id);
    change(folder, |cabinet| {
        let game = cabinet.games.entry(id).or_default();
        if game.title.is_empty() {
            game.title = title.into();
        }
        game.steam = game.steam.or(steam);
        game.unlocked.extend(new);
        game.unlocked.extend(past);
        game.far.extend(ways);
    })?;
    let mut list: Vec<Definition> = pack.goals.iter().map(|g| g.definition.clone()).collect();
    if let Some(steam) = steam {
        // one of the game's own list has its picture there
        let official = definitions(folder, steam);
        for one in &mut list {
            if let Some(own) = official.iter().find(|o| o.name == one.name) {
                *one = own.clone();
            }
        }
    }
    let trophies: Vec<Definition> = told
        .iter()
        .filter(|name| !elsewhere.contains(&name.to_lowercase()))
        .map(|name| describe(name, &list))
        .collect();
    if trophies.is_empty() {
        return Ok(None);
    }
    if !earlier {
        for trophy in &trophies {
            note(folder, title, steam, trophy);
        }
    }
    Ok(Some(News {
        game: title.into(),
        steam: steam.unwrap_or(0),
        earlier,
        from_save: true,
        trophies,
    }))
}

/// Keeps what an older version of the save proves. `saved_ms`: when that
/// version was made; what it proves was reached then or before.
pub(crate) fn take_past(
    folder: &Path,
    title: &str,
    steam: Option<u64>,
    pack: &Pack,
    proved: &[(String, String)],
    saved_ms: u64,
) -> Result<Option<News>> {
    let id = key(title, steam);
    let there = reached_of(folder, &id);
    let new: Vec<&(String, String)> = proved
        .iter()
        .filter(|(name, _)| !there.contains(&name.to_lowercase()))
        .collect();
    if new.is_empty() {
        return Ok(None);
    }
    let day = chrono::DateTime::from_timestamp_millis(saved_ms as i64)
        .map(|t| t.format("%d/%m/%Y").to_string())
        .unwrap_or_default();
    change(folder, |cabinet| {
        let game = cabinet.games.entry(id).or_default();
        if game.title.is_empty() {
            game.title = title.into();
        }
        game.steam = game.steam.or(steam);
        for (name, proof) in &new {
            let unlock = Unlock {
                at_ms: 0,
                found_ms: now_ms(),
                how: How::Detected,
                proof: format!("{proof}, bản save {day}"),
                undone: false,
            };
            game.unlocked.entry(name.clone()).or_insert(unlock);
        }
    })?;
    let mut list: Vec<Definition> = pack.goals.iter().map(|g| g.definition.clone()).collect();
    if let Some(steam) = steam {
        list.splice(0..0, definitions(folder, steam));
    }
    Ok(Some(News {
        game: title.into(),
        steam: steam.unwrap_or(0),
        earlier: true,
        from_save: true,
        trophies: new.iter().map(|(name, _)| describe(name, &list)).collect(),
    }))
}

/// What any device has of a game, in small letters.
fn reached_of(folder: &Path, id: &str) -> Vec<String> {
    all(folder)
        .into_iter()
        .find(|g| g.key == id)
        .map(|g| {
            g.trophies
                .into_iter()
                .filter(|t| t.unlock.is_some())
                .map(|t| t.definition.name.to_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

/// Every game that has a pack, whether it runs or not.
pub fn scan_packs(folder: &Path) -> Vec<News> {
    let games: Vec<(String, Option<u64>)> = {
        let numbers = numbers(folder);
        let mut all: BTreeMap<String, (String, Option<u64>)> = BTreeMap::new();
        let saves = crate::session::cached(folder).outcome;
        let mut add = |title: &str, steam: Option<u64>| {
            let name = normalize(title);
            let steam = steam.or_else(|| numbers.get(&name).copied());
            let one = all.entry(name).or_insert_with(|| (title.into(), steam));
            one.1 = one.1.or(steam);
        };
        saves.games.iter().for_each(|g| add(&g.title, g.steam_id));
        saves
            .without_saves
            .iter()
            .for_each(|g| add(&g.title, g.steam_id));
        for entry in play::history(folder) {
            add(&entry.event.title, entry.event.steam);
        }
        all.into_values().collect()
    };
    let packs = packs::all(folder);
    games
        .iter()
        .filter(|(title, steam)| packs.iter().any(|p| p.is_for(title, *steam)))
        .filter_map(|(title, steam)| {
            check_pack(folder, title, *steam, None, &mut Watched::default())
                .ok()
                .flatten()
        })
        .collect()
}

/// Keeps what others keep on this device (see [`crate::outside`]). News only
/// of games that were here before, and not of Steam's: Steam tells itself.
pub fn take_in(folder: &Path, list: &[Outside]) -> Result<Vec<News>> {
    let (_, base) = own_path(folder)?;
    let known: Cabinet = read_json(&base.join(FILE))?.unwrap_or_default();
    let mut out = Vec::new();
    for one in list {
        let id = key(&one.title, one.steam);
        let before = known.games.get(&id);
        if one.steam.is_some() && one.reached.is_empty() && before.is_none() {
            // Steam knows thousands that were never played
            continue;
        }
        let new: Vec<_> = one
            .reached
            .iter()
            .filter(|(name, _)| {
                let old = before.and_then(|g| g.unlocked.get(name));
                old.is_none_or(|u| u.how == How::Manual)
            })
            .collect();
        if let Some(steam) = one.steam
            && definitions(folder, steam).is_empty()
        {
            play::writing(folder, |_| {
                let path = base.join(DEFINITIONS).join(format!("{steam}.json"));
                write_json(&path, &one.list)
            })?;
        }
        let keeps_list = one.steam.is_none();
        let same = before.is_some_and(|b| {
            b.source == one.source && (!keeps_list || b.list == one.list) && new.is_empty()
        });
        if same {
            continue;
        }
        // the time of a save says nothing of what was reached long before
        let undated = one.source == crate::epic::SOURCE && before.is_none();
        let elsewhere = reached_of(folder, &id);
        let trophies: Vec<Definition> = new
            .iter()
            .filter(|(name, _)| !elsewhere.contains(&name.to_lowercase()))
            .map(|(name, _)| describe(name, &one.list))
            .collect();
        change(folder, |cabinet| {
            let game = cabinet.games.entry(id).or_default();
            if game.title.is_empty() {
                game.title.clone_from(&one.title);
            }
            game.steam = one.steam;
            game.source = one.source.into();
            if keeps_list {
                game.list.clone_from(&one.list);
            }
            if one.source == crate::epic::SOURCE && !one.list.is_empty() {
                // written down before the list came, by its number
                let old = std::mem::take(&mut game.unlocked);
                game.unlocked = old
                    .into_iter()
                    .map(|(name, unlock)| (crate::epic::name_in(&one.list, name), unlock))
                    .collect();
            }
            for (name, at) in new {
                if game
                    .unlocked
                    .get(name)
                    .is_some_and(|u| u.how == How::Detected)
                {
                    continue;
                }
                game.unlocked.insert(
                    name.clone(),
                    Unlock {
                        at_ms: if undated { 0 } else { *at },
                        found_ms: now_ms(),
                        how: How::Detected,
                        proof: one.source.into(),
                        undone: false,
                    },
                );
            }
        })?;
        if keeps_list && !trophies.is_empty() {
            let earlier = before.is_none();
            if !earlier {
                for trophy in &trophies {
                    note(folder, &one.title, None, trophy);
                }
            }
            out.push(News {
                game: one.title.clone(),
                steam: 0,
                earlier,
                from_save: true,
                trophies,
            });
        }
    }
    Ok(out)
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

/// The user's own Steam accounts. What came from others goes first, once,
/// and all of it when the user chose others.
fn own_accounts(folder: &Path, roots: &[PathBuf]) -> Result<Vec<u64>> {
    let (mine, new) = accounts::mine(folder, roots)?;
    let (_, base) = own_path(folder)?;
    let old = read_json::<Cabinet>(&base.join(FILE))
        .ok()
        .flatten()
        .is_some_and(|c| c.format < FORMAT);
    if new || old {
        change(folder, |cabinet| {
            if new {
                cabinet.forget_steam();
            }
        })?;
    }
    Ok(mine)
}

/// Looks at every game.
pub fn scan(folder: &Path, machine: Option<&Machine>) -> Result<Vec<News>> {
    let mut out = Vec::new();
    let mine = own_accounts(folder, machine.map_or(&[], |m| &m.steam_roots))?;
    for place in places(folder, machine) {
        out.extend(check(folder, &place, &mut Watched::default())?);
    }
    if let Some(machine) = machine {
        scan_steam(folder, machine, &mine)?;
        let mut outside = crate::outside::all(&machine.steam_roots, machine.home.as_deref());
        if let Some(home) = &machine.home {
            outside.extend(crate::outside::playnite(home));
        }
        outside.extend(crate::epic::read(
            folder,
            &machine.steam_roots,
            machine.home.as_deref(),
        ));
        outside.retain(|o| o.account.is_none_or(|a| mine.contains(&a)));
        out.extend(take_in(folder, &outside)?);
    }
    out.extend(scan_packs(folder));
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

// ---- Steam's own games

/// What Steam says of one of its own games.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FromSteam {
    pub title: String,
    pub steam: u64,
    /// Names and when they were reached, in milliseconds.
    pub reached: Vec<(String, u64)>,
}

/// Steam unlocks these itself and shows it; here they are only kept with the
/// rest. How many weren't known.
pub fn from_steam(folder: &Path, games: &[FromSteam]) -> Result<usize> {
    let (_, base) = own_path(folder)?;
    let known: Cabinet = read_json(&base.join(FILE))?.unwrap_or_default();
    let mut count = 0;
    for game in games.iter().filter(|g| g.steam > 0 && !g.title.is_empty()) {
        let id = key(&game.title, Some(game.steam));
        let before = known.games.get(&id);
        let new: Vec<_> = game
            .reached
            .iter()
            .filter(|(name, _)| {
                let old = before.and_then(|g| g.unlocked.get(name));
                !name.is_empty() && old.is_none_or(|u| u.how == How::Manual)
            })
            .collect();
        if new.is_empty() && before.is_some() {
            continue;
        }
        if definitions(folder, game.steam).is_empty() {
            let _ = fetch_definitions(folder, game.steam);
        }
        // a game without achievements needs no page
        if new.is_empty() && definitions(folder, game.steam).is_empty() {
            continue;
        }
        count += new.len();
        change(folder, |cabinet| {
            let own = cabinet.games.entry(id.clone()).or_default();
            own.title.clone_from(&game.title);
            own.steam = Some(game.steam);
            for (name, at) in new {
                own.unlocked.insert(
                    name.clone(),
                    Unlock {
                        at_ms: *at,
                        found_ms: now_ms(),
                        how: How::Detected,
                        proof: "Steam".into(),
                        undone: false,
                    },
                );
            }
        })?;
    }
    Ok(count)
}

/// The same from the running Steam: of whoever is signed in.
pub fn from_client(folder: &Path, roots: &[PathBuf], games: Vec<FromSteam>) -> Result<usize> {
    let mine = own_accounts(folder, roots)?;
    if !accounts::current(roots).is_some_and(|a| mine.contains(&a)) {
        return Ok(0);
    }
    from_steam(folder, &games)
}

/// The same from the files Steam keeps on this device: for the app on
/// Windows, which can't ask Steam. They may lack some.
fn scan_steam(folder: &Path, machine: &Machine, mine: &[u64]) -> Result<usize> {
    let mut games: BTreeMap<u64, FromSteam> = BTreeMap::new();
    for root in &machine.steam_roots {
        for user in std::fs::read_dir(root.join("userdata"))
            .into_iter()
            .flatten()
            .flatten()
        {
            let account = user.file_name().to_string_lossy().parse::<u64>().ok();
            if !account.is_some_and(|a| mine.contains(&a)) {
                continue;
            }
            let cache = user.path().join("config/librarycache");
            for file in std::fs::read_dir(cache).into_iter().flatten().flatten() {
                let path = file.path();
                let id = path.file_stem().and_then(|s| s.to_str());
                let Some(steam) = id.and_then(|s| s.parse::<u64>().ok()) else {
                    continue;
                };
                let install = machine
                    .installs
                    .iter()
                    .find(|i| i.store == Store::Steam && i.id == Some(steam.to_string()));
                let Some(install) = install else { continue };
                let source = achievement_files::AchievementSource::Steam;
                let list = achievement_files::parse_checked(&path, source).unwrap_or_default();
                let game = games.entry(steam).or_insert_with(|| FromSteam {
                    title: install.title.clone(),
                    steam,
                    reached: Vec::new(),
                });
                game.reached.extend(
                    list.into_iter()
                        .map(|u| (u.name, u64::try_from(u.unlock_time).unwrap_or(0))),
                );
            }
        }
    }
    games.retain(|_, g| !g.reached.is_empty());
    from_steam(folder, &games.into_values().collect::<Vec<_>>())
}

/// The files a game's achievements are read from.
pub(crate) fn records(folder: &Path, place: &Place) -> Vec<AchievementFile> {
    let mut watched = Watched::default();
    use_chosen(folder);
    watched.find(place);
    watched.files.retain(|f| {
        f.path.is_file()
            && !f
                .path
                .components()
                .any(|c| c.as_os_str().eq_ignore_ascii_case("steam_settings"))
    });
    if watched.files.is_empty() {
        return guess_files(place, &definitions(folder, place.steam), true);
    }
    watched.files
}

/// Whether an achievement of the game was read on this device, or the file
/// for them is there.
pub(crate) fn was_read(folder: &Path, place: &Place) -> bool {
    let id = key(&place.title, Some(place.steam));
    let read = own_path(folder)
        .and_then(|(_, base)| read_json::<Cabinet>(&base.join(FILE)))
        .ok()
        .flatten()
        .and_then(|mut c| c.games.remove(&id))
        .is_some_and(|g| {
            g.unlocked
                .values()
                .any(|u| u.how == How::Detected && u.proof != STEAM)
        });
    if read {
        return true;
    }
    // the list that comes with the game says nothing was reached
    !records(folder, place).is_empty()
}

/// Steam was asked and has none for the game.
pub(crate) fn has_none(folder: &Path, steam: u64) -> bool {
    let none: BTreeMap<u64, u64> = read_json(&folder.join(NONE))
        .ok()
        .flatten()
        .unwrap_or_default();
    none.contains_key(&steam) && definitions(folder, steam).is_empty()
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
        ..Definition::default()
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
pub(crate) const STEAM_PICTURES: &str =
    "https://cdn.cloudflare.steamstatic.com/steamcommunity/public/images/apps";
const DEFINITIONS_AGE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// A game without achievements is asked about again after this.
const NONE_AGE_MS: u64 = 3 * 24 * 60 * 60 * 1000;
const NONE: &str = "no-achievements.json";

/// A public page, through rclone: it is there on every device anyway.
pub(crate) fn get(folder: &Path, address: &str) -> Result<Vec<u8>> {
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
                percent: number(one.get("player_percent_unlocked")),
                ..Definition::default()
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
                percent: Some(*share),
                ..Definition::default()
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
    let _ = learn_names(folder, &games.keys().copied().collect::<Vec<_>>());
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

/// The names of games as the store has them, many at once.
fn learn_names(folder: &Path, steam: &[u64]) -> Result<()> {
    let path = folder.join(NAMES);
    let mut known: BTreeMap<u64, String> = read_json(&path).ok().flatten().unwrap_or_default();
    let wanted: Vec<u64> = steam
        .iter()
        .copied()
        .filter(|s| !known.contains_key(s))
        .collect();
    for some in wanted.chunks(50) {
        let ask = serde_json::json!({
            "ids": some.iter().map(|s| serde_json::json!({"appid": s})).collect::<Vec<_>>(),
            "context": {"language": "english", "country_code": "US"},
        });
        let ask: String = ask
            .to_string()
            .bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect();
        let answer = get(
            folder,
            &format!("{STEAM_API}/IStoreBrowseService/GetItems/v1/?input_json={ask}"),
        )?;
        known.extend(names_in(&answer));
        write_json(&path, &known)?;
    }
    Ok(())
}

fn names_in(answer: &[u8]) -> Vec<(u64, String)> {
    let whole: Value = serde_json::from_slice(answer).unwrap_or_default();
    whole
        .pointer("/response/store_items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let name = i.get("name")?.as_str().filter(|n| !n.is_empty())?;
            Some((i.get("appid")?.as_u64()?, name.to_string()))
        })
        .collect()
}

pub(crate) fn definitions(folder: &Path, steam: u64) -> Vec<Definition> {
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
    /// Game Hub's own, not of the game's list.
    pub hub: bool,
    /// How far it is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub have: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub need: Option<f64>,
    pub way: Way,
    /// How sure it is; nothing while it isn't unlocked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trust: Option<Trust>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Trust {
    /// Who keeps the game's list says so: Steam, its stand-in, a console.
    Verified,
    /// A rule of Game Hub saw it happen in the save or the hours.
    Detected,
    /// The save says so, from before it was watched: nobody knows when.
    Reconstructed,
    /// The user says so.
    Manual,
}

/// How one is unlocked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Way {
    /// Whoever keeps the list says it.
    #[default]
    Keeper,
    Save,
    Hours,
    /// Nothing says it: the user can.
    Hand,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameTrophies {
    pub key: String,
    pub title: String,
    pub steam: Option<u64>,
    /// Of the game's own list; of Game Hub's where it has none. The two are
    /// never counted together.
    pub unlocked: usize,
    pub total: usize,
    pub points: i64,
    /// The whole list is known, not only what was reached.
    pub complete: bool,
    /// Who says so: `Steam`, `RPCS3`, …; empty: files of the game.
    pub source: String,
    /// What the user can do so that more is read.
    pub ways: Vec<packs::Way>,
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
    let cabinets: Vec<Cabinet> = play::device_folders(folder)
        .iter()
        .filter_map(|path| read_json::<Cabinet>(&path.join(FILE)).ok().flatten())
        .map(|mut cabinet| {
            // a device with an older version still sends what isn't the user's
            cabinet.renew();
            cabinet
        })
        .collect();
    // one that a device knows by name only is the one with Steam's number
    let mut known = numbers(folder);
    for game in cabinets.iter().flat_map(|c| c.games.values()) {
        if let Some(steam) = game.steam {
            known.entry(normalize(&game.title)).or_insert(steam);
        }
    }
    for cabinet in cabinets {
        for (id, file) in cabinet.games {
            // a console's version of a game has a list of its own
            let steam = file.steam.or_else(|| {
                known
                    .get(&normalize(&file.title))
                    .copied()
                    .filter(|_| file.list.is_empty())
            });
            let id = steam.map_or(id, |s| format!("s-{s}"));
            let file = GameFile { steam, ..file };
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
            if merged.file.source.is_empty() || !file.source.is_empty() {
                merged.file.source = file.source;
            }
            if file.list.len() > merged.file.list.len() {
                merged.file.list = file.list;
            }
            for (name, far) in file.far {
                let old = merged.file.far.entry(name).or_insert(far);
                if far.0 > old.0 {
                    *old = far;
                }
            }
            for trophy in file.own {
                if !merged.file.own.iter().any(|t| t.name == trophy.name) {
                    merged.file.own.push(trophy);
                }
            }
        }
    }
    let packs = packs::all(folder);
    let names: BTreeMap<u64, String> = read_json(&folder.join(NAMES))
        .ok()
        .flatten()
        .unwrap_or_default();
    let mut out: Vec<GameTrophies> = games
        .into_iter()
        .map(|(key, Merged { mut file, by })| {
            // only what was played counts, not what was said
            file.unlocked
                .retain(|_, u| !u.undone && u.how != How::Manual);
            if file.source == STEAM
                && let Some(name) = file.steam.and_then(|s| names.get(&s))
            {
                file.title.clone_from(name);
            }
            let mut list = file.steam.map_or_else(Vec::new, |s| definitions(folder, s));
            if list.is_empty() {
                list = std::mem::take(&mut file.list);
            }
            let complete = !list.is_empty();
            let pack = packs.iter().find(|p| p.is_for(&file.title, file.steam));
            let far = std::mem::take(&mut file.far);
            let mut trophies: Vec<Trophy> = Vec::new();
            let take =
                |definition: Definition, own: bool, unlocked: &mut BTreeMap<String, Unlock>| {
                    let name = unlocked
                        .keys()
                        .find(|k: &&String| k.eq_ignore_ascii_case(&definition.name))
                        .cloned();
                    let goal = pack.and_then(|p| {
                        p.goals
                            .iter()
                            .find(|g| g.definition.name == definition.name)
                    });
                    let rule = goal.and_then(|g| g.rule.as_ref());
                    let far = far.get(&definition.name);
                    let unlock = name.as_ref().and_then(|n| unlocked.remove(n));
                    let saved = unlock
                        .as_ref()
                        .is_some_and(|u| u.proof.starts_with("save:"));
                    Trophy {
                        trust: unlock.as_ref().map(|u| match (u.how, rule) {
                            (How::Manual, _) => Trust::Manual,
                            _ if saved && u.at_ms == 0 => Trust::Reconstructed,
                            _ if saved => Trust::Detected,
                            (_, Some(_)) if u.at_ms == 0 => Trust::Reconstructed,
                            (_, Some(_)) => Trust::Detected,
                            _ => Trust::Verified,
                        }),
                        hub: false,
                        have: far.map(|f| f.0),
                        need: far.map(|f| f.1),
                        way: match (rule, goal) {
                            _ if saved => Way::Save,
                            (Some(rule), _) if rule.is_of_saves() => Way::Save,
                            (Some(_), _) => Way::Hours,
                            (None, Some(_)) => Way::Hand,
                            _ => Way::Keeper,
                        },
                        device: name
                            .as_ref()
                            .and_then(|n| by.get(n).cloned())
                            .unwrap_or_default(),
                        unlock,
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
            // Game Hub's own; one with the title of the game's is that one
            for goal in pack.map(|p| p.goals.as_slice()).unwrap_or_default() {
                let same = |t: &Trophy| {
                    t.definition.name == goal.definition.name
                        || normalize(&t.definition.title) == normalize(&goal.definition.title)
                };
                if trophies.iter().any(same) {
                    file.unlocked.remove(&goal.definition.name);
                    continue;
                }
                let mut one = take(goal.definition.clone(), false, &mut file.unlocked);
                one.hub = true;
                trophies.push(one);
            }
            // reached, but on no list; an own one that was removed is gone
            let rest: Vec<String> = file
                .unlocked
                .keys()
                // so is Game Hub's whose pack isn't here now
                .filter(|n| !n.starts_with("own-") && !n.starts_with("gh-"))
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
            let has_own = trophies.iter().any(|t| !t.hub);
            let counted = trophies.iter().filter(|t| t.hub != has_own);
            let reached = counted.clone().filter(|t| t.unlock.is_some());
            GameTrophies {
                key,
                title: file.title,
                steam: file.steam,
                unlocked: reached.clone().count(),
                total: counted.count(),
                points: reached.filter_map(|t| t.definition.points).sum(),
                complete: complete || !has_own,
                source: file.source,
                ways: pack.map(|p| p.ways.clone()).unwrap_or_default(),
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

    #[test]
    fn only_the_users_own_steam_account_counts() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, root) = (dir.path().join("sync"), dir.path().join("steam"));
        for sub in ["config", "appcache/stats"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        std::fs::create_dir_all(&folder).unwrap();
        let users = "\"users\" { \"76561197960265738\" { \"MostRecent\" \"0\" } \"76561197960265739\" { \"MostRecent\" \"1\" } }";
        std::fs::write(root.join("config/loginusers.vdf"), users).unwrap();
        let text = |kind: u8, name: &str| [&[kind], name.as_bytes(), &[0]].concat();
        let said = |name: &str, value: &str| [text(1, name), value.into(), vec![0]].concat();
        let count = |name: &str, n: i32| [text(2, name), n.to_le_bytes().to_vec()].concat();
        let under =
            |name: &str, parts: Vec<Vec<u8>>| [text(0, name), parts.concat(), vec![8]].concat();
        let bit = |at: &str, name: &str| {
            let title = under("name", vec![said("english", name)]);
            under(at, vec![said("name", name), under("display", vec![title])])
        };
        let bits = under("bits", vec![bit("0", "A"), bit("1", "B"), bit("2", "C")]);
        let stats = under("stats", vec![under("1", vec![bits])]);
        let schema = under("9", vec![said("gamename", "Quest"), stats]);
        let stats = root.join("appcache/stats");
        std::fs::write(stats.join("UserGameStatsSchema_9.bin"), schema).unwrap();
        // the other account has all three, two of them long ago
        for (account, data) in [(10, 7), (11, 1)] {
            let times = under(
                "AchievementTimes",
                vec![
                    count("0", 1000),
                    count("1", 1000),
                    count("2", 1_700_000_000),
                ],
            );
            let own = under("cache", vec![under("1", vec![count("data", data), times])]);
            std::fs::write(stats.join(format!("UserGameStats_{account}_9.bin")), own).unwrap();
        }
        // what the last version wrote down
        let game = |names: &[&str]| GameFile {
            title: "Quest".into(),
            steam: Some(9),
            source: STEAM.into(),
            unlocked: names
                .iter()
                .map(|n| {
                    let unlock = Unlock {
                        proof: STEAM.into(),
                        ..Unlock::default()
                    };
                    (n.to_string(), unlock)
                })
                .collect(),
            ..GameFile::default()
        };
        let (_, base) = own_path(&folder).unwrap();
        std::fs::create_dir_all(&base).unwrap();
        let old = Cabinet {
            format: 1,
            games: [("s-9".into(), game(&["A", "B", "C"]))].into(),
            ..Cabinet::default()
        };
        write_json(&base.join(FILE), &old).unwrap();
        let machine = Machine {
            steam_roots: vec![root],
            installs: Vec::new(),
            environments: Vec::new(),
            shortcuts: Vec::new(),
            home: None,
        };
        let names = || -> Vec<String> {
            let mut out: Vec<String> = all(&folder)
                .into_iter()
                .flat_map(|g| g.trophies)
                .filter(|t| t.unlock.is_some())
                .map(|t| t.definition.name)
                .collect();
            out.sort();
            out
        };
        assert!(names().is_empty());
        scan(&folder, Some(&machine)).unwrap();
        assert_eq!(names(), ["A"]);
        // An overlapping session cannot prove ownership of another account.
        play::note(
            &folder,
            Event {
                title: "Quest".into(),
                steam: Some(9),
                started_ms: 1_699_999_000_000,
                ended_ms: 1_700_000_100_000,
                ..Event::now()
            },
        )
        .unwrap();
        scan(&folder, Some(&machine)).unwrap();
        assert_eq!(names(), ["A"]);
        accounts::choose(&folder, vec![10]).unwrap();
        scan(&folder, Some(&machine)).unwrap();
        assert_eq!(names(), ["A", "B", "C"]);
        accounts::choose(&folder, Vec::new()).unwrap();
        scan(&folder, Some(&machine)).unwrap();
        assert!(names().is_empty());
        // the running Steam, signed in as somebody else
        accounts::choose(&folder, vec![10]).unwrap();
        let live = FromSteam {
            title: "Quest".into(),
            steam: 9,
            reached: vec![("B".into(), 5_000), ("C".into(), 1_700_000_000_000)],
        };
        from_client(&folder, &machine.steam_roots, vec![live]).unwrap();
        assert!(names().is_empty());
    }

    #[test]
    fn ali213_and_sovereign_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let names = ["ACH_A", "ACH_B"];
        let list: Vec<Definition> = names
            .iter()
            .map(|n| Definition {
                name: (*n).into(),
                ..Definition::default()
            })
            .collect();
        for (game, file, text) in [
            (
                "one",
                "Profile/Me/Stats/Achievements.Bin",
                "\u{feff}[ACH_A]\r\nHaveAchieved=1\r\nHaveAchievedTime=1700000000\r\n[ACH_B]\r\nHaveAchieved=0\r\n",
            ),
            (
                "two",
                "SOVEREIGN.ini",
                "[Settings]\nAppID=77\n[Achievements]\nACH_A=1700000000\nACH_B=0\n",
            ),
            (
                "three",
                "achievements.ini",
                "[ACH_A]\nUnlocked=1700000000\n[ACH_B]\nUnlocked=0\n",
            ),
        ] {
            let root = dir.path().join(game);
            let program = root.join("Game.exe");
            let file = root.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&program, "").unwrap();
            std::fs::write(&file, text).unwrap();
            let place = Place {
                title: game.into(),
                steam: 77,
                executable: Some(program),
                folders: Folders::wine(&dir.path().join("pfx"), ""),
                prefix: None,
            };
            let files = guess_files(&place, &list, true);
            assert_eq!(files.len(), 1, "{game}");
            let read = achievement_files::parse_checked(&files[0].path, files[0].source).unwrap();
            assert_eq!(read.len(), 1, "{game} {read:?}");
            assert_eq!(read[0].name, "ACH_A", "{game}");
            assert_eq!(read[0].unlock_time, 1_700_000_000_000, "{game}");
        }
    }

    #[test]
    fn a_broken_file_comes_back_and_steps_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("sync");
        std::fs::create_dir_all(&folder).unwrap();
        mark(&folder, "Stray", None, "a", true).unwrap();
        // the first change of a day puts away what was there
        mark(&folder, "Stray", None, "b", true).unwrap();
        let (_, base) = own_path(&folder).unwrap();
        std::fs::write(base.join(FILE), "{ half").unwrap();
        mark(&folder, "Stray", None, "c", true).unwrap();
        let kept: Cabinet = read_json(&base.join(FILE)).unwrap().unwrap();
        let game = kept.games.values().next().unwrap();
        assert!(game.unlocked.contains_key("a") && game.unlocked.contains_key("c"));
        // said by hand: kept, and never shown as reached
        assert!(all(&folder).is_empty());

        let file = dir.path().join("achievements.json");
        std::fs::write(
            &file,
            r#"{"A":{"earned":false,"progress":3,"max_progress":10},"B":{"earned":true}}"#,
        )
        .unwrap();
        assert_eq!(steps_in(&file), BTreeMap::from([("A".into(), (3., 10.))]));
    }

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
        let found = guess_files(&place, &list(&["AchFirstRun", "AchTen"]), true);
        assert_eq!(found.len(), 1);
        assert!(found[0].path.ends_with("achievements.ini"));
        assert!(guess_files(&place, &list(&["Something"]), true).is_empty());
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

    /// Assassin's Creed Shadows with a stand-in of Ubisoft's: its numbers are
    /// found in Steam's list, and wait for it when it comes later.
    #[test]
    fn ubisofts_numbers_get_their_names() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("state");
        std::fs::create_dir_all(&folder).unwrap();
        let prefix = root.path().join("pfx");
        let shadows = Place {
            title: "Assassin's Creed Shadows".into(),
            steam: 3_159_330,
            executable: None,
            folders: Folders::wine(&prefix, ""),
            prefix: Some(prefix),
        };
        let dir = shadows
            .folders
            .documents
            .join("RUNE/Ubisoft Connect/achievements/u1/8006");
        std::fs::create_dir_all(&dir).unwrap();
        let put = |ids: &[u32]| {
            let rows: String = ids
                .iter()
                .map(|id| format!("\"{id}\" {{ \"earned\" \"1\" \"time\" \"1700000000\" }}\n"))
                .collect();
            let text = format!("\"achievements\"\n{{\n{rows}}}\n");
            std::fs::write(dir.join("achievements.cfg"), text).unwrap();
        };
        let mut watched = Watched::default();
        put(&[3]);
        check(&folder, &shadows, &mut watched).unwrap();
        assert!(all(&folder).iter().all(|g| g.unlocked == 0), "no name yet");
        let (_, base) = own_path(&folder).unwrap();
        let list: Vec<Definition> = (1..=12)
            .map(|n| Definition {
                name: format!("ACH_{n}"),
                title: format!("Title {n}"),
                percent: Some(5.0),
                ..Definition::default()
            })
            .collect();
        write_json(&base.join(DEFINITIONS).join("3159330.json"), &list).unwrap();
        let news = check(&folder, &shadows, &mut watched).unwrap().unwrap();
        assert_eq!(news.trophies[0].title, "Title 3");
        assert!(check(&folder, &shadows, &mut watched).unwrap().is_none());
        std::thread::sleep(Duration::from_millis(20));
        put(&[3, 12]);
        let news = check(&folder, &shadows, &mut watched).unwrap().unwrap();
        assert_eq!(
            (news.trophies.len(), news.trophies[0].title.as_str()),
            (1, "Title 12")
        );
        assert_eq!(all(&folder)[0].unlocked, 2);
    }

    #[test]
    fn a_rehearsal_reads_what_each_writer_makes() {
        let root = tempfile::tempdir().unwrap();
        let place = place(root.path());
        let folder = root.path().join("state");
        std::fs::create_dir_all(&folder).unwrap();
        keep_local_definitions(&folder, &place).unwrap();
        for writer in ["RUNE", "CODEX", "Goldberg"] {
            let done = rehearse(&folder, "Hades", place.steam, writer).unwrap();
            assert!(
                done.seen && done.once && done.replaced,
                "{writer}: {done:?}"
            );
        }
        // nothing of it stays
        assert!(all(&folder).iter().all(|g| g.unlocked == 0));
        assert!(rehearse(&folder, "Hades", 5, "RUNE").is_err());
    }

    #[test]
    fn empty_primary_does_not_hide_other_records() {
        let root = tempfile::tempdir().unwrap();
        let place = place(root.path());
        let folder = root.path().join("state");
        std::fs::create_dir_all(&folder).unwrap();
        keep_local_definitions(&folder, &place).unwrap();
        let primary = place.folders.public_documents.join("Steam/RUNE/1145360");
        std::fs::create_dir_all(&primary).unwrap();
        std::fs::write(
            primary.join("achievements.ini"),
            "[Achievements]\nCount=0\n",
        )
        .unwrap();
        let odd = place.folders.app_data.join("Other/1145360");
        std::fs::create_dir_all(&odd).unwrap();
        std::fs::write(
            odd.join("achievements.ini"),
            "[AchFirstRun]\nAchieved=1\nUnlockTime=1700000000\n",
        )
        .unwrap();
        let mut watched = Watched::default();
        check(&folder, &place, &mut watched).unwrap();
        assert_eq!(all(&folder)[0].unlocked, 1);
        assert!(check(&folder, &place, &mut watched).unwrap().is_none());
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
        // only what was played counts
        assert_eq!(games[0].unlocked, 2);
        let marked = games[0].trophies.iter().find(|t| t.own).unwrap();
        assert!(marked.unlock.is_none());
        mark(&b, "Hades", Some(1145360), &id, false).unwrap();
        assert_eq!(all(&b)[0].unlocked, 2);
    }
}
