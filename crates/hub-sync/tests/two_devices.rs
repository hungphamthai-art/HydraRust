//! A Windows PC and a Bazzite handheld, as real folders, with one cloud.

use std::fs;
use std::path::{Path, PathBuf};

use hub_discovery::machine::{LibraryGame, Machine};
use hub_discovery::manifest::Manifest;
use hub_discovery::process::Process;
use hub_sync::engine::{Engine, GameStatus, Outcome, Status};
use hub_sync::place::{self, NewFile};
use hub_sync::store::{Folder, Store};
use tempfile::TempDir;

const MANIFEST: &str = r#"
"ELDEN RING":
  files:
    "<winAppData>/EldenRing/<storeUserId>": { tags: [save], when: [{ os: windows }] }
    "<winAppData>/EldenRing/GraphicsConfig.xml": { tags: [config], when: [{ os: windows }] }
  steam: { id: 1245620 }
"Stardew Valley":
  files:
    "<winAppData>/StardewValley/Saves": { tags: [save], when: [{ os: windows }] }
    "<xdgConfig>/StardewValley/Saves": { tags: [save], when: [{ os: linux }] }
  steam: { id: 413150 }
"God of War":
  files:
    "<home>/Saved Games/God of War": { tags: [save], when: [{ os: windows }] }
  steam: { id: 1593500 }
"Portable Quest":
  files:
    "<base>/Saves/*.sav": { tags: [save], when: [{ os: windows }] }
    "<winAppData>/PortableQuest": { tags: [save], when: [{ os: windows }] }
  steam: { id: 777 }
"#;
const ACCOUNT: &str = "76561198000000001";

struct Device {
    root: TempDir,
    windows: bool,
    library: Vec<LibraryGame>,
}

impl Device {
    fn new(windows: bool) -> Device {
        let root = TempDir::new().unwrap();
        let device = Device {
            root,
            windows,
            library: Vec::new(),
        };
        for (id, name) in [(1245620, "ELDEN RING"), (413150, "Stardew Valley")] {
            let apps = device.steam().join("steamapps");
            fs::create_dir_all(apps.join("common").join(name)).unwrap();
            let text = format!(
                "\"AppState\" {{ \"appid\" \"{id}\" \"name\" \"{name}\" \"installdir\" \"{name}\" }}"
            );
            fs::write(apps.join(format!("appmanifest_{id}.acf")), text).unwrap();
        }
        // Proton made the prefix of Elden Ring; Stardew runs natively
        fs::create_dir_all(device.roaming()).unwrap();
        device
    }

    fn steam(&self) -> PathBuf {
        if self.windows {
            self.root.path().join("Steam")
        } else {
            self.root.path().join(".local/share/Steam")
        }
    }

    fn roaming(&self) -> PathBuf {
        if self.windows {
            self.root.path().join("Users/me/AppData/Roaming")
        } else {
            self.steam()
                .join("steamapps/compatdata/1245620/pfx/drive_c/users/steamuser/AppData/Roaming")
        }
    }

    fn save(&self, name: &str) -> PathBuf {
        self.roaming().join("EldenRing").join(ACCOUNT).join(name)
    }

    fn write(&self, name: &str, text: &str) {
        put(&self.save(name), text);
    }

    fn read(&self, name: &str) -> Option<String> {
        fs::read_to_string(self.save(name)).ok()
    }

    fn state(&self) -> PathBuf {
        self.root.path().join("state")
    }

    fn with<T>(
        &self,
        store: &dyn Store,
        processes: Vec<Process>,
        work: impl FnOnce(&mut Engine) -> T,
    ) -> T {
        let mut manifest = Manifest::parse(MANIFEST).unwrap();
        let mut machine = if self.windows {
            Machine::windows(
                self.root.path(),
                &self.root.path().join("Users/me"),
                Some(&self.steam()),
            )
        } else {
            Machine::linux(self.root.path())
        };
        machine.add_library(&self.library, &mut manifest);
        let mut engine =
            Engine::open(&self.state(), store, &machine, &manifest, processes).unwrap();
        engine.state.device_name = if self.windows { "PC" } else { "Bazzite" }.into();
        work(&mut engine)
    }

    fn sync(&self, store: &dyn Store) -> Outcome {
        self.with(store, Vec::new(), |e| e.sync(None, true).unwrap())
    }

    fn choose(&self, store: &dyn Store, game: &GameStatus, id: Option<&str>) {
        self.with(store, Vec::new(), |e| {
            e.choose(&game.game, &game.system, id).unwrap()
        });
    }
}

/// Written long enough ago that the engine doesn't wait for it to settle.
fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(600);
    fs::File::options()
        .write(true)
        .open(path)
        .unwrap()
        .set_modified(old)
        .unwrap();
}

fn elden(outcome: &Outcome) -> &GameStatus {
    outcome
        .games
        .iter()
        .find(|g| g.title == "ELDEN RING" && g.system == "windows")
        .unwrap_or_else(|| panic!("{outcome:#?}"))
}

