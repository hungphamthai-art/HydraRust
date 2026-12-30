//! Saves no rule names: picked by hand, found while playing, or lying
//! somewhere.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use hub_discovery::machine::{LibraryGame, Machine};
use hub_discovery::manifest::Manifest;
use hub_discovery::process::Process;
use hub_discovery::shortcuts::Shortcut;
use hub_sync::engine::{Engine, Outcome, Status};
use hub_sync::finder::Finder;
use hub_sync::store::Folder;
use tempfile::TempDir;

const MANIFEST: &str =
    "\"Known Game\":\n  files: { \"<home>/nowhere\": { tags: [save] } }\n  steam: { id: 777 }\n";
const TITLE: &str = "My Odd Game";

struct Device {
    root: TempDir,
}

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    let when = SystemTime::now() - Duration::from_secs(600);
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(when).unwrap();
}

impl Device {
    fn new() -> Device {
        let device = Device {
            root: TempDir::new().unwrap(),
        };
        put(&device.user().join("Documents/readme.txt"), "x");
        put(&device.exe(), "");
        device
    }

    fn steam(&self) -> PathBuf {
        self.root.path().join(".local/share/Steam")
    }

    fn prefix(&self) -> PathBuf {
        self.steam().join("steamapps/compatdata/3000000000/pfx")
    }

    fn user(&self) -> PathBuf {
        self.prefix().join("drive_c/users/steamuser")
    }

    fn exe(&self) -> PathBuf {
        self.root.path().join("Games/Odd/bin/odd.exe")
    }

    fn known(&self) -> (Machine, Manifest) {
        let mut manifest = Manifest::parse(MANIFEST).unwrap();
        let mut machine = Machine::linux(self.root.path());
        let game = LibraryGame {
            shop: "steam".into(),
            object_id: "777".into(),
            title: "Known Game".into(),
            executable: Some(self.root.path().join("Games/Known/known.exe")),
            prefix: None,
        };
        machine.add_library(&[game], &mut manifest);
        let shortcut = Shortcut {
            id: 3_000_000_000,
            title: TITLE.into(),
            command: format!("\"{}\"\n", self.exe().display()),
        };
        machine.add_shortcuts(&[shortcut], &mut manifest);
        (machine, manifest)
    }

    fn with<T>(&self, cloud: &Path, work: impl FnOnce(&mut Engine) -> T) -> T {
        let (machine, manifest) = self.known();
        let store = Folder(cloud.into());
        let folder = self.root.path().join("state");
        let mut engine = Engine::open(&folder, &store, &machine, &manifest, Vec::new()).unwrap();
        work(&mut engine)
    }

    fn sync(&self, cloud: &Path) -> Outcome {
        self.with(cloud, |e| e.sync(None, true).unwrap())
    }

    fn pick(&self, cloud: &Path, game: &str, paths: &[PathBuf]) {
        self.with(cloud, |e| {
            e.state.folders.insert(game.into(), paths.to_vec());
            e.save_state().unwrap();
        });
    }
}

fn missing(outcome: &Outcome) -> String {
    let game = outcome.without_saves.iter().find(|m| m.title == TITLE);
    game.unwrap_or_else(|| panic!("{outcome:#?}")).game.clone()
}

#[test]
fn several_folders_and_single_files_are_one_save() {
    let (deck, other, cloud) = (Device::new(), Device::new(), TempDir::new().unwrap());
    let user = deck.user();
    put(&user.join("Documents/zz/a.bin"), "slots");
    put(&user.join("AppData/Local/qq/profile.dat"), "profile");
    put(&user.join("AppData/Local/qq/huge.log"), "not picked");
    let game = missing(&deck.sync(cloud.path()));
    deck.pick(
        cloud.path(),
        &game,
        &[
            user.join("Documents/zz"),
            user.join("AppData/Local/qq/profile.dat"),
        ],
    );
    let sent = deck.sync(cloud.path());
    assert_eq!(sent.uploaded, [TITLE], "{sent:#?}");
    let status = sent.games.iter().find(|g| g.title == TITLE).unwrap();
    assert_eq!((status.local_files, status.places.len()), (2, 2));

    // the other device puts both where they belong, and knows them from now on
    assert_eq!(other.sync(cloud.path()).restored, [TITLE]);
    let there = other.user();
    let read = |p: &str| fs::read_to_string(there.join(p)).ok();
    assert_eq!(read("Documents/zz/a.bin").as_deref(), Some("slots"));
    assert_eq!(
        read("AppData/Local/qq/profile.dat").as_deref(),
        Some("profile")
    );
    assert_eq!(read("AppData/Local/qq/huge.log"), None);
    put(
        &there.join("AppData/Local/qq/other.dat"),
        "still not the save",
    );
    put(&there.join("AppData/Local/qq/profile.dat"), "played there");
    assert_eq!(other.sync(cloud.path()).uploaded, [TITLE]);
    assert_eq!(deck.sync(cloud.path()).restored, [TITLE]);
    assert!(!user.join("AppData/Local/qq/other.dat").exists());
    let back = fs::read_to_string(user.join("AppData/Local/qq/profile.dat")).unwrap();
    assert_eq!(back, "played there");
}

#[test]
fn the_state_of_the_first_version_is_read() {
    let old = r#"{"folders":{"g":"/a/b"},"deviceId":"d"}"#;
    let state: hub_sync::model::State = serde_json::from_str(old).unwrap();
    assert_eq!(state.folders["g"], [PathBuf::from("/a/b")]);
}

