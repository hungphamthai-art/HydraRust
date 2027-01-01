//! Why a game's achievements show or don't: what was looked at, one thing
//! after another, so that the user sees where it stops.

use std::path::{Path, PathBuf};

use hub_discovery::machine::Machine;
use hub_discovery::manifest::normalize;
use hydra_achievement_files::achievement_files;
use hydra_achievement_files::achievement_game_files::{ACHIEVEMENTS_FILE_NAME, resolve_locations};
use hydra_achievement_files::achievement_games;
use serde::Serialize;

use crate::trophies::{self, Trust};
use crate::{facts, packs, report};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sign {
    Good,
    /// This is where it stops.
    Bad,
    /// Good to know.
    Plain,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub sign: Sign,
    pub title: &'static str,
    pub text: String,
}

/// What a copy's files say it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Copy {
    name: String,
    /// It writes achievements into files.
    writes: bool,
    /// It would, but has no list of them.
    lacks_list: bool,
    /// The file that gave it away.
    by: String,
}

fn copy_of(program: &Path) -> Option<Copy> {
    let there = resolve_locations(program);
    let made = |name: &str, writes: bool, by: &str| Copy {
        name: name.into(),
        writes,
        by: by.into(),
        ..Copy::default()
    };
    if let Some(settings) = there.steam_settings.first() {
        let has_list = there
            .steam_settings
            .iter()
            .any(|d| d.join(ACHIEVEMENTS_FILE_NAME).is_file());
        let by = settings
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        return Some(Copy {
            lacks_list: !has_list,
            ..made("Goldberg hoặc GBE", has_list, &by)
        });
    }
    let mut names: Vec<(String, PathBuf)> = there
        .bases
        .iter()
        .flat_map(|b| std::fs::read_dir(b).into_iter().flatten().flatten())
        .map(|e| (e.file_name().to_string_lossy().to_lowercase(), e.path()))
        .collect();
    names.sort();
    let find = |name: &str| names.iter().find(|n| n.0 == name).map(|n| &n.1);
    if let Some(file) = find("steam_emu.ini") {
        let text = std::fs::read(file).unwrap_or_default();
        let text = String::from_utf8_lossy(&text).to_uppercase();
        let name = ["RUNE", "CODEX", "PLAZA", "SKIDROW", "RELOADED"]
            .into_iter()
            .find(|n| text.contains(n))
            .unwrap_or("Loại dùng steam_emu.ini");
        return Some(made(name, true, "steam_emu.ini"));
    }
    for (file, name) in [
        ("tenoke.ini", "TENOKE"),
        ("onlinefix.ini", "OnlineFix"),
        ("onlinefix64.dll", "OnlineFix"),
        ("sovereign.ini", "SOVEREIGN"),
        ("ali213.ini", "ALI213"),
        ("valve.ini", "ALI213"),
        ("smartsteamemu.ini", "SmartSteamEmu"),
        ("cream_api.ini", "CreamAPI"),
        ("3dmgame.ini", "3DM"),
    ] {
        if find(file).is_some() {
            return Some(made(name, true, file));
        }
    }
    if let Some((file, _)) = names
        .iter()
        .find(|n| n.0.starts_with("goggame-") && n.0.ends_with(".info"))
    {
        return Some(made("Bản GOG", false, file));
    }
    [
        "steam_api64.dll",
        "steam_api.dll",
        "eossdk-win64-shipping.dll",
    ]
    .into_iter()
    .find(|n| find(n).is_some())
    .map(|file| made("Không rõ loại", false, file))
}

fn short(path: &Path, home: Option<&Path>) -> String {
    let text = path.to_string_lossy().into_owned();
    // of a prefix only what is inside it says something
    if let Some(at) = text.find("drive_c") {
        return format!("C:{}", text[at + 7..].replace('/', "\\"));
    }
    match home {
        Some(home) => text.replace(&*home.to_string_lossy(), "~"),
        None => text,
    }
}

fn day(at: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(at)
        .format("%d/%m/%Y %H:%M")
        .to_string()
}

