//! "Scan everything": looks at every game, save, hour and achievement of
//! this device again, and writes down what it found together with what the
//! saves look like. The user hands that report to Claude, who makes packs
//! (see [`crate::packs`]) from it. It is only made when the user asks, on
//! this device or another one of theirs, and only goes to their own Drive.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use hub_discovery::machine::{self, LibraryGame, Machine};
use hub_discovery::manifest::normalize;
use hub_discovery::shortcuts;
use hydra_achievement_files::achievement_formats::modified_ms;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::engine::now_ms;
use crate::model::{Result, read_json, write_json};
use crate::session::{Session, cached};
use crate::{facts, milestones, packs, play, retro, support, trophies};

const REPORT: &str = "report.json.gz";
const ASKED: &str = "asked.json";
const LAST: &str = "scan.json";
/// Of one save, and of all of them.
const MOST_OF_ONE: u64 = 1536 * 1024;
const MOST_BYTES: u64 = 40 << 20;
const SAVES_OF_ONE: usize = 3;
const FACTS_OF_ONE: usize = 1500;
const NAMES_OF_ONE: usize = 300;
const BUSY_RETRIES: usize = 60;
const BUSY_WAIT: std::time::Duration = std::time::Duration::from_secs(3);
/// An ask that old is forgotten.
const ASK_AGE_MS: u64 = 14 * 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    #[default]
    Games,
    Packs,
    Lists,
    Reading,
    Saves,
    Sending,
    Done,
}

/// How it goes on, and at the end what it found.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Scan {
    pub step: Step,
    pub title: String,
    pub done: usize,
    pub total: usize,
    pub at_ms: u64,
    pub games: usize,
    pub saves: usize,
    pub reached: usize,
    /// New ones this time.
    pub fresh: usize,
    /// Games whose achievements nothing here writes down.
    pub unread: usize,
    /// The report went to Drive.
    pub sent: bool,
    pub error: Option<String>,
}

