//! One game added to Steam three times: three Proton prefixes, three saves.
#![cfg(unix)]

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use hub_discovery::machine::Machine;
use hub_discovery::manifest::Manifest;
use hub_discovery::shortcuts;
use hub_sync::clean::{self, Junk, Kind};
use hub_sync::engine::{Engine, GameStatus, Status};
use hub_sync::store::Folder;
use tempfile::TempDir;

const MANIFEST: &str = r#"
"God of War":
  files:
    "<home>/Saved Games/God of War": { tags: [save], when: [{ os: windows }] }
  steam: { id: 1593500 }
"#;
const OWNED: &str = "1593500";
const OLD: u32 = 2_835_922_808;
const NOW: u32 = 3_621_667_074;

/// As Steam writes it.
fn vdf(list: &[(u32, &str, &str)]) -> Vec<u8> {
    let mut out = b"\0shortcuts\0".to_vec();
    for (at, (id, title, exe)) in list.iter().enumerate() {
        out.extend(format!("\0{at}\0").bytes());
        out.extend(b"\x02appid\0");
        out.extend(id.to_le_bytes());
        out.extend(format!("\x01AppName\0{title}\0\x01Exe\0\"{exe}\"\0").bytes());
        out.extend(b"\0tags\0\x010\0x\0\x08\x08");
    }
    out.extend(b"\x08\x08");
    out
}

struct Deck {
    /// As a session does; without: only the prefixes are known.
    with_shortcuts: bool,
    /// The user is asked about a new start, however new it is.
    asks: bool,
    root: TempDir,
    cloud: TempDir,
}

impl Deck {
    fn new() -> Deck {
        let deck = Deck {
            with_shortcuts: false,
            asks: false,
            root: TempDir::new().unwrap(),
            cloud: TempDir::new().unwrap(),
        };
        deck.save(OWNED, "from steam", 30);
        deck.save(&OLD.to_string(), "80 hours", 20);
        deck.save(&NOW.to_string(), "a new start", 1);
        deck.shortcuts(&[(NOW, "God of War", "/games/gow/GoW.exe")]);
        deck
    }

    fn apps(&self) -> PathBuf {
        self.root.path().join(".local/share/Steam/steamapps")
    }

    fn prefix(&self, id: &str) -> PathBuf {
        self.apps().join("compatdata").join(id)
    }

    fn user(&self, id: &str) -> PathBuf {
        self.prefix(id).join("pfx/drive_c/users/steamuser")
    }

    fn file(&self, id: &str) -> PathBuf {
        self.user(id).join("Saved Games/God of War/game.sav")
    }

    fn save(&self, id: &str, text: &str, days: u64) {
        put(&self.file(id), text, days);
    }

    fn shortcuts(&self, list: &[(u32, &str, &str)]) {
        let file = self
            .root
            .path()
            .join(".local/share/Steam/userdata/1/config/shortcuts.vdf");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, vdf(list)).unwrap();
    }

    fn with<T>(&self, work: impl FnOnce(&mut Engine) -> T) -> T {
        let manifest = Manifest::parse(MANIFEST).unwrap();
        let mut manifest = manifest;
        let mut machine = Machine::linux(self.root.path());
        if self.with_shortcuts
            && let Some(list) = shortcuts::all(&machine.steam_roots)
        {
            machine.add_shortcuts(&list, &mut manifest);
        }
        let store = Folder(self.cloud.path().into());
        let folder = self.root.path().join("state");
        let mut engine = Engine::open(&folder, &store, &machine, &manifest, Vec::new()).unwrap();
        if self.asks {
            engine.new_for = Duration::ZERO;
        }
        work(&mut engine)
    }

    fn sync(&self) -> GameStatus {
        self.with(|e| {
            let outcome = e.sync(None, true).unwrap();
            assert_eq!(outcome.games.len(), 1, "{outcome:#?}");
            outcome.games[0].clone()
        })
    }

    fn confirm(&self) {
        let game = self.sync().game;
        self.with(|e| {
            e.state.confirmed.insert(game);
            e.save_state().unwrap();
        });
    }

    fn junk(&self) -> Vec<Junk> {
        self.with(|e| clean::list(e, &[]).unwrap())
    }

    fn delete(&self, ids: &[&str]) -> clean::Cleaned {
        let paths: Vec<PathBuf> = ids.iter().map(|id| self.prefix(id)).collect();
        self.with(|e| clean::delete(e, &paths, &[]).unwrap())
    }
}

fn put(path: &Path, text: &str, days: u64) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    let when = SystemTime::now() - Duration::from_secs(days * 86_400);
    let file = fs::File::options().write(true).open(path).unwrap();
    file.set_modified(when).unwrap();
}

fn ids(junk: &[Junk], kind: Kind) -> Vec<&str> {
    let mut out: Vec<&str> = junk
        .iter()
        .filter(|j| j.kind == kind)
        .map(|j| j.id.as_str())
        .collect();
    out.sort();
    out
}

