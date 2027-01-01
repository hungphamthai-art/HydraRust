//! Games that Steam doesn't have, so that no number tells what they are: by
//! their program. Their achievements are read from their own save, and the
//! list of them comes from Epic's store.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hub_discovery::machine::steam_libraries;
use hub_discovery::shortcuts;
use hydra_achievement_files::achievement_epic;
use hydra_achievement_files::achievement_files::{self, Folders};
use serde::Serialize;

use crate::model::{Result, read_json, write_json};
use crate::outside::Outside;
use crate::play;
use crate::trophies::{self, Definition};

pub struct Game {
    program: &'static str,
    pub title: &'static str,
    /// Epic's number for it, as in Hydra: the sandbox, then anything.
    id: &'static str,
}

const GAMES: &[Game] = &[Game {
    program: "alanwake2.exe",
    title: "Alan Wake II",
    id: "c4763f236d08423eb47b4c3008779c84:game",
}];
pub const SOURCE: &str = "Epic";

impl Game {
    pub fn sandbox(&self) -> &'static str {
        self.id.split(':').next().unwrap_or_default()
    }
}

/// The game a program is, when Steam can't say.
pub fn of(program: &Path) -> Option<&'static Game> {
    // also a Windows path on Linux
    let text = program.to_string_lossy().to_lowercase();
    let name = text.rsplit(['/', '\\']).next()?.to_string();
    GAMES.iter().find(|g| g.program == name)
}

/// What the user calls them in Steam.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Named {
    pub title: String,
    pub sandbox: String,
    /// Its list is still missing.
    pub wants_list: bool,
}

pub fn named(folder: &Path, steam_roots: &[PathBuf]) -> BTreeMap<String, Named> {
    shortcuts::all(steam_roots)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|s| {
            let game = of(&trophies::program(&s.command)?)?;
            let named = Named {
                title: game.title.into(),
                sandbox: game.sandbox().into(),
                wants_list: list(folder, game.sandbox()).is_empty(),
            };
            Some((s.title, named))
        })
        .collect()
}

