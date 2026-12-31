//! Where a game's stand-in for Steam writes besides the usual folders: what
//! its settings say, beside the game, or under the game's name. Folders of
//! this one game only; which of their files count is decided by their
//! content.

use std::path::{Path, PathBuf};

use hydra_achievement_files::achievement_files::Folders;
use hydra_achievement_files::achievement_game_files::resolve_locations;

/// The names Rockstar's games have in the folders of a stand-in for their
/// Social Club, which knows no numbers.
const BY_NAME: &[(u64, &[&str])] = &[
    (1174180, &["RDR2", "Red Dead Redemption 2"]),
    (2668510, &["RDR", "Red Dead Redemption"]),
    (271590, &["GTA V", "GTAV", "Grand Theft Auto V"]),
    (3240220, &["GTAV Enhanced", "GTA V Enhanced"]),
    (12210, &["GTA IV", "GTAIV", "Grand Theft Auto IV"]),
    (204100, &["Max Payne 3"]),
    (110800, &["LA Noire", "L.A. Noire"]),
    (12200, &["Bully", "Bully Scholarship Edition"]),
];

/// A Windows path of a settings file, where it really is.
fn unfold(text: &str, folders: &Folders, prefix: Option<&Path>, beside: &Path) -> Option<PathBuf> {
    let text = text.trim().trim_matches('"').replace('/', "\\");
    if text.is_empty() {
        return None;
    }
    let public = folders.public_documents.parent()?;
    let profile = folders.documents.parent()?;
    let drive = prefix.map(|p| p.join("drive_c"));
    let mut roots: Vec<(&str, PathBuf)> = vec![
        ("%public%", public.to_path_buf()),
        ("%systemdrive%\\users\\public", public.to_path_buf()),
        ("c:\\users\\public", public.to_path_buf()),
        ("%appdata%", folders.app_data.clone()),
        ("%localappdata%", folders.local_app_data.clone()),
        ("%programdata%", folders.program_data.clone()),
        ("%userprofile%", profile.to_path_buf()),
    ];
    if let Some(drive) = drive {
        roots.push(("%systemdrive%", drive.clone()));
        roots.push(("c:", drive));
    }
    let lower = text.to_lowercase();
    let join = |base: &Path, rest: &str| {
        rest.split('\\')
            .filter(|p| !p.is_empty() && *p != ".")
            .fold(base.to_path_buf(), |path, part| path.join(part))
    };
    for (name, root) in roots {
        if lower.starts_with(name) && text.is_char_boundary(name.len()) {
            return Some(join(&root, &text[name.len()..]));
        }
    }
    if text.contains('%') {
        return None;
    }
    if text.as_bytes().get(1) == Some(&b':') {
        return cfg!(windows).then(|| PathBuf::from(&text));
    }
    Some(join(beside, &text))
}

/// `key=value` of an ini file, whatever its section.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name.trim().eq_ignore_ascii_case(key) && !value.trim().is_empty()).then(|| value.trim())
    })
}