struct World {
    _cloud: TempDir,
    store: Folder,
    pc: Device,
    deck: Device,
}

fn world() -> World {
    let cloud = TempDir::new().unwrap();
    World {
        store: Folder(cloud.path().into()),
        _cloud: cloud,
        pc: Device::new(true),
        deck: Device::new(false),
    }
}

#[test]
fn play_here_go_on_there_and_back() {
    let w = world();
    w.pc.write("ER0000.sl2", "level 1");
    put(&w.pc.roaming().join("EldenRing/GraphicsConfig.xml"), "4k");
    assert_eq!(w.pc.sync(&w.store).uploaded, ["ELDEN RING"]);
    assert_eq!(w.deck.sync(&w.store).restored, ["ELDEN RING"]);
    assert_eq!(w.deck.read("ER0000.sl2").as_deref(), Some("level 1"));
    assert!(
        !w.deck
            .roaming()
            .join("EldenRing/GraphicsConfig.xml")
            .exists(),
        "settings stay per device"
    );

    w.deck.write("ER0000.sl2", "level 2");
    w.deck.write("ER0001.sl2", "second character");
    assert_eq!(w.deck.sync(&w.store).uploaded, ["ELDEN RING"]);
    assert_eq!(w.pc.sync(&w.store).restored, ["ELDEN RING"]);
    assert_eq!(w.pc.read("ER0000.sl2").as_deref(), Some("level 2"));
    assert_eq!(w.pc.read("ER0001.sl2").as_deref(), Some("second character"));

    // nothing changed: nothing is sent
    for device in [&w.pc, &w.deck] {
        let again = device.sync(&w.store);
        assert!(again.uploaded.is_empty() && again.restored.is_empty());
        assert_eq!(elden(&again).status, Status::Synced);
        assert_eq!(elden(&again).versions.len(), 2);
    }
}

#[test]
fn both_changed_nothing_is_lost() {
    let w = world();
    w.pc.write("ER0000.sl2", "start");
    w.pc.sync(&w.store);
    w.deck.sync(&w.store);
    w.pc.write("ER0000.sl2", "played on the pc");
    w.deck.write("ER0000.sl2", "played on the deck");
    w.pc.sync(&w.store);

    let conflict = w.deck.sync(&w.store);
    assert_eq!(elden(&conflict).status, Status::Conflict);
    assert_eq!(
        w.deck.read("ER0000.sl2").as_deref(),
        Some("played on the deck")
    );

    // take the PC's: the deck's goes to the cloud first
    let newest = elden(&conflict).versions.iter().find(|v| v.newest).unwrap();
    assert_eq!(newest.device, "PC");
    w.deck.choose(&w.store, elden(&conflict), Some(&newest.id));
    assert_eq!(
        w.deck.read("ER0000.sl2").as_deref(),
        Some("played on the pc")
    );
    let after = w.deck.sync(&w.store);
    assert_eq!(elden(&after).status, Status::Synced);
    assert_eq!(elden(&w.pc.sync(&w.store)).status, Status::Synced);

    // and the deck's can come back, on the other device too
    let mine = elden(&after)
        .versions
        .iter()
        .filter(|v| v.device == "Bazzite")
        .min_by_key(|v| v.created_ms)
        .unwrap();
    w.pc.choose(&w.store, elden(&after), Some(&mine.id));
    assert_eq!(
        w.pc.read("ER0000.sl2").as_deref(),
        Some("played on the deck")
    );
    assert_eq!(w.deck.sync(&w.store).restored, ["ELDEN RING"]);
    assert_eq!(
        w.deck.read("ER0000.sl2").as_deref(),
        Some("played on the deck")
    );
}

#[test]
fn the_chosen_device_plays_on_without_a_conflict() {
    let w = world();
    w.pc.write("ER0000.sl2", "start");
    w.pc.sync(&w.store);
    w.deck.sync(&w.store);
    w.pc.write("ER0000.sl2", "pc");
    w.pc.sync(&w.store);
    w.deck.write("ER0000.sl2", "deck");
    let conflict = w.deck.sync(&w.store);
    let theirs = elden(&conflict).versions.iter().find(|v| v.newest).unwrap();
    w.deck.choose(&w.store, elden(&conflict), Some(&theirs.id));

    // the PC never saw the choice, which was its own save
    w.pc.write("ER0000.sl2", "pc, later");
    assert_eq!(w.pc.sync(&w.store).uploaded, ["ELDEN RING"]);
    assert_eq!(w.deck.sync(&w.store).restored, ["ELDEN RING"]);
    assert_eq!(w.deck.read("ER0000.sl2").as_deref(), Some("pc, later"));
}

