//! Whether playing a game now will bring its achievements: asked before the
//! first hour is played, not after the tenth.

use std::path::{Path, PathBuf};

use hub_discovery::machine::Machine;
use hub_discovery::manifest::normalize;
use serde::Serialize;

use crate::session::cached;
use crate::support::{self, Step};
use crate::{epic, facts, packs, trophies};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Check {
    /// It will: one way or another.
    pub sure: bool,
    /// How many the game has; 0: nobody knows its list.
    pub list: usize,
    /// What the copy itself does, see [`Step`].
    pub record: Option<Step>,
    /// When it last wrote one down; 0: not yet.
    pub record_ms: u64,
    /// Files of its save, how many of them say something, and when the last
    /// one was written.
    pub saves: usize,
    pub read: usize,
    pub save_ms: u64,
    /// How many achievements can be told from the save.
    pub from_save: usize,
    pub candidates: usize,
    pub matched: usize,
    pub epic_record: bool,
    pub epic_matched: usize,
    pub checked: usize,
}

fn modified(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// Enough to know whether they can be read.
const SOME: usize = 12;

pub fn of(folder: &Path, machine: Option<&Machine>, title: &str, steam: Option<u64>) -> Check {
    let is_it = |other: &str, number: Option<u64>| match (steam, number) {
        (Some(a), Some(b)) => a == b,
        _ => normalize(other) == normalize(title),
    };
    let mut out = Check::default();
    for place in trophies::places(folder, machine) {
        if !is_it(&place.title, Some(place.steam)) {
            continue;
        }
        let step = support::of(folder, &place).step;
        out.record = Some(out.record.map_or(step, |old| old.min(step)));
        let last = trophies::records(folder, &place)
            .iter()
            .map(|f| modified(&f.path))
            .max();
        out.record_ms = out.record_ms.max(last.unwrap_or(0));
    }
    let own = trophies::all(folder)
        .into_iter()
        .find(|g| is_it(&g.title, g.steam));
    out.list = own.as_ref().filter(|g| g.complete).map_or(0, |g| g.total);
    // one whose save is a list of them
    let (roots, home) = machine.map_or((&[][..], None), |m| {
        (m.steam_roots.as_slice(), m.home.as_deref())
    });
    let epic = epic::read(folder, roots, home)
        .into_iter()
        .find(|e| normalize(&e.title) == normalize(title));
    let told = epic.is_some();
    if let Some(record) = epic {
        out.epic_matched = record
            .reached
            .iter()
            .filter(|(id, _)| record.list.iter().any(|d| d.name == *id))
            .count();
    }
    let pack = packs::of(folder, title, steam);
    let places: Vec<PathBuf> = cached(folder)
        .outcome
        .games
        .into_iter()
        .filter(|g| is_it(&g.title, g.steam_id))
        .flat_map(|g| g.places)
        .filter(|p| !crate::told::sensitive(p))
        .collect();
    out.epic_record = told;
    let ids: Vec<_> = steam
        .into_iter()
        .flat_map(|id| trophies::definitions(folder, id))
        .map(|d| d.name)
        .collect();
    let mut candidates = crate::told::files(&places);
    candidates.sort_by_key(|f| std::cmp::Reverse(modified(f)));
    out.candidates = candidates.len();
    if !ids.is_empty() {
        let mut budget = 64u64 << 20;
        let mut matches = std::collections::BTreeSet::new();
        for file in candidates.iter().take(SOME) {
            let Ok(meta) = file.symlink_metadata() else {
                continue;
            };
            if meta.len() > budget {
                continue;
            }
            budget -= meta.len();
            out.checked += 1;
            matches.extend(crate::told::read(file, &ids));
        }
        out.matched = matches.len();
    }
    let mut files: Vec<PathBuf> = places
        .into_iter()
        .flat_map(|p| walkdir::WalkDir::new(p).max_depth(5).into_iter().flatten())
        .filter(|e| e.file_type().is_file() && !crate::told::sensitive(e.path()))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            !["secret", "password", "token", "credential"]
                .iter()
                .any(|part| name.contains(part))
        })
        .map(walkdir::DirEntry::into_path)
        .take(4_000)
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(modified(f)));
    out.saves = files.len();
    out.save_ms = files.first().map_or(0, |f| modified(f));
    let unpack = pack.as_ref().map(|p| p.unpack.clone()).unwrap_or_default();
    out.read = files
        .iter()
        .take(SOME)
        .filter(|f| facts::read(f, &unpack).is_some())
        .count();
    out.from_save = if told {
        out.epic_matched
    } else if out.saves > 0 {
        pack.map_or(0, |p| p.goals.iter().filter(|g| g.rule.is_some()).count())
    } else {
        0
    };
    out.sure = out.matched > 0
        || out.epic_matched > 0
        || matches!(out.record, Some(Step::Works | Step::Ready | Step::Live));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_that_writes_them_down_is_known_before_it_is_played() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("state");
        let game = root.path().join("Games/Quest");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Quest.exe"), "").unwrap();
        let library = serde_json::json!([{"title": "Quest", "shop": "steam", "objectId": "9",
            "executable": game.join("Quest.exe"), "prefix": root.path().join("pfx")}]);
        std::fs::write(folder.join("library.json"), library.to_string()).unwrap();
        let before = of(&folder, None, "Quest", Some(9));
        assert_eq!((before.sure, before.record), (false, Some(Step::None)));
        std::fs::write(game.join("steam_api64.dll"), "").unwrap();
        std::fs::write(game.join("steam_emu.ini"), "[Settings]\n").unwrap();
        let after = of(&folder, None, "quest", None);
        assert_eq!((after.sure, after.record), (true, Some(Step::Ready)));
        assert_eq!((after.record_ms, after.saves), (0, 0));
        assert_eq!(of(&folder, None, "Other", None), Check::default());
    }
}
