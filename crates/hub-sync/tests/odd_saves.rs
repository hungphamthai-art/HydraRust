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
use hub_sync::companion::Companion;
use hub_sync::engine::{Engine, Outcome, Status};
use hub_sync::finder::Finder;
use hub_sync::play::Games;
use hub_sync::session::Session;
use hub_sync::store::Folder;
use hub_sync::trace::{self, What};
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
    let zorp = user.join("AppData/Local/Zorp/Profiles/Saves/one.sav");
    put(&zorp, "y");
    // not the one written last, which would be the shortcut's own
    let file = fs::File::options().write(true).open(&zorp).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(900))
        .unwrap();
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

/// A game with a rule, played on this device, with its save in the cloud.
struct Played {
    deck: Device,
    cloud: TempDir,
    session: Session,
    library: Vec<LibraryGame>,
    game: String,
    process: Process,
}

const SAVES: &str = "AppData/Roaming/Known/Saves";

fn played(files: &[(&str, &[u8])]) -> Played {
    let (deck, cloud) = (Device::new(), TempDir::new().unwrap());
    let state = deck.root.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let rule = "\"Known Game\":\n  files: { \"<winAppData>/Known/Saves\": { tags: [save], when: [{ os: windows }] } }\n  steam: { id: 777 }\n";
    fs::write(state.join("manifest.yaml"), rule).unwrap();
    let exe = deck.root.path().join("Games/Known/known.exe");
    put(&exe, "");
    let library = vec![LibraryGame {
        shop: "steam".into(),
        object_id: "777".into(),
        title: "Known Game".into(),
        executable: Some(exe.clone()),
        prefix: Some(deck.prefix()),
    }];
    let mut session = Session::new(state).unwrap();
    session.home = Some(deck.root.path().into());
    session.store = Some(cloud.path().into());
    session.set_library(&library).unwrap();
    for (name, bytes) in files {
        let path = deck.user().join(SAVES).join(name);
        put(&path, "");
        fs::write(&path, bytes).unwrap();
        let when = SystemTime::now() - Duration::from_secs(600);
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(when).unwrap();
    }
    let game = session.game_id("steam", "777", "Known Game").unwrap();
    session.link(&game, true).unwrap();
    let sent = session.sync(None, true).unwrap();
    assert_eq!(sent.uploaded, ["Known Game"], "{sent:#?}");
    let process = Process {
        pid: 77,
        name: "known.exe".into(),
        executable: Some(exe),
        prefix: Some(deck.prefix()),
        ..Process::default()
    };
    Played {
        deck,
        cloud,
        session,
        library,
        game,
        process,
    }
}

impl Played {
    /// The game runs, writes `files` below the user's folder, and closes.
    fn play(&mut self, files: &[(String, &[u8])]) {
        let home = self.deck.root.path();
        let games = Games::of(&self.session.folder, Some(Machine::linux(home)));
        let mut companion = Companion::default();
        let running = [self.process.clone()];
        assert!(
            companion
                .look(&mut self.session, &running, &games, &|_| ())
                .is_empty()
        );
        for (name, bytes) in files {
            let path = self.deck.user().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, bytes).unwrap();
        }
        companion.look(&mut self.session, &running, &games, &|_| ());
        let mut closed = Vec::new();
        for _ in 0..3 {
            closed.extend(companion.look(&mut self.session, &[], &games, &|_| ()));
        }
        assert_eq!(closed.len(), 1);
        assert_eq!(closed[0].game.as_ref(), Some(&self.game));
        std::thread::sleep(Duration::from_millis(1_700));
    }

    fn sync(&mut self) -> Outcome {
        self.session.sync(Some(&self.game), true).unwrap()
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.deck.user().join(name)).ok()
    }

    fn traces(&self) -> Vec<What> {
        trace::all(&self.session.folder)
            .iter()
            .map(|e| e.what)
            .collect()
    }
}

/// Encrypted, and with nothing in its name.
const SECRET: &[u8] = &[
    0x9f, 1, 2, 200, 201, 3, 0, 0, 7, 8, 9, 1, 2, 3, 4, 5, 6, 80, 80, 80,
];
const SECRET_NEW: &[u8] = &[
    0x11, 9, 2, 100, 220, 3, 0, 1, 7, 8, 9, 1, 2, 3, 4, 5, 6, 1, 1, 1,
];

/// Another copy of the game keeps its save somewhere else: it is seen while
/// playing, wherever that is, and the old save goes on there.
#[test]
fn a_copy_that_saves_somewhere_else_gets_the_old_save() {
    let places = [
        "AppData/Roaming/GSE Saves/777/remote/989898",
        "AppData/Local/KnownStudio/Known/989898",
        "AppData/LocalLow/KnownStudio/Known",
        "Documents/Known/Player/989898",
        "Saved Games/Known/989898",
    ];
    for there in places {
        // several slots, a file without an ending, and one beside them
        let mut one = played(&[
            ("76223/profile", SECRET),
            ("76223/slot1.sav", b"GVAS 80 hours in the first"),
            ("76223/slot2.sav", b"GVAS 12 hours in the second"),
            ("76223/thumbs/slot1.bin", SECRET),
        ]);
        one.play(&[
            (format!("{there}/profile"), SECRET_NEW),
            (format!("{there}/slot1.sav"), b"GVAS a new start, 1 minute"),
        ]);
        let done = one.sync();
        assert_eq!(done.restored, ["Known Game"], "{there}: {done:#?}");
        let read = |one: &Played, name: &str| one.read(&format!("{there}/{name}"));
        assert_eq!(read(&one, "profile").as_deref(), Some(SECRET), "{there}");
        assert_eq!(
            read(&one, "slot1.sav").as_deref(),
            Some(&b"GVAS 80 hours in the first"[..])
        );
        assert!(read(&one, "slot2.sav").is_some() && read(&one, "thumbs/slot1.bin").is_some());
        // where it was stays as it was
        assert_eq!(
            one.read(&format!("{SAVES}/76223/profile")).as_deref(),
            Some(SECRET)
        );
        let status = one.sync().games[0].clone();
        assert_eq!(status.status, Status::Synced, "{status:#?}");
        assert!(status.moved && status.versions.len() <= 4);
        let seen = one.traces();
        assert!(seen.contains(&What::NewPlace) && seen.contains(&What::Mapped));

        // the user takes it back: the new start is there again
        let history = trace::all(&one.session.folder);
        let backup = history.iter().rev().find_map(|e| e.backup.clone()).unwrap();
        let game = one.game.clone();
        one.session.take_back(&game, &backup).unwrap();
        assert_eq!(read(&one, "profile").as_deref(), Some(SECRET_NEW));
        assert_eq!(one.sync().games[0].status, Status::Synced);
        assert!(one.session.take_back(&game, "../../x").is_err());
    }
}