#[test]
fn uploads_that_cross_are_a_conflict() {
    let w = world();
    // both upload a first version without seeing the other's
    let other = TempDir::new().unwrap();
    w.pc.write("ER0000.sl2", "pc");
    w.deck.write("ER0000.sl2", "deck");
    w.pc.sync(&w.store);
    let elsewhere = Folder(other.path().into());
    w.deck.sync(&elsewhere);
    elsewhere
        .pull("versions", &w.store.0.join("versions"))
        .unwrap();
    elsewhere.pull("blobs", &w.store.0.join("blobs")).unwrap();
    for device in [&w.pc, &w.deck] {
        assert_eq!(elden(&device.sync(&w.store)).status, Status::Conflict);
    }
    assert_eq!(w.pc.read("ER0000.sl2").as_deref(), Some("pc"));
    assert_eq!(w.deck.read("ER0000.sl2").as_deref(), Some("deck"));
    // keep this device's: both agree afterwards
    let status = w.pc.sync(&w.store);
    w.pc.choose(&w.store, elden(&status), None);
    assert_eq!(elden(&w.pc.sync(&w.store)).status, Status::Synced);
    assert_eq!(w.deck.sync(&w.store).restored, ["ELDEN RING"]);
}

#[test]
fn offline_then_on_again() {
    let w = world();
    w.pc.write("ER0000.sl2", "one");
    let gone = Folder(w.store.0.join("not-there"));
    let offline = w.pc.sync(&gone);
    assert!(offline.offline.is_some() && offline.uploaded.is_empty());
    assert_eq!(w.pc.sync(&w.store).uploaded, ["ELDEN RING"]);
}

#[test]
fn a_deleted_save_is_neither_uploaded_nor_forced_back() {
    let w = world();
    w.pc.write("ER0000.sl2", "one");
    w.pc.sync(&w.store);
    fs::remove_dir_all(w.pc.roaming().join("EldenRing")).unwrap();
    let missing = w.pc.sync(&w.store);
    assert_eq!(elden(&missing).status, Status::LocalMissing);
    assert_eq!(w.pc.read("ER0000.sl2"), None);
    w.pc.choose(
        &w.store,
        elden(&missing),
        Some(&elden(&missing).versions[0].id),
    );
    assert_eq!(w.pc.read("ER0000.sl2").as_deref(), Some("one"));
    assert_eq!(elden(&w.pc.sync(&w.store)).status, Status::Synced);
}

#[test]
fn a_running_game_is_left_alone() {
    let w = world();
    w.pc.write("ER0000.sl2", "one");
    w.pc.sync(&w.store);
    let game = Process {
        pid: 1,
        name: "eldenring.exe".into(),
        steam_app: Some(1245620),
        prefix: None,
        ..Process::default()
    };
    let outcome = w
        .deck
        .with(&w.store, vec![game], |e| e.sync(None, true).unwrap());
    assert_ne!(w.deck.read("ER0000.sl2").as_deref(), Some("one"));
    assert!(outcome.restored.is_empty());
}

#[test]
fn windows_and_native_linux_saves_are_not_mixed() {
    let w = world();
    put(
        &w.pc.roaming().join("StardewValley/Saves/Farm/Farm"),
        "windows farm",
    );
    let native = w
        .deck
        .root
        .path()
        .join(".config/StardewValley/Saves/Farm/Farm");
    put(&native, "linux farm");
    w.pc.sync(&w.store);
    let deck = w.deck.sync(&w.store);
    assert_eq!(fs::read_to_string(&native).unwrap(), "linux farm");
    let systems: Vec<&str> = deck
        .games
        .iter()
        .filter(|g| g.title == "Stardew Valley")
        .map(|g| g.system.as_str())
        .collect();
    assert_eq!(systems, ["linux", "windows"]);
}

#[test]
fn a_damaged_or_hostile_cloud_changes_nothing() {
    let w = world();
    w.pc.write("ER0000.sl2", "good");
    w.pc.sync(&w.store);
    w.deck.write("ER0000.sl2", "good");
    w.deck.sync(&w.store);
    w.pc.write("ER0000.sl2", "better");
    w.pc.sync(&w.store);
    let better = {
        let files = std::collections::BTreeMap::from([("a".to_string(), w.pc.save("ER0000.sl2"))]);
        hub_discovery::fingerprint::fingerprint(&files)
            .unwrap()
            .files["a"]
            .clone()
    };
    let blob = w.store.0.join("blobs").join(format!("{better}.gz"));
    let good = fs::read(&blob).unwrap();
    let raw = w.store.0.join("raw");
    fs::write(&raw, "bettex").unwrap();
    hub_sync::pack::pack(&raw, &blob).unwrap();
    let broken = w.deck.sync(&w.store);
    assert_eq!(elden(&broken).status, Status::Blocked);
    assert_eq!(w.deck.read("ER0000.sl2").as_deref(), Some("good"));
    // one that would fill the disk isn't unpacked
    fs::write(&raw, "0".repeat(5_000_000)).unwrap();
    hub_sync::pack::pack(&raw, &blob).unwrap();
    assert_eq!(elden(&w.deck.sync(&w.store)).status, Status::Blocked);
    fs::write(&blob, &good).unwrap();
    assert_eq!(w.deck.sync(&w.store).restored, ["ELDEN RING"]);

    // a version that points outside its folder is not a version
    let folder = w
        .store
        .0
        .join("versions")
        .join(&elden(&broken).game)
        .join("windows");
    let any = fs::read_dir(&folder)
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = fs::read_to_string(any).unwrap();
    let mut evil: serde_json::Value = serde_json::from_str(&text).unwrap();
    evil["id"] = "9-evil".into();
    evil["parents"] = serde_json::json!([]);
    evil["files"][0]["relative"] = "../../../../evil.txt".into();
    fs::write(folder.join("9-evil.json"), evil.to_string()).unwrap();
    assert_eq!(elden(&w.deck.sync(&w.store)).status, Status::Synced);
}

