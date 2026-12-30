//! The programs in a game's folder, and which of them is the game.

use std::path::{Path, PathBuf};

use hub_discovery::manifest::normalize;
use hub_discovery::process;
use hydra_core::executables;
use serde::Serialize;
use walkdir::WalkDir;

const DEPTH: usize = 8;
const MOST: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    Game,
    Launcher,
    Setup,
    Server,
    /// Editors, tools, what comes with the game.
    Other,
    Crash,
    Uninstall,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Program {
    pub path: PathBuf,
    /// Below the folder that was looked in.
    pub below: String,
    pub role: Role,
    pub size: u64,
    /// The one to start with, as far as can be told.
    pub best: bool,
    #[serde(skip)]
    points: i64,
}

/// By its name and the folder it is in.
pub fn role(below: &str) -> Role {
    let lower = below.to_lowercase().replace('\\', "/");
    let name = lower.rsplit('/').next().unwrap_or_default();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if name.starts_with("unins") || has(&["uninstall", "uninst."]) {
        Role::Uninstall
    } else if has(&[
        "crash",
        "bugreport",
        "bugsplat",
        "errorreport",
        "crs-handler",
        "senddmp",
    ]) {
        Role::Crash
    } else if lower
        .rsplit_once('/')
        .is_some_and(|(dir, _)| executables::is_redistributable_path(&format!("{dir}/x")))
        || has(&[
            "redist",
            "vc_",
            "vcredist",
            "dxsetup",
            "dotnet",
            "directx",
            "oalinst",
            "physx",
            "touchup",
            "cleanup",
            "easyanticheat",
            "eaanticheat",
            "battleye",
            "beservice",
            "cefprocess",
            "cefsharp",
            "webhelper",
            "subprocess",
            "helper",
            "quicksfv",
            "7z",
            "unrar",
            "ffmpeg",
            "benchmark",
            "editor",
            "dedicated_tool",
            "language",
        ])
    {
        Role::Other
    } else if process::is_installer(name) || name.ends_with(".msi") {
        Role::Setup
    } else if has(&["server"]) {
        Role::Server
    } else if has(&["launcher", "launch", "config", "settings"])
        || process::role(name) == process::Role::Launcher
    {
        Role::Launcher
    } else {
        Role::Game
    }
}

/// Whether a file can be started: a Windows program, or one of Linux.
fn runs(name: &str, _path: &Path) -> bool {
    let lower = name.to_lowercase();
    let ending = lower.rsplit_once('.').map(|(_, e)| e);
    match ending {
        Some("exe" | "x86_64" | "appimage") => true,
        Some("msi" | "bat") => true,
        // the usual names a Linux game is started by
        Some("sh") => ["start", "run", "launch", "game"]
            .iter()
            .any(|w| lower.contains(w)),
        _ => false,
    }
}

/// Everything that can be started in `folder`, the game first. `title`: what
/// it is called, else the folder's name counts.
pub fn list(folder: &Path, title: &str) -> Vec<Program> {
    let folder_name = folder
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let names = [normalize(title), normalize(&folder_name)];
    // GTA V, RDR2, GoW: the first letters
    let letters: Vec<String> = [title, &folder_name]
        .iter()
        .map(|n| {
            n.split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .map(|w| {
                    if w.chars().all(|c| c.is_ascii_digit()) {
                        w.to_string()
                    } else {
                        w.chars().take(1).collect()
                    }
                })
                .collect::<String>()
                .to_lowercase()
        })
        .collect();
    let mut found: Vec<Program> = WalkDir::new(folder)
        .max_depth(DEPTH)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file() && runs(&e.file_name().to_string_lossy(), e.path()))
        .filter_map(|e| {
            let below = e.path().strip_prefix(folder).ok()?.to_string_lossy();
            let below = below.replace('\\', "/");
            let size = e.metadata().map_or(0, |m| m.len());
            let role = role(&below);
            let stem = below.rsplit('/').next()?.to_lowercase();
            let stem = stem.rsplit_once('.').map_or(stem.as_str(), |(s, _)| s);
            let key = normalize(stem);
            let mut points = match role {
                Role::Game => 1_000,
                Role::Launcher => 500,
                _ => 0,
            };
            // the name says more than the size
            let named = |n: &String| {
                n.len() > 2 && key.len() > 2 && (key.contains(n.as_str()) || n.contains(&key))
            };
            if names.iter().any(named) {
                points += 300;
            }
            if letters
                .iter()
                .any(|l| l.len() > 1 && key.starts_with(l.as_str()))
            {
                points += 200;
            }
            // Unreal: the big one lies deep, and is what really runs
            if stem.ends_with("-shipping") {
                points += 150;
            }
            points += (size >> 20).min(200) as i64 / 2;
            points -= 40 * below.matches('/').count() as i64;
            Some(Program {
                path: e.into_path(),
                below,
                role,
                size,
                best: false,
                points,
            })
        })
        .collect();
    found.sort_by(|a, b| {
        a.role
            .cmp(&b.role)
            .then(b.points.cmp(&a.points))
            .then(a.path.cmp(&b.path))
    });
    found.truncate(MOST);
    let best = found
        .iter()
        .enumerate()
        .filter(|(_, p)| p.points >= 500)
        .max_by(|a, b| a.1.points.cmp(&b.1.points).then(b.0.cmp(&a.0)))
        .map(|(at, _)| at);
    if let Some(at) = best {
        found[at].best = true;
        let best = found.remove(at);
        found.insert(0, best);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(files: &[(&str, usize)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for (name, size) in files {
            let path = root.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; *size]).unwrap();
        }
        root
    }

    #[test]
    fn every_program_is_told_apart() {
        for (name, wanted) in [
            ("RDR2.exe", Role::Game),
            ("Launcher.exe", Role::Launcher),
            ("PlayGTAVLauncher.exe", Role::Launcher),
            ("setup.exe", Role::Setup),
            ("Game_Installer.exe", Role::Setup),
            ("unins000.exe", Role::Uninstall),
            ("CrashReportClient.exe", Role::Crash),
            ("UnityCrashHandler64.exe", Role::Crash),
            ("DedicatedServer.exe", Role::Server),
            ("_CommonRedist/vcredist/vc_redist.x64.exe", Role::Other),
        ] {
            assert_eq!(role(name), wanted, "{name}");
        }
    }

    #[test]
    fn the_game_comes_first_whatever_else_is_there() {
        let mb = 1 << 20;
        let root = folder(&[
            ("Red Dead Redemption 2/unins000.exe", 3 * mb),
            ("Red Dead Redemption 2/Launcher.exe", 2 * mb),
            ("Red Dead Redemption 2/RDR2.exe", mb),
            (
                "Red Dead Redemption 2/Redistributables/vc_redist.x64.exe",
                9 * mb,
            ),
            ("Stray/Stray.exe", 1000),
            ("Stray/Engine/Extras/CrashReportClient.exe", 9 * mb),
            (
                "Stray/Hk_project/Binaries/Win64/Stray-Win64-Shipping.exe",
                9 * mb,
            ),
            ("Only/setup.exe", 100),
        ]);
        let names = |dir: &str| -> Vec<(String, bool)> {
            list(&root.path().join(dir), "")
                .iter()
                .map(|p| (p.below.clone(), p.best))
                .collect()
        };
        let red = names("Red Dead Redemption 2");
        assert_eq!(red[0], ("RDR2.exe".into(), true));
        assert_eq!(red.len(), 4);
        assert!(names("Stray")[0].0.contains("Stray"));
        // an installer is never offered as the game
        assert_eq!(names("Only"), [("setup.exe".to_string(), false)]);
    }
}
