//! The programs in a game's folder, and which of them is the game.

use std::path::{Path, PathBuf};

use crate::identity;
use hub_discovery::manifest::normalize;
use hub_discovery::process;
use hydra_core::executables;
use serde::Serialize;
use walkdir::WalkDir;

const DEPTH: usize = 8;
const MOST: usize = 60;
const LOOKED_INTO: usize = 24;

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
    /// The game it says it is.
    pub product: Option<String>,
    /// It says it is another game than the one that is looked for.
    pub other: bool,
    /// Why it is thought to be the game: `known`, `product`, `name`,
    /// `engine` or `only`.
    pub why: Option<&'static str>,
    #[serde(skip)]
    points: i64,
}

/// What is offered for a download: the likeliest first, and whether one
/// stands out.
#[derive(Clone, Debug, Serialize)]
pub struct Offer {
    pub programs: Vec<Program>,
    pub sure: bool,
    pub total: usize,
}

/// `known`: the program the lists of games name, or that ran before.
pub fn offer(folder: &Path, title: &str, known: Option<&Path>) -> Offer {
    let mut all: Vec<Program> = list(folder, title)
        .into_iter()
        .filter(|p| matches!(p.role, Role::Game | Role::Launcher) && !p.other)
        .collect();
    if let Some(one) = all.iter_mut().find(|p| Some(p.path.as_path()) == known) {
        one.points += 600;
        one.why = Some("known");
    }
    all.sort_by(|a, b| b.points.cmp(&a.points).then(a.path.cmp(&b.path)));
    let total = all.len();
    if let [only] = all.as_mut_slice()
        && only.why.is_none()
    {
        only.why = Some("only");
    }
    let sure = match all.as_slice() {
        [] => false,
        [one] => one.points >= 500,
        [one, two, ..] => one.why.is_some() && one.points - two.points >= 150,
    };
    for (n, one) in all.iter_mut().enumerate() {
        one.best = n == 0 && sure;
    }
    all.truncate(3);
    Offer {
        programs: all,
        sure,
        total,
    }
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

/// For how many bits a Windows program was made; 0: can't be told.
fn bits(path: &Path) -> u8 {
    use std::io::{Read, Seek, SeekFrom};
    let look = || -> std::io::Result<u16> {
        let mut file = std::fs::File::open(path)?;
        let mut at = [0; 4];
        file.seek(SeekFrom::Start(0x3C))?;
        file.read_exact(&mut at)?;
        file.seek(SeekFrom::Start(u32::from_le_bytes(at).into()))?;
        let mut head = [0; 6];
        file.read_exact(&mut head)?;
        Ok(if &head[..4] == b"PE\0\0" {
            u16::from_le_bytes([head[4], head[5]])
        } else {
            0
        })
    };
    match look() {
        Ok(0x8664) => 64,
        Ok(0x14C) => 32,
        _ => 0,
    }
}

/// Whether the file's own name is one of these.
fn file_is(one: &Program, called: &[&str]) -> bool {
    one.path.file_stem().is_some_and(|stem| {
        called
            .iter()
            .any(|n| identity::same(&stem.to_string_lossy(), n))
    })
}

/// The first letters of a title, its numbers whole: `rdr2`, `gow`.
fn initials(title: &str) -> String {
    title
        .split(|c: char| !c.is_alphanumeric())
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
}

/// Whether a program found by itself can be taken for `title` without asking:
/// the file, what it says it is, or a folder it is in has the game's name.
pub fn belongs(program: &Path, title: &str) -> bool {
    if title.is_empty() {
        return false;
    }
    // "GoW" says it is God of War: three first letters or more, and exactly
    let short = initials(title);
    let same =
        |name: &str| identity::same(name, title) || (short.len() >= 3 && normalize(name) == short);
    if let Some(name) = identity::told(program).as_ref().and_then(|t| t.name())
        && same(name)
    {
        return true;
    }
    if program
        .file_stem()
        .is_some_and(|stem| same(&stem.to_string_lossy()))
    {
        return true;
    }
    // "Dispatch/Binaries/Win64/game.exe", but no farther up: a folder of
    // games may be called anything
    let stem_is_nobodys = identity::told(program).is_none_or(|t| t.name().is_none());
    stem_is_nobodys
        && program
            .ancestors()
            .skip(1)
            .take(4)
            .filter_map(Path::file_name)
            .any(|dir| same(&dir.to_string_lossy()))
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
    let letters = [title, &folder_name].map(initials);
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
            let mut why = None;
            if names.iter().any(named) {
                points += 300;
                why = Some("name");
            }
            if letters
                .iter()
                .any(|l| l.len() > 1 && key.starts_with(l.as_str()))
            {
                points += 200;
                why = why.or(Some("name"));
            }
            // Unreal: the big one lies deep, and is what really runs
            if stem.ends_with("-shipping") {
                points += 150;
                why = why.or(Some("engine"));
            }
            points += (size >> 20).min(200) as i64 / 2;
            points -= 40 * below.matches('/').count() as i64;
            Some(Program {
                path: e.into_path(),
                below,
                role,
                size,
                best: false,
                product: None,
                other: false,
                why,
                points,
            })
        })
        .collect();
    let called = [title, folder_name.as_str()];
    let mut asked = 0;
    for one in &mut found {
        // what isn't a game needs no look inside, and nobody ships so many
        if !matches!(one.role, Role::Game | Role::Launcher) || asked >= LOOKED_INTO {
            continue;
        }
        asked += 1;
        one.product = identity::told(&one.path).and_then(|t| t.name().map(String::from));
        let Some(product) = &one.product else {
            continue;
        };
        if called.iter().any(|name| identity::same(product, name)) {
            one.points += 400;
            one.why = Some("product");
        } else if !title.is_empty() && !file_is(one, &called) {
            one.other = true;
            one.points -= 700;
        }
    }
    // the same program twice, as x86/Hades.exe and x64/Hades.exe: a device of
    // today has no use for the old one
    let name = |p: &Program| p.path.file_name().map(|n| n.to_ascii_lowercase());
    let twice: Vec<(usize, u8)> = (0..found.len())
        .filter(|at| {
            found[*at].role == Role::Game
                && found
                    .iter()
                    .enumerate()
                    .any(|(n, p)| n != *at && name(p) == name(&found[*at]))
        })
        .take(LOOKED_INTO)
        .map(|at| (at, bits(&found[at].path)))
        .collect();
    for (at, bits) in &twice {
        let newer = twice
            .iter()
            .any(|(n, b)| *b == 64 && name(&found[*n]) == name(&found[*at]));
        if *bits == 32 && newer {
            found[*at].points -= 800;
        }
    }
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
    fn the_program_for_64_bits_comes_first() {
        let root = folder(&[]);
        for (dir, machine) in [("x86", 0x14Cu16), ("x64", 0x8664)] {
            let mut bytes = vec![0; 0x100];
            bytes[..2].copy_from_slice(b"MZ");
            bytes[0x3C] = 0x80;
            bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
            bytes[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
            std::fs::create_dir_all(root.path().join(dir)).unwrap();
            std::fs::write(root.path().join(dir).join("Hades.exe"), bytes).unwrap();
        }
        let old = root.path().join("x86/Hades.exe");
        for known in [None, Some(old.as_path())] {
            let found = offer(root.path(), "Hades", known);
            assert_eq!(found.programs[0].below, "x64/Hades.exe");
            assert!(found.sure);
        }
    }

    #[test]
    fn a_program_of_another_game_is_not_taken() {
        use crate::identity::tests::program;
        let root = tempfile::tempdir().unwrap();
        let write = |name: &str, words: &[(&str, &str)], more: usize| {
            let path = root.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut bytes = program(words);
            bytes.resize(bytes.len() + more, 0);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        // the bigger one is a game that lies beside it
        let war = write(
            "Downloads/Play God of War III.exe",
            &[("ProductName", "God of War III")],
            9 << 20,
        );
        let own = write("Downloads/game.exe", &[("ProductName", "Dispatch")], 0);
        let found = list(&root.path().join("Downloads"), "Dispatch");
        assert_eq!(found[0].path, own);
        assert!(found[0].best && !found[0].other);
        assert!(found[1].other);
        assert!(belongs(&own, "Dispatch"));
        assert!(!belongs(&war, "Dispatch"));
        assert!(!belongs(&war, "God of War"));
        // alone it is still not the game: it has to be asked for
        std::fs::remove_file(&own).unwrap();
        assert!(!list(&root.path().join("Downloads"), "Dispatch")[0].best);
        // an engine's name says nothing: the folder does
        let deep = write(
            "Dispatch/Binaries/Win64/a.exe",
            &[("ProductName", "Unreal Engine")],
            0,
        );
        assert!(belongs(&deep, "Dispatch"));
        assert!(!belongs(&deep, "Hades"));
        assert!(!belongs(&deep, ""));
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

    #[test]
    fn one_that_stands_out_is_offered_and_else_three() {
        let mb = 1 << 20;
        let root = folder(&[
            ("Một Game Hay/bin/x64/Một Game Hay.exe", 2 * mb),
            ("Một Game Hay/tools/editor.exe", 9 * mb),
            ("Một Game Hay/unins000.exe", mb),
            ("Two/alpha.exe", mb),
            ("Two/beta.exe", mb),
            ("Two/gamma.exe", mb),
            ("Two/delta.exe", mb),
            ("None/setup.exe", mb),
            ("Needs/NeedsLauncher.exe", mb),
            ("Needs/bin/Needs.exe", mb),
        ]);
        let at = |name: &str| root.path().join(name);
        let one = offer(&at("Một Game Hay"), "Một Game Hay", None);
        assert!(one.sure && one.total == 1, "{one:?}");
        assert_eq!(one.programs[0].below, "bin/x64/Một Game Hay.exe");
        let two = offer(&at("Two"), "Hades", None);
        assert!(!two.sure && two.total == 4 && two.programs.len() == 3);
        assert!(two.programs.iter().all(|p| !p.best));
        // what the lists of games name wins, a launcher too
        let known = at("Two/gamma.exe");
        let two = offer(&at("Two"), "Hades", Some(&known));
        assert!(two.sure && two.programs[0].path == known);
        let starts = at("Needs/NeedsLauncher.exe");
        let needs = offer(&at("Needs"), "Needs", Some(&starts));
        assert_eq!(needs.programs[0].path, starts, "{needs:?}");
        assert!(offer(&at("None"), "None", None).programs.is_empty());
    }

    #[test]
    fn the_first_letters_are_a_game_only_when_there_are_enough() {
        assert_eq!(initials("God of War"), "gow");
        assert_eq!(initials("Red Dead Redemption 2"), "rdr2");
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("GoW.exe");
        std::fs::write(&program, "MZ").unwrap();
        assert!(belongs(&program, "God of War"));
        assert!(!belongs(&program, "Dispatch"));
        // two letters are anybody's
        let short = dir.path().join("HK.exe");
        std::fs::write(&short, "MZ").unwrap();
        assert!(!belongs(&short, "Hollow Knight"));
    }
}