pub fn last(folder: &Path) -> Option<Scan> {
    read_json(&folder.join(LAST)).ok().flatten()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Asked {
    at_ms: u64,
}

/// Without the user's name. Bazzite's `/home` is a link to `/var/home`: the
/// same folder has both names.
fn tilde(text: &str, home: &str) -> String {
    if home.is_empty() {
        return text.into();
    }
    let short = home
        .strip_prefix("/var")
        .filter(|h| h.starts_with("/home/"));
    let bare = short.unwrap_or(home);
    if bare.starts_with("/home/") {
        text.replace(&format!("/var{bare}"), "~").replace(bare, "~")
    } else {
        text.replace(home, "~")
    }
}

/// Asks the user's other devices to do the same when they are on.
fn ask(folder: &Path) -> Result<()> {
    let own = play::device(folder)?.id;
    play::writing(folder, |base| {
        write_json(&base.join(own).join(ASKED), &Asked { at_ms: now_ms() })
    })
}

/// Whether another device asked since this one last looked.
pub fn is_asked(folder: &Path) -> bool {
    let Ok(own) = play::device(folder) else {
        return false;
    };
    let mine = last(folder).map_or(0, |s| s.at_ms);
    play::device_folders(folder)
        .iter()
        .filter(|d| d.file_name().is_none_or(|n| n != own.id.as_str()))
        .filter_map(|d| read_json::<Asked>(&d.join(ASKED)).ok().flatten())
        .any(|a| a.at_ms > mine && a.at_ms + ASK_AGE_MS > now_ms())
}

/// Everything known of one game on this device.
#[derive(Default)]
pub(crate) struct Game {
    pub title: String,
    pub steam: Option<u64>,
    pub store: String,
    pub executable: Option<PathBuf>,
    dir: Option<PathBuf>,
    pub places: Vec<PathBuf>,
}

pub(crate) fn gather(folder: &Path, machine: Option<&Machine>) -> Vec<Game> {
    let numbers = trophies::numbers(folder);
    let mut all: BTreeMap<String, Game> = BTreeMap::new();
    let mut of = |title: &str, steam: Option<u64>, add: &mut dyn FnMut(&mut Game)| {
        let name = normalize(title);
        if name.is_empty() || shortcuts::NOT_GAMES.contains(&title) {
            return;
        }
        let steam = steam.or_else(|| numbers.get(&name).copied());
        let same = steam.and_then(|s| {
            all.iter()
                .find(|(_, g)| g.steam == Some(s))
                .map(|(k, _)| k.clone())
        });
        let game = all.entry(same.unwrap_or(name)).or_default();
        if game.title.is_empty() {
            game.title = title.into();
        }
        game.steam = game.steam.or(steam);
        add(game);
    };
    let library: Vec<LibraryGame> = read_json(&folder.join("library.json"))
        .ok()
        .flatten()
        .unwrap_or_default();
    for one in &library {
        of(&one.title, play::steam_of(one), &mut |g| {
            g.store = "library".into();
            g.executable = g.executable.take().or_else(|| one.executable.clone());
        });
    }
    for place in trophies::places(folder, machine) {
        of(&place.title, Some(place.steam), &mut |g| {
            g.executable = g.executable.take().or_else(|| place.executable.clone());
        });
    }
    if let Some(machine) = machine {
        for one in &machine.installs {
            let steam = one
                .id
                .as_deref()
                .filter(|_| one.store == machine::Store::Steam)
                .and_then(|i| i.parse().ok());
            of(&one.title, steam, &mut |g| {
                g.store = format!("{:?}", one.store);
                g.dir = Some(one.dir.clone());
            });
        }
        for one in shortcuts::all(&machine.steam_roots).unwrap_or_default() {
            let executable = trophies::program(&one.command);
            of(&one.title, None, &mut |g| {
                g.executable = g.executable.take().or_else(|| executable.clone());
            });
        }
    }
    let saves = cached(folder).outcome;
    for one in &saves.games {
        of(&one.title, one.steam_id, &mut |g| {
            g.places.extend(one.places.clone());
        });
    }
    for one in &saves.without_saves {
        of(&one.title, one.steam_id, &mut |g| {
            g.places.extend(one.suggested.clone());
        });
    }
    for one in play::history(folder) {
        of(&one.event.title, one.event.steam, &mut |_| {});
    }
    let mut out: Vec<Game> = all.into_values().collect();
    for game in &mut out {
        if game.dir.is_none()
            && let Some(executable) = &game.executable
        {
            game.dir = machine::install_root(executable, &[]).filter(|d| !machine::is_shared(d));
        }
        game.places.sort();
        game.places.dedup();
    }
    out
}

/// Names of files that may open an account.
fn is_private(path: &Path) -> bool {
    let name = path.to_string_lossy().to_lowercase();
    [
        "token",
        "auth",
        "credential",
        "cookie",
        "password",
        "passwd",
        "login",
        "secret",
        "webcache",
        ".key",
        ".pem",
        "crash",
    ]
    .iter()
    .any(|w| name.contains(w))
}

fn engine_of(names: &[String]) -> &'static str {
    let has = |word: &str| names.iter().any(|n| n.to_lowercase().contains(word));
    if has("unityplayer.dll") || has("globalgamemanagers") {
        "Unity"
    } else if has("/binaries/win64") || has("engine/binaries") || has("content/paks") {
        "Unreal"
    } else if has("re_chunk_000") {
        "RE Engine"
    } else if has("data.win") {
        "GameMaker"
    } else if has(".pck") {
        "Godot"
    } else if has("renpy/") {
        "RenPy"
    } else if has("resources/app") || has("nw.pak") {
        "Web"
    } else {
        ""
    }
}