#[test]
fn a_crash_in_the_middle_is_undone() {
    let dir = TempDir::new().unwrap();
    let (a, b, c) = (
        dir.path().join("a"),
        dir.path().join("b"),
        dir.path().join("c"),
    );
    put(&a, "old a");
    put(&b, "old b");
    let backup = dir.path().join("backups/game/1");
    // the state of a crash: the journal is written, one file is replaced,
    // one new file was made and the third was never reached
    put(&backup.join("files/0"), "old a");
    put(&backup.join("files/1"), "old b");
    let journal = serde_json::json!({"steps": [
        {"target": a, "old": backup.join("files/0")},
        {"target": c, "old": null},
        {"target": b, "old": backup.join("files/1")},
    ]});
    put(&backup.join("journal.json"), &journal.to_string());
    put(&a, "new a");
    put(&c, "new c");
    assert_eq!(place::recover(&dir.path().join("backups")).unwrap(), 1);
    assert_eq!(fs::read_to_string(&a).unwrap(), "old a");
    assert_eq!(fs::read_to_string(&b).unwrap(), "old b");
    assert!(!c.exists());
    assert_eq!(place::recover(&dir.path().join("backups")).unwrap(), 0);

    // an error half way: a folder is where the second file should go
    let source = dir.path().join("source");
    put(&source, "new");
    let hash = hub_discovery::fingerprint::hash_file(&source).unwrap();
    let blocked = dir.path().join("blocked");
    fs::create_dir_all(blocked.join("x")).unwrap();
    let files: Vec<NewFile> = [&a, &blocked]
        .map(|target| NewFile {
            target: target.clone(),
            source: source.clone(),
            hash: hash.clone(),
            modified_ms: 1_000_000_000_000,
        })
        .into();
    assert!(
        place::replace(
            &files,
            std::slice::from_ref(&b),
            &dir.path().join("backups/game/2")
        )
        .is_err()
    );
    assert_eq!(fs::read_to_string(&a).unwrap(), "old a");
    assert_eq!(fs::read_to_string(&b).unwrap(), "old b");
}

fn hydra_game(shop: &str, id: &str, title: &str, exe: &Path, prefix: Option<&Path>) -> LibraryGame {
    put(exe, "x");
    LibraryGame {
        shop: shop.into(),
        object_id: id.into(),
        title: title.into(),
        executable: Some(exe.into()),
        prefix: prefix.map(Path::to_path_buf),
    }
}

/// A game Hydra installed: not in Steam's library, known by what the user
/// linked in the app.
#[test]
fn a_hydra_game_is_known_without_steam() {
    let mut w = world();
    let pc = w.pc.root.path().join("Games/Portable Quest");
    let exe = pc.join("Binaries/Win64/quest.exe");
    w.pc.library = vec![hydra_game("steam", "777", "Portable Quest", &exe, None)];
    put(&pc.join("Saves/one.sav"), "from the pc");
    let deck = w.deck.root.path().join("Games/elsewhere");
    let prefix = w.deck.root.path().join("prefixes/777");
    fs::create_dir_all(prefix.join("drive_c/users/steamuser/Documents")).unwrap();
    let exe = deck.join("quest.exe");
    w.deck.library = vec![hydra_game(
        "steam",
        "777",
        "Portable Quest",
        &exe,
        Some(&prefix),
    )];

    assert_eq!(w.pc.sync(&w.store).uploaded, ["Portable Quest"]);
    assert_eq!(w.deck.sync(&w.store).restored, ["Portable Quest"]);
    assert_eq!(
        fs::read_to_string(deck.join("Saves/one.sav")).unwrap(),
        "from the pc"
    );
    let all = w.deck.sync(&w.store);
    let game = all
        .games
        .iter()
        .find(|g| g.title == "Portable Quest")
        .unwrap();
    assert_eq!(game.status, Status::Synced);
}