#[test]
fn steams_list_is_read_and_a_strange_one_is_not_empty() {
    let bytes = vdf(&[(OLD, "A", "/a"), (NOW, "B", "/b")]);
    let list = shortcuts::parse(&bytes).unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!((list[1].id, list[1].title.as_str()), (NOW, "B"));
    assert!(list[0].command.contains("/a"));
    assert_eq!(shortcuts::parse(&bytes[..bytes.len() - 9]), None);
    assert_eq!(shortcuts::parse(b"{}"), None);
}

#[test]
fn the_save_played_last_is_the_games_until_the_user_says_otherwise() {
    let deck = Deck::new();
    deck.confirm();
    let game = deck.sync();
    assert_eq!(game.status, Status::Synced);
    assert_eq!(game.copies.len(), 3);
    assert!(
        game.copies[0].used
            && game.copies[0]
                .prefix
                .starts_with(deck.prefix(&NOW.to_string()))
    );
    assert_eq!(game.versions.len(), 1);

    let old = deck.prefix(&OLD.to_string()).join("pfx");
    deck.with(|e| {
        e.state.copies.insert(game.game.clone(), old.clone());
        e.state.chosen_now.insert(game.game.clone());
        e.save_state().unwrap();
    });
    let after = deck.sync();
    assert_eq!(after.status, Status::Synced);
    assert_eq!(after.copies[0].prefix, old);
    // both are in the cloud, and nothing here was touched
    assert_eq!(after.versions.len(), 2);
    for (id, text) in [(OLD, "80 hours"), (NOW, "a new start")] {
        assert_eq!(
            fs::read_to_string(deck.file(&id.to_string())).unwrap(),
            text
        );
    }
}

#[test]
fn an_old_prefix_goes_and_its_save_stays() {
    let deck = Deck::new();
    deck.confirm();
    deck.sync();
    put(
        &deck.user(&OLD.to_string()).join("Documents/odd/thing.bin"),
        "?",
        20,
    );
    put(
        &deck.user(&OLD.to_string()).join("AppData/Local/Temp/x.tmp"),
        "x",
        20,
    );
    std::os::unix::fs::symlink(
        deck.root.path(),
        deck.prefix(&OLD.to_string()).join("pfx/z:"),
    )
    .unwrap();
    fs::create_dir_all(deck.apps().join("shadercache/777")).unwrap();
    fs::create_dir_all(deck.apps().join("compatdata/0")).unwrap();

    let junk = deck.junk();
    // the shortcut Steam still has is not offered
    let old = OLD.to_string();
    assert_eq!(ids(&junk, Kind::Prefix), [OWNED, old.as_str()]);
    assert_eq!(ids(&junk, Kind::Shaders), ["777"]);
    assert!(
        junk.iter()
            .filter(|j| j.kind == Kind::Prefix)
            .all(|j| j.title == "God of War")
    );

    let done = deck.delete(&[&old]);
    assert!(done.failed.is_empty(), "{done:?}");
    assert_eq!(done.saves, ["God of War"]);
    assert!(!deck.prefix(&old).exists());
    assert!(deck.root.path().exists() && deck.file(&NOW.to_string()).exists());

    let game = deck.sync();
    assert_eq!(game.status, Status::Synced);
    let newest = game.versions.iter().filter(|v| v.newest).count();
    assert_eq!((game.versions.len(), newest), (3, 1));
    // the old save can come back, from the cloud and from this disk
    let hours = game.versions.iter().find(|v| v.size == 8).unwrap();
    deck.with(|e| e.choose(&game.game, "windows", Some(&hours.id)).unwrap());
    assert_eq!(
        fs::read_to_string(deck.file(&NOW.to_string())).unwrap(),
        "80 hours"
    );
    let kept = deck.junk();
    let kept = kept.iter().find(|j| j.kind == Kind::Kept).unwrap();
    assert!(kept.path.join("steamuser/Documents/odd/thing.bin").exists());
    assert!(!kept.path.join("steamuser/AppData/Local/Temp").exists());
}

