//! Whether a game's achievements reach Game Hub, and how: so that the user
//! knows before playing, not after hours without one.

use std::collections::BTreeMap;
use std::path::Path;

use hydra_achievement_files::achievement_game_files::{
    ACHIEVEMENTS_FILE_NAME, resolve_locations, uplay_stand_ins,
};
use hydra_achievement_files::achievement_games;
use serde::{Deserialize, Serialize};

use crate::model::{Result, read_json, write_json};
use crate::trophies::{self, Place};

const FILE: &str = "achievement-support.json";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// One was read already, or the file they are written to is there.
    Works,
    /// What the copy came with writes them down; none yet.
    Ready,
    /// Read from the running game, by Game Hub on Windows.
    Live,
    /// The same, but only there.
    OnWindows,
    /// It could write them, and lacks the list: Game Hub can put it there.
    Off,
    /// Nothing that writes them was found.
    None,
    /// The game has none on Steam.
    Without,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Support {
    pub title: String,
    pub steam: u64,
    pub step: Step,
}

/// The settings of stand-ins whose files are read.
const STAND_INS: &[&str] = &[
    "steam_emu.ini",
    "tenoke.ini",
    "smartsteamemu.ini",
    "onlinefix.ini",
    "cream_api.ini",
    "3dmgame.ini",
    "sovereign.ini",
    "ali213.ini",
    "valve.ini",
];

/// How it stands with one game.
pub fn of(folder: &Path, place: &Place) -> Support {
    Support {
        title: place.title.clone(),
        steam: place.steam,
        step: step(folder, place),
    }
}

fn step(folder: &Path, place: &Place) -> Step {
    if trophies::was_read(folder, place) {
        return Step::Works;
    }
    if trophies::has_none(folder, place.steam) {
        return Step::Without;
    }
    let mut out = Step::None;
    if let Some(program) = place.executable.as_deref().filter(|p| p.is_file()) {
        let there = resolve_locations(program);
        let mut settings = there.steam_settings.iter();
        if settings.any(|d| d.join(ACHIEVEMENTS_FILE_NAME).is_file()) {
            return Step::Ready;
        }
        let has_stand_in = there.bases.iter().any(|base| {
            std::fs::read_dir(base)
                .into_iter()
                .flatten()
                .flatten()
                .any(|e| {
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    STAND_INS.contains(&name.as_str())
                })
        });
        if has_stand_in {
            return Step::Ready;
        }
        if !there.steam_settings.is_empty() {
            out = Step::Off;
        }
        let ubisofts = uplay_stand_ins(program);
        if ubisofts.iter().any(|(_, on)| *on) {
            return Step::Ready;
        }
        if !ubisofts.is_empty() {
            out = Step::Off;
        }
    }
    if achievement_games::is_hooked(&place.steam.to_string()) {
        return if cfg!(windows) || is_listened_to(folder, place) {
            Step::Live
        } else {
            Step::OnWindows
        };
    }
    out
}

/// The Decky plugin has Steam start a listener with it.
fn is_listened_to(folder: &Path, place: &Place) -> bool {
    let programs: Vec<std::path::PathBuf> = read_json(&folder.join("live-programs.json"))
        .ok()
        .flatten()
        .unwrap_or_default();
    place
        .executable
        .as_ref()
        .is_some_and(|e| programs.contains(e))
}

fn path(folder: &Path) -> std::path::PathBuf {
    folder.join(FILE)
}

fn known(folder: &Path) -> BTreeMap<u64, Support> {
    read_json(&path(folder)).ok().flatten().unwrap_or_default()
}

/// What was found the last time.
pub fn last(folder: &Path, steam: u64) -> Option<Support> {
    known(folder).remove(&steam)
}

pub(crate) fn keep(folder: &Path, one: &Support) -> Result<()> {
    let mut all = known(folder);
    if all.insert(one.steam, one.clone()).as_ref() == Some(one) {
        return Ok(());
    }
    write_json(&path(folder), &all)
}

/// Every game on this device. Of two copies the better one counts.
pub fn all(folder: &Path, machine: Option<&hub_discovery::machine::Machine>) -> Vec<Support> {
    let mut out: BTreeMap<u64, Support> = BTreeMap::new();
    for place in trophies::places(folder, machine) {
        let now = of(folder, &place);
        match out.get(&now.steam) {
            Some(old) if old.step <= now.step => {}
            _ => {
                out.insert(now.steam, now);
            }
        }
    }
    let _ = write_json(&path(folder), &out);
    out.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_says_whether_it_writes_them_down() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("state");
        std::fs::create_dir_all(&folder).unwrap();
        let game = |name: &str, files: &[&str]| {
            let dir = root.path().join("Games").join(name);
            for file in files.iter().chain(&["Game.exe"]) {
                let file = dir.join(file);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, "{}").unwrap();
            }
            dir.join("Game.exe")
        };
        let library = serde_json::json!([
            {"title": "Plain", "shop": "steam", "objectId": "11", "executable": game("Plain", &[])},
            {"title": "Listed", "shop": "steam", "objectId": "12", "executable":
                game("Listed", &["steam_api64.dll", "steam_settings/achievements.json"])},
            {"title": "Bare", "shop": "steam", "objectId": "13", "executable":
                game("Bare", &["steam_api64.dll", "steam_settings/steam_appid.txt"])},
            {"title": "Other", "shop": "steam", "objectId": "14", "executable":
                game("Other", &["steam_api64.dll", "steam_emu.ini"])},
            {"title": "Red", "shop": "steam", "objectId": "1174180", "executable": game("Red", &[])},
        ]);
        let mut library = library;
        for one in library.as_array_mut().unwrap() {
            one["prefix"] = serde_json::json!(root.path().join("pfx"));
        }
        std::fs::write(folder.join("library.json"), library.to_string()).unwrap();
        let steps: Vec<(String, Step)> = all(&folder, None)
            .into_iter()
            .map(|s| (s.title, s.step))
            .collect();
        let live = if cfg!(windows) {
            Step::Live
        } else {
            Step::OnWindows
        };
        assert_eq!(
            steps,
            [
                ("Plain".to_string(), Step::None),
                ("Listed".to_string(), Step::Ready),
                ("Bare".to_string(), Step::Off),
                ("Other".to_string(), Step::Ready),
                ("Red".to_string(), live),
            ]
        );
        assert_eq!(last(&folder, 13).unwrap().step, Step::Off);
        // Steam's own word on one of its games is kept once
        let one = trophies::FromSteam {
            title: "Life is Strange".into(),
            steam: 319630,
            reached: vec![("ACH_1".into(), 5_000)],
        };
        assert_eq!(
            trophies::from_steam(&folder, std::slice::from_ref(&one)),
            Ok(1)
        );
        assert_eq!(trophies::from_steam(&folder, &[one]), Ok(0));
        assert_eq!(trophies::all(&folder)[0].unlocked, 1);
    }
}