/// Like Steam Cloud: a device sends the saves of games the other doesn't
/// have, and the other takes them when it gets the game, before it starts.
#[test]
fn saves_wait_in_the_cloud_for_a_device_without_the_game() {
    let mut w = world();
    let title = "Portable Quest";
    let exe = w.deck.root.path().join("Games/quest/quest.exe");
    let prefix = w.deck.root.path().join("prefixes/777");
    let roaming = "drive_c/users/steamuser/AppData/Roaming/PortableQuest";
    put(&prefix.join(roaming).join("a/slot.sav"), "80 hours");
    w.deck.library = vec![hydra_game("steam", "777", title, &exe, Some(&prefix))];
    assert!(w.deck.sync(&w.store).uploaded.contains(&title.to_string()));

    // the PC only knows of it
    let before = w.pc.sync(&w.store);
    assert!(before.restored.is_empty(), "{before:#?}");
    let known = before.games.iter().find(|g| g.title == title).unwrap();
    assert_eq!(known.status, Status::NotInstalled);
    let game = known.game.clone();
    let here =
        w.pc.root
            .path()
            .join("Users/me/AppData/Roaming/PortableQuest");
    assert!(!here.exists());

    // downloaded, and about to start for the first time
    let exe = w.pc.root.path().join("Downloads/Portable Quest/quest.exe");
    put(&exe, "");
    w.pc.library = vec![hydra_game("steam", "777", title, &exe, None)];
    let first =
        w.pc.with(&w.store, Vec::new(), |e| e.sync(Some(&game), true).unwrap());
    assert_eq!(first.restored, [title], "{first:#?}");
    let save = here.join("a/slot.sav");
    assert_eq!(fs::read_to_string(&save).unwrap(), "80 hours");

    // and what is played here goes back
    put(&save, "81 hours");
    assert_eq!(w.pc.sync(&w.store).uploaded, [title]);
    assert!(w.deck.sync(&w.store).restored.contains(&title.to_string()));
    let back = fs::read_to_string(prefix.join(roaming).join("a/slot.sav")).unwrap();
    assert_eq!(back, "81 hours");
}

/// No rule anywhere names the save: the user picks the folder on one device
/// and the other finds its place by itself.
#[test]
fn a_picked_folder_follows_to_the_other_device() {
    let mut w = world();
    let title = "Homemade Game";
    let documents = w.pc.root.path().join("Users/me/Documents");
    put(&documents.join("HomeData/slot1.dat"), "made here");
    put(&documents.join("HomeData/logs/run.log"), "noise");
    let exe = w.pc.root.path().join("Games/Home/home.exe");
    w.pc.library = vec![hydra_game("custom", "id", title, &exe, None)];
    let prefix = w.deck.root.path().join("prefixes/home");
    let there = prefix.join("drive_c/users/steamuser/Documents/HomeData");
    fs::create_dir_all(there.parent().unwrap()).unwrap();
    let exe = w.deck.root.path().join("Games/Home/home.exe");
    w.deck.library = vec![hydra_game("custom", "id", title, &exe, Some(&prefix))];

    let before = w.pc.sync(&w.store);
    let missing = before.without_saves.iter().find(|m| m.title == title);
    let game = missing
        .expect("listed as a game without a save")
        .game
        .clone();
    w.pc.with(&w.store, Vec::new(), |e| {
        e.state
            .folders
            .insert(game, vec![documents.join("HomeData")]);
        e.save_state().unwrap();
    });
    assert_eq!(w.pc.sync(&w.store).uploaded, [title]);
    assert_eq!(w.deck.sync(&w.store).restored, [title]);
    assert_eq!(
        fs::read_to_string(there.join("slot1.dat")).unwrap(),
        "made here"
    );
    assert!(!there.join("logs").exists(), "logs are not a save");

    // and back
    put(&there.join("slot1.dat"), "played there");
    assert_eq!(w.deck.sync(&w.store).uploaded, [title]);
    assert_eq!(w.pc.sync(&w.store).restored, [title]);
    let back = fs::read_to_string(documents.join("HomeData/slot1.dat")).unwrap();
    assert_eq!(back, "played there");
}