#[test]
fn what_is_used_is_never_deleted() {
    let deck = Deck::new();
    let (old, now) = (OLD.to_string(), NOW.to_string());
    put(
        &deck.prefix(&old).join("pfx/drive_c/Games/GoW/GoW.exe"),
        "",
        20,
    );
    let program = deck.junk();
    let program = program.iter().find(|j| j.id == old).unwrap();
    assert_eq!(program.programs, ["Games"]);

    // another shortcut starts the game that is in the old prefix
    let exe = deck.prefix(&old).join("pfx/drive_c/Games/GoW/GoW.exe");
    deck.shortcuts(&[(NOW, "God of War", exe.to_str().unwrap())]);
    assert_eq!(ids(&deck.junk(), Kind::Prefix), [OWNED]);
    let done = deck.delete(&[&old, &now]);
    assert_eq!((done.deleted.len(), done.failed.len()), (0, 2));

    // Steam's list can't be read: nothing is known to be unused
    let file = ".local/share/Steam/userdata/1/config/shortcuts.vdf";
    fs::write(deck.root.path().join(file), b"\0shortcuts\0\0").unwrap();
    assert!(deck.with(|e| clean::list(e, &[])).is_err());

    // the cloud can't be reached: the save has no other copy
    deck.shortcuts(&[(NOW, "God of War", "/games/gow/GoW.exe")]);
    fs::remove_dir_all(deck.cloud.path()).unwrap();
    fs::write(deck.cloud.path(), "not a folder").unwrap();
    let done = deck.delete(&[&old]);
    assert_eq!(done.failed.len(), 1);
    assert!(deck.file(&old).exists() && deck.file(&now).exists());
}

/// Played in one prefix and synced, then removed from Steam and added again.
fn added_again() -> (Deck, String) {
    let deck = Deck {
        with_shortcuts: true,
        asks: true,
        root: TempDir::new().unwrap(),
        cloud: TempDir::new().unwrap(),
    };
    deck.save(&OLD.to_string(), "80 hours", 20);
    deck.shortcuts(&[(OLD, "God of War", "/games/gow/GoW.exe")]);
    deck.confirm();
    let game = deck.sync();
    assert_eq!(game.status, Status::Synced);
    deck.shortcuts(&[(NOW, "God of War", "/games/gow/GoW.exe")]);
    fs::create_dir_all(deck.user(&NOW.to_string())).unwrap();
    (deck, game.game)
}

fn text(deck: &Deck, id: u32) -> String {
    fs::read_to_string(deck.file(&id.to_string())).unwrap_or_default()
}

#[test]
fn a_game_added_again_gets_its_save() {
    let (deck, _) = added_again();
    deck.sync();
    assert_eq!(text(&deck, NOW), "80 hours");
    assert_eq!(text(&deck, OLD), "80 hours");
    // from now on the new one is the game's
    deck.save(&NOW.to_string(), "81 hours", 0);
    let game = deck.sync();
    assert_eq!(game.status, Status::Synced);
    assert_eq!(game.versions.len(), 2);
    assert_eq!(text(&deck, OLD), "80 hours");
}

#[test]
fn also_when_the_old_prefix_is_deleted() {
    let (deck, _) = added_again();
    fs::remove_dir_all(deck.prefix(&OLD.to_string())).unwrap();
    assert_eq!(deck.sync().status, Status::Synced);
    assert_eq!(text(&deck, NOW), "80 hours");
}

#[test]
fn a_new_start_never_replaces_the_old_save() {
    for gone in [false, true] {
        let (deck, id) = added_again();
        deck.save(&NOW.to_string(), "a new start", 0);
        if gone {
            fs::remove_dir_all(deck.prefix(&OLD.to_string())).unwrap();
        }
        let game = deck.sync();
        assert_eq!(game.status, Status::Conflict);
        assert_eq!(game.message.as_deref(), Some("new-install"));
        assert_eq!(game.versions.len(), 1);
        assert_eq!(text(&deck, NOW), "a new start");
        // the user wants the old one: the new start is kept in the cloud
        let old = game.versions[0].id.clone();
        deck.with(|e| e.choose(&id, "windows", Some(&old)).unwrap());
        assert_eq!(text(&deck, NOW), "80 hours");
        let after = deck.sync();
        assert_eq!(after.status, Status::Synced);
        assert!(after.versions.iter().any(|v| v.size == 11));
    }
}

/// The game was installed again, and has made a save of its own.
#[test]
fn a_new_copy_goes_on_with_the_old_save() {
    let (deck, _) = added_again();
    let deck = Deck {
        asks: false,
        ..deck
    };
    deck.save(&NOW.to_string(), "a new start", 0);
    deck.sync();
    assert_eq!(text(&deck, NOW), "80 hours");
    let game = deck.sync();
    assert_eq!(game.status, Status::Synced);
    assert!(game.versions.iter().any(|v| v.size == 11));
}

#[test]
fn the_copy_the_user_picks_goes_where_the_game_runs() {
    let (deck, id) = added_again();
    deck.save(&NOW.to_string(), "a new start", 0);
    assert_eq!(deck.sync().status, Status::Conflict);
    let old = deck.prefix(&OLD.to_string()).join("pfx");
    deck.with(|e| {
        e.state.copies.insert(id.clone(), old);
        e.state.chosen_now.insert(id.clone());
        e.save_state().unwrap();
    });
    deck.sync();
    assert_eq!(text(&deck, NOW), "80 hours");
    let game = deck.sync();
    assert_eq!(game.status, Status::Synced);
    assert!(game.versions.iter().any(|v| v.size == 11));
    assert!(deck.with(|e| e.state.chosen_now.is_empty()));
}
