//! Puts a version's files on disk.
//!
//! Before the first file changes, everything that will change is copied to a
//! backup folder and written down in a journal. A crash, or any error, puts
//! the old files back.

use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use hub_discovery::fingerprint::hash_file;
use serde::{Deserialize, Serialize};

use crate::model::{Result, read_json, write_json};

const JOURNAL: &str = "journal.json";

#[derive(Clone, Debug)]
pub struct NewFile {
    pub target: PathBuf,
    /// The downloaded copy.
    pub source: PathBuf,
    pub hash: String,
    pub modified_ms: u64,
}

#[derive(Debug, Serialize, Deserialize)]
struct Step {
    target: PathBuf,
    /// The old file's copy; `None`: there was no file.
    old: Option<PathBuf>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Journal {
    steps: Vec<Step>,
}

fn at(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

fn staged(target: &Path) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".gamehub-new");
    target.with_file_name(name)
}

fn copy_checked(from: &Path, to: &Path) -> Result<()> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(at(folder))?;
    }
    std::fs::copy(from, to).map_err(at(to))?;
    // a read-only save would refuse the next write
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(to)
        .map_err(at(to))?;
    file.sync_all().map_err(at(to))?;
    let time = std::fs::metadata(from).and_then(|m| m.modified());
    if let Ok(time) = time {
        let _ = file.set_modified(time);
    }
    Ok(())
}

/// Replaces `files` and removes `remove`. `backup` is a new folder that keeps
/// the old files afterwards.
pub fn replace(files: &[NewFile], remove: &[PathBuf], backup: &Path) -> Result<()> {
    if backup.exists() {
        return Err(format!("{} exists already", backup.display()));
    }
    for file in files {
        if hash_file(&file.source).map_err(at(&file.source))? != file.hash {
            return Err(format!("damaged download: {}", file.source.display()));
        }
    }
    let mut journal = Journal::default();
    let targets = files.iter().map(|f| &f.target).chain(remove);
    for (number, target) in targets.enumerate() {
        let old = if target.is_file() {
            let copy = backup.join("files").join(number.to_string());
            copy_checked(target, &copy)?;
            if hash_file(&copy).map_err(at(&copy))? != hash_file(target).map_err(at(target))? {
                return Err(format!(
                    "{} changed while it was backed up",
                    target.display()
                ));
            }
            Some(copy)
        } else {
            None
        };
        journal.steps.push(Step {
            target: target.clone(),
            old,
        });
    }
    write_json(&backup.join(JOURNAL), &journal)?;
    let done = apply(files, remove);
    if let Err(error) = done {
        undo(backup)?;
        return Err(error);
    }
    std::fs::rename(backup.join(JOURNAL), backup.join("done.json")).map_err(at(backup))
}

fn apply(files: &[NewFile], remove: &[PathBuf]) -> Result<()> {
    for file in files {
        let new = staged(&file.target);
        copy_checked(&file.source, &new)?;
        let time = UNIX_EPOCH + Duration::from_millis(file.modified_ms);
        if let Ok(handle) = std::fs::OpenOptions::new().write(true).open(&new) {
            let _ = handle.set_modified(time);
        }
        if let Err(error) = std::fs::rename(&new, &file.target) {
            let _ = std::fs::remove_file(&new);
            return Err(at(&file.target)(error));
        }
        if hash_file(&file.target).map_err(at(&file.target))? != file.hash {
            return Err(format!("{} was not written whole", file.target.display()));
        }
    }
    for path in remove {
        if path.is_file() {
            std::fs::remove_file(path).map_err(at(path))?;
        }
    }
    Ok(())
}

/// Puts the files of an unfinished [`replace`] back. Does nothing after a
/// finished one.
pub fn undo(backup: &Path) -> Result<bool> {
    let path = backup.join(JOURNAL);
    let Some(journal) = read_json::<Journal>(&path)? else {
        return Ok(false);
    };
    for step in &journal.steps {
        let _ = std::fs::remove_file(staged(&step.target));
        match &step.old {
            Some(old) => {
                let new = staged(&step.target);
                copy_checked(old, &new)?;
                std::fs::rename(&new, &step.target).map_err(at(&step.target))?;
            }
            None if step.target.is_file() => {
                std::fs::remove_file(&step.target).map_err(at(&step.target))?;
            }
            None => {}
        }
    }
    std::fs::rename(&path, backup.join("undone.json")).map_err(at(&path))?;
    Ok(true)
}

/// Undoes what a crash left unfinished in any backup folder below `backups`.
pub fn recover(backups: &Path) -> Result<usize> {
    let mut undone = 0;
    for game in std::fs::read_dir(backups).into_iter().flatten().flatten() {
        for backup in std::fs::read_dir(game.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            undone += usize::from(undo(&backup.path())?);
        }
    }
    Ok(undone)
}

/// Leaves only the last `count` finished backups of a game. Their names begin
/// with the time.
pub fn keep_last(folder: &Path, count: usize) {
    let mut all: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !p.join(JOURNAL).exists())
        .collect();
    all.sort();
    let old = all.len().saturating_sub(count);
    for backup in &all[..old] {
        let _ = std::fs::remove_dir_all(backup);
    }
}

/// Puts the files a finished [`replace`] changed back as they were before it.
/// What is there now goes to `now` in the same way, so that this can be taken
/// back too.
pub fn take_back(backup: &Path, now: &Path) -> Result<()> {
    let journal: Journal = read_json(&backup.join("done.json"))?.ok_or("no such version")?;
    let (mut files, mut remove) = (Vec::new(), Vec::new());
    for step in journal.steps {
        let Some(old) = step.old else {
            if step.target.is_file() {
                remove.push(step.target);
            }
            continue;
        };
        let modified_ms = std::fs::metadata(&old)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        files.push(NewFile {
            hash: hash_file(&old).map_err(at(&old))?,
            target: step.target,
            source: old,
            modified_ms,
        });
    }
    if files.is_empty() {
        return Err("there was no save before it".into());
    }
    replace(&files, &remove, now)
}