/// The game keeps a folder for each account in its own, and runs as another
/// one on every device.
#[test]
fn a_save_goes_to_the_account_the_game_uses_here() {
    let cloud = TempDir::new().unwrap();
    let store = Folder(cloud.path().into());
    let (mut deck, mut pc) = (Device::new(false), Device::new(true));
    for device in [&mut deck, &mut pc] {
        let folder = device.root.path().join("Games/God of War");
        put(&folder.join("GoW.exe"), "");
        let prefix = (!device.windows).then(|| device.root.path().join("prefix"));
        if let Some(prefix) = &prefix {
            fs::create_dir_all(prefix.join("drive_c/users/steamuser")).unwrap();
        }
        device.library = vec![LibraryGame {
            shop: "steam".into(),
            object_id: "1593500".into(),
            title: "God of War".into(),
            executable: Some(folder.join("GoW.exe")),
            prefix,
        }];
    }
    let saves = |d: &Device| {
        let home = if d.windows {
            "Users/me"
        } else {
            "prefix/drive_c/users/steamuser"
        };
        d.root.path().join(home).join("Saved Games/God of War")
    };
    const DECK: &str = "1420711335/slot0/game.sav";
    const PC: &str = "2067922899/slot0/game.sav";
    let read = |d: &Device, name: &str| fs::read_to_string(saves(d).join(name)).ok();
    let war = |outcome: &Outcome| -> GameStatus {
        let game = outcome.games.iter().find(|g| g.title == "God of War");
        game.unwrap_or_else(|| panic!("{outcome:#?}")).clone()
    };
    let play = |d: &Device, name: &str, text: &str| {
        // newer than what was there
        let path = saves(d).join(name);
        put(&path, text);
        let time = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
        let file = fs::File::options().write(true).open(path).unwrap();
        file.set_modified(time).unwrap();
    };
    put(&saves(&deck).join(DECK), "deck");
    deck.with(&store, Vec::new(), |e| {
        let game = war(&e.sync(None, false).unwrap()).game;
        e.state.confirmed.insert(game);
        e.save_state().unwrap();
    });
    assert_eq!(deck.sync(&store).uploaded, ["God of War"]);

    // the PC has its own, in a folder the user picked by hand
    put(&saves(&pc).join(PC), "pc");
    let game = war(&deck.sync(&store)).game;
    pc.with(&store, Vec::new(), |e| {
        let own = saves(&pc).join("2067922899");
        e.state.folders.insert(game.clone(), vec![own]);
        e.save_state().unwrap();
    });
    let seen = war(&pc.sync(&store));
    assert_eq!(seen.status, Status::Conflict, "{seen:#?}");
    let theirs = seen.versions.iter().find(|v| v.newest).unwrap().id.clone();
    pc.choose(&store, &seen, Some(&theirs));
    assert_eq!(read(&pc, PC).as_deref(), Some("deck"));
    assert_eq!(read(&pc, DECK), None);
    assert_eq!(war(&pc.sync(&store)).status, Status::Synced);

    // and from now on both ways, each under its own number
    play(&pc, PC, "pc 2");
    assert_eq!(pc.sync(&store).uploaded, ["God of War"]);
    assert_eq!(deck.sync(&store).restored, ["God of War"]);
    assert_eq!(read(&deck, DECK).as_deref(), Some("pc 2"));
    assert_eq!(read(&deck, PC), None);
    play(&deck, DECK, "deck 3");
    assert_eq!(deck.sync(&store).uploaded, ["God of War"]);
    assert_eq!(pc.sync(&store).restored, ["God of War"]);
    assert_eq!(read(&pc, PC).as_deref(), Some("deck 3"));

    // an earlier version put the other device's folder beside this one's, and
    // it is the newer one: the game still uses its own
    play(&deck, DECK, "deck 4");
    assert_eq!(deck.sync(&store).uploaded, ["God of War"]);
    put(&saves(&pc).join(DECK), "deck 4");
    let new = fs::File::options()
        .write(true)
        .open(saves(&pc).join(DECK))
        .unwrap();
    new.set_modified(std::time::SystemTime::now()).unwrap();
    drop(new);
    pc.with(&store, Vec::new(), |e| {
        e.state.accounts.clear();
        e.save_state().unwrap();
    });
    let seen = war(&pc.sync(&store));
    let used = seen.copies.iter().find(|c| c.used).unwrap();
    assert!(used.prefix.ends_with("2067922899"), "{seen:#?}");
    if seen.status == Status::Conflict {
        let newest = seen.versions.iter().find(|v| v.newest).unwrap();
        pc.choose(&store, &seen, Some(&newest.id));
    }
    assert_eq!(read(&pc, PC).as_deref(), Some("deck 4"));
    fs::remove_dir_all(saves(&pc).join("1420711335")).unwrap();

    // another number's folder too: the one played last is the game's, and
    // the other stays as it is
    let other = Device::new(true);
    let other = Device {
        library: vec![LibraryGame {
            executable: Some(other.root.path().join("Games/God of War/GoW.exe")),
            ..pc.library[0].clone()
        }],
        ..other
    };
    const OTHER: &str = "123456789/slot0/game.sav";
    put(&other.root.path().join("Games/God of War/GoW.exe"), "");
    put(&saves(&other).join(PC), "old");
    play(&other, OTHER, "mine");
    let seen = war(&other.sync(&store));
    assert_eq!((seen.status, seen.copies.len()), (Status::Conflict, 2));
    assert!(seen.copies[0].used && seen.copies[0].prefix.ends_with("123456789"));
    let newest = |g: &GameStatus| g.versions.iter().find(|v| v.newest).unwrap().id.clone();
    other.choose(&store, &seen, Some(&newest(&seen)));
    assert_eq!(read(&other, OTHER).as_deref(), Some("deck 4"));
    assert_eq!(read(&other, PC).as_deref(), Some("old"));
    let time = std::time::Duration::from_secs(5);
    let step = |d: &Device, name: &str| {
        let file = fs::File::options()
            .write(true)
            .open(saves(d).join(name))
            .unwrap();
        file.set_modified(std::time::SystemTime::now() + time)
            .unwrap();
    };
    play(&other, OTHER, "other 4");
    step(&other, OTHER);
    assert_eq!(other.sync(&store).uploaded, ["God of War"]);
    assert_eq!(deck.sync(&store).restored, ["God of War"]);
    assert_eq!(read(&deck, DECK).as_deref(), Some("other 4"));

    // removed, and another copy installed that runs as a new number: the old
    // save goes on there, and what the copy made is kept as a version
    let fresh = "987654321/slot0/game.sav";
    put(&saves(&deck).join(fresh), "a new start");
    step(&deck, fresh);
    assert_eq!(deck.sync(&store).restored, ["God of War"]);
    assert_eq!(read(&deck, fresh).as_deref(), Some("other 4"));
    let seen = war(&deck.sync(&store));
    assert_eq!(seen.status, Status::Synced, "{seen:#?}");
    let blobs = fs::read_dir(cloud.path().join("blobs")).unwrap();
    let kept = blobs.flatten().any(|b| {
        let text = root_of(&deck).join("text");
        hub_sync::pack::unpack(&b.path(), &text, "a new start".len() as u64).is_ok()
            && fs::read_to_string(text).unwrap() == "a new start"
    });
    assert!(kept);

    // one that is no new folder any more is asked about
    let later = "555444333/slot0/game.sav";
    put(&saves(&deck).join(later), "played for days");
    step(&deck, later);
    let time = std::time::SystemTime::now() + std::time::Duration::from_secs(20);
    fs::File::options()
        .write(true)
        .open(saves(&deck).join(later))
        .unwrap()
        .set_modified(time)
        .unwrap();
    let seen = deck.with(&store, Vec::new(), |e| {
        e.new_for = std::time::Duration::ZERO;
        war(&e.sync(None, true).unwrap())
    });
    assert_eq!(seen.status, Status::Conflict, "{seen:#?}");
    assert_eq!(read(&deck, later).as_deref(), Some("played for days"));
}

