//! What a file is, so that caches, logs and temporary files never reach a
//! backup and settings and mods only do when the user asks.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FileKind {
    Save,
    SaveBackup,
    Config,
    Mod,
    Cache,
    ShaderCache,
    Log,
    CrashDump,
    Temp,
    /// A program or a library: part of a game, of Proton or of Steam, and
    /// never a save. Not disposable either: nothing here may delete it.
    Program,
    Unknown,
}

impl FileKind {
    /// Whether a backup of a save location takes it. Unknown files count:
    /// leaving out part of a save is worse than keeping one file too many.
    pub fn is_progress(self) -> bool {
        matches!(self, Self::Save | Self::SaveBackup | Self::Unknown)
    }

    /// Made again by the game: never uploaded.
    pub fn is_disposable(self) -> bool {
        matches!(
            self,
            Self::Cache | Self::ShaderCache | Self::Log | Self::CrashDump | Self::Temp
        )
    }
}

/// `steam.dll`, `libfoo.so.6`; `file` in lowercase.
fn is_program(file: &str) -> bool {
    const PROGRAMS: &[&str] = &["exe", "dll", "so", "sys", "drv", "ocx", "asi"];
    let Some((stem, extension)) = file.rsplit_once('.') else {
        return false;
    };
    if stem.is_empty() {
        return false;
    }
    if PROGRAMS.contains(&extension) {
        return true;
    }
    // `libfoo.so.6`, `libfoo.so.1.2.3`
    let mut rest = file;
    while let Some((before, last)) = rest.rsplit_once('.') {
        if last == "so" {
            return !before.is_empty();
        }
        if last.is_empty() || !last.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        rest = before;
    }
    false
}

/// What the manifest says about the path a file is under.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    pub save: bool,
    pub config: bool,
}

const CONFIG_EXTENSIONS: &[&str] = &["ini", "cfg", "conf", "config", "settings"];
const CONFIG_STEMS: &[&str] = &[
    "config",
    "settings",
    "options",
    "graphics",
    "graphicsconfig",
    "gameusersettings",
    "input",
    "keybindings",
    "prefs",
    "preferences",
];

fn by_folder(folder: &str) -> Option<FileKind> {
    Some(match folder {
        "shadercache" | "shader_cache" | "shaders_cache" | "d3dscache" | "dxcache" | "glcache"
        | "pipelinecache" | "gpucache" => FileKind::ShaderCache,
        "cache" | "caches" | "webcache" | "code cache" | "httpcache" => FileKind::Cache,
        "logs" | "log" => FileKind::Log,
        "crashes" | "crashdumps" | "crashreports" | "crashreportclient" | "minidumps"
        | "crashpad" | "krash" | "crashreport" | "crash reports" => FileKind::CrashDump,
        // `PBZCrashes`, `MyGameCrashes`
        _ if folder.ends_with("crashes") || folder.ends_with("crashdump") => FileKind::CrashDump,
        "temp" | "tmp" => FileKind::Temp,
        "mods" | "workshop" => FileKind::Mod,
        _ => return None,
    })
}

const SETTINGS_FOLDERS: &[&str] = &[
    "settings",
    "config",
    "configs",
    "configuration",
    "options",
    "preferences",
];
/// Names that are this device's screen, sound and keys and nothing else.
const SETTINGS_STEMS: &[&str] = &[
    "config",
    "options",
    "graphics",
    "graphicsconfig",
    "input",
    "inputs",
    "controls",
    "keybindings",
    "keybinds",
    "bindings",
    "prefs",
    "preferences",
    "video",
    "display",
    "audio",
    "resolution",
    "renderer",
    "engine",
];

/// Settings of one device, also inside a save folder: another device has
/// another screen and other keys, so they never travel with a save.
pub fn is_settings(relative: &str) -> bool {
    let lower = relative.to_lowercase().replace('\\', "/");
    let mut folders: Vec<&str> = lower.split('/').collect();
    let file = folders.pop().unwrap_or("");
    let (stem, extension) = file.rsplit_once('.').unwrap_or((file, ""));
    // a save folder below the settings' is one again
    if let Some(at) = folders.iter().rposition(|f| SETTINGS_FOLDERS.contains(f))
        && !folders[at..].iter().any(|f| is_save_folder(f))
    {
        return true;
    }
    if stem.starts_with("save") || stem.starts_with("autosave") {
        return false;
    }
    let plain = stem.replace(['_', '-', ' '], "");
    let written_as = matches!(
        extension,
        "" | "ini"
            | "cfg"
            | "conf"
            | "config"
            | "settings"
            | "xml"
            | "json"
            | "sav"
            | "txt"
            | "toml"
            | "yaml"
            | "yml"
    );
    written_as && (plain.ends_with("settings") || SETTINGS_STEMS.contains(&plain.as_str()))
}