#[test]
fn a_save_is_found_while_playing_whatever_its_name() {
    let deck = Device::new();
    let (machine, _) = deck.known();
    let process = |pid, exe: &Path, prefix: Option<PathBuf>| Process {
        pid,
        parent: None,
        name: exe.file_name().unwrap().to_string_lossy().into(),
        executable: Some(exe.into()),
        steam_app: None,
        shortcut: None,
        prefix,
    };
    let before = process(1, Path::new("/usr/bin/other"), None);
    let mut finder = Finder::new(machine, TITLE, None, std::slice::from_ref(&before));
    assert!(!finder.note(std::slice::from_ref(&before), true));
    assert!(finder.look().is_empty());

    // its installer runs under its name first, and isn't it
    let setup = Path::new("/mnt/games/repack/setup.exe");
    let helper = Path::new("/mnt/games/repack/language.exe");
    let installing = [
        before.clone(),
        process(5, setup, Some(deck.prefix())),
        process(6, helper, Some(deck.prefix())),
        process(7, Path::new("C:/users/x/Temp/is-1AB2C.tmp"), None),
    ];
    assert!(!finder.note(&installing, true));
    assert!(finder.look().is_empty());

    let game = [before, process(2, &deck.exe(), Some(deck.prefix()))];
    assert!(finder.note(&game, false));
    let odd = deck.user().join("AppData/Roaming/xk12_q");
    fs::create_dir_all(&odd).unwrap();
    fs::write(odd.join("slot_01.sav"), "new").unwrap();
    fs::write(deck.user().join("Documents/readme.txt"), "x").unwrap();
    fs::create_dir_all(deck.user().join("AppData/Local/Temp")).unwrap();
    fs::write(deck.user().join("AppData/Local/Temp/a.sav"), "no").unwrap();
    let found = finder.look();
    assert!(found[0].likely, "{found:#?}");
    assert_eq!(found[0].path, odd);
    assert!(!found.iter().any(|f| f.path.ends_with("Temp")));
}

#[test]
fn saves_in_strange_places_are_offered() {
    let (deck, cloud) = (Device::new(), TempDir::new().unwrap());
    let user = deck.user();
    // named by the number of a game that is installed
    put(&deck.root.path().join("Games/Known/known.exe"), "");
    put(
        &user.join("AppData/Roaming/Something Else/777/remote/save0.dat"),
        "x",
    );
    // and one nobody knows
    put(&user.join("AppData/Local/Zorp/Profiles/Saves/one.sav"), "y");
    put(&user.join("AppData/Local/Microsoft/Saves/one.sav"), "no");
    let seen = deck.sync(cloud.path());
    let known = seen.games.iter().find(|g| g.title == "Known Game");
    assert_eq!(
        known.unwrap().status,
        hub_sync::engine::Status::NeedsConfirmation
    );
    let names: Vec<&str> = seen.unknown.iter().map(|u| u.name.as_str()).collect();
    assert_eq!(names, ["Profiles"], "{:#?}", seen.unknown);
}

/// One game's program lies in the folder that all the others are in too.
#[test]
fn a_folder_of_games_is_nobodys() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path();
    let steam = home.join(".local/share/Steam");
    let games = home.join("Games");
    let pfx = |id: u32| steam.join(format!("steamapps/compatdata/{id}/pfx"));
    std::fs::create_dir_all(games.join("God of War")).unwrap();
    std::fs::write(games.join("zelda.exe"), "").unwrap();
    std::fs::write(games.join("God of War/GoW.exe"), "").unwrap();
    let mut list = Vec::new();
    for (id, title, exe) in [
        (3_000_000_001, "Zelda Like", "zelda.exe"),
        (3_000_000_002, "Axe Like", "God of War/GoW.exe"),
    ] {
        let save = pfx(id)
            .join("drive_c/users/steamuser/Saved Games")
            .join(title);
        std::fs::create_dir_all(&save).unwrap();
        std::fs::write(save.join("1.sav"), title).unwrap();
        list.push(hub_discovery::shortcuts::Shortcut {
            id,
            title: title.into(),
            command: format!("\"{}\"\n", games.join(exe).display()),
        });
    }
    let mut manifest = Manifest::default();
    let mut machine = Machine::linux(home);
    machine.steam_roots = vec![steam.clone()];
    machine.add_shortcuts(&list, &mut manifest);
    assert!(machine.installs.iter().all(|i| i.dir != games));
    let running = vec![Process {
        pid: 9,
        name: "GoW.exe".into(),
        executable: Some(games.join("God of War/GoW.exe")),
        prefix: Some(pfx(3_000_000_002)),
        ..Process::default()
    }];
    let cloud = home.join("cloud");
    std::fs::create_dir_all(&cloud).unwrap();
    let store = Folder(cloud);
    let mut engine =
        Engine::open(&home.join("state"), &store, &machine, &manifest, running).unwrap();
    let outcome = engine.sync(None, false).unwrap();
    let of = |title: &str| {
        let game = outcome.games.iter().find(|g| g.title == title);
        game.unwrap_or_else(|| panic!("{title}: {:?}", outcome.without_saves))
            .status
    };
    assert_eq!(of("Axe Like"), Status::Busy);
    assert_ne!(of("Zelda Like"), Status::Busy);
}