/// The computer may be switched off while the game runs: its save is there
/// already. The last four that differ are kept, and one for each time played.
#[test]
fn sent_while_playing_and_only_four_are_kept() {
    let cloud = TempDir::new().unwrap();
    let store = Folder(cloud.path().into());
    let (deck, pc) = (Device::new(false), Device::new(true));
    let running = |d: &Device| Process {
        pid: 9,
        parent: None,
        name: "eldenring.exe".into(),
        executable: Some(d.steam().join("steamapps/common/ELDEN RING/eldenring.exe")),
        steam_app: Some(1_245_620),
        shortcut: None,
        prefix: None,
    };
    let play = |text: &str, time: &str| {
        deck.write("ER0000.sl2", text);
        deck.with(&store, vec![running(&deck)], |e| {
            let game = elden(&e.sync(None, false).unwrap()).clone();
            assert_eq!(game.status, Status::Busy);
            e.state.playing.insert(game.game.clone(), time.into());
            e.while_playing = true;
            let sent = e.sync(Some(&game.game), true).unwrap();
            assert_eq!(sent.uploaded, ["ELDEN RING"], "{sent:#?}");
        });
    };
    let blobs = || fs::read_dir(cloud.path().join("blobs")).unwrap().count();
    for time in ["one", "two", "three", "four", "five", "six"] {
        for part in 0..3 {
            play(&format!("{time} {part}"), time);
            // the other device has it while the game still runs here
            assert_eq!(pc.sync(&store).restored, ["ELDEN RING"]);
            assert_eq!(pc.read("ER0000.sl2"), Some(format!("{time} {part}")));
        }
        assert_eq!(elden(&deck.sync(&store)).status, Status::Synced);
    }
    let seen = elden(&deck.sync(&store)).clone();
    assert_eq!(seen.versions.len(), 4, "{seen:#?}");
    assert_eq!(blobs(), 4);
    assert_eq!(elden(&pc.sync(&store)).versions.len(), 4);

    // each of them can be gone back to, and what is here now is kept too
    let oldest = seen.versions.last().unwrap().id.clone();
    pc.choose(&store, &seen, Some(&oldest));
    assert_eq!(pc.read("ER0000.sl2").as_deref(), Some("three 2"));
    assert_eq!(deck.sync(&store).restored, ["ELDEN RING"]);
    assert_eq!(deck.read("ER0000.sl2").as_deref(), Some("three 2"));
    let newest = &elden(&deck.sync(&store)).versions.clone()[1..];
    assert!(newest.iter().any(|v| !v.newest));

    // while it runs nothing is put in its place
    pc.write("ER0000.sl2", "from the pc");
    assert_eq!(pc.sync(&store).uploaded, ["ELDEN RING"]);
    deck.with(&store, vec![running(&deck)], |e| {
        e.while_playing = true;
        let seen = e.sync(Some(&seen.game), true).unwrap();
        assert!(seen.restored.is_empty() && seen.uploaded.is_empty());
    });
    assert_eq!(deck.read("ER0000.sl2").as_deref(), Some("three 2"));
}

