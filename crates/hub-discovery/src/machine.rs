//! What is on this computer: Steam libraries, launcher installs, Proton and
//! Wine prefixes, and the user folders of each.
//!
//! Every reader takes the folder to read from, so tests run the Linux and
//! the Windows layouts on fixtures.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::expand::Places;
use crate::manifest::{Game, Manifest, Os};
use crate::shortcuts::Shortcut;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Store {
    Steam,
    Gog,
    Epic,
    Lutris,
    Hydra,
    Folder,
}

#[derive(Clone, Debug)]
pub struct Install {
    pub store: Store,
    /// The store's id (Steam AppID, GOG id, Lutris slug).
    pub id: Option<String>,
    pub title: String,
    pub dir: PathBuf,
}

/// One place games keep user data: the real user, Steam's Flatpak sandbox,
/// or a Wine prefix.
#[derive(Clone, Debug)]
pub struct Environment {
    pub label: String,
    /// Which manifest rules apply.
    pub os: Os,
    pub places: Places,
    /// The only game that uses it, as (store, id, title); `None`: any game.
    pub owner: Option<(Store, String, String)>,
    pub is_prefix: bool,
}

impl Environment {
    /// The Wine prefix it is in: the folder that holds `drive_c`.
    pub fn prefix(&self) -> Option<&Path> {
        self.is_prefix
            .then(|| self.places.get("winDir")?.parent()?.parent())
            .flatten()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Machine {
    pub steam_roots: Vec<PathBuf>,
    pub installs: Vec<Install>,
    pub environments: Vec<Environment>,
    /// The prefixes of games the user added to Steam by hand, by title.
    pub shortcuts: Vec<(String, PathBuf)>,
    /// The user's folder.
    pub home: Option<PathBuf>,
}

/// Every `"…"` token, with `\\` and `\"` undone.
pub fn vdf_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut token = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => token.extend(chars.next()),
                c => token.push(c),
            }
        }
        out.push(token);
    }
    out
}

fn vdf_value(tokens: &[String], key: &str) -> Option<String> {
    tokens
        .windows(2)
        .find(|w| w[0].eq_ignore_ascii_case(key))
        .map(|w| w[1].clone())
}

/// The Steam folder and its libraries, on any drive.
pub fn steam_libraries(steam: &Path) -> Vec<PathBuf> {
    let mut out = vec![steam.to_path_buf()];
    for file in ["steamapps/libraryfolders.vdf", "config/libraryfolders.vdf"] {
        let Ok(text) = std::fs::read_to_string(steam.join(file)) else {
            continue;
        };
        for pair in vdf_tokens(&text).windows(2) {
            let path = PathBuf::from(&pair[1]);
            if pair[0].eq_ignore_ascii_case("path") && path.is_dir() && !same(&out, &path) {
                out.push(path);
            }
        }
    }
    out
}

fn same(list: &[PathBuf], path: &Path) -> bool {
    let real = path.canonicalize().ok();
    list.iter()
        .any(|p| p == path || (real.is_some() && p.canonicalize().ok() == real))
}

