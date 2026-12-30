//! Which running programs are games, whatever started them.

use std::path::{Path, PathBuf};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::learned::Learned;
use crate::machine::Install;
use crate::manifest::normalize;

#[derive(Clone, Debug, Default)]
pub struct Process {
    pub pid: u32,
    pub parent: Option<u32>,
    pub name: String,
    /// The game's own file: for a Windows game on Linux, the `.exe` and not
    /// Wine's loader.
    pub executable: Option<PathBuf>,
    /// Steam puts it in the environment of everything it starts.
    pub steam_app: Option<u64>,
    /// The game the user added to Steam by hand that it belongs to.
    pub shortcut: Option<u32>,
    /// The Wine prefix it runs in: the folder that holds `drive_c`.
    pub prefix: Option<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Launcher,
    /// Crash reporters, anti-cheat, Wine's own services, the desktop.
    Helper,
    Other,
}

const LAUNCHERS: &[&str] = &[
    "steam",
    "steamwebhelper",
    "steamservice",
    "epicgameslauncher",
    "epicwebhelper",
    "galaxyclient",
    "galaxyclienthelper",
    "galaxycommunication",
    "eadesktop",
    "ealauncher",
    "eabackgroundservice",
    "origin",
    "upc",
    "ubisoftconnect",
    "uplaywebcore",
    "battlenet",
    "agent",
    "xboxpcapp",
    "gamingservices",
    "itch",
    "heroic",
    "legendary",
    "gogdl",
    "nile",
    "lutris",
    "hydra",
    "hydraneo",
    "gamehub",
    "bottles",
    "playnitedesktopapp",
    "playnitefullscreenapp",
    "rockstarservice",
    "launcherpatcher",
    "riotclientservices",
    "riotclientux",
    "minecraftlauncher",
    "prismlauncher",
];
const HELPERS: &[&str] = &[
    "unitycrashhandler64",
    "unitycrashhandler32",
    "crashreportclient",
    "crashpadhandler",
    "easyanticheat",
    "easyanticheateos",
    "beservice",
    "bedaisy",
    "gameoverlayui",
    "wineserver",
    "wine",
    "wine64",
    "winepreloader",
    "wine64preloader",
    "winedevice",
    "services",
    "plugplay",
    "svchost",
    "rpcss",
    "explorer",
    "tabtip",
    "conhost",
    "xalia",
    "pressurevessel",
    "pvadverb",
    "proton",
    "reaper",
    "gamescope",
    "gamemoderun",
    "mangohud",
    "umurun",
    "bash",
    "sh",
    "python3",
    "cefsharpbrowsersubprocess",
    // other programs' windows and what runs beside a game
    "msedgewebview2",
    "msedge",
    "chrome",
    "firefox",
    "brave",
    "opera",
    "spotify",
    "discord",
    "slack",
    "telegram",
    "zalo",
    "zalocall",
    "claude",
    "obs64",
    "nvidiaoverlay",
    "nvidiaapp",
    "nvcontainer",
    "wemod",
    "msiafterburner",
    "rtss",
    "lghub",
    "razersynapse",
    "dxsetup",
    "vcredistx64",
    "vcredistx86",
    "gamehubstore",
    "gamehubsync",
    "rclone",
    "7z",
    "7zz",
    "7zzs",
    "msiexec",
];

pub fn role(name: &str) -> Role {
    let lower = name.to_lowercase();
    let key = normalize(lower.strip_suffix(".exe").unwrap_or(&lower));
    if LAUNCHERS.contains(&key.as_str()) {
        Role::Launcher
    } else if HELPERS.contains(&key.as_str()) || is_installer(name) {
        Role::Helper
    } else {
        Role::Other
    }
}

/// A program that puts a game on the disk, or takes it off.
pub fn is_installer(name: &str) -> bool {
    let lower = name.to_lowercase();
    // Inno Setup goes on as "setup.tmp", or "is-1ab2c.tmp"
    if lower.ends_with(".tmp") {
        return true;
    }
    let key = normalize(lower.strip_suffix(".exe").unwrap_or(&lower));
    [
        "setup", "install", "unins", "vcredist", "dotnetfx", "quicksfv", "unarc",
    ]
    .iter()
    .any(|start| key.starts_with(start))
        || ["setup", "installer", "setupx64", "setupx86"]
            .iter()
            .any(|end| key.ends_with(end))
}

