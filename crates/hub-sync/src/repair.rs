//! Takes back the places an earlier version took for a save: the libraries
//! Proton, Steam and OpenXR put into every prefix.
//!
//! It only unlinks. No file is deleted, nothing is sent, and what was linked
//! before is written down first, so that [`undo`] can bring it back. Anything
//! that is not surely wrong stays as it is and is listed for the user.

use std::path::{Path, PathBuf};

use hub_discovery::classify::{FileKind, Tags, classify};
use hub_discovery::learn::{below, is_in_runtime};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::engine::now_ms;
use crate::model::{Result, State, read_json, write_json};

/// Counted up when there is something new to repair.
pub const VERSION: u32 = 1;
const FILE: &str = "repair.json";
const MAX_FILES: usize = 5_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    /// All of it is Proton's, Steam's or a program.
    OnlyPrograms,
    /// Programs and other files: the user has to look.
    Mixed,
    /// The place is not there: a drive that isn't connected, or it is gone.
    NotThere,
    /// It has only programs in it, and the user may have picked it.
    MaybePicked,
    /// Too much to look through.
    TooBig,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum From {
    Suggested,
    Folders,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub game: String,
    pub from: From,
    pub paths: Vec<PathBuf>,
    pub why: Why,
    /// The app had linked it itself.
    #[serde(default)]
    pub learned: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Repair {
    pub version: u32,
    pub at_ms: u64,
    /// The state as it was before.
    pub backup: Option<PathBuf>,
    pub unlinked: Vec<Item>,
    pub review: Vec<Item>,
    pub undone: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Content {
    /// `true`: all of them where only Proton and Steam put something.
    Programs(bool),
    Mixed,
    Other,
    NotThere,
    TooBig,
}

fn content(path: &Path) -> Content {
    let Ok(meta) = std::fs::metadata(path) else {
        return Content::NotThere;
    };
    let runtime = is_in_runtime(path);
    let program = |file: &Path, relative: &str| {
        is_in_runtime(file) || classify(relative, Tags::default()) == FileKind::Program
    };
    if meta.is_file() {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        return if program(path, &name) {
            Content::Programs(runtime)
        } else {
            Content::Other
        };
    }
    let (mut programs, mut others, mut all_runtime) = (0, 0, true);
    let files = WalkDir::new(path).max_depth(9).into_iter();
    for (at, entry) in files.enumerate() {
        // what can't be read is not known to be wrong
        let Ok(entry) = entry else {
            others += 1;
            continue;
        };
        if at >= MAX_FILES {
            return Content::TooBig;
        }
        if entry.file_type().is_dir() {
            continue;
        }
        if program(entry.path(), &below(path, entry.path())) {
            programs += 1;
            all_runtime &= is_in_runtime(entry.path());
        } else {
            others += 1;
        }
    }
    match (programs, others) {
        (0, _) => Content::Other,
        (_, 0) => Content::Programs(all_runtime),
        _ => Content::Mixed,
    }
}

/// What a repair would do. Changes nothing.
pub fn plan(state: &State) -> Repair {
    let mut out = Repair {
        version: VERSION,
        ..Repair::default()
    };
    let item = |game: &String, from, paths: Vec<PathBuf>, why| Item {
        game: game.clone(),
        from,
        paths,
        why,
        learned: from == From::Folders && state.learned.contains(game),
    };
    for (game, paths) in &state.suggested {
        let mut wrong = Vec::new();
        for path in paths {
            match content(path) {
                // only ever a question of the app's
                Content::Programs(_) => wrong.push(path.clone()),
                Content::Mixed => {
                    out.review
                        .push(item(game, From::Suggested, vec![path.clone()], Why::Mixed));
                }
                _ => {}
            }
        }
        if !wrong.is_empty() {
            out.unlinked
                .push(item(game, From::Suggested, wrong, Why::OnlyPrograms));
        }
    }
    for (game, paths) in &state.folders {
        let found: Vec<Content> = paths.iter().map(|p| content(p)).collect();
        let learned = state.learned.contains(game);
        // before `learned` was kept nobody can say who linked it; in Proton's
        // own folders it is wrong either way
        let wrong = |c: &Content| matches!(c, Content::Programs(runtime) if learned || *runtime);
        if !found.is_empty() && found.iter().all(wrong) {
            out.unlinked
                .push(item(game, From::Folders, paths.clone(), Why::OnlyPrograms));
            continue;
        }
        for (path, found) in paths.iter().zip(&found) {
            let why = match found {
                Content::Programs(_) => Why::MaybePicked,
                Content::Mixed => Why::Mixed,
                Content::NotThere => Why::NotThere,
                Content::TooBig => Why::TooBig,
                Content::Other => continue,
            };
            out.review
                .push(item(game, From::Folders, vec![path.clone()], why));
        }
    }
    out
}

/// The last repair of this device.
pub fn last(folder: &Path) -> Option<Repair> {
    read_json(&folder.join(FILE)).ok().flatten()
}

/// Repairs `state` when this version hasn't yet. The caller has the lock.
pub(crate) fn once(folder: &Path, state: &mut State) -> Result<()> {
    if last(folder).is_some_and(|r| r.version >= VERSION) {
        return Ok(());
    }
    let mut done = plan(state);
    done.at_ms = now_ms();
    if !done.unlinked.is_empty() {
        let backup = folder.join(format!("state-before-repair-{VERSION}.json"));
        // interrupted after this: the first copy is the true one
        if !backup.exists() {
            write_json(&backup, state)?;
        }
        done.backup = Some(backup);
        for item in &done.unlinked {
            match item.from {
                From::Suggested => {
                    if let Some(paths) = state.suggested.get_mut(&item.game) {
                        paths.retain(|p| !item.paths.contains(p));
                        if paths.is_empty() {
                            state.suggested.remove(&item.game);
                        }
                    }
                }
                From::Folders => {
                    state.folders.remove(&item.game);
                    state.learned.remove(&item.game);
                }
            }
        }
    }
    // said first: a state that is repaired and not noted is repaired again,
    // which changes nothing; the other way round it never would be
    write_json(&folder.join("state.json"), state)?;
    write_json(&folder.join(FILE), &done)
}

/// Links again what the last repair took away. What the user picked since
/// then stays.
pub fn undo(folder: &Path, state: &mut State) -> Result<usize> {
    let mut done = last(folder).ok_or("nothing was repaired")?;
    if done.undone {
        return Ok(0);
    }
    let mut back = 0;
    for item in &done.unlinked {
        match item.from {
            From::Suggested => {
                let known = state.suggested.entry(item.game.clone()).or_default();
                for path in &item.paths {
                    if !known.contains(path) {
                        known.push(path.clone());
                        back += 1;
                    }
                }
            }
            From::Folders if !state.folders.contains_key(&item.game) => {
                state.folders.insert(item.game.clone(), item.paths.clone());
                if item.learned {
                    state.learned.insert(item.game.clone());
                }
                back += 1;
            }
            From::Folders => {}
        }
    }
    write_json(&folder.join("state.json"), state)?;
    done.undone = true;
    write_json(&folder.join(FILE), &done)?;
    Ok(back)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn put(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }

    #[test]
    fn protons_folders_are_unlinked_once_and_can_come_back() {
        let root = tempfile::tempdir().unwrap();
        let drive = root.path().join("compatdata/1/pfx/drive_c");
        let steam = drive.join("Program Files (x86)/Steam");
        put(&steam.join("GameOverlayRenderer64.dll"));
        put(&steam.join("Steam.dll"));
        put(&drive.join("openxr/wineopenxr64.json"));
        put(&drive.join("vrclient/bin/vrclient_x64.dll"));
        let real = drive.join("users/steamuser/Saved Games/PBZ");
        put(&real.join("slot1.sav"));
        let mixed = root.path().join("Game");
        put(&mixed.join("game.exe"));
        put(&mixed.join("save1.dat"));
        let picked = root.path().join("Picked");
        put(&picked.join("a.dll"));
        let gone = root.path().join("run/media/card/saves");

        let mut state = State::default();
        let proton = vec![steam.clone(), drive.join("openxr"), drive.join("vrclient")];
        let mut asked = proton.clone();
        asked.push(real.clone());
        state.suggested.insert("pbz".into(), asked);
        state.folders.insert("bad".into(), proton.clone());
        state.folders.insert("good".into(), vec![real.clone()]);
        state.folders.insert("mixed".into(), vec![mixed]);
        state.folders.insert("picked".into(), vec![picked.clone()]);
        state.folders.insert("gone".into(), vec![gone]);
        state.folders.insert("learned".into(), vec![picked]);
        state.learned.insert("learned".into());
        let before = state.clone();

        // a dry run changes nothing
        let planned = plan(&state);
        assert_eq!(planned.unlinked.len(), 3);
        let why: Vec<Why> = planned.review.iter().map(|i| i.why).collect();
        assert_eq!(why, [Why::NotThere, Why::Mixed, Why::MaybePicked]);

        let folder = root.path().join("state");
        once(&folder, &mut state).unwrap();
        assert_eq!(state.suggested["pbz"], [real]);
        let left: Vec<&String> = state.folders.keys().collect();
        assert_eq!(left, ["gone", "good", "mixed", "picked"]);
        assert!(steam.join("Steam.dll").is_file(), "no file is touched");

        // again: nothing changes
        let (noted, repaired) = (last(&folder), state.clone());
        once(&folder, &mut state).unwrap();
        assert_eq!(last(&folder), noted);
        assert_eq!(state.folders, repaired.folders);

        assert_eq!(undo(&folder, &mut state).unwrap(), 5);
        assert_eq!(state.folders, before.folders);
        assert_eq!(state.learned, before.learned);
        assert_eq!(state.suggested["pbz"].len(), 4);
        assert_eq!(undo(&folder, &mut state).unwrap(), 0);
        // and it is not taken away again behind the user's back
        once(&folder, &mut state).unwrap();
        assert_eq!(state.folders, before.folders);
    }
}