/// `relative` is the path below the location, with `/` or `\\`.
pub fn classify(relative: &str, tags: Tags) -> FileKind {
    let lower = relative.to_lowercase().replace('\\', "/");
    let mut folders: Vec<&str> = lower.split('/').collect();
    let file = folders.pop().unwrap_or("");
    let (stem, extension) = file.rsplit_once('.').unwrap_or((file, ""));

    // whatever a rule says of the folder it is in
    // Steam's own notes of what it keeps: only it reads them, and alone they are
    // no save
    if matches!(file, "remotecache.vdf" | "steam_autocloud.vdf") {
        return FileKind::Cache;
    }
    if is_program(file) {
        return FileKind::Program;
    }
    match extension {
        "tmp" | "temp" | "partial" | "crdownload" | "lock" => return FileKind::Temp,
        "log" => return FileKind::Log,
        "dmp" | "mdmp" => return FileKind::CrashDump,
        "upipelinecache" | "ushaderprecache" | "dxvk-cache" => return FileKind::ShaderCache,
        // Unreal's record of which shaders it built and sent
        _ if file.starts_with("psoupload") || file.contains("pipelinecache") => {
            return FileKind::ShaderCache;
        }
        _ if file.ends_with('~') => return FileKind::Temp,
        _ => {}
    }
    if let Some(kind) = folders.iter().find_map(|f| by_folder(f)) {
        return kind;
    }
    if tags.config && !tags.save || is_settings(relative) {
        return FileKind::Config;
    }
    let config = CONFIG_EXTENSIONS.contains(&extension) || CONFIG_STEMS.contains(&stem);
    if config && !(tags.save && !tags.config) {
        return FileKind::Config;
    }
    // which mods are on: beside the saves, written at every start
    if matches!(stem, "enabledmods" | "modlist" | "loadorder") {
        return FileKind::Mod;
    }
    let saved = tags.save || has_save_shape(&folders, file);
    let backup = matches!(extension, "bak" | "backup" | "old")
        || folders.iter().any(|f| matches!(*f, "backup" | "backups"));
    match (saved, backup) {
        (true, true) => FileKind::SaveBackup,
        (true, false) => FileKind::Save,
        _ => FileKind::Unknown,
    }
}

pub fn is_save_folder(name: &str) -> bool {
    matches!(
        name.to_lowercase().replace([' ', '_', '-'], "").as_str(),
        "save"
            | "saves"
            | "saved"
            | "savegame"
            | "savegames"
            | "savedgames"
            | "savedata"
            | "savefiles"
            | "slots"
            | "wgs"
    )
}

/// The name or a folder says it is a save.
fn has_save_shape(folders: &[&str], file: &str) -> bool {
    let name = file.split('.').next().unwrap_or("");
    file.split('.').skip(1).any(|e| {
        matches!(
            e,
            "sav" | "save" | "savegame" | "sl2" | "es3" | "slot" | "savedata"
        )
    }) || name.starts_with("save")
        || name.starts_with("autosave")
        || name.starts_with("quicksave")
        || folders.iter().any(|f| is_save_folder(f))
}

/// Whether a file nobody has a rule for looks like a save.
pub fn looks_like_save(relative: &str) -> bool {
    matches!(
        classify(relative, Tags::default()),
        FileKind::Save | FileKind::SaveBackup
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_never_count_as_a_save() {
        let save = Tags {
            save: true,
            config: false,
        };
        for path in [
            "Settings/system.xml",
            "SaveGames/GameUserSettings.sav",
            "SaveGames/EnhancedInputUserSettings.sav",
            "video.ini",
            "76561/config/controls.json",
            "Options",
        ] {
            assert!(!classify(path, save).is_progress(), "{path}");
            assert!(!classify(path, Tags::default()).is_progress(), "{path}");
        }
        for path in [
            "Profiles/A1B2/SRDR30000",
            "Profiles/A1B2/profile.dat",
            "SaveGames/ArchiveSaveFile.1.sav",
            "config/saves/slot1.dat",
            "savesettings.sav",
            "user1.dat",
        ] {
            assert!(classify(path, save).is_progress(), "{path}");
        }
    }

    #[test]
    fn steams_notes_are_no_save() {
        let save = Tags {
            save: true,
            config: false,
        };
        assert!(!classify("remotecache.vdf", save).is_progress());
        assert!(!classify("Saves/steam_autocloud.vdf", save).is_progress());
        assert!(classify("remote/slot/data.save", save).is_progress());
    }

    #[test]
    fn a_program_is_never_a_save() {
        let save = Tags {
            save: true,
            config: false,
        };
        for path in [
            "Saved/SaveGames/steam.dll",
            "Saved\\SaveGames\\Steam.DLL",
            "save.exe",
            "libsteam_api.so",
            "libfoo.so.6",
            "libfoo.so.1.2.3",
            "win32k.sys",
            "winepulse.drv",
            "a.ocx",
            "plugins/x.asi",
        ] {
            for tags in [save, Tags::default()] {
                let kind = classify(path, tags);
                assert_eq!(kind, FileKind::Program, "{path}");
                assert!(!kind.is_progress() && !kind.is_disposable(), "{path}");
            }
        }
        // Need for Speed calls its slots `1`, `2`
        for path in ["1", "SaveGame/1", "slot.so.sav", "also.dat", "save.1"] {
            assert!(classify(path, save).is_progress(), "{path}");
        }
    }

    #[test]
    fn what_unreal_leaves_behind_is_no_save() {
        let save = Tags {
            save: true,
            config: false,
        };
        for path in [
            "Saved/PBZCrashes/a.dat",
            "Saved/Krash/x.bin",
            "Saved/PSOUploadEnv.txt",
            "Saved/PBZ_PCD3D_SM6.upipelinecache",
            "Saved/Config/CrashReportClient/x.ini",
        ] {
            assert_ne!(classify(path, save), FileKind::Save, "{path}");
        }
        assert_eq!(classify("Saved/SaveGames/slot1.sav", save), FileKind::Save);
    }
}
