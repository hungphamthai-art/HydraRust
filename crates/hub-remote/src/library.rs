//! The games of this PC: what Steam installed, what the user added to Steam,
//! and the programs the user allowed here. A device names one by its number;
//! it never sends a path.

use std::path::{Path, PathBuf};

use hub_discovery::{process, shortcuts};
use serde::Serialize;

use crate::desk::Desk;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Game {
    pub id: String,
    pub title: String,
    pub steam: Option<u32>,
    pub kind: &'static str,
    pub last_ms: u64,
    pub running: bool,
    /// Its program isn't where it was.
    pub lost: bool,
    #[serde(skip)]
    pub folder: PathBuf,
    #[serde(skip)]
    pub program: Option<PathBuf>,
    #[serde(skip)]
    pub open: String,
}

/// `"name"  "value"` of Steam's own text files, in the order they come.
fn pairs(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for row in text.lines() {
        let mut words = Vec::new();
        let mut word: Option<String> = None;
        let mut letters = row.chars();
        while let Some(c) = letters.next() {
            match (&mut word, c) {
                (Some(w), '\\') => w.extend(letters.next()),
                (Some(_), '"') => words.extend(word.take()),
                (Some(w), c) => w.push(c),
                (None, '"') => word = Some(String::new()),
                _ => {}
            }
        }
        if let [name, value] = words.as_slice() {
            out.push((name.to_lowercase(), value.clone()));
        }
    }
    out
}

/// What comes with Steam and is no game.
fn is_tool(title: &str, id: u32) -> bool {
    let low = title.to_lowercase();
    matches!(id, 228980 | 1070560 | 1391110 | 1628350) || low.starts_with("proton ") || low.starts_with("steam linux runtime") || low.starts_with("steamworks common")
}
fn same(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    plain(a) == plain(b)
}
fn within(path: &Path, folder: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let (path, folder) = (plain(path), plain(folder));
    !folder.is_empty() && path.strip_prefix(&folder).is_some_and(|rest| rest.starts_with('\\'))
}

fn of_steam(root: &Path) -> Vec<Game> {
    let mut roots = vec![root.to_path_buf()];
    let listed = std::fs::read_to_string(root.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    for (name, value) in pairs(&listed) {
        let path = PathBuf::from(&value);
        if name == "path" && !roots.iter().any(|r| same(r, &path)) {
            roots.push(path);
        }
    }
    let mut out: Vec<Game> = Vec::new();
    for root in roots {
        let apps = root.join("steamapps");
        for file in std::fs::read_dir(&apps).into_iter().flatten().flatten() {
            let name = file.file_name().to_string_lossy().to_lowercase();
            if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
                continue;
            }
            let all = pairs(&std::fs::read_to_string(file.path()).unwrap_or_default());
            let get = |name: &str| all.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str()).unwrap_or_default();
            let Ok(id) = get("appid").parse::<u32>() else { continue };
            let (title, dir) = (get("name"), get("installdir"));
            // 4: all of it is there
            if get("stateflags").parse::<u32>().unwrap_or(0) & 4 == 0 || title.is_empty() || dir.is_empty() || is_tool(title, id) || out.iter().any(|g| g.steam == Some(id)) {
                continue;
            }
            out.push(Game {
                id: format!("steam:{id}"),
                title: title.into(),
                steam: Some(id),
                kind: "steam",
                last_ms: get("lastplayed").parse::<u64>().unwrap_or(0) * 1000,
                running: false,
                lost: false,
                folder: apps.join("common").join(dir),
                program: None,
                open: format!("steam://rungameid/{id}"),
            });
        }
    }
    out
}

