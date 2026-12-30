//! Takes saves over from a Ludusavi backup: a game without a save gets the
//! one that lies there, a game with one keeps it.
//!
//! The backup is laid out as the computer it came from, and that computer
//! syncs once: the saves are then in the cloud as any other device's, and go
//! where they belong wherever the game is installed.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use hub_discovery::classify::{Tags, classify, is_save_folder};
use hub_discovery::machine::{LibraryGame, Machine, is_shared};
use hub_discovery::manifest::Manifest;
use hub_discovery::scan::game_uuid;
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::engine::{Engine, now_ms};
use crate::model::Result;
use crate::store::Store;

/// What the versions say they came from.
const NAME: &str = "Ludusavi";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    /// Taken over.
    pub added: Vec<String>,
    /// They have a save already.
    pub kept: Vec<String>,
    /// Only settings and logs are in the backup.
    pub empty: Vec<String>,
    /// Not on the list of games, or something went wrong.
    pub failed: Vec<String>,
}

#[derive(Deserialize)]
struct Mapping {
    name: String,
    #[serde(default)]
    drives: BTreeMap<String, String>,
    #[serde(default)]
    backups: Vec<Backup>,
}

#[derive(Deserialize)]
struct Backup {
    name: String,
    when: Option<String>,
    os: Option<String>,
    #[serde(default)]
    files: BTreeMap<String, serde_yaml_ng::Value>,
}

impl Backup {
    fn made_ms(&self) -> u64 {
        self.when
            .as_deref()
            .and_then(|w| chrono::DateTime::parse_from_rfc3339(w).ok())
            .map_or(0, |w| w.timestamp_millis().max(0) as u64)
    }
}

/// Drive and zip programs write another sign for what a name can't have.
fn plain(name: &str) -> String {
    name.chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .collect()
}

/// Settings and logs, which lie among some saves: with nothing else there is
/// no save.
fn is_beside(path: &str) -> bool {
    let end = path.rsplit('.').next().unwrap_or_default().to_lowercase();
    matches!(end.as_str(), "ini" | "log" | "cfg" | "reg")
}

/// The game's Steam number, from the folder an emulator of Steam keeps its
/// save in. Two games may have one name.
fn number_in(path: &str) -> Option<u64> {
    let parts: Vec<&str> = path.split('/').collect();
    parts.windows(2).find_map(|pair| {
        let emulator = matches!(
            pair[0].to_lowercase().as_str(),
            "codex" | "rune" | "gse saves" | "goldberg steamemu saves" | "empress"
        );
        emulator.then(|| pair[1].parse().ok()).flatten()
    })
}

/// What the backup itself says is the save, for a game whose rules don't:
/// folders on the computer it was laid out as.
fn places_in(files: &[PathBuf], computer: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for file in files {
        let Ok(below) = file.strip_prefix(computer) else {
            continue;
        };
        let text = below.to_string_lossy().replace('\\', "/");
        // Steam looks after its own
        if text.contains("/Steam/userdata/") || !classify(&text, Tags::default()).is_progress() {
            continue;
        }
        let mut folder = computer.to_path_buf();
        let parts: Vec<&str> = text.split('/').collect();
        for part in &parts[..parts.len() - 1] {
            folder.push(part);
            // "Saved Games" is everybody's
            let whole = is_save_folder(part) && !part.eq_ignore_ascii_case("saved games");
            if part.eq_ignore_ascii_case("remote") || whole {
                break;
            }
        }
        out.push(folder);
    }
    out.sort();
    out.dedup();
    let all = out.clone();
    out.retain(|p| !all.iter().any(|o| o != p && p.starts_with(o)));
    out
}

/// Below `folder`, whatever became of the signs in the names.
fn find(folder: &Path, parts: &[&str]) -> Option<PathBuf> {
    let Some((first, rest)) = parts.split_first() else {
        return folder.is_file().then(|| folder.to_path_buf());
    };
    let exact = folder.join(first);
    if exact.exists() {
        return find(&exact, rest);
    }
    let wanted = plain(first);
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|e| plain(&e.file_name().to_string_lossy()) == wanted)
        .find_map(|e| find(&e.path(), rest))
}