pub fn steam_installs(library: &Path) -> Vec<Install> {
    let apps = library.join("steamapps");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&apps).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("appmanifest_") || !name.ends_with(".acf") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let tokens = vdf_tokens(&text);
        let (Some(id), Some(dir)) = (
            vdf_value(&tokens, "appid"),
            vdf_value(&tokens, "installdir"),
        ) else {
            continue;
        };
        let dir = apps.join("common").join(dir);
        if dir.is_dir() {
            out.push(Install {
                store: Store::Steam,
                title: vdf_value(&tokens, "name").unwrap_or_else(|| id.clone()),
                id: Some(id),
                dir,
            });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn windows_places(drive: &Path, home: &Path) -> Places {
    let either = |modern: &str, legacy: &str| {
        let (modern, legacy) = (home.join(modern), home.join(legacy));
        if !modern.exists() && legacy.exists() {
            legacy
        } else {
            modern
        }
    };
    let mut places = Places::default();
    places.folders.extend([
        ("home", home.to_path_buf()),
        ("winDocuments", either("Documents", "My Documents")),
        ("winAppData", either("AppData/Roaming", "Application Data")),
        (
            "winLocalAppData",
            either("AppData/Local", "Local Settings/Application Data"),
        ),
        ("winPublic", drive.join("users/Public")),
        ("winProgramData", drive.join("ProgramData")),
        ("winDir", drive.join("windows")),
        // for a save outside of every folder above
        ("winDrive", drive.to_path_buf()),
    ]);
    places
}

fn linux_places(home: &Path, data: PathBuf, config: PathBuf) -> Places {
    let mut places = Places::default();
    places.folders.extend([
        ("home", home.to_path_buf()),
        ("xdgData", data),
        ("xdgConfig", config),
    ]);
    places
}

/// The environments of a prefix, one per Windows user in it. `prefix` holds
/// `drive_c`, or `pfx` with it.
pub fn prefix_environments(
    prefix: &Path,
    label: &str,
    owner: Option<(Store, String, String)>,
) -> Vec<Environment> {
    let root = if prefix.join("pfx/drive_c").is_dir() {
        prefix.join("pfx")
    } else {
        prefix.to_path_buf()
    };
    let drive = root.join("drive_c");
    let mut users: Vec<PathBuf> = std::fs::read_dir(drive.join("users"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| !e.file_name().eq_ignore_ascii_case("public"))
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    users.sort();
    users
        .into_iter()
        .map(|home| Environment {
            label: label.to_string(),
            os: Os::Windows,
            places: windows_places(&drive, &home),
            owner: owner.clone(),
            is_prefix: true,
        })
        .collect()
}

fn text(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// A game of the Hydra library, with what the user linked to it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LibraryGame {
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub executable: Option<PathBuf>,
    pub prefix: Option<PathBuf>,
}

/// The install folder of an executable: the one the manifest names, else the
/// first above the folders engines put executables in.
pub fn install_root(executable: &Path, names: &[String]) -> Option<PathBuf> {
    const INNER: &[&str] = &[
        "bin", "bin32", "bin64", "binaries", "win32", "win64", "wingdk", "x64", "x86", "retail",
        "game", "release", "system",
    ];
    let folder = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    let named = executable
        .ancestors()
        .skip(1)
        .find(|a| folder(a).is_some_and(|f| names.iter().any(|n| n.to_lowercase() == f)));
    if let Some(root) = named {
        return Some(root.to_path_buf());
    }
    // Unreal: its `Engine` folder lies beside the game's own, at the top
    if let Some(top) = executable
        .ancestors()
        .skip(1)
        .take(6)
        .take_while(|a| a.components().count() > 3 && !is_shared(a))
        .find(|a| a.join("Engine/Binaries").is_dir())
    {
        return Some(top.to_path_buf());
    }
    let mut root = executable.parent()?;
    while folder(root).is_some_and(|f| INNER.contains(&f.as_str())) {
        // a drive or the home folder is never a game's
        match root.parent() {
            Some(up) if up.components().count() > 2 => root = up,
            _ => break,
        }
    }
    Some(root.to_path_buf())
}

/// The install folder of a game's executable, by what is known of the game:
/// where a folder lies that its saves are said to be in, else as above. An
/// executable may lie anywhere below: `PBZ/platform/steam/PBZ.exe` belongs to
/// `PBZ`, where `ProjectPBZ/Saved` is.
pub fn root_of(executable: &Path, game: Option<&Game>) -> Option<PathBuf> {
    let Some(game) = game else {
        return install_root(executable, &[]);
    };
    let firsts: Vec<&str> = game
        .rules
        .iter()
        .filter_map(|r| r.template.strip_prefix("<base>/")?.split('/').next())
        .filter(|f| !f.contains(['<', '*', '?', '[']))
        .collect();
    executable
        .ancestors()
        .skip(1)
        .take(7)
        // a drive or the home folder is never a game's
        .take_while(|a| a.components().count() > 3)
        .find(|a| firsts.iter().any(|f| a.join(f).is_dir()))
        .map(Path::to_path_buf)
        .or_else(|| install_root(executable, &game.install_dirs))
}

/// Folders that hold more than one game's files.
pub fn is_shared(dir: &Path) -> bool {
    const SHARED: &[&str] = &[
        "downloads",
        "desktop",
        "documents",
        "games",
        "program files",
        "program files (x86)",
        "programs",
        "roms",
        "emulators",
        "applications",
        "drive_c",
        "bin",
    ];
    dir.components().count() < 3
        || dir
            .file_name()
            .is_some_and(|n| SHARED.contains(&n.to_string_lossy().to_lowercase().as_str()))
}

/// Stands for the folder of a game that has none of its own.
const NO_FOLDER: &str = "gamehub-no-folder";

impl Machine {
    /// A folder with another game's folder in it is a collection: a program
    /// in it says nothing about which game it is.
    fn drop_collections(&mut self) {
        let dirs: Vec<PathBuf> = self.installs.iter().map(|i| i.dir.clone()).collect();
        for install in &mut self.installs {
            let holds_others = dirs.iter().any(|d| {
                *d != install.dir && d.starts_with(&install.dir) && !d.ends_with(NO_FOLDER)
            });
            if matches!(install.store, Store::Folder | Store::Hydra)
                && (is_shared(&install.dir) || holds_others)
                && !install.dir.ends_with(NO_FOLDER)
            {
                install.dir = install.dir.join(NO_FOLDER);
            }
        }
    }

    /// The library's games: what the user linked says which game a folder
    /// is. Games the manifest doesn't know are added to it.
    pub fn add_library(&mut self, games: &[LibraryGame], manifest: &mut Manifest) {
        for game in games {
            let steam = (game.shop == "steam")
                .then(|| game.object_id.parse::<u64>().ok())
                .flatten();
            let at = steam
                .and_then(|id| manifest.by_steam(id))
                .or_else(|| steam.is_none().then(|| manifest.by_name(&game.title))?);
            let at = at.unwrap_or_else(|| {
                manifest.add(Game {
                    name: game.title.clone(),
                    steam,
                    ..Game::default()
                })
            });
            if let Some(prefix) = &game.prefix {
                for environment in prefix_environments(
                    prefix,
                    &game.title,
                    Some((Store::Hydra, game.object_id.clone(), game.title.clone())),
                ) {
                    let home = environment.places.get("home").cloned();
                    if !self
                        .environments
                        .iter()
                        .any(|e| e.places.get("home").cloned() == home)
                    {
                        self.environments.push(environment);
                    }
                }
            }
            let root = game
                .executable
                .as_deref()
                .and_then(|e| root_of(e, Some(&manifest.games[at])))
                .filter(|r| r.is_dir());
            if let Some(dir) = root
                && !self
                    .installs
                    .iter()
                    .any(|i| same(std::slice::from_ref(&i.dir), &dir))
            {
                self.installs.push(Install {
                    store: Store::Hydra,
                    id: steam.map(|id| id.to_string()),
                    title: game.title.clone(),
                    dir,
                });
            }
        }
        self.drop_collections();
    }

    /// Games the user added to Steam by hand. The name is the user's: it
    /// says whose prefix it is when the game list has it, else the prefix
    /// may be any game's and the name is only one more game to look for.
    pub fn add_shortcuts(&mut self, list: &[Shortcut], manifest: &mut Manifest) {
        for shortcut in list {
            let folder = self.steam_roots.iter().find_map(|root| {
                let path = root.join(format!("steamapps/compatdata/{}", shortcut.id));
                path.join("pfx/drive_c").is_dir().then(|| path.join("pfx"))
            });
            let Some(prefix) = folder else {
                // an emulator, a Linux game, or not played yet: still a game
                // that can be asked about by its name
                if manifest.by_name(&shortcut.title).is_none() {
                    manifest.add(Game {
                        name: shortcut.title.clone(),
                        ..Game::default()
                    });
                }
                continue;
            };
            self.shortcuts
                .push((shortcut.title.clone(), prefix.clone()));
            let known = manifest.by_name(&shortcut.title);
            if known.is_none() {
                manifest.add(Game {
                    name: shortcut.title.clone(),
                    ..Game::default()
                });
            }
            for environment in &mut self.environments {
                if known.is_some() && environment.prefix() == Some(&prefix) {
                    environment.owner = Some((
                        Store::Folder,
                        shortcut.id.to_string(),
                        shortcut.title.clone(),
                    ));
                }
            }
            let dir = shortcut
                .command
                .lines()
                .next()
                .map(|exe| PathBuf::from(exe.trim_matches('"')))
                .and_then(|exe| root_of(&exe, known.map(|at| &manifest.games[at])))
                .filter(|d| d.is_dir() && d.components().count() > 3)
                // no folder of its own: still a game the user has
                .unwrap_or_else(|| prefix.join("drive_c").join(NO_FOLDER));
            if !self
                .installs
                .iter()
                .any(|i| i.title == shortcut.title && i.dir == dir)
            {
                self.installs.push(Install {
                    store: Store::Folder,
                    id: None,
                    title: shortcut.title.clone(),
                    dir,
                });
            }
        }
        self.drop_collections();
    }

    fn add_steam(&mut self, steam: &Path) {
        if !steam.join("steamapps").is_dir() || same(&self.steam_roots, steam) {
            return;
        }
        self.steam_roots.push(steam.to_path_buf());
        for library in steam_libraries(steam) {
            let installs = steam_installs(&library);
            let compatdata = library.join("steamapps/compatdata");
            for entry in std::fs::read_dir(&compatdata)
                .into_iter()
                .flatten()
                .flatten()
            {
                let id = entry.file_name().to_string_lossy().to_string();
                let Ok(number) = id.parse::<u64>() else {
                    continue;
                };
                // Steam numbers non-Steam shortcuts from 2^31 up; the number
                // says nothing about which game it is.
                let shortcut = number >= 1 << 31;
                let title = installs
                    .iter()
                    .find(|i| i.id.as_deref() == Some(&id))
                    .map_or_else(String::new, |i| i.title.clone());
                let owner = (!shortcut && number != 0).then(|| (Store::Steam, id.clone(), title));
                let label = if shortcut {
                    format!("Proton (non-Steam {id})")
                } else {
                    format!("Proton {id}")
                };
                self.environments
                    .extend(prefix_environments(&entry.path(), &label, owner));
            }
            self.installs.extend(installs);
        }
    }

    /// Heroic's GOG and Epic games, and each game's prefix.
    fn add_heroic(&mut self, config: &Path) {
        let mut games: Vec<(Store, String, String, PathBuf)> = Vec::new();
        if let Some(list) = read_json(&config.join("gog_store/installed.json")) {
            for game in list
                .get("installed")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                if let (Some(id), Some(dir)) = (text(game, "appName"), text(game, "install_path")) {
                    let title = Path::new(&dir)
                        .file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().to_string());
                    games.push((Store::Gog, id, title, PathBuf::from(dir)));
                }
            }
        }
        for file in [
            config.join("legendaryConfig/legendary/installed.json"),
            config.join("../legendary/installed.json"),
        ] {
            if let Some(Value::Object(list)) = read_json(&file) {
                for (id, game) in list {
                    if let (Some(title), Some(dir)) =
                        (text(&game, "title"), text(&game, "install_path"))
                        && !games.iter().any(|g| g.1 == id)
                    {
                        games.push((Store::Epic, id, title, PathBuf::from(dir)));
                    }
                }
            }
        }
        for (store, id, title, dir) in games {
            let prefix = read_json(&config.join("GamesConfig").join(format!("{id}.json")))
                .and_then(|c| text(c.get(&id)?, "winePrefix"));
            if let Some(prefix) = prefix {
                self.environments.extend(prefix_environments(
                    Path::new(&prefix),
                    &format!("Heroic {title}"),
                    Some((store, id.clone(), title.clone())),
                ));
            }
            if dir.is_dir() {
                self.installs.push(Install {
                    store,
                    id: Some(id),
                    title,
                    dir,
                });
            }
        }
    }

    /// Lutris writes one YAML file per game: `<slug>-<timestamp>.yml`.
    fn add_lutris(&mut self, games: &Path) {
        for entry in std::fs::read_dir(games).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().to_string();
            let Some(stem) = file.strip_suffix(".yml") else {
                continue;
            };
            let slug = stem
                .rsplit_once('-')
                .filter(|(_, n)| n.len() > 6 && n.chars().all(|c| c.is_ascii_digit()))
                .map_or(stem, |(slug, _)| slug)
                .to_string();
            let Some(config) = std::fs::read_to_string(entry.path())
                .ok()
                .and_then(|t| serde_yaml_ng::from_str::<Value>(&t).ok())
            else {
                continue;
            };
            let Some(game) = config.get("game") else {
                continue;
            };
            let title = slug.replace('-', " ");
            if let Some(prefix) = text(game, "prefix") {
                self.environments.extend(prefix_environments(
                    Path::new(&prefix),
                    &format!("Lutris {title}"),
                    Some((Store::Lutris, slug.clone(), title.clone())),
                ));
            }
            let dir = text(game, "exe").and_then(|e| Path::new(&e).parent().map(Path::to_path_buf));
            if let Some(dir) = dir.filter(|d| d.is_dir()) {
                self.installs.push(Install {
                    store: Store::Lutris,
                    id: Some(slug),
                    title,
                    dir,
                });
            }
        }
    }

    /// Folders the user picked: each folder in them may be a game.
    pub fn add_folder(&mut self, dir: &Path) {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() && !self.installs.iter().any(|i| i.dir == path) {
                self.installs.push(Install {
                    store: Store::Folder,
                    id: None,
                    title: entry.file_name().to_string_lossy().to_string(),
                    dir: path,
                });
            }
        }
    }

    /// A Linux desktop, Bazzite included, whose home is `home`.
    pub fn linux(home: &Path) -> Machine {
        let mut out = Machine {
            home: Some(home.to_path_buf()),
            ..Machine::default()
        };
        out.environments.push(Environment {
            label: "Linux".into(),
            os: Os::Linux,
            places: linux_places(home, home.join(".local/share"), home.join(".config")),
            owner: None,
            is_prefix: false,
        });
        let sandbox = home.join(".var/app/com.valvesoftware.Steam");
        if sandbox.is_dir() {
            out.environments.push(Environment {
                label: "Steam Flatpak".into(),
                os: Os::Linux,
                places: linux_places(
                    &sandbox,
                    sandbox.join(".local/share"),
                    sandbox.join(".config"),
                ),
                owner: None,
                is_prefix: false,
            });
        }
        for steam in [
            home.join(".local/share/Steam"),
            home.join(".steam/root"),
            home.join(".steam/steam"),
            sandbox.join(".local/share/Steam"),
            sandbox.join("data/Steam"),
        ] {
            out.add_steam(&steam);
        }
        out.add_heroic(&home.join(".config/heroic"));
        out.add_heroic(&home.join(".var/app/com.heroicgameslauncher.hgl/config/heroic"));
        for lutris in [
            ".config/lutris/games",
            ".local/share/lutris/games",
            ".var/app/net.lutris.Lutris/config/lutris/games",
            ".var/app/net.lutris.Lutris/data/lutris/games",
        ] {
            out.add_lutris(&home.join(lutris));
        }
        // Hydra's prefixes are named by the game's Steam id.
        let prefixes = ["gamehub", "hydralauncher-native"]
            .map(|app| home.join(".config").join(app).join("wine-prefixes"));
        for entry in prefixes
            .iter()
            .flat_map(std::fs::read_dir)
            .flatten()
            .flatten()
        {
            let id = entry.file_name().to_string_lossy().to_string();
            if id.parse::<u64>().is_ok() {
                out.environments.extend(prefix_environments(
                    &entry.path(),
                    &format!("Hydra {id}"),
                    Some((Store::Hydra, id, String::new())),
                ));
            }
        }
        out
    }

    /// A Windows user whose drive is `drive` and home `home`, without the
    /// registry (which [`Machine::current`] adds).
    pub fn windows(drive: &Path, home: &Path, steam: Option<&Path>) -> Machine {
        let mut out = Machine {
            home: Some(home.to_path_buf()),
            ..Machine::default()
        };
        out.environments.push(Environment {
            label: "Windows".into(),
            os: Os::Windows,
            places: windows_places(drive, home),
            owner: None,
            is_prefix: false,
        });
        if let Some(steam) = steam {
            out.add_steam(steam);
        }
        let epic = drive.join("ProgramData/Epic/EpicGamesLauncher/Data/Manifests");
        for entry in std::fs::read_dir(epic).into_iter().flatten().flatten() {
            if entry.path().extension().is_none_or(|e| e != "item") {
                continue;
            }
            let Some(item) = read_json(&entry.path()) else {
                continue;
            };
            if let (Some(title), Some(dir)) =
                (text(&item, "DisplayName"), text(&item, "InstallLocation"))
                && Path::new(&dir).is_dir()
            {
                out.installs.push(Install {
                    store: Store::Epic,
                    id: text(&item, "AppName"),
                    title,
                    dir: PathBuf::from(dir),
                });
            }
        }
        out
    }

    /// This computer.
    #[cfg(not(windows))]
    pub fn current() -> Option<Machine> {
        Some(Machine::linux(&dirs::home_dir()?))
    }

    /// This computer. Known folders come from Windows, so Documents moved to
    /// OneDrive or another drive are found.
    #[cfg(windows)]
    pub fn current() -> Option<Machine> {
        use known_folders::{KnownFolder, get_known_folder_path as known};
        use winreg::RegKey;
        use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

        let home = dirs::home_dir()?;
        let drive =
            PathBuf::from(std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into()) + "\\");
        let steam: Option<String> = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey(r"Software\Valve\Steam")
            .and_then(|k| k.get_value("SteamPath"))
            .ok();
        let mut out = Machine::windows(&drive, &home, steam.as_deref().map(Path::new));
        let places = &mut out.environments[0].places.folders;
        for (key, folder) in [
            ("winDocuments", KnownFolder::Documents),
            ("winAppData", KnownFolder::RoamingAppData),
            ("winLocalAppData", KnownFolder::LocalAppData),
            ("winProgramData", KnownFolder::ProgramData),
            ("winPublic", KnownFolder::Public),
            ("winSavedGames", KnownFolder::SavedGames),
        ] {
            if let Some(path) = known(folder) {
                places.insert(key, path);
            }
        }
        if let Ok(games) =
            RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\WOW6432Node\GOG.com\Games")
        {
            for id in games.enum_keys().flatten() {
                let Ok(game) = games.open_subkey(&id) else {
                    continue;
                };
                let title = game.get_value("gameName").unwrap_or_else(|_| id.clone());
                if let Ok(dir) = game.get_value::<String, _>("path")
                    && Path::new(&dir).is_dir()
                {
                    out.installs.push(Install {
                        store: Store::Gog,
                        id: Some(id),
                        title,
                        dir: PathBuf::from(dir),
                    });
                }
            }
        }
        Some(out)
    }
}