/// From there it goes on, and a device with the first copy of the game gets
/// it where that one looks.
#[test]
fn two_places_are_one_save() {
    let mut one = played(&[("76223/slot1.sav", b"80 hours of playing")]);
    let new = "AppData/Roaming/GSE Saves/777/remote/989898/slot1.sav";
    one.play(&[(new.into(), b"a new start of it all")]);
    assert_eq!(one.sync().restored, ["Known Game"]);
    fs::write(one.deck.user().join(new), "81 hours").unwrap();
    std::thread::sleep(Duration::from_millis(1_700));
    assert_eq!(one.sync().uploaded, ["Known Game"]);

    let other = Device::new();
    let folder = other.root.path().join("state");
    fs::create_dir_all(&folder).unwrap();
    let manifest = one.session.folder.join("manifest.yaml");
    fs::copy(manifest, folder.join("manifest.yaml")).unwrap();
    let exe = other.root.path().join("Games/Known/known.exe");
    put(&exe, "");
    let first = other.user().join(SAVES).join("76223/slot1.sav");
    put(&first, "80 hours of playing");
    let mut session = Session::new(folder).unwrap();
    session.home = Some(other.root.path().into());
    session.store = Some(one.cloud.path().into());
    let library = [LibraryGame {
        executable: Some(exe),
        prefix: Some(other.prefix()),
        ..one.library[0].clone()
    }];
    session.set_library(&library).unwrap();
    session.link(&one.game, true).unwrap();
    // both changed, as far as this device can tell: asked once
    let seen = session.sync(None, true).unwrap();
    let status = seen.games.iter().find(|g| g.game == one.game).unwrap();
    assert_eq!(status.status, Status::Conflict);
    let newest = status.versions.iter().find(|v| v.newest).unwrap();
    session
        .choose(&one.game, &status.system, Some(&newest.id))
        .unwrap();
    assert_eq!(fs::read_to_string(&first).unwrap(), "81 hours");
    let only = other.user().join("AppData/Roaming/GSE Saves");
    assert!(!only.exists(), "no second folder");
    // and back
    fs::write(&first, "82 hours").unwrap();
    std::thread::sleep(Duration::from_millis(1_700));
    assert_eq!(
        session.sync(Some(&one.game), true).unwrap().uploaded,
        ["Known Game"]
    );
    assert_eq!(one.sync().restored, ["Known Game"]);
    assert_eq!(one.read(new).as_deref(), Some(&b"82 hours"[..]));
}

/// What isn't sure is left alone.
#[test]
fn a_file_that_only_has_the_name_is_not_the_save() {
    let mut one = played(&[("76223/slot1.sav", b"GVAS\x02\0 80 hours in the first")]);
    let log = "AppData/Local/KnownStudio/Known/slot1.sav";
    one.play(&[(log.into(), b"2026-12-30 opened slot 1, all is well")]);
    let after = one.sync();
    assert!(after.restored.is_empty() && after.uploaded.is_empty());
    assert_eq!(after.games[0].status, Status::Synced);
    assert!(!after.games[0].moved);
    assert_eq!(one.traces(), [What::Unsure]);
    // it writes there again, and now it looks like one: still not without a
    // word, the user may have played on in it
    one.play(&[(log.into(), b"GVAS\x02\0 2 hours of the new one")]);
    assert!(one.sync().restored.is_empty());
    let game = one.game.clone();
    let place = one.deck.user().join("AppData/Local/KnownStudio/Known");
    one.session.set_folders(&game, vec![place]).unwrap();
    let asked = one.sync().games[0].clone();
    assert_eq!(asked.status, Status::Conflict);
    let old = asked.versions[0].id.clone();
    one.session.choose(&game, "windows", Some(&old)).unwrap();
    assert_eq!(
        one.read(log).as_deref(),
        Some(&b"GVAS\x02\0 80 hours in the first"[..])
    );
    assert_eq!(one.sync().games[0].status, Status::Synced);

    // and a game that writes where it always did is never looked for elsewhere
    let mut one = played(&[("76223/slot1.sav", b"GVAS\x02\0 80 hours in the first")]);
    one.play(&[
        (
            format!("{SAVES}/76223/slot1.sav"),
            b"GVAS 81 hours in the first",
        ),
        (
            "AppData/Local/KnownStudio/Known/slot1.sav".into(),
            b"GVAS a copy it makes itself",
        ),
    ]);
    let after = one.sync();
    assert_eq!(after.uploaded, ["Known Game"], "{after:#?}");
    assert!(one.traces().is_empty());
}