struct Computer {
    home: PathBuf,
    install: Option<PathBuf>,
    files: Vec<PathBuf>,
}

/// Lays the newest whole backup out below `to` as the computer was: a folder
/// for each drive. Its user's home folder, and a folder it is installed in.
fn lay_out(game: &Path, mapping: &Mapping, to: &Path) -> Result<Computer> {
    let backup = mapping
        .backups
        .iter()
        .filter(|b| b.os.as_deref().is_none_or(|os| os == "windows"))
        .max_by_key(|b| b.made_ms())
        .ok_or("no backup from Windows")?;
    let from = if backup.name == "." {
        game.to_path_buf()
    } else {
        game.join(&backup.name)
    };
    let when = backup.made_ms();
    let (mut home, mut install) = (None, None);
    let mut files = Vec::new();
    for path in backup.files.keys() {
        let (Some((letter, below)), true) = (path.split_once(":/"), path.len() < 1_000) else {
            continue;
        };
        let parts: Vec<&str> = below.split('/').collect();
        let safe = Path::new(below)
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if letter.len() != 1 || !safe || parts.contains(&"") || is_beside(below) {
            continue;
        }
        let drive = mapping
            .drives
            .iter()
            .find(|(_, name)| {
                name.trim_end_matches('/')
                    .eq_ignore_ascii_case(&format!("{letter}:"))
            })
            .map(|(folder, _)| folder.as_str());
        let Some(source) = drive.and_then(|drive| {
            let mut all = vec![drive];
            all.extend(&parts);
            find(&from, &all)
        }) else {
            continue;
        };
        let letter = letter.to_uppercase();
        let target = parts
            .iter()
            .fold(to.join(&letter), |path, part| path.join(part));
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        std::fs::copy(&source, &target).map_err(|e| format!("{}: {e}", source.display()))?;
        // when it was unpacked says nothing
        let time = std::fs::metadata(&source)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(when, |t| t.as_millis() as u64);
        let time = if when > 0 { time.min(when) } else { time };
        if let Ok(file) = std::fs::OpenOptions::new().write(true).open(&target) {
            let _ = file.set_modified(UNIX_EPOCH + Duration::from_millis(time));
        }
        files.push(target);
        if letter == "C" && parts.len() > 2 && parts[0] == "Users" && parts[1] != "Public" {
            home = Some(to.join("C/Users").join(parts[1]));
        }
        let system = letter == "C"
            && matches!(
                parts[0],
                "Users" | "ProgramData" | "Program Files" | "Program Files (x86)" | "Windows"
            );
        if !system && parts.len() > 1 {
            let mut folder = to.join(&letter);
            for part in &parts[..parts.len() - 1] {
                folder.push(part);
                if !is_shared(&folder) {
                    break;
                }
            }
            install = Some(folder);
        }
    }
    Ok(Computer {
        home: home.unwrap_or_else(|| to.join("C/Users/me")),
        install: install.filter(|i| i.is_dir()),
        files,
    })
}

