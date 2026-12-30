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
    let blob = w.store.0.join("blobs").join(&better);
    fs::write(&blob, "bettex").unwrap();
    let broken = w.deck.sync(&w.store);
    assert_eq!(elden(&broken).status, Status::Blocked);
    assert_eq!(w.deck.read("ER0000.sl2").as_deref(), Some("good"));
    fs::write(&blob, "better").unwrap();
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