/// Without what belongs to an installation: the installer runs under the
/// game's name, in its prefix, and starts programs of its own.
pub fn without_installs(processes: &[Process]) -> Vec<Process> {
    let installers: Vec<&Process> = processes.iter().filter(|p| is_installer(&p.name)).collect();
    let is_part = |process: &Process| {
        installers.iter().any(|i| {
            i.pid == process.pid
                || process.parent == Some(i.pid)
                || i.shortcut.is_some() && i.shortcut == process.shortcut
                || i.prefix.is_some() && i.prefix == process.prefix
        })
    };
    processes.iter().filter(|p| !is_part(p)).cloned().collect()
}

/// The Linux path of a Windows path Wine shows: `Z:` is the whole disk, the
/// other drives are folders of the prefix.
pub fn wine_path(path: &str, prefix: Option<&Path>) -> Option<PathBuf> {
    let (drive, rest) = path.split_once(':')?;
    if drive.len() != 1 || !drive.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let rest = rest.replace('\\', "/");
    if drive.eq_ignore_ascii_case("z") {
        return Some(PathBuf::from(rest));
    }
    let drive = drive.to_lowercase();
    let root = prefix?;
    let linked = root.join("dosdevices").join(format!("{drive}:"));
    // (on Windows itself "c:" would be the real drive)
    let base = if cfg!(unix) && linked.exists() {
        linked
    } else {
        root.join(format!("drive_{drive}"))
    };
    Some(base.join(rest.trim_start_matches('/')))
}

/// The file a process really runs, from its own path and command line.
pub fn real_executable(
    executable: Option<&Path>,
    command: &[String],
    prefix: Option<&Path>,
) -> Option<PathBuf> {
    let wine = executable.is_some_and(|e| {
        e.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("wine"))
    });
    if !wine {
        return executable.map(Path::to_path_buf);
    }
    let program = command
        .iter()
        .find(|a| a.to_lowercase().ends_with(".exe"))?;
    if program.starts_with('/') {
        Some(PathBuf::from(program))
    } else {
        wine_path(program, prefix)
    }
}

/// The running programs. Fields the system keeps from us stay empty. An error
/// is not an empty list: it must not read as "the game closed".
pub fn list() -> Result<Vec<Process>, String> {
    let mut system = System::new().map_err(|e| format!("processes: {e:?}"))?;
    let refresh = ProcessRefreshKind::nothing()
        .with_exe(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet)
        .with_environ(UpdateKind::OnlyIfNotSet);
    system.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh);
    Ok(system
        .processes()
        .iter()
        .filter(|(_, p)| p.thread_kind().is_none())
        .map(|(pid, p)| {
            let variable = |name: &str| {
                p.environ().iter().find_map(|v| {
                    v.to_string_lossy()
                        .strip_prefix(name)?
                        .strip_prefix('=')
                        .map(str::to_string)
                })
            };
            let prefix = variable("WINEPREFIX")
                .or_else(|| variable("STEAM_COMPAT_DATA_PATH").map(|p| format!("{p}/pfx")));
            let command: Vec<String> = p
                .cmd()
                .iter()
                .map(|a| a.to_string_lossy().to_string())
                .collect();
            let executable = real_executable(p.exe(), &command, prefix.as_deref().map(Path::new));
            Process {
                pid: pid.as_u32(),
                parent: p.parent().map(|p| p.as_u32()),
                name: executable
                    .as_deref()
                    .and_then(Path::file_name)
                    .map_or_else(|| p.name().to_string_lossy(), |n| n.to_string_lossy())
                    .to_string(),
                executable,
                steam_app: variable("SteamAppId")
                    .and_then(|v| v.parse().ok())
                    .filter(|id| *id != 0),
                // such a game's number is above 32 bits; an app's is below
                shortcut: variable("SteamGameId")
                    .and_then(|v| v.parse::<u64>().ok())
                    .and_then(|id| u32::try_from(id >> 32).ok())
                    .filter(|id| *id != 0),
                prefix: prefix.map(PathBuf::from).map(|p| {
                    let inner = p.join("pfx");
                    if inner.join("drive_c").is_dir() {
                        inner
                    } else {
                        p
                    }
                }),
            }
        })
        .collect())
}