fn is_sandbox(text: &str) -> bool {
    text.len() == 32 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

fn file(sandbox: &str) -> String {
    format!("{}/epic-{sandbox}.json", trophies::DEFINITIONS)
}

fn list(folder: &Path, sandbox: &str) -> Vec<Definition> {
    play::device_folders(folder)
        .iter()
        .filter_map(|d| read_json(&d.join(file(sandbox))).ok().flatten())
        .max_by_key(Vec::len)
        .unwrap_or_default()
}

/// Keeps what the store said. It goes to the other devices as well.
pub fn keep_list(folder: &Path, sandbox: &str, list: &[Definition]) -> Result<()> {
    if !is_sandbox(sandbox) || list.is_empty() {
        return Err("not a list".into());
    }
    let own = play::device(folder)?.id;
    play::writing(folder, |base| {
        write_json(&base.join(own).join(file(sandbox)), &list)
    })
}

fn digits(name: &str) -> Option<u32> {
    let at = name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    name[at..].parse().ok()
}

/// The store writes the save's `32` as `ACH_32`.
pub(crate) fn name_in(list: &[Definition], name: String) -> String {
    let same = list.iter().find(|d| d.name == name).or_else(|| {
        let number = digits(&name)?;
        let mut matches = list.iter().filter(|d| digits(&d.name) == Some(number));
        let first = matches.next()?;
        matches.next().is_none().then_some(first)
    });
    same.map_or(name, |d| d.name.clone())
}

/// The user's folders a game can have written to.
fn homes(steam_roots: &[PathBuf], home: Option<&Path>) -> Vec<Folders> {
    if cfg!(windows) {
        return Folders::windows().into_iter().collect();
    }
    let mut roots = steam_roots.to_vec();
    if roots.is_empty() {
        roots.extend(home.map(|h| h.join(".local/share/Steam")));
    }
    let mut libraries: Vec<PathBuf> = roots.iter().flat_map(|r| steam_libraries(r)).collect();
    libraries.sort();
    libraries.dedup();
    libraries
        .iter()
        .filter_map(|l| std::fs::read_dir(l.join("steamapps/compatdata")).ok())
        .flatten()
        .flatten()
        .map(|e| e.path().join("pfx"))
        .filter(|p| p.join("drive_c").is_dir())
        .map(|p| Folders::wine(&p, ""))
        .collect()
}

fn files(
    game: &Game,
    steam_roots: &[PathBuf],
    home: Option<&Path>,
) -> Vec<achievement_files::AchievementFile> {
    homes(steam_roots, home)
        .iter()
        .flat_map(|f| achievement_epic::files(game.id, None, f, false))
        .collect()
}

pub fn read(folder: &Path, steam_roots: &[PathBuf], home: Option<&Path>) -> Vec<Outside> {
    let mut out = Vec::new();
    for game in GAMES {
        let found = files(game, steam_roots, home);
        if found.is_empty() {
            continue;
        }
        let list = list(folder, game.sandbox());
        let mut reached: BTreeMap<String, u64> = BTreeMap::new();
        for file in found {
            for one in achievement_files::parse_checked(&file.path, file.source).unwrap_or_default()
            {
                let name = name_in(&list, one.name);
                let at = u64::try_from(one.unlock_time).unwrap_or(0);
                let known = reached.entry(name).or_insert(at);
                *known = (*known).min(at);
            }
        }
        out.push(Outside {
            title: game.title.into(),
            source: SOURCE,
            list,
            reached: reached.into_iter().collect(),
            ..Outside::default()
        });
    }
    out
}

/// When any of their files last changed.
pub fn changed(home: &Path) -> Option<std::time::SystemTime> {
    GAMES
        .iter()
        .flat_map(|g| files(g, &[], Some(home)))
        .filter_map(|f| std::fs::metadata(f.path).ok()?.modified().ok())
        .max()
}

/// The machine's shortcuts under the names the list of saves knows.
pub fn rename(list: &mut [shortcuts::Shortcut]) {
    for one in list {
        if let Some(game) = trophies::program(&one.command).and_then(|p| of(&p)) {
            one.title = game.title.into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alan_wake_two_is_not_the_first_one() {
        assert_eq!(
            of(Path::new("Z:\\Games\\AW\\AlanWake2.exe")).unwrap().title,
            "Alan Wake II"
        );
        assert!(of(Path::new("/g/AlanWake.exe")).is_none());
    }

    #[test]
    #[cfg(not(windows))]
    fn its_save_says_what_was_reached() {
        let dir = tempfile::tempdir().unwrap();
        let (home, folder) = (dir.path().join("home"), dir.path().join("sync"));
        std::fs::create_dir_all(&folder).unwrap();
        let own = home.join(
            ".local/share/Steam/steamapps/compatdata/7/pfx/drive_c/users/steamuser/AppData/Local/Remedy/AlanWake2/9/achievements",
        );
        std::fs::create_dir_all(&own).unwrap();
        std::fs::write(own.join("--containerDisplayName.chunk"), "achievements").unwrap();
        let mut save = [1u32, 3].map(u32::to_le_bytes).concat();
        for (id, done) in [(1u32, 0u32), (2, 1), (3, 0)] {
            save.extend([2, id, done, 0].map(u32::to_le_bytes).concat());
        }
        std::fs::write(own.join("data.chunk"), save).unwrap();
        assert!(changed(&home).is_some());
        let before = read(&folder, &[], Some(&home));
        assert_eq!(before[0].reached[0].0, "2");
        let definition = |n: &str| Definition {
            name: n.into(),
            title: format!("Title {n}"),
            ..Definition::default()
        };
        let sandbox = GAMES[0].sandbox();
        let all = ["ACH_01", "ACH_02", "ACH_03"].map(definition);
        keep_list(&folder, sandbox, &all).unwrap();
        let after = read(&folder, &[], Some(&home));
        assert_eq!(after[0].reached[0].0, "ACH_02");
        assert_eq!(after[0].list.len(), 3);
        assert!(keep_list(&folder, "../x", &all).is_err());
        // found before its list came: the same one, not a second
        trophies::take_in(&folder, &before).unwrap();
        trophies::take_in(&folder, &after).unwrap();
        let games = trophies::all(&folder);
        assert_eq!((games[0].unlocked, games[0].total), (1, 3));
        // nobody knows when it was
        let unlock = games[0].trophies[0].unlock.as_ref().unwrap();
        assert_eq!(unlock.at_ms, 0);
    }
}