pub fn games(desk: &Desk, steam: Option<&Path>) -> Vec<Game> {
    let mut out = steam.map(of_steam).unwrap_or_default();
    if let Some(steam) = steam {
        for one in shortcuts::all(&[steam.to_path_buf()]).unwrap_or_default() {
            if one.title.is_empty() || shortcuts::NOT_GAMES.contains(&one.title.as_str()) {
                continue;
            }
            let program = one.command.lines().next().map(|l| PathBuf::from(l.trim().trim_matches('"')));
            out.push(Game {
                id: format!("shortcut:{}", one.id),
                title: one.title,
                steam: None,
                kind: "shortcut",
                last_ms: 0,
                running: false,
                lost: program.as_ref().is_some_and(|p| p.is_absolute() && !p.is_file()),
                folder: program.as_deref().and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default(),
                program,
                open: format!("steam://rungameid/{}", u64::from(one.id) << 32 | 0x0200_0000),
            });
        }
    }
    for one in &desk.programs {
        out.push(Game {
            id: format!("own:{}", one.id),
            title: one.title.clone(),
            steam: None,
            kind: "own",
            last_ms: 0,
            running: false,
            lost: !one.path.is_file(),
            folder: one.path.parent().map(Path::to_path_buf).unwrap_or_default(),
            program: Some(one.path.clone()),
            open: String::new(),
        });
    }
    out
}

/// The processes of a game. Launchers and crash reporters don't count: a game
/// isn't running because its launcher is.
pub fn pids(game: &Game, all: &[process::Process]) -> Vec<u32> {
    all.iter()
        .filter(|p| process::role(&p.name) == process::Role::Other)
        .filter(|p| {
            p.executable.as_deref().is_some_and(|exe| match &game.program {
                // a shortcut's folder may be a desktop full of others
                Some(own) => same(exe, own) || (game.folder.components().count() > 3 && within(exe, &game.folder)),
                None => within(exe, &game.folder),
            })
        })
        .map(|p| p.pid)
        .collect()
}
pub fn with_running(mut games: Vec<Game>) -> Vec<Game> {
    let all = process::list().unwrap_or_default();
    for game in &mut games {
        game.running = !pids(game, &all).is_empty();
    }
    games.sort_by(|a, b| b.running.cmp(&a.running).then(b.last_ms.cmp(&a.last_ms)).then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    games
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steams_games_are_read_and_its_tools_left_out() {
        let root = tempfile::tempdir().unwrap();
        let (steam, second) = (root.path().join("Steam"), root.path().join("D"));
        for one in [&steam, &second] {
            std::fs::create_dir_all(one.join("steamapps")).unwrap();
        }
        let escaped = second.to_string_lossy().replace('\\', "\\\\");
        std::fs::write(steam.join("steamapps/libraryfolders.vdf"), format!("\"libraryfolders\"\n{{\n\"1\"\n{{\n\t\"path\"\t\t\"{escaped}\"\n}}\n}}")).unwrap();
        let app = |at: &Path, id: u32, name: &str, state: u32| std::fs::write(at.join(format!("steamapps/appmanifest_{id}.acf")), format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"StateFlags\"\t\t\"{state}\"\n\t\"installdir\"\t\t\"Dir {id}\"\n\t\"LastPlayed\"\t\t\"1700000000\"\n}}")).unwrap();
        app(&steam, 10, "Một \\\"Game\\\"", 4);
        app(&second, 20, "Hai", 4);
        app(&second, 30, "Đang tải", 1026);
        app(&steam, 228980, "Steamworks Common Redistributables", 4);
        let found = games(&Desk::default(), Some(&steam));
        let titles: Vec<&str> = found.iter().map(|g| g.title.as_str()).collect();
        assert_eq!(titles, ["Một \"Game\"", "Hai"]);
        assert_eq!(found[0].last_ms, 1_700_000_000_000);
    }
    #[test]
    fn a_game_runs_only_when_a_program_of_its_own_does() {
        assert!(within(Path::new(r"D:\Games\Hades\x64\Hades.exe"), Path::new("d:/games/hades")));
        assert!(!within(Path::new(r"D:\Games\Hades II\Hades2.exe"), Path::new("d:/games/hades")));
        assert!(!within(Path::new(r"D:\x.exe"), Path::new("")));
    }
}