/// `has`: the games with a save on this device, whether it is synced or not.
/// `only`: this game alone, also when it has a save: the user chooses between
/// the two then. `work` is a folder for this alone; it is gone afterwards.
pub fn import(
    backup: &Path,
    work: &Path,
    store: &dyn Store,
    manifest: &Manifest,
    has: &dyn Fn(&str) -> bool,
    only: Option<&str>,
) -> Result<Imported> {
    let mut found: Vec<PathBuf> = WalkDir::new(backup)
        .max_depth(4)
        .into_iter()
        .flatten()
        .filter(|e| e.file_name() == "mapping.yaml")
        .filter_map(|e| Some(e.path().parent()?.to_path_buf()))
        .collect();
    found.sort();
    if found.is_empty() {
        return Err("no-backup: there is no Ludusavi backup in it".into());
    }
    let mut out = Imported::default();
    for (number, folder) in found.iter().enumerate() {
        let read = std::fs::read_to_string(folder.join("mapping.yaml"))
            .map_err(|e| e.to_string())
            .and_then(|t| serde_yaml_ng::from_str::<Mapping>(&t).map_err(|e| e.to_string()));
        let shown = folder
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let Ok(mapping) = read else {
            if only.is_none() {
                out.failed.push(shown);
            }
            continue;
        };
        let title = mapping.name.clone();
        let steam = mapping
            .backups
            .iter()
            .flat_map(|b| b.files.keys())
            .find_map(|path| number_in(path));
        let at = steam
            .and_then(|n| manifest.by_steam(n))
            .or_else(|| manifest.by_name(&title));
        let Some(known) = at.map(|at| &manifest.games[at]) else {
            if only.is_none() {
                out.failed.push(title);
            }
            continue;
        };
        let game = game_uuid(known);
        if only.is_some_and(|only| only != game) {
            continue;
        }
        if only.is_none() && has(&game) {
            out.kept.push(title);
            continue;
        }
        let place = work.join(number.to_string());
        let done = one(
            folder,
            &mapping,
            &place,
            known.steam,
            &game,
            store,
            manifest,
            only.is_some(),
        );
        let _ = std::fs::remove_dir_all(&place);
        match done {
            Ok(Some(true)) => out.added.push(title),
            Ok(Some(false)) => out.kept.push(title),
            Ok(None) => out.empty.push(title),
            // without a network the others fail the same way
            Err(error) if error.starts_with("offline") => return Err(error),
            Err(error) => {
                eprintln!("{title}: {error}");
                out.failed.push(title);
            }
        }
    }
    let _ = std::fs::remove_dir_all(work);
    if only.is_some() && out == Imported::default() {
        return Err("no-backup: this game isn't in it".into());
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
/// Whether the game's save was taken; `None`: there is none.
fn one(
    folder: &Path,
    mapping: &Mapping,
    place: &Path,
    steam: Option<u64>,
    game: &str,
    store: &dyn Store,
    manifest: &Manifest,
    beside: bool,
) -> Result<Option<bool>> {
    let computer = place.join("computer");
    let Computer {
        home,
        install,
        files,
    } = lay_out(folder, mapping, &computer)?;
    if files.is_empty() {
        return Ok(None);
    }
    let client = computer.join("C/Program Files (x86)/Steam");
    let mut machine = Machine::windows(
        &computer.join("C"),
        &home,
        Some(client.as_path()).filter(|c| c.is_dir()),
    );
    let mut manifest = manifest.clone();
    let library = LibraryGame {
        shop: "steam".into(),
        object_id: steam.map(|s| s.to_string()).unwrap_or_default(),
        title: mapping.name.clone(),
        executable: install.map(|i| i.join("game.exe")),
        prefix: None,
    };
    machine.add_library(&[library], &mut manifest);
    let mut engine = Engine::open(&place.join("state"), store, &machine, &manifest, Vec::new())?;
    engine.state.device_name = NAME.into();
    engine.state.confirmed.insert(game.into());
    engine.keep_all = true;
    engine.made_ms = mapping
        .backups
        .iter()
        .map(Backup::made_ms)
        .max()
        .filter(|when| *when > 0)
        .map(|when| when.min(now_ms()));
    let mut outcome = engine.sync(Some(game), true)?;
    // the cloud may have one where no rule finds this one
    let unseen = beside && outcome.games.iter().all(|g| g.local_files == 0);
    if outcome.offline.is_none() && (outcome.games.is_empty() || unseen) {
        let places = places_in(&files, &computer);
        if places.is_empty() {
            return Ok(None);
        }
        engine.state.folders.insert(game.into(), places);
        outcome = engine.sync(Some(game), true)?;
    }
    if let Some(error) = outcome.offline {
        return Err(format!("offline: {error}"));
    }
    if !outcome.uploaded.is_empty() {
        return Ok(Some(true));
    }
    let Some(seen) = outcome.games.first() else {
        return Ok(None);
    };
    if beside && !seen.versions.is_empty() {
        let system = seen.system.clone();
        return engine.add_beside(game, &system).map(Some);
    }
    match &seen.message {
        Some(message) if seen.versions.is_empty() => Err(message.clone()),
        _ if seen.versions.is_empty() => Ok(None),
        _ => Ok(Some(false)),
    }
}
