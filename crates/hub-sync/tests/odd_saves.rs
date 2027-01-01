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
use hub_sync::companion::{Closed, Companion, End, Finished, settle};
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

/// Proton writes its own libraries into the prefix while the game starts:
/// Phantom Blade Zero was asked about for exactly these three folders.
#[test]
fn what_proton_puts_into_a_prefix_is_no_save() {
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
    let drive = deck.prefix().join("drive_c");
    let steam = drive.join("Program Files (x86)/Steam");
    for folder in [&steam, &drive.join("openxr"), &drive.join("vrclient/bin")] {
        fs::create_dir_all(folder).unwrap();
    }
    let mut finder = Finder::new(machine, TITLE, None, &[]);
    let game = [process(2, &deck.exe(), Some(deck.prefix()))];
    assert!(finder.note(&game, false));
    for file in [
        "Program Files (x86)/Steam/GameOverlayRenderer64.dll",
        "Program Files (x86)/Steam/Steam.dll",
        "Program Files (x86)/Steam/steamclient.cfg",
        "Program Files/Common Files/x/data.dat",
        "openxr/wineopenxr64.json",
        "vrclient/bin/vrclient.dll",
        "vrclient/bin/vrclient_x64.dll",
        // a library in a folder that is called as a save's
        "users/steamuser/AppData/Local/PBZ/Saved/SaveGames/upscaler.dll",
    ] {
        let path = drive.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "x").unwrap();
    }
    finder.note(&game, false);
    let found = finder.look();
    assert!(found.is_empty(), "{found:#?}");

    // then the game really saves: that folder and no other
    let real = deck.user().join("AppData/Local/PBZ/Saved/SaveGames");
    fs::write(real.join("Slot1.sav"), "GVAS").unwrap();
    // some keep it in Steam's own folder of the user
    let there = steam.join("userdata/123/777/remote");
    fs::create_dir_all(&there).unwrap();
    fs::write(there.join("save1.sav"), "x").unwrap();
    // a way out of the prefix is not followed
    let outside = deck.root.path().join("elsewhere");
    put(&outside.join("save9.sav"), "x");
    std::os::unix::fs::symlink(&outside, deck.user().join("AppData/Local/link")).unwrap();
    finder.note(&game, false);
    let found = finder.look();
    let mut paths: Vec<_> = found.iter().map(|f| f.path.clone()).collect();
    paths.sort();
    let mut wanted = vec![there, real.parent().unwrap().to_path_buf()];
    wanted.sort();
    assert_eq!(paths, wanted, "{found:#?}");
    assert!(found.iter().all(|f| f.payload && f.likely));
    let names: Vec<_> = found.iter().flat_map(|f| f.files.clone()).collect();
    assert!(!names.iter().any(|n| n.ends_with(".dll")), "{names:?}");
}