/// One game, step by step.
pub fn of(folder: &Path, machine: Option<&Machine>, title: &str, steam: Option<u64>) -> Vec<Check> {
    let mut out = Vec::new();
    let mut say = |sign, title, text: String| out.push(Check { sign, title, text });
    let home = machine.and_then(|m| m.home.as_deref());
    let name = normalize(title);
    let game = report::gather(folder, machine)
        .into_iter()
        .find(|g| steam.is_some() && g.steam == steam || normalize(&g.title) == name)
        .unwrap_or_default();
    let steam = steam.or(game.steam);
    let own = trophies::all(folder)
        .into_iter()
        .find(|g| steam.is_some() && g.steam == steam || normalize(&g.title) == name);

    let Some(number) = steam else {
        say(
            Sign::Bad,
            "Nhận diện game",
            "Chưa biết đây là game nào trên Steam nên chưa lấy được danh sách thành tựu.".into(),
        );
        return out;
    };
    say(
        Sign::Good,
        "Nhận diện game",
        format!(
            "{}, số {number} trên Steam.",
            own.as_ref().map_or(title, |g| &g.title)
        ),
    );

    let list = trophies::definitions(folder, number);
    if trophies::has_none(folder, number) {
        say(
            Sign::Plain,
            "Danh sách thành tựu",
            "Trên Steam, game này không có thành tựu.".into(),
        );
    } else if list.is_empty() {
        say(
            Sign::Bad,
            "Danh sách thành tựu",
            "Chưa tải được từ Steam. Xem lại mạng rồi bấm Quét toàn bộ.".into(),
        );
    } else {
        say(
            Sign::Good,
            "Danh sách thành tựu",
            format!("Có đủ {} thành tựu.", list.len()),
        );
    }

    if game.store == "Steam" {
        say(
            Sign::Good,
            "Loại bản",
            "Mua trên Steam. Steam tự mở khóa và tự hiện popup.".into(),
        );
    }
    let program = game.executable.as_deref().filter(|p| p.is_file());
    let copy = program.and_then(copy_of);
    let hooked = achievement_games::is_hooked(&number.to_string());
    if game.store != "Steam" {
        match (program, &copy) {
            (None, _) => say(
                Sign::Bad,
                "File chạy của game",
                "Không thấy trên máy này nên không biết bản này thuộc loại gì. Game cài ở máy kia, \
                 hoặc đường dẫn trong Steam đã cũ."
                    .into(),
            ),
            (Some(program), Some(copy)) => {
                say(Sign::Good, "File chạy của game", short(program, home));
                let ending = if copy.lacks_list {
                    "Loại này ghi được thành tựu, nhưng đang thiếu danh sách. Bấm Bật ghi thành tựu."
                } else if copy.writes {
                    "Loại này ghi thành tựu ra file."
                } else {
                    "Không thấy phần nào ghi thành tựu ra file."
                };
                say(
                    if copy.writes { Sign::Good } else { Sign::Bad },
                    "Loại bản",
                    format!("{}, nhận ra nhờ {}. {ending}", copy.name, copy.by),
                );
            }
            (Some(program), None) => {
                say(Sign::Good, "File chạy của game", short(program, home));
                say(
                    Sign::Bad,
                    "Loại bản",
                    "Không thấy lớp giả lập Steam nào cạnh game, nên bản này không ghi thành tựu ra file."
                        .into(),
                );
            }
        }
        let mut files = Vec::new();
        for place in trophies::places(folder, machine)
            .iter()
            .filter(|p| p.steam == number)
        {
            files.extend(trophies::records(folder, place));
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        files.dedup_by(|a, b| a.path == b.path);
        for file in files.iter().take(4) {
            let count =
                achievement_files::parse_checked(&file.path, file.source).map_or(0, |l| l.len());
            let time = std::fs::metadata(&file.path)
                .and_then(|m| m.modified())
                .map_or_else(|_| String::new(), day);
            say(
                if count > 0 { Sign::Good } else { Sign::Plain },
                "File thành tựu",
                format!(
                    "{}. Ghi {count} thành tựu đã đạt, sửa lần cuối {time}.",
                    short(&file.path, home)
                ),
            );
        }
        if files.is_empty() {
            let writes = copy.as_ref().is_some_and(|c| c.writes);
            say(
                if writes { Sign::Plain } else { Sign::Bad },
                "File thành tựu",
                if writes {
                    "Chưa có file nào. Loại này chỉ tạo file khi bạn đạt thành tựu đầu tiên.".into()
                } else {
                    "Đã tìm trong thư mục game, save và các chỗ quen thuộc, không thấy file nào."
                        .into()
                },
            );
        }
        if hooked {
            say(
                if cfg!(windows) {
                    Sign::Good
                } else {
                    Sign::Plain
                },
                "Đọc từ game đang chạy",
                if cfg!(windows) {
                    "Game này được hỗ trợ khi Game Hub đang mở.".into()
                } else {
                    "Game này chỉ được hỗ trợ trên PC.".into()
                },
            );
        }
    }

    let saves = packs::files(&game.places);
    let pack = packs::of(folder, title, steam).filter(|p| !p.goals.is_empty());
    match (&pack, saves.first()) {
        (Some(pack), _) => say(
            Sign::Good,
            "Đọc từ save",
            format!("Đã có bộ {} thành tựu Game Hub.", pack.goals.len()),
        ),
        (None, None) => say(
            Sign::Plain,
            "Đọc từ save",
            "Chưa thấy save của game trên máy này.".into(),
        ),
        (None, Some(_)) => {
            let kind = saves
                .iter()
                .take(8)
                .find_map(|(path, _, _)| facts::read(path, &[]))
                .map(|f| f.kind);
            say(
                Sign::Plain,
                "Đọc từ save",
                match kind {
                    Some(kind) => format!(
                        "Save đọc được ({kind}), chưa có bộ thành tựu. Bấm Quét toàn bộ rồi nhờ Claude soạn."
                    ),
                    None => {
                        "Save có định dạng lạ hoặc bị mã hóa, cần Claude xem báo cáo quét mới biết \
                             soạn được không."
                            .into()
                    }
                },
            );
        }
    }

    if let Some(own) = &own {
        let of = |trust| {
            own.trophies
                .iter()
                .filter(|t| t.trust == Some(trust))
                .count()
        };
        let read = of(Trust::Verified) + of(Trust::Detected) + of(Trust::Reconstructed);
        say(
            if read > 0 { Sign::Good } else { Sign::Plain },
            "Đang có trong Game Hub",
            format!(
                "{read} thành tựu đọc được, {} bạn tự đánh dấu.",
                of(Trust::Manual)
            ),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_says_where_it_stops() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("state");
        std::fs::create_dir_all(&folder).unwrap();
        let game = |name: &str, files: &[(&str, &str)]| {
            let dir = root.path().join("Games").join(name);
            for (file, text) in files.iter().chain(&[("Game.exe", "")]) {
                let file = dir.join(file);
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(file, text).unwrap();
            }
            dir.join("Game.exe")
        };
        let prefix = root.path().join("pfx");
        let library = serde_json::json!([
            {"title": "Rune One", "shop": "steam", "objectId": "11", "prefix": prefix,
             "executable": game("Rune One", &[("steam_api64.dll", ""), ("steam_emu.ini", "### RUNE ###")])},
            {"title": "Bare", "shop": "steam", "objectId": "12", "prefix": prefix,
             "executable": game("Bare", &[("steam_api64.dll", ""), ("steam_settings/steam_appid.txt", "12")])},
            {"title": "Plain", "shop": "steam", "objectId": "13", "prefix": prefix,
             "executable": game("Plain", &[])},
        ]);
        std::fs::write(folder.join("library.json"), library.to_string()).unwrap();
        let kind = |title: &str| {
            of(&folder, None, title, None)
                .into_iter()
                .find(|c| c.title == "Loại bản")
                .unwrap()
        };
        let rune = kind("Rune One");
        assert_eq!(rune.sign, Sign::Good);
        assert!(
            rune.text.starts_with("RUNE, nhận ra nhờ steam_emu.ini"),
            "{}",
            rune.text
        );
        assert!(kind("Bare").text.contains("thiếu danh sách"));
        assert_eq!(kind("Plain").sign, Sign::Bad);
        let nobody = of(&folder, None, "Who", None);
        assert_eq!((nobody.len(), nobody[0].sign), (1, Sign::Bad));

        // its first achievement: only there the folders of Windows are in a
        // prefix, on Windows itself they are the user's own
        if cfg!(windows) {
            return;
        }
        let file = prefix.join("drive_c/users/Public/Documents/Steam/RUNE/11/achievements.ini");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "[A]\nAchieved=1\nUnlockTime=1700000000\n").unwrap();
        let read = of(&folder, None, "Rune One", None)
            .into_iter()
            .find(|c| c.title == "File thành tựu")
            .unwrap();
        assert_eq!(read.sign, Sign::Good, "{}", read.text);
        assert!(
            read.text.contains("RUNE\\11") && read.text.contains("Ghi 1"),
            "{}",
            read.text
        );
    }
}