/// The folders that are there now.
pub fn folders(
    steam: u64,
    executable: Option<&Path>,
    own: &Folders,
    prefix: Option<&Path>,
) -> Vec<PathBuf> {
    let id = steam.to_string();
    let mut out: Vec<PathBuf> = Vec::new();
    for (base, names) in [
        (
            &own.public_documents,
            &["Steam/CPY", "Steam/RLD!", "Steam/TENOKE"][..],
        ),
        (
            &own.app_data,
            &["Steam/RUNE", "Steam/RLD!", "Steam/CPY"][..],
        ),
        (&own.documents, &["DARKSiDERS", "SkidRow", "TENOKE"][..]),
    ] {
        out.extend(names.iter().map(|n| base.join(n).join(&id)));
    }
    for (_, names) in BY_NAME.iter().filter(|(number, _)| *number == steam) {
        let club = own.app_data.join("Goldberg SocialClub Emu Saves");
        out.extend(names.iter().map(|n| club.join(n)));
    }
    if let Some(program) = executable.filter(|p| p.is_file()) {
        let there = resolve_locations(program);
        for base in &there.bases {
            // a portable copy keeps the tree beside its settings
            for tree in ["RUNE", "CODEX", "CPY", "TENOKE"] {
                out.push(base.join("Documents/Steam").join(tree).join(&id));
                out.push(base.join("Steam").join(tree).join(&id));
                out.push(base.join(tree).join(&id));
            }
            for name in ["steam_emu.ini", "cpy.ini", "tenoke.ini"] {
                let Ok(text) = std::fs::read(base.join(name)) else {
                    continue;
                };
                let text = String::from_utf8_lossy(&text);
                let said = text
                    .lines()
                    .find_map(|l| l.split_once("data is stored at"))
                    .map(|(_, at)| at.trim().trim_end_matches(['#', ' ']))
                    .or_else(|| value(&text, "SavePath"));
                if let Some(at) = said.and_then(|s| unfold(s, own, prefix, base)) {
                    // it ends in the number, or in a word that stands for it
                    let is_number = at.file_name().is_some_and(|n| n == id.as_str());
                    if is_number {
                        out.push(at);
                    } else {
                        out.push(at.join(&id));
                        out.extend(at.parent().map(|p| p.join(&id)));
                    }
                }
            }
        }
        for settings in &there.steam_settings {
            for name in ["configs.user.ini", "local_save.txt"] {
                let Ok(text) = std::fs::read_to_string(settings.join(name)) else {
                    continue;
                };
                let beside = settings.parent().unwrap_or(settings);
                let moved = if name == "local_save.txt" {
                    text.lines().next()
                } else {
                    value(&text, "local_save_path")
                };
                if let Some(at) = moved.and_then(|m| unfold(m, own, prefix, beside)) {
                    out.push(at.join(&id));
                }
                if let Some(renamed) = value(&text, "saves_folder_name") {
                    out.push(own.app_data.join(renamed).join(&id));
                }
            }
        }
    }
    out.retain(|p| p.is_dir());
    // Windows doesn't tell `Users` from `users`
    let name = |p: &PathBuf| {
        let whole: PathBuf = p.components().collect();
        let text = whole.to_string_lossy().into_owned();
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    out.sort_by_key(name);
    out.dedup_by_key(|p| name(p));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_that_send_it_elsewhere_are_followed() {
        let root = tempfile::tempdir().unwrap();
        let prefix = root.path().join("pfx");
        let own = Folders::wine(&prefix, "");
        let game = root.path().join("Game");
        let make = |path: PathBuf| {
            std::fs::create_dir_all(&path).unwrap();
            path
        };
        make(game.join("steam_settings"));
        for (name, text) in [
            ("Game.exe", ""),
            ("steam_api64.dll", ""),
            (
                "steam_emu.ini",
                "### Game data is stored at %SystemDrive%\\Users\\Public\\Documents\\Mine\\<appid>\n[Settings]\n",
            ),
            (
                "steam_settings/configs.user.ini",
                "[user::saves]\nlocal_save_path=./kept\n",
            ),
        ] {
            std::fs::write(game.join(name), text).unwrap();
        }
        let wanted = [
            make(own.public_documents.join("Mine/77")),
            make(game.join("kept/77")),
            make(own.app_data.join("Steam/RUNE/77")),
        ];
        make(own.app_data.join("Steam/RUNE/78"));
        let found = folders(77, Some(&game.join("Game.exe")), &own, Some(&prefix));
        assert_eq!(found.len(), 3, "{found:?}");
        // the same folder, however it is written
        let real = |p: &PathBuf| std::fs::canonicalize(p).unwrap();
        let found: Vec<PathBuf> = found.iter().map(real).collect();
        assert!(wanted.iter().all(|w| found.contains(&real(w))), "{found:?}");
        let club = make(own.app_data.join("Goldberg SocialClub Emu Saves/RDR2"));
        assert_eq!(folders(1174180, None, &own, Some(&prefix)), [club]);
    }
}