fn names_in(dir: &Path) -> Vec<String> {
    walkdir::WalkDir::new(dir)
        .max_depth(4)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .take(4_000)
        .filter_map(|e| {
            let name = e
                .path()
                .strip_prefix(dir)
                .ok()?
                .to_string_lossy()
                .into_owned();
            Some(name.replace('\\', "/"))
        })
        // worlds and films are many, and say nothing
        .filter(|n| {
            let n = n.to_lowercase();
            ![".forge", ".webm", ".bk2", ".pak", ".psarc", ".rpf", ".wem"]
                .iter()
                .any(|e| n.ends_with(e))
        })
        .collect()
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for part in bytes.chunks(3) {
        let all = u32::from(part[0]) << 16
            | u32::from(*part.get(1).unwrap_or(&0)) << 8
            | u32::from(*part.get(2).unwrap_or(&0));
        for at in 0..4 {
            if at <= part.len() {
                out.push(LETTERS[(all >> (18 - 6 * at) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn saves_of(game: &Game, room: &mut u64, home: &str) -> Value {
    let hide = |path: &Path| {
        let text = path.to_string_lossy().into_owned();
        let text = if home.is_empty() {
            text
        } else {
            tilde(&text, home)
        };
        text.replace('\\', "/")
    };
    let files = packs::files(&game.places);
    let mut looked = 0;
    let mut out = Vec::new();
    for (path, time, size) in files.iter().take(NAMES_OF_ONE) {
        let mut one = json!({
            "path": hide(path),
            "size": size,
            "modifiedMs": time
                .duration_since(std::time::SystemTime::UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
        });
        let picture = path.extension().is_some_and(|e| {
            ["png", "jpg", "jpeg", "bmp", "webp", "log", "vdf", "dds"]
                .iter()
                .any(|p| e.eq_ignore_ascii_case(p))
        });
        if looked < SAVES_OF_ONE && !picture && !is_private(path) && *size > 0 {
            looked += 1;
            if let Some(read) = facts::read(path, &[]) {
                one["kind"] = read.kind.into();
                one["count"] = read.all.len().into();
                one["facts"] = read
                    .all
                    .iter()
                    .take(FACTS_OF_ONE)
                    .map(|(name, fact)| json!([name, fact.json()]))
                    .collect();
            }
            if *size <= MOST_OF_ONE
                && *size <= *room
                && let Ok(bytes) = std::fs::read(path)
            {
                *room -= size;
                one["bytes"] = base64(&bytes).into();
            } else if let Ok(file) = std::fs::File::open(path) {
                // how it begins still tells what it is
                let mut head = Vec::new();
                let _ = std::io::Read::read_to_end(&mut std::io::Read::take(file, 4096), &mut head);
                one["head"] = base64(&head).into();
            }
        }
        out.push(one);
    }
    Value::Array(out)
}

/// The report of this device, and how many games and saves are in it.
fn report(
    folder: &Path,
    machine: Option<&Machine>,
    tell: &dyn Fn(usize, usize, &str),
) -> Result<(Value, usize, usize)> {
    let games = gather(folder, machine);
    let trophies = trophies::all(folder);
    let supports: BTreeMap<u64, support::Support> = support::all(folder, machine)
        .into_iter()
        .map(|s| (s.steam, s))
        .collect();
    let history = play::history(folder);
    let hours = play::summary(&history);
    let home = machine
        .and_then(|m| m.home.as_deref())
        .map(|h| h.to_string_lossy().into_owned())
        .unwrap_or_default();
    // where a copy writes what was reached, so that a wrong place is seen
    let records: Vec<_> = trophies::places(folder, machine)
        .into_iter()
        .map(|p| {
            let files = trophies::records(folder, &p);
            (p, files)
        })
        .collect();
    let mut room = MOST_BYTES;
    let mut saves = 0;
    let mut out = Vec::new();
    for (at, game) in games.iter().enumerate() {
        tell(at, games.len(), &game.title);
        let names = game.dir.as_deref().map(names_in).unwrap_or_default();
        let own = trophies.iter().find(|t| {
            game.steam.is_some() && t.steam == game.steam
                || normalize(&t.title) == normalize(&game.title)
        });
        let played = hours.games.iter().find(|g| {
            game.steam.is_some() && g.steam == game.steam
                || normalize(&g.title) == normalize(&game.title)
        });
        let files = saves_of(game, &mut room, &home);
        saves += usize::from(files.as_array().is_some_and(|a| !a.is_empty()));
        let interesting: BTreeSet<&String> = names
            .iter()
            .filter(|n| {
                let n = n.to_lowercase();
                n.matches('/').count() < 2
                    || [
                        "steam", "achiev", "emu", ".ini", "goldberg", "eos", "galaxy",
                    ]
                    .iter()
                    .any(|w| n.contains(w))
            })
            .take(NAMES_OF_ONE)
            .collect();
        out.push(json!({
            "title": game.title,
            "steam": game.steam,
            "store": game.store,
            "program": game.executable.as_ref()
                .and_then(|e| e.file_name())
                .map(|n| n.to_string_lossy()),
            "engine": engine_of(&names),
            "names": interesting,
            "support": game.steam.and_then(|s| supports.get(&s)).map(|s| s.step),
            "playedMs": played.map_or(0, |p| p.total_ms),
            "list": own.map(|t| t.trophies.iter().map(|t| json!([
                t.definition.name, t.definition.title, t.definition.description,
                t.unlock.is_some(),
            ])).collect::<Vec<_>>()),
            "source": own.map(|t| t.source.clone()),
            "records": records.iter().filter(|(p, _)| Some(p.steam) == game.steam)
                .flat_map(|(_, files)| files).map(|f| {
                    let about = std::fs::metadata(&f.path).ok();
                    json!({
                        "path": tilde(&f.path.to_string_lossy(), &home),
                        "kind": format!("{:?}", f.source),
                        "size": about.as_ref().map(std::fs::Metadata::len),
                        "modifiedMs": modified_ms(&f.path),
                    })
                }).collect::<Vec<_>>(),
            "saves": files,
        }));
    }
    let count = out.len();
    let device = play::device(folder)?;
    let whole = json!({
        "format": 1,
        "atMs": now_ms(),
        "version": env!("CARGO_PKG_VERSION"),
        "device": device.name,
        "system": device.system,
        "packs": packs::all(folder).iter()
            .map(|p| json!([p.title, p.version])).collect::<Vec<_>>(),
        "milestones": milestones::all(&history, &trophies).len(),
        "games": out,
    });
    Ok((whole, count, saves))
}

fn keep(folder: &Path, report: &Value) -> Result<()> {
    let own = play::device(folder)?.id;
    let bytes = serde_json::to_vec(report).map_err(|e| e.to_string())?;
    let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    zip.write_all(&bytes).map_err(|e| e.to_string())?;
    let bytes = zip.finish().map_err(|e| e.to_string())?;
    play::writing(folder, |base| {
        let dir = base.join(own);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let new = dir.join("report.tmp");
        std::fs::write(&new, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&new, dir.join(REPORT)).map_err(|e| e.to_string())
    })
}

const CHECKS: &str = "checks";
const MOST_OF_A_CHECK: u64 = 8 << 20;

/// What the user looked at on this device, a game or all of them, goes the
/// same way: to their own Drive, and from there to their other devices. One
/// file for each name, the newest.
pub fn hand_in(session: &Session, name: &str, file: &Path) -> Result<()> {
    let size = std::fs::metadata(file).map_err(|e| e.to_string())?.len();
    if size > MOST_OF_A_CHECK {
        return Err("too large".into());
    }
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let name = match normalize(name) {
        name if name.is_empty() => "game".to_string(),
        name => name.chars().take(60).collect(),
    };
    let own = play::device(&session.folder)?.id;
    play::writing(&session.folder, |base| {
        let dir = base.join(own).join(CHECKS);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let new = dir.join(format!("{name}.tmp"));
        std::fs::write(&new, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&new, dir.join(format!("{name}.json"))).map_err(|e| e.to_string())
    })?;
    session.sync_history().map(|_| ())
}

/// Puts every device's report where Claude can be shown it: beside the
/// app's logs. How many were new.
pub fn lay_out(folder: &Path) -> usize {
    let Some(logs) = folder.parent().map(|p| p.join("logs")) else {
        return 0;
    };
    if !logs.is_dir() {
        return 0;
    }
    let to = logs.join("reports");
    let time = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    play::device_folders(folder)
        .iter()
        .filter(|device| {
            let from = device.join(REPORT);
            let Some(name) = device.file_name() else {
                return false;
            };
            let to = to.join(format!("{}.json.gz", name.to_string_lossy()));
            let new = time(&from).is_some_and(|t| time(&to).is_none_or(|old| old < t));
            new && std::fs::create_dir_all(to.parent().unwrap_or(&logs)).is_ok()
                && std::fs::copy(&from, &to).is_ok()
        })
        .count()
}

/// Looks at everything. `asking`: the other devices should as well.
pub fn scan(
    session: &mut Session,
    machine: Option<&Machine>,
    asking: bool,
    tell: &dyn Fn(&Scan),
) -> Result<Vec<trophies::News>> {
    let folder = session.folder.clone();
    let before: usize = trophies::all(&folder).iter().map(|g| g.unlocked).sum();
    let mut now = Scan::default();
    tell(&now);
    if asking {
        ask(&folder)?;
    }
    let connected = session.is_connected();
    // the saves come first; without a network what is here does
    for _ in 0..BUSY_RETRIES {
        now.error = session.sync(None, connected).err();
        // the companion is at it: its turn ends soon
        if !now.error.as_ref().is_some_and(|e| e.starts_with("busy:")) {
            break;
        }
        std::thread::sleep(BUSY_WAIT);
    }
    if !connected {
        // the page says that by itself
        now.error = None;
    }
    now.step = Step::Packs;
    tell(&now);
    let _ = packs::fetch(&folder);
    now.step = Step::Lists;
    tell(&now);
    let _ = trophies::learn_all(&folder, machine);
    now.step = Step::Reading;
    tell(&now);
    let mut news = trophies::scan(&folder, machine)?;
    if connected {
        // an older save may know what the one here has forgotten
        match retro::scan(session, &|title| {
            tell(&Scan {
                step: Step::Reading,
                title: title.into(),
                ..Scan::default()
            });
        }) {
            Ok(more) => news.extend(more),
            Err(error) => eprintln!("older saves: {error}"),
        }
    }
    let (whole, games, saves) = report(&folder, machine, &|done, total, title| {
        tell(&Scan {
            step: Step::Saves,
            title: title.into(),
            done,
            total,
            ..Scan::default()
        });
    })?;
    keep(&folder, &whole)?;
    now.step = Step::Sending;
    tell(&now);
    if connected {
        match session.sync_history() {
            Ok(_) => now.sent = true,
            Err(error) => now.error = Some(error),
        }
    }
    lay_out(&folder);
    let all = trophies::all(&folder);
    now.reached = all.iter().map(|g| g.unlocked).sum();
    now.fresh = now.reached.saturating_sub(before);
    now.unread = support::all(&folder, machine)
        .iter()
        .filter(|s| {
            matches!(
                s.step,
                support::Step::None | support::Step::OnWindows | support::Step::Off
            )
        })
        .count();
    now.games = games;
    now.saves = saves;
    now.step = Step::Done;
    now.at_ms = now_ms();
    write_json(&folder.join(LAST), &now)?;
    tell(&now);
    Ok(news)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_shows_the_saves_and_no_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home/ann");
        let saves = home.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot.json"), r#"{"boss":true}"#).unwrap();
        std::fs::write(saves.join("auth_token.json"), r#"{"t":"abc"}"#).unwrap();
        let game = Game {
            title: "Stone Path".into(),
            places: vec![saves],
            ..Game::default()
        };
        let mut room = MOST_BYTES;
        let out = saves_of(&game, &mut room, &home.to_string_lossy());
        let list = out.as_array().unwrap();
        let slot = list
            .iter()
            .find(|f| f["path"] == "~/saves/slot.json")
            .unwrap();
        assert_eq!(slot["facts"][0], json!(["boss", true]));
        assert_eq!(slot["bytes"], "eyJib3NzIjp0cnVlfQ==");
        let token = list
            .iter()
            .find(|f| f["path"].as_str().unwrap().contains("token"))
            .unwrap();
        assert!(token["bytes"].is_null() && token["facts"].is_null());
    }

    #[test]
    fn a_device_asks_the_others_once() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("sync");
        std::fs::create_dir_all(folder.parent().unwrap().join("logs")).unwrap();
        assert!(!is_asked(&folder));
        ask(&folder).unwrap();
        // its own is not another's
        assert!(!is_asked(&folder));
        let other = folder.join("timeline/0123456789abcdef0123456789abcdef");
        std::fs::create_dir_all(&other).unwrap();
        write_json(&other.join(ASKED), &Asked { at_ms: now_ms() }).unwrap();
        assert!(is_asked(&folder));
        std::fs::write(other.join(REPORT), "x").unwrap();
        assert_eq!(lay_out(&folder), 1);
        assert_eq!(lay_out(&folder), 0);
        let seen = Scan {
            at_ms: now_ms() + 1,
            ..Scan::default()
        };
        write_json(&folder.join(LAST), &seen).unwrap();
        assert!(!is_asked(&folder));
    }
}