/// An earlier version sent Proton's libraries as a save. They are never put
/// back, and the game isn't said to have lost its save.
#[test]
fn libraries_in_the_cloud_are_not_a_lost_save() {
    let (deck, cloud) = (Device::new(), TempDir::new().unwrap());
    let folder = deck.user().join("Documents/zz");
    put(&folder.join("a.bin"), "a");
    let game = missing(&deck.sync(cloud.path()));
    deck.pick(cloud.path(), &game, std::slice::from_ref(&folder));
    assert_eq!(deck.sync(cloud.path()).uploaded, [TITLE]);
    // the version as it would have been
    let versions = cloud.path().join("versions").join(&game);
    let list = walkdir::WalkDir::new(versions);
    let file = list.into_iter().flatten().find(|e| e.file_type().is_file());
    let file = file.unwrap().into_path();
    let text = fs::read_to_string(&file).unwrap();
    fs::write(&file, text.replace("a.bin", "vrclient.dll")).unwrap();
    let local = deck.root.path().join("state/cloud");
    for one in walkdir::WalkDir::new(&local).into_iter().flatten() {
        if one.file_type().is_file() {
            let text = fs::read_to_string(one.path()).unwrap_or_default();
            fs::write(one.path(), text.replace("a.bin", "vrclient.dll")).unwrap();
        }
    }
    // unlinked, as the repair does
    fs::remove_dir_all(&folder).unwrap();
    deck.with(cloud.path(), |e| {
        e.state.folders.clear();
        e.save_state().unwrap();
    });
    let seen = deck.sync(cloud.path());
    assert!(seen.restored.is_empty());
    assert!(!seen.games.iter().any(|g| g.game == game), "{seen:#?}");
    assert!(!folder.exists());

    // the first true save goes up, on top of it
    put(&folder.join("a.bin"), "b");
    deck.pick(cloud.path(), &game, std::slice::from_ref(&folder));
    let seen = deck.sync(cloud.path());
    assert_eq!(seen.uploaded, [TITLE], "{seen:#?}");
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
        "../Public/Documents/Steam/RUNE/777/remote",
        "../Public/Documents/Steam/CODEX/777/remote",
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

/// Each time a game runs is told apart, and how it ended is said of that game
/// alone: another one that was sent in the same moment is not it.
#[test]
fn how_a_session_ended_is_about_that_session() {
    let mut one = played(&[("76223/slot1.sav", b"80 hours")]);
    let closed = |game: &str| Closed {
        session: "s1".into(),
        game: Some(game.into()),
        title: "Known Game".into(),
        steam: Some(777),
        shortcut: None,
        places: Vec::new(),
    };
    let game = one.game.clone();
    let same = one.sync();
    let end = Finished::of(&closed(&game), "j1", &Ok(same.clone()));
    assert_eq!((end.status, end.verified_remote), (End::Unchanged, true));
    assert_eq!((end.session.as_str(), end.job.as_str()), ("s1", "j1"));
    assert!(end.revision.is_some());

    // another game's upload says nothing of this one
    let mut other = same;
    other.uploaded.push("Another Game".into());
    let end = Finished::of(&closed(&game), "j2", &Ok(other.clone()));
    assert_eq!(end.status, End::Unchanged);
    let end = Finished::of(&closed("unknown"), "j3", &Ok(other.clone()));
    assert_eq!((end.status, end.verified_remote), (End::NoSave, false));

    other.uploaded.push("Known Game".into());
    assert_eq!(
        Finished::of(&closed(&game), "j4", &Ok(other.clone())).status,
        End::Synced
    );
    other.offline = Some("no network".into());
    let end = Finished::of(&closed(&game), "j5", &Ok(other.clone()));
    assert_eq!((end.status, end.verified_remote), (End::Offline, false));
    other.offline = None;
    other.games[0].status = Status::Conflict;
    let end = Finished::of(&closed(&game), "j6", &Ok(other));
    assert_eq!((end.status, end.verified_remote), (End::Conflict, false));
    let end = Finished::of(&closed(&game), "j7", &Err("full".into()));
    assert_eq!((end.status, end.verified_remote), (End::Failed, false));
}

/// The save is sent when it is done being written.
#[test]
fn a_save_that_is_still_written_is_waited_for() {
    let root = TempDir::new().unwrap();
    let file = root.path().join("slot1.sav");
    fs::write(&file, "1").unwrap();
    let every = Duration::from_millis(60);
    let writer = {
        let file = file.clone();
        std::thread::spawn(move || {
            for n in 0..20 {
                fs::write(&file, "x".repeat(n + 2)).unwrap();
                std::thread::sleep(Duration::from_millis(15));
            }
        })
    };
    let begun = std::time::Instant::now();
    let places = [root.path().to_path_buf()];
    assert!(settle(&places, every, Duration::from_secs(10)));
    writer.join().unwrap();
    assert!(begun.elapsed() >= Duration::from_millis(250));
    assert_eq!(fs::metadata(&file).unwrap().len(), 21);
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

/// Phantom Blade Zero on a GPD WIN 5: its program lies in `PBZ/platform/steam`,
/// its saves beside that, in the folder it is installed in.
#[test]
fn a_save_in_the_install_folder_above_the_program_is_found() {
    let device = TempDir::new().unwrap();
    let home = device.path();
    let steam = home.join(".local/share/Steam");
    let prefix = steam.join("steamapps/compatdata/3000000009/pfx");
    fs::create_dir_all(prefix.join("drive_c/users/steamuser/AppData/Local")).unwrap();
    let game = home.join("Game/Phantom Blade Zero (2026)/PBZ");
    let exe = game.join("platform/steam/PBZ.exe");
    put(&exe, "");
    let saves = game.join("ProjectPBZ/Saved/SaveGames/Steam/76561197960287930");
    put(&saves.join("PBZSaveGame.sav"), "now");
    put(&saves.join("1RealTime/20261229-090013-723.sav"), "before");
    let text = "Phantom Blade Zero:\n  installDir: { PBZ: {} }\n  steam: { id: 4115450 }\n  files:\n    \"<base>/ProjectPBZ/Saved/SaveGames/Steam/<storeUserId>\":\n      tags: [save]\n      when: [{ os: windows }]\n";
    let mut manifest = Manifest::parse(text).unwrap();
    let mut machine = Machine::linux(home);
    machine.steam_roots = vec![steam];
    let shortcut = Shortcut {
        id: 3_000_000_009,
        title: "Phantom Blade Zero".into(),
        command: format!("\"{}\"\n", exe.display()),
    };
    machine.add_shortcuts(&[shortcut], &mut manifest);
    assert!(
        machine.installs.iter().any(|i| i.dir == game),
        "{:?}",
        machine.installs
    );
    let cloud = home.join("cloud");
    fs::create_dir_all(&cloud).unwrap();
    let store = Folder(cloud);
    let mut engine =
        Engine::open(&home.join("state"), &store, &machine, &manifest, Vec::new()).unwrap();
    let outcome = engine.sync(None, true).unwrap();
    let found = outcome
        .games
        .iter()
        .find(|g| g.title == "Phantom Blade Zero");
    let found = found.unwrap_or_else(|| panic!("{outcome:#?}"));
    assert_eq!(found.local_files, 2, "{found:#?}");
    // nothing goes out before the user said that it is the one
    assert_eq!(
        (found.status, found.places.len()),
        (Status::NeedsConfirmation, 1)
    );
    assert!(outcome.uploaded.is_empty());
}

/// The same for a game nobody knows, made with Unreal.
#[test]
fn an_unreal_game_starts_where_its_engine_lies() {
    let device = TempDir::new().unwrap();
    let game = device.path().join("Game/Some Game");
    fs::create_dir_all(game.join("Engine/Binaries")).unwrap();
    let exe = game.join("Own/Binaries/Win64/Own-Win64-Shipping.exe");
    put(&exe, "");
    assert_eq!(hub_discovery::machine::install_root(&exe, &[]), Some(game));
}

/// Two copies of a game run as two accounts: the user brings the save of one
/// under the other's number, and can take that back.
#[test]
fn a_save_goes_from_one_number_to_another() {
    let mut one = played(&[
        ("76561198000004111/slot1.sav", b"80 hours"),
        ("76561198000004111/sub/extra.sav", b"more"),
    ]);
    let base = one.deck.user().join(SAVES);
    let (old, new) = (
        base.join("76561198000004111"),
        base.join("76561198000004222"),
    );
    put(&new.join("slot1.sav"), "a new start");
    put(&new.join("slot9.sav"), "only there");
    let game = one.game.clone();
    one.sync();
    let ids = one.session.ids(&game);
    assert_eq!(ids.len(), 1, "{ids:#?}");
    let named = |id: &str| ids[0].iter().find(|i| i.id == id).unwrap().clone();
    assert_eq!(named("76561198000004222").files, 2);
    // only from and to what was offered
    assert!(one.session.carry(&game, &old, &one.deck.user()).is_err());
    assert!(one.session.carry(&game, &old, &old).is_err());

    one.session.carry(&game, &old, &new).unwrap();
    let read = |p: PathBuf| fs::read_to_string(p).ok();
    assert_eq!(read(new.join("slot1.sav")).as_deref(), Some("80 hours"));
    assert_eq!(read(new.join("sub/extra.sav")).as_deref(), Some("more"));
    assert_eq!(read(new.join("slot9.sav")), None);
    assert_eq!(read(old.join("slot1.sav")).as_deref(), Some("80 hours"));
    let after = one.sync();
    assert_eq!(after.games[0].status, Status::Synced, "{after:#?}");
    let used = after.games[0].copies.iter().find(|c| c.used).unwrap();
    assert!(used.prefix.ends_with("76561198000004222"));

    let backup = hub_sync::trace::all(&one.session.folder)
        .into_iter()
        .rev()
        .find_map(|t| t.backup)
        .unwrap();
    one.session
        .with_engine(|e| e.take_back(&game, &backup))
        .unwrap();
    assert_eq!(read(new.join("slot1.sav")).as_deref(), Some("a new start"));
    assert_eq!(read(new.join("slot9.sav")).as_deref(), Some("only there"));
}

/// The save came before the game was ever started here: it lies under the
/// other device's number until the game has made its own.
#[test]
fn a_save_that_was_here_first_follows_the_number_the_game_makes() {
    let mut one = played(&[("76561198000004111/slot1.sav", b"80 hours")]);
    let base = one.deck.user().join(SAVES);
    let made = base.join("76561198000004222/slot1.sav");
    put(&made, "a new start");
    let file = fs::File::options().write(true).open(&made).unwrap();
    file.set_modified(SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    let after = one.sync();
    let now = fs::read_to_string(base.join("76561198000004222/slot1.sav")).unwrap();
    assert_eq!(now, "80 hours", "{after:#?}");
}

/// A short number, or letters: never taken for accounts by itself, but the
/// user can say so.
#[test]
fn short_numbers_are_the_users_to_name() {
    let mut one = played(&[("4111/slot1.sav", b"80 hours")]);
    let base = one.deck.user().join(SAVES);
    put(&base.join("4222/slot1.sav"), "a new start");
    let game = one.game.clone();
    one.sync();
    let ids = one.session.ids(&game);
    assert_eq!(ids.len(), 1, "{ids:#?}");
    one.session
        .carry(&game, &base.join("4111"), &base.join("4222"))
        .unwrap();
    let now = fs::read_to_string(base.join("4222/slot1.sav")).unwrap();
    assert_eq!(now, "80 hours");
}

/// Removed with its save, and downloaded again later: nothing is here that
/// could be lost, so what is on Drive comes back by itself. A save that is
/// gone from a game that stayed is still asked about.
#[test]
fn a_game_that_is_installed_again_gets_its_save_back() {
    let device = TempDir::new().unwrap();
    let home = device.path();
    let steam = home.join(".local/share/Steam");
    let prefix = steam.join("steamapps/compatdata/3000000009/pfx");
    let saves = prefix.join("drive_c/users/steamuser/AppData/Roaming/Known/Saves");
    let game = home.join("Game/Known Game");
    let exe = game.join("known.exe");
    put(&exe, "");
    put(&saves.join("slot1.sav"), "80 hours");
    let text = "Known Game:\n  installDir: { \"Known Game\": {} }\n  steam: { id: 777 }\n  files:\n    \"<winAppData>/Known/Saves\":\n      tags: [save]\n      when: [{ os: windows }]\n";
    let cloud = home.join("cloud");
    fs::create_dir_all(&cloud).unwrap();
    let store = Folder(cloud);
    let sync = || {
        let mut manifest = Manifest::parse(text).unwrap();
        let mut machine = Machine::linux(home);
        machine.steam_roots = vec![steam.clone()];
        let shortcut = Shortcut {
            id: 3_000_000_009,
            title: "Known Game".into(),
            command: format!("\"{}\"\n", exe.display()),
        };
        machine.add_shortcuts(&[shortcut], &mut manifest);
        let state = home.join("state");
        let mut engine = Engine::open(&state, &store, &machine, &manifest, Vec::new()).unwrap();
        let seen = engine.sync(None, false).unwrap();
        for one in seen.games {
            engine.state.confirmed.insert(one.game);
        }
        engine.save_state().unwrap();
        engine.sync(None, true).unwrap()
    };
    assert_eq!(sync().uploaded, ["Known Game"]);
    fs::remove_dir_all(&saves).unwrap();
    assert_eq!(sync().games[0].status, Status::LocalMissing);
    fs::remove_dir_all(&game).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    fs::create_dir_all(&game).unwrap();
    fs::write(&exe, "").unwrap();
    let after = sync();
    assert_eq!(after.restored, ["Known Game"], "{after:#?}");
    let back = fs::read_to_string(saves.join("slot1.sav")).unwrap();
    assert_eq!(back, "80 hours");
}

/// Elden Ring names its owner inside the file: brought to another account, the
/// file is made that account's, and one that is wrong where it lies is mended.
#[test]
fn a_save_that_names_its_owner_is_given_to_the_other() {
    use hub_sync::inside::{owner, sample};
    const A: u64 = 76_561_198_000_004_111;
    const B: u64 = 76_561_198_000_004_222;
    let was = sample(A);
    let mut one = played(&[(&format!("{A}/ER0000.sl2"), was.as_slice())]);
    let base = one.deck.user().join(SAVES);
    let (old, new) = (base.join(A.to_string()), base.join(B.to_string()));
    put(&new.join("ER0000.sl2"), "");
    fs::write(new.join("ER0000.sl2"), sample(B)).unwrap();
    let game = one.game.clone();
    one.sync();
    one.session.carry(&game, &old, &new).unwrap();
    let now = fs::read(new.join("ER0000.sl2")).unwrap();
    assert_eq!((owner(&now), now.len()), (Some(B), was.len()));
    assert_eq!(fs::read(old.join("ER0000.sl2")).unwrap(), was);

    // put there by hand, or from Drive: the folder is right and the file isn't
    fs::write(new.join("ER0000.sl2"), &was).unwrap();
    one.sync();
    let ids = one.session.ids(&game);
    let wrong = ids[0].iter().find(|i| i.id == B.to_string()).unwrap();
    assert_eq!(wrong.inside, Some(A.to_string()));
    one.session.carry(&game, &new, &new).unwrap();
    assert_eq!(owner(&fs::read(new.join("ER0000.sl2")).unwrap()), Some(B));

    // a damaged one changes nothing
    let mut broken = was.clone();
    broken[0x400] ^= 1;
    fs::write(old.join("ER0000.sl2"), &broken).unwrap();
    let error = one.session.carry(&game, &old, &new).unwrap_err();
    assert!(error.starts_with("id-inside"), "{error}");
    assert_eq!(fs::read(new.join("ER0000.sl2")).unwrap(), now);
}

/// A version is looked into, and written under another number or in another
/// folder than it would be: nothing else changes, and it can be taken back.
#[test]
fn a_version_goes_where_the_user_says() {
    use hub_sync::engine::Aim;
    let aim = |text: &str| serde_json::from_str::<Aim>(text).unwrap();
    const A: &str = "76561198000004111";
    const B: &str = "76561198000004222";
    let mut one = played(&[
        (&format!("{A}/slot1.sav"), b"80 hours"),
        (&format!("{A}/sub/{A}.sav"), b"more"),
    ]);
    let base = one.deck.user().join(SAVES);
    let game = one.game.clone();
    let seen = one.sync();
    let system = seen.games[0].system.clone();
    let id = seen.games[0].versions[0].id.clone();
    let look = |one: &mut Played, aim: &Aim| {
        one.session
            .with_engine(|e| e.look_into(&game, &system, &id, aim))
    };
    let plain = look(&mut one, &Aim::default()).unwrap();
    let files: Vec<_> = plain.spots.iter().flat_map(|s| &s.files).collect();
    assert_eq!(files.len(), 2);
    assert!(files.iter().all(|f| f.state == "same"), "{plain:#?}");
    assert_eq!(
        plain.ids.len(),
        1,
        "no part of the prefix is a number: {plain:#?}"
    );
    assert_eq!(plain.ids[0].id, A);
    assert!(plain.remove.is_empty());

    // another number, that isn't there yet, and one that is
    put(&base.join(B).join("slot1.sav"), "a new start");
    put(&base.join(B).join("slot9.sav"), "only there");
    put(&base.join(B).join("settings.ini"), "the screen");
    let to_b = aim(&format!("{{\"clear\":true,\"ids\":{{\"{A}\":\"{B}\"}}}}"));
    let there = look(&mut one, &to_b).unwrap();
    let states: Vec<_> = there
        .spots
        .iter()
        .flat_map(|s| &s.files)
        .map(|f| f.state)
        .collect();
    assert!(
        states.contains(&"changed") && states.contains(&"new"),
        "{there:#?}"
    );
    assert_eq!(there.remove, [base.join(B).join("slot9.sav")]);
    one.session
        .with_engine(|e| e.choose_into(&game, &system, &id, &to_b))
        .unwrap();
    let read = |p: PathBuf| fs::read_to_string(p).ok();
    assert_eq!(
        read(base.join(B).join("slot1.sav")).as_deref(),
        Some("80 hours")
    );
    assert_eq!(
        read(base.join(B).join(format!("sub/{B}.sav"))).as_deref(),
        Some("more")
    );
    assert_eq!(read(base.join(B).join("slot9.sav")), None);
    assert_eq!(
        read(base.join(B).join("settings.ini")).as_deref(),
        Some("the screen")
    );
    assert_eq!(
        read(base.join(A).join("slot1.sav")).as_deref(),
        Some("80 hours")
    );
    assert_eq!(one.sync().games[0].status, Status::Synced);
    let backup = hub_sync::trace::all(&one.session.folder)
        .into_iter()
        .rev()
        .find_map(|t| t.backup)
        .unwrap();
    one.session
        .with_engine(|e| e.take_back(&game, &backup))
        .unwrap();
    assert_eq!(
        read(base.join(B).join("slot1.sav")).as_deref(),
        Some("a new start")
    );
    assert_eq!(
        read(base.join(B).join("slot9.sav")).as_deref(),
        Some("only there")
    );

    // by default nothing that only lies there goes; one file is left out, and
    // one gets another name. Only this time: the next sync looks where it did
    // (the files are called as they would lie here now: under the new number)
    let now = look(&mut one, &Aim::default()).unwrap();
    let called = |end: &str| {
        let mut all = now.spots[0].files.iter().map(|f| f.relative.clone());
        all.find(|r| r.ends_with(end)).unwrap()
    };
    let (slot, other) = (
        called("slot1.sav"),
        now.spots[0]
            .files
            .iter()
            .map(|f| f.relative.clone())
            .find(|r| !r.ends_with("slot1.sav"))
            .unwrap(),
    );
    let parts = aim(&format!(
        "{{\"once\":true,\"skip\":[\"0/{slot}\"],\"names\":{{\"0/{other}\":\"{B}/other/new name.sav\"}}}}"
    ));
    let shown = look(&mut one, &parts).unwrap();
    assert!(
        shown.remove.is_empty() && !shown.beside.is_empty(),
        "{shown:#?}"
    );
    one.session
        .with_engine(|e| e.choose_into(&game, &system, &id, &parts))
        .unwrap();
    assert_eq!(
        read(base.join(B).join("slot1.sav")).as_deref(),
        Some("a new start")
    );
    assert_eq!(
        read(base.join(B).join("slot9.sav")).as_deref(),
        Some("only there")
    );
    assert_eq!(
        read(base.join(B).join("other/new name.sav")).as_deref(),
        Some("more")
    );
    let none = aim(&format!("{{\"skip\":[\"0/{slot}\",\"0/{other}\"]}}"));
    let error = one
        .session
        .with_engine(|e| e.choose_into(&game, &system, &id, &none));
    assert_eq!(error.unwrap_err(), "nothing-chosen");
    for bad in ["../x.sav", "/etc/x", "a/../../x"] {
        let bad = aim(&format!("{{\"names\":{{\"0/{slot}\":\"{bad}\"}}}}"));
        assert!(look(&mut one, &bad).is_err(), "{bad:?}");
    }

    // no way out of the save's folder
    for bad in ["../x", "a/b", "", ".."] {
        let bad = aim(&format!(
            "{{\"ids\":{{\"{A}\":\"{bad}\",\"{B}\":\"{bad}\"}}}}"
        ));
        assert!(look(&mut one, &bad).is_err());
        assert!(
            one.session
                .with_engine(|e| e.choose_into(&game, &system, &id, &bad))
                .is_err()
        );
    }
    let wide = aim(&format!("{{\"folders\":{{\"0\":{:?}}}}}", one.deck.user()));
    assert!(look(&mut one, &wide).is_err());

    // another folder
    let own = base.join("Mine");
    put(&own.join("note.txt"), "stays");
    let mine = aim(&format!("{{\"folders\":{{\"0\":{own:?}}}}}"));
    one.session
        .with_engine(|e| e.choose_into(&game, &system, &id, &mine))
        .unwrap();
    // the account the game was last said to run as
    assert_eq!(
        read(own.join(B).join("slot1.sav")).as_deref(),
        Some("80 hours")
    );
    assert_eq!(read(own.join("note.txt")).as_deref(), Some("stays"));
    let after = one.sync();
    assert_eq!(after.games[0].status, Status::Synced, "{after:#?}");

    // (the first one is by now too old to be kept)
    let id = after.games[0].versions[0].id.clone();
    // the folder of a number, picked itself
    let c = base.join("76561198000004333");
    fs::create_dir_all(&c).unwrap();
    let picked = aim(&format!("{{\"folders\":{{\"0\":{c:?}}}}}"));
    one.session
        .with_engine(|e| e.choose_into(&game, &system, &id, &picked))
        .unwrap();
    assert_eq!(read(c.join("slot1.sav")).as_deref(), Some("80 hours"));
    assert!(!c.join(A).exists() && !c.join(B).exists());
    let after = one.sync();
    assert_eq!(after.games[0].status, Status::Synced, "{after:#?}");
}

/// A copy of a game for Windows beside Steam's own for Linux: each has its
/// place, and the one that isn't played here any more asks nobody anything.
#[test]
fn the_other_kind_of_a_game_is_no_lost_save() {
    let (deck, cloud) = (Device::new(), TempDir::new().unwrap());
    let home = deck.root.path();
    let state = home.join("state");
    fs::create_dir_all(&state).unwrap();
    let rule = "\"Known Game\":\n  files:\n    \"<winAppData>/Known/Saves\": { tags: [save], when: [{ os: windows }] }\n    \"<xdgData>/Known/saves\": { tags: [save], when: [{ os: linux }] }\n  steam: { id: 777 }\n";
    fs::write(state.join("manifest.yaml"), rule).unwrap();
    let exe = home.join("Games/Known/known.exe");
    put(&exe, "");
    let windows = deck.user().join(SAVES).join("one.sav");
    let linux = home.join(".local/share/Known/saves/one.sav");
    put(&windows, "played in Proton");
    put(&linux, "played on Linux");
    let mut session = Session::new(state).unwrap();
    session.home = Some(home.into());
    session.store = Some(cloud.path().into());
    session
        .set_library(&[LibraryGame {
            shop: "steam".into(),
            object_id: "777".into(),
            title: "Known Game".into(),
            executable: Some(exe),
            prefix: Some(deck.prefix()),
        }])
        .unwrap();
    let game = session.game_id("steam", "777", "Known Game").unwrap();
    session.link(&game, true).unwrap();
    let sent = session.sync(None, true).unwrap();
    assert_eq!(sent.games.len(), 2, "{sent:#?}");

    fs::remove_dir_all(linux.parent().unwrap()).unwrap();
    let seen = session.sync(None, true).unwrap();
    let of = |system: &str| {
        seen.games
            .iter()
            .find(|g| serde_json::to_value(&g.system).unwrap() == system)
            .unwrap()
    };
    assert_eq!(of("windows").status, Status::Synced);
    assert_eq!(of("linux").status, Status::NotInstalled, "{seen:#?}");
    assert_eq!(of("linux").message.as_deref(), Some("other-kind"));
    assert!(!linux.exists(), "nothing is written by itself");

    // neither is there: now one is missed
    fs::remove_dir_all(windows.parent().unwrap()).unwrap();
    let seen = session.sync(None, true).unwrap();
    assert!(
        seen.games.iter().any(|g| g.status == Status::LocalMissing),
        "{seen:#?}"
    );
}

/// Two copies of a game, each with its own place (here one of its own and one
/// of an emulator): whichever is played, both have the newest.
#[test]
fn copies_in_different_places_share_one_save() {
    for there in [
        "../Public/Documents/Steam/RUNE/777/remote",
        "AppData/Roaming/Steam/CODEX/777/remote",
        "AppData/Roaming/GSE Saves/777/remote",
        "AppData/Roaming/Goldberg SteamEmu Saves/777/remote",
    ] {
        let first = format!("{SAVES}/slot1.sav");
        let second = format!("{there}/slot1.sav");
        let mut one = played(&[("slot1.sav", b"GVAS 80 hours in the first")]);
        one.play(&[(second.clone(), b"GVAS a new start, 1 minute")]);
        one.sync();
        let both = |one: &Played, text: &[u8]| {
            assert_eq!(one.read(&first).as_deref(), Some(text), "{there}");
            assert_eq!(one.read(&second).as_deref(), Some(text), "{there}");
        };
        both(&one, b"GVAS 80 hours in the first");
        for (path, text) in [
            (&first, &b"GVAS 81 hours, in the first"[..]),
            (&second, b"GVAS 82 hours, in the second"),
            (&second, b"GVAS 83 hours, in the second"),
            (&first, b"GVAS 84 hours, in the first"),
        ] {
            one.play(&[(path.clone(), text)]);
            let done = one.sync();
            assert_eq!(done.uploaded, ["Known Game"], "{there}: {done:#?}");
            both(&one, text);
            assert_eq!(done.games[0].together.len(), 1);
        }
        assert!(one.sync().uploaded.is_empty());

        // both went on without the other: neither is written over
        let base = one.deck.user();
        put(&base.join(&first), "GVAS 90 hours, in the first");
        put(&base.join(&second), "GVAS 70 hours, in the second");
        let done = one.sync();
        assert_eq!(done.games[0].parted.len(), 1, "{done:#?}");
        let kept = [&first, &second].map(|p| one.read(p).unwrap());
        assert_ne!(kept[0], kept[1]);
        // until the user says so, and that can be taken back
        let game = one.game.clone();
        assert_eq!(one.session.share(&game).unwrap(), 1);
        assert_eq!(one.read(&first), one.read(&second));
        let backup = trace::all(&one.session.folder)
            .into_iter()
            .rev()
            .find_map(|e| e.backup)
            .unwrap();
        assert!(
            one.session
                .folder
                .join("backups")
                .join(&game)
                .join(backup)
                .is_dir()
        );
    }
}

/// As The Last of Us has it: a folder for each account below the game's own.
#[test]
fn every_account_has_the_save() {
    let (deck, cloud) = (Device::new(), TempDir::new().unwrap());
    let state = deck.root.path().join("state");
    fs::create_dir_all(&state).unwrap();
    let rule = "\"Known Game\":\n  files: { \"<home>/Saved Games/Known/users/<storeUserId>/savedata\": { tags: [save], when: [{ os: windows }] } }\n  steam: { id: 777 }\n";
    fs::write(state.join("manifest.yaml"), rule).unwrap();
    let exe = deck.root.path().join("Games/Known/known.exe");
    put(&exe, "");
    let users = deck.user().join("Saved Games/Known/users");
    let of = |id: &str| users.join(id).join("savedata/SAVEFILE0A/USR-DATA");
    put(&of("678813054"), "2 h 38 min");
    // one without a save, one that only has the folder, one with its own
    fs::create_dir_all(users.join("1638/savedata")).unwrap();
    fs::create_dir_all(users.join("4242")).unwrap();
    let mut session = Session::new(state).unwrap();
    session.home = Some(deck.root.path().into());
    session.store = Some(cloud.path().into());
    session
        .set_library(&[LibraryGame {
            shop: "steam".into(),
            object_id: "777".into(),
            title: "Known Game".into(),
            executable: Some(exe),
            prefix: Some(deck.prefix()),
        }])
        .unwrap();
    let game = session.game_id("steam", "777", "Known Game").unwrap();
    session.link(&game, true).unwrap();
    session.sync(None, true).unwrap();
    let text = |id: &str| fs::read_to_string(of(id)).unwrap_or_default();
    for id in ["678813054", "1638", "4242"] {
        assert_eq!(text(id), "2 h 38 min", "{id}");
    }

    // played on as another account, and then as one that is new here
    fs::write(of("1638"), "3 h 10 min").unwrap();
    let done = session.sync(None, true).unwrap();
    assert_eq!(done.uploaded, ["Known Game"], "{done:#?}");
    fs::create_dir_all(users.join("76561198999999999/savedata")).unwrap();
    session.sync(None, true).unwrap();
    for id in ["678813054", "1638", "4242", "76561198999999999"] {
        assert_eq!(text(id), "3 h 10 min", "{id}");
    }

    // somebody's own progress isn't written over
    put(&of("555666777"), "another one's 9 hours");
    let file = fs::File::options()
        .write(true)
        .open(of("555666777"))
        .unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(9_000))
        .unwrap();
    let done = session.sync(None, true).unwrap();
    assert_eq!(text("555666777"), "another one's 9 hours");
    assert_eq!(text("1638"), "3 h 10 min");
    assert_eq!(done.games[0].parted.len(), 1, "{done:#?}");

    // what goes away in one place goes away in no other
    fs::remove_dir_all(users.join("1638")).unwrap();
    session.sync(None, true).unwrap();
    assert_eq!(text("678813054"), "3 h 10 min");
}