fn root_of(device: &Device) -> PathBuf {
    device.root.path().to_path_buf()
}

/// The computer went off while the game wrote: what is left is nothing but
/// zeros, and never replaces a good save.
#[test]
fn a_save_cut_off_while_written_is_not_sent() {
    let cloud = TempDir::new().unwrap();
    let store = Folder(cloud.path().into());
    let deck = Device::new(false);
    deck.write("ER0000.sl2", "80 hours");
    assert_eq!(deck.sync(&store).uploaded, ["ELDEN RING"]);
    for broken in ["", "\0\0\0\0\0\0\0\0"] {
        deck.write("ER0000.sl2", broken);
        let seen = elden(&deck.sync(&store)).clone();
        assert_eq!(seen.status, Status::Conflict);
        assert_eq!(seen.message.as_deref(), Some("broken-save"));
        assert_eq!(seen.versions.len(), 1);
    }
    let seen = elden(&deck.sync(&store)).clone();
    deck.choose(&store, &seen, Some(&seen.versions[0].id));
    assert_eq!(deck.read("ER0000.sl2").as_deref(), Some("80 hours"));
}

/// Thirty megabytes of nothing with a few letters in them are a few bytes in
/// the cloud, and the same file again on the other device.
#[test]
fn an_empty_save_costs_nothing_to_send() {
    let cloud = TempDir::new().unwrap();
    let store = Folder(cloud.path().into());
    let (deck, pc) = (Device::new(false), Device::new(true));
    let mut text = "\0".repeat(30_000_000);
    text.push_str("80 hours");
    deck.write("ER0000.sl2", &text);
    assert_eq!(deck.sync(&store).uploaded, ["ELDEN RING"]);
    let size: u64 = fs::read_dir(cloud.path().join("blobs"))
        .unwrap()
        .flatten()
        .map(|b| b.metadata().unwrap().len())
        .sum();
    assert!(size < 200_000, "{size}");
    assert_eq!(pc.sync(&store).restored, ["ELDEN RING"]);
    assert!(pc.read("ER0000.sl2") == Some(text));
}

/// Steam Cloud brings the save itself: Drive only gets a copy.
#[test]
fn what_steam_cloud_keeps_is_only_sent() {
    let w = world();
    let cloud = |d: &Device| put(&d.steam().join("userdata/7/1245620/remotecache.vdf"), "x");
    cloud(&w.deck);
    w.deck.write("ER0000.sl2", "level 1");
    assert_eq!(w.deck.sync(&w.store).uploaded, ["ELDEN RING"]);
    // the PC has a copy that Steam Cloud doesn't know, and plays on
    assert_eq!(w.pc.sync(&w.store).restored, ["ELDEN RING"]);
    w.pc.write("ER0000.sl2", "level 22");
    assert_eq!(w.pc.sync(&w.store).uploaded, ["ELDEN RING"]);
    for _ in 0..2 {
        let seen = w.deck.sync(&w.store);
        assert!(seen.restored.is_empty() && seen.uploaded.is_empty());
        assert_eq!(elden(&seen).status, Status::Synced);
        assert_eq!(w.deck.read("ER0000.sl2").unwrap(), "level 1");
    }
    // both went on: sent without a question here, and asked about there
    w.deck.write("ER0000.sl2", "level 333");
    let seen = w.deck.sync(&w.store);
    assert_eq!(seen.uploaded, ["ELDEN RING"]);
    assert_eq!(elden(&seen).status, Status::Synced);
    let seen = w.pc.sync(&w.store);
    assert_eq!(elden(&seen).status, Status::Conflict);
    assert_eq!(w.pc.read("ER0000.sl2").unwrap(), "level 22");
    // the choice there changes nothing here, and is here when asked for
    w.pc.choose(&w.store, elden(&seen), None);
    assert!(w.deck.sync(&w.store).restored.is_empty());
    assert_eq!(w.deck.read("ER0000.sl2").unwrap(), "level 333");
    let seen = w.deck.sync(&w.store);
    let theirs = elden(&seen).versions.iter().find(|v| v.newest).unwrap();
    w.deck.choose(&w.store, elden(&seen), Some(&theirs.id));
    assert_eq!(w.deck.read("ER0000.sl2").unwrap(), "level 22");
    assert!(w.deck.sync(&w.store).uploaded.is_empty());
}

/// Installed, and never started here: Steam brings it.
#[test]
fn steam_cloud_brings_the_first_save_too() {
    let w = world();
    w.pc.write("ER0000.sl2", "level 1");
    w.pc.sync(&w.store);
    put(
        &w.deck.steam().join("userdata/7/1245620/remotecache.vdf"),
        "x",
    );
    let seen = w.deck.sync(&w.store);
    assert!(seen.restored.is_empty() && w.deck.read("ER0000.sl2").is_none());
    assert_eq!(elden(&seen).message.as_deref(), Some("steam-cloud"));
}