#[derive(Clone, Debug, PartialEq)]
pub enum Identity {
    /// Runs from this install's folder (index into the installs).
    Install(usize),
    /// Steam started it as this app.
    SteamApp(u64),
    /// The user linked this executable before (the learned game's id).
    Learned(String),
    /// Started by a launcher, but from no install we know.
    LauncherChild,
    /// Not known as a game: the user may link it.
    Unknown,
}

/// What a process is. Launchers and helpers are never games, whoever
/// started them.
pub fn identify(
    process: &Process,
    all: &[Process],
    installs: &[Install],
    learned: &Learned,
) -> Option<Identity> {
    if role(&process.name) != Role::Other {
        return None;
    }
    let executable = process.executable.as_deref();
    if let Some(game) = executable.and_then(|e| learned.by_executable(e)) {
        return Some(Identity::Learned(game.uuid.clone()));
    }
    if let Some(executable) = executable {
        let folded = fold(executable);
        // the deepest folder wins: a library folder may hold another
        let found = installs
            .iter()
            .enumerate()
            .filter(|(_, i)| folded.starts_with(fold(&i.dir)))
            .max_by_key(|(_, i)| i.dir.components().count());
        if let Some((at, _)) = found {
            return Some(Identity::Install(at));
        }
    }
    if let Some(id) = process.steam_app {
        return Some(Identity::SteamApp(id));
    }
    let mut parent = process.parent;
    for _ in 0..16 {
        let Some(found) = parent.and_then(|id| all.iter().find(|p| p.pid == id)) else {
            break;
        };
        if role(&found.name) == Role::Launcher {
            return Some(Identity::LauncherChild);
        }
        parent = found.parent;
    }
    Some(Identity::Unknown)
}

/// Windows paths compare without case.
pub(crate) fn fold(path: &Path) -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(path.to_string_lossy().to_lowercase().replace('/', "\\"))
    } else {
        path.to_path_buf()
    }
}

/// The process and everything it started.
pub fn family(root: u32, all: &[Process]) -> Vec<u32> {
    let mut out = vec![root];
    let mut at = 0;
    while at < out.len() {
        let parent = out[at];
        for child in all.iter().filter(|p| p.parent == Some(parent)) {
            if !out.contains(&child.pid) {
                out.push(child.pid);
            }
        }
        at += 1;
    }
    out
}

/// The files a process has open for writing right now. `None`: the system
/// doesn't say (Windows needs its own reader; another user's process).
#[cfg(target_os = "linux")]
pub fn open_for_writing(pid: u32) -> Option<Vec<PathBuf>> {
    let entries = std::fs::read_dir(format!("/proc/{pid}/fd")).ok()?;
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let Ok(path) = std::fs::read_link(entry.path()) else {
            continue;
        };
        if !path.is_absolute() || path.starts_with("/dev") || path.starts_with("/proc") {
            continue;
        }
        let info = format!("/proc/{pid}/fdinfo/{}", entry.file_name().to_string_lossy());
        let flags = std::fs::read_to_string(info).ok().and_then(|text| {
            let line = text.lines().find_map(|l| l.strip_prefix("flags:"))?;
            u32::from_str_radix(line.trim(), 8).ok()
        });
        // O_WRONLY or O_RDWR
        if flags.is_some_and(|f| f & 0o3 != 0) {
            out.push(path);
        }
    }
    Some(out)
}

#[cfg(not(target_os = "linux"))]
pub fn open_for_writing(_pid: u32) -> Option<Vec<PathBuf>> {
    None
}

/// Whether `path` is in `folder`; on Windows without regard to case.
pub fn is_inside(path: &Path, folder: &Path) -> bool {
    fold(path).starts_with(fold(folder))
}
