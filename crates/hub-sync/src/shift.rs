//! A save under one account's number brought under another's, on this device:
//! another copy of a game may run as another account, and only looks in the
//! folder that has its own number. The user says from where to where; what
//! lay there goes to a backup that can be taken back.

use std::path::{Path, PathBuf};

use hub_discovery::expand::is_account_id;
use hub_discovery::fingerprint::hash_file;
use hub_discovery::machine::is_shared;
use serde::Serialize;
use walkdir::WalkDir;

use crate::engine::{Engine, now_ms};
use crate::inside;
use crate::model::{Result, is_account, is_safe_id};
use crate::place::{self, NewFile};
use crate::trace::{self, What};

/// More than any save has: a wrong folder isn't read to its end.
const MOST: usize = 5_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Id {
    pub path: PathBuf,
    pub id: String,
    pub files: usize,
    pub size: u64,
    pub modified_ms: u64,
    /// The account the save itself names, when it does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside: Option<String>,
}

/// The account the files of a folder name inside.
fn inside_of(folder: &Path) -> Option<u64> {
    files(folder)
        .into_iter()
        .filter(|f| inside::may(&f.file_name().unwrap_or_default().to_string_lossy()))
        .find_map(|f| inside::owner(&std::fs::read(f).ok()?))
}

fn number(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().to_string();
    // "000", "001": slots, not accounts
    (is_account_id(&name) && !name.starts_with('0')).then_some(name)
}

fn files(folder: &Path) -> Vec<PathBuf> {
    WalkDir::new(folder)
        .follow_links(false)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .take(MOST + 1)
        .map(walkdir::DirEntry::into_path)
        .collect()
}

/// The folders with a number for a name in `parent`, the last used first.
pub(crate) fn beside(parent: &Path) -> Vec<Id> {
    let mut group: Vec<Id> = std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let path = e.path();
            let id = number(&path)?;
            let mut one = Id {
                path: path.clone(),
                id,
                files: 0,
                size: 0,
                modified_ms: 0,
                inside: inside_of(&path).map(|id| id.to_string()),
            };
            for file in files(&path) {
                let Ok(meta) = file.metadata() else { continue };
                one.files += 1;
                one.size += meta.len();
                let time = meta.modified().ok()?;
                let time = time.duration_since(std::time::UNIX_EPOCH).ok()?;
                one.modified_ms = one.modified_ms.max(time.as_millis() as u64);
            }
            Some(one)
        })
        .collect();
    group.sort_by_key(|one| std::cmp::Reverse(one.modified_ms));
    group
}

/// The folders with a number for a name that lie beside each other where the
/// game keeps its save: `places` is where that was found.
pub fn ids(places: &[PathBuf]) -> Vec<Vec<Id>> {
    let mut parents: Vec<PathBuf> = Vec::new();
    for place in places {
        // the place itself holds the numbers, or it lies in one of them
        let mut around = vec![place.clone()];
        let mut at = place.as_path();
        for _ in 0..4 {
            let Some(up) = at.parent() else { break };
            if number(at).is_some() {
                around.push(up.to_path_buf());
            }
            at = up;
        }
        for one in around {
            if one.is_dir() && !is_shared(&one) && !parents.contains(&one) {
                parents.push(one);
            }
        }
    }
    let mut out = Vec::new();
    for parent in parents {
        let group = beside(&parent);
        // one alone may still be another account's inside
        let wrong = |one: &Id| one.inside.as_ref().is_some_and(|inside| *inside != one.id);
        if group.len() > 1 && group.iter().any(|one| one.files > 0) || group.iter().any(wrong) {
            out.push(group);
        }
    }
    out
}

/// What is under `from` goes under `to`; `from` stays as it is. With the same
/// folder twice only the number inside its files is made to fit.
pub fn carry(
    engine: &mut Engine,
    game: &str,
    places: &[PathBuf],
    from: &Path,
    to: &Path,
) -> Result<()> {
    let id = to.file_name().unwrap_or_default().to_string_lossy();
    let owner = id.parse::<u64>().ok().filter(|_| id.len() == 17);
    if !is_safe_id(game) || from == to && inside_of(from).is_none_or(|own| Some(own) == owner) {
        return Err("no such save".into());
    }
    let known = ids(places).into_iter().any(|group| {
        [from, to]
            .iter()
            .all(|p| group.iter().any(|one| one.path == *p))
    });
    if !known {
        return Err("no such save".into());
    }
    if engine.runs(game) {
        return Err("the game is running".into());
    }
    let list = files(from);
    if list.is_empty() {
        return Err("this version has no files".into());
    }
    if list.len() > MOST {
        return Err("this folder can't be a save folder".into());
    }
    let mut new = Vec::new();
    let now = now_ms();
    let work = tempfile::tempdir().map_err(|e| e.to_string())?;
    for (n, source) in list.into_iter().enumerate() {
        let below = source.strip_prefix(from).map_err(|e| e.to_string())?;
        let target = to.join(below);
        let mut source = source.clone();
        if inside::may(&below.to_string_lossy()) {
            let mut bytes = std::fs::read(&source).map_err(|e| e.to_string())?;
            if inside::owner(&bytes).is_some() {
                let owner = owner.ok_or("id-inside: the folder has no account's number")?;
                inside::give(&mut bytes, owner)?;
                source = work.path().join(n.to_string());
                std::fs::write(&source, &bytes).map_err(|e| e.to_string())?;
            }
        }
        new.push(NewFile {
            target,
            hash: hash_file(&source).map_err(|e| format!("{}: {e}", source.display()))?,
            modified_ms: now,
            source,
        });
    }
    // what only the other one had would mix two saves
    let remove: Vec<PathBuf> = files(to)
        .into_iter()
        .filter(|old| !new.iter().any(|n| n.target == *old))
        .collect();
    let had = new.iter().any(|n| n.target.is_file()) || !remove.is_empty();
    let backup = engine
        .folder
        .join("backups")
        .join(game)
        .join(format!("{now}-id"));
    place::replace(&new, &remove, &backup)?;
    trace::note(
        &engine.folder,
        trace::Entry {
            from: from
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            to: to.display().to_string(),
            backup: backup
                .file_name()
                .filter(|_| had)
                .map(|n| n.to_string_lossy().to_string()),
            ..trace::entry(game, &engine.name_of(game), What::Mapped)
        },
    );
    let systems: Vec<&str> = ["windows", "linux"]
        .into_iter()
        .filter(|system| engine.state.base.contains_key(&format!("{game}/{system}")))
        .collect();
    if is_account(&id) {
        engine.use_account(game, &id)?;
    }
    for system in systems {
        // the user's choice; without a network it is asked about later
        if let Err(error) = engine.choose(game, system, None) {
            eprintln!("{game}: {error}");
        }
    }
    Ok(())
}
