//! Real folders on disk, laid out as Steam, Heroic, Lutris and Proton do.

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use hub_discovery::classify::{FileKind, Tags, classify};
use hub_discovery::fingerprint::{fingerprint, is_settled};
use hub_discovery::learn::{ChangeKind, Reason, Snapshot, analyze, changes, roots};
use hub_discovery::learned::{Decision, Learned, title_uuid};
use hub_discovery::machine::{Install, Machine, Store};
use hub_discovery::manifest::Manifest;
use hub_discovery::mapping::{Target, target};
use hub_discovery::process::{self, Identity, Process, Role};
use hub_discovery::scan::{Confidence, Detection, Evidence, Report, scan, scan_for};
use tempfile::TempDir;

const MANIFEST: &str = r#"
"The Witcher 3: Wild Hunt":
  files:
    "<winDocuments>/The Witcher 3/*.settings": { tags: [config], when: [{ os: windows }] }
    "<winDocuments>/The Witcher 3/gamesaves/*.sav": { tags: [save], when: [{ os: windows }] }
  installDir: { "The Witcher 3": {} }
  steam: { id: 292030 }
  gog: { id: 1495134320 }
"ELDEN RING":
  files:
    "<winAppData>/EldenRing/<storeUserId>": { tags: [save], when: [{ os: windows }] }
    "<winAppData>/EldenRing/GraphicsConfig.xml": { tags: [config], when: [{ os: windows }] }
  installDir: { "ELDEN RING": {} }
  steam: { id: 1245620 }
"Stardew Valley":
  files:
    "<winAppData>/StardewValley/Saves": { tags: [save], when: [{ os: windows }] }
    "<xdgConfig>/StardewValley": { tags: [config], when: [{ os: linux }] }
    "<xdgConfig>/StardewValley/Saves": { tags: [save], when: [{ os: linux }] }
  installDir: { "Stardew Valley": {} }
  steam: { id: 413150 }
"Celeste":
  files:
    "<base>/Saves/*.celeste": { tags: [save], when: [{ os: windows }] }
  installDir: { "Celeste": {} }
  launch: { "<base>/Celeste.exe": [{ when: [{ os: windows }] }] }
  steam: { id: 504230 }
"Twin": { files: { "<winAppData>/Shared": { tags: [save] } }, steam: { id: 11 } }
"Twin Deluxe": { files: { "<winAppData>/Shared": { tags: [save] } }, steam: { id: 12 } }
"Too Wide": { files: { "<winDocuments>/My Games": { tags: [save] } }, steam: { id: 13 } }
"Reg Game": { registry: { "HKEY_CURRENT_USER/Software/Reg": { tags: [save] } }, steam: { id: 14 } }
"Old Name": { alias: "Celeste" }
"#;

fn put(path: PathBuf, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn app(library: &Path, id: u64, name: &str, dir: &str) {
    put(
        library.join(format!("steamapps/appmanifest_{id}.acf")),
        &format!(
            "\"AppState\"\n{{\n\t\"appid\"\t\"{id}\"\n\t\"name\"\t\"{name}\"\n\t\"installdir\"\t\"{dir}\"\n}}"
        ),
    );
    fs::create_dir_all(library.join("steamapps/common").join(dir)).unwrap();
}

fn user(library: &Path, id: u64) -> PathBuf {
    library.join(format!(
        "steamapps/compatdata/{id}/pfx/drive_c/users/steamuser"
    ))
}

fn libraries(steam: &Path, others: &[&Path]) {
    let mut text = String::from("\"libraryfolders\"\n{\n");
    for (i, path) in std::iter::once(&steam).chain(others).enumerate() {
        text += &format!(
            "\"{i}\" {{ \"path\" \"{}\" }}\n",
            path.display().to_string().replace('\\', "\\\\")
        );
    }
    put(steam.join("steamapps/libraryfolders.vdf"), &(text + "}"));
}

fn find<'a>(report: &'a Report, title: &str) -> &'a Detection {
    report
        .detections
        .iter()
        .find(|d| d.title == title)
        .unwrap_or_else(|| panic!("{title} not found in {:#?}", report.detections))
}

fn manifest() -> Manifest {
    Manifest::parse(MANIFEST).unwrap()
}

#[test]
fn proton_saves_on_every_library() {
    let home = TempDir::new().unwrap();
    let ssd = TempDir::new().unwrap();
    let steam = home.path().join(".local/share/Steam");
    libraries(&steam, &[ssd.path()]);
    app(&steam, 1245620, "ELDEN RING", "ELDEN RING");
    app(ssd.path(), 292030, "The Witcher 3", "The Witcher 3");
    let id = "76561198000000001";
    put(
        user(&steam, 1245620).join(format!("AppData/Roaming/EldenRing/{id}/ER0000.sl2")),
        "a",
    );
    put(
        user(&steam, 1245620).join("AppData/Roaming/EldenRing/GraphicsConfig.xml"),
        "g",
    );
    // Wine doesn't care about case; the scan can't either
    put(
        user(ssd.path(), 292030).join("Documents/the witcher 3/GameSaves/Quick.SAV"),
        "w",
    );

    put(
        user(ssd.path(), 292030).join("Documents/the witcher 3/GameSaves/Auto.sav"),
        "w",
    );

    let report = scan(&Machine::linux(home.path()), &manifest());
    let elden = find(&report, "ELDEN RING");
    let save = &elden
        .locations
        .iter()
        .find(|l| l.saves().next().is_some())
        .unwrap();
    assert_eq!(save.confidence, Confidence::High);
    assert_eq!(save.portable, "<winAppData>/EldenRing/<storeUserId>");
    assert_eq!(save.user_id.as_deref(), Some(id));
    let config = elden
        .locations
        .iter()
        .find(|l| l.only.as_deref() == Some("GraphicsConfig.xml"))
        .unwrap();
    assert_eq!(config.saves().count(), 0, "settings are not a save");

    let witcher = find(&report, "The Witcher 3: Wild Hunt");
    assert!(witcher.installed);
    assert_eq!(
        witcher.locations.len(),
        1,
        "one folder, not one place per file"
    );
    assert_eq!(witcher.locations[0].files.len(), 2);
    assert_eq!(witcher.locations[0].only.as_deref(), Some("*.sav"));
    assert!(witcher.locations[0].may_link_automatically());
    assert!(witcher.locations[0].path.starts_with(ssd.path()));
}

#[test]
fn a_steam_link_is_not_scanned_twice() {
    let home = TempDir::new().unwrap();
    let steam = home.path().join(".local/share/Steam");
    libraries(&steam, &[]);
    app(&steam, 292030, "The Witcher 3", "The Witcher 3");
    put(
        user(&steam, 292030).join("Documents/The Witcher 3/gamesaves/a.sav"),
        "w",
    );
    #[cfg(unix)]
    {
        fs::create_dir_all(home.path().join(".steam")).unwrap();
        std::os::unix::fs::symlink(&steam, home.path().join(".steam/root")).unwrap();
    }
    let machine = Machine::linux(home.path());
    assert_eq!(machine.steam_roots.len(), 1);
    assert_eq!(
        find(&scan(&machine, &manifest()), "The Witcher 3: Wild Hunt")
            .locations
            .len(),
        1
    );
}

#[test]
fn a_non_steam_shortcut_is_never_linked_alone() {
    let home = TempDir::new().unwrap();
    let steam = home.path().join(".local/share/Steam");
    libraries(&steam, &[]);
    put(
        user(&steam, 3_000_000_123).join("Documents/The Witcher 3/gamesaves/a.sav"),
        "w",
    );
    let report = scan(&Machine::linux(home.path()), &manifest());
    let location = &find(&report, "The Witcher 3: Wild Hunt").locations[0];
    assert_eq!(location.confidence, Confidence::Medium);
    assert!(location.evidence.contains(&Evidence::NotInstalled));
}

#[test]
fn a_prefix_only_holds_its_own_game() {
    let home = TempDir::new().unwrap();
    let steam = home.path().join(".local/share/Steam");
    libraries(&steam, &[]);
    app(&steam, 1245620, "ELDEN RING", "ELDEN RING");
    put(
        user(&steam, 1245620).join("Documents/The Witcher 3/gamesaves/a.sav"),
        "w",
    );
    let report = scan(&Machine::linux(home.path()), &manifest());
    assert!(
        report
            .detections
            .iter()
            .all(|d| d.title != "The Witcher 3: Wild Hunt")
    );
    assert_eq!(report.without_saves, ["ELDEN RING"]);
}

#[test]
fn native_linux_and_nested_rules() {
    let home = TempDir::new().unwrap();
    let steam = home.path().join(".local/share/Steam");
    libraries(&steam, &[]);
    app(&steam, 413150, "Stardew Valley", "Stardew Valley");
    let config = home.path().join(".config/StardewValley");
    put(config.join("Saves/Farm_1/Farm_1"), "farm");
    put(config.join("startup_preferences"), "p");
    let report = scan(&Machine::linux(home.path()), &manifest());
    let game = find(&report, "Stardew Valley");
    let saves: Vec<_> = game.locations.iter().flat_map(|l| l.saves()).collect();
    assert_eq!(saves.len(), 1);
    assert_eq!(saves[0].relative, "Farm_1/Farm_1");
    assert_eq!(
        game.locations.iter().map(|l| l.files.len()).sum::<usize>(),
        2,
        "no file twice"
    );
}

#[test]
fn shared_paths_and_broad_rules() {
    let drive = TempDir::new().unwrap();
    let home = drive.path().join("Users/me");
    put(home.join("AppData/Roaming/Shared/slot.dat"), "s");
    put(home.join("Documents/My Games/Other/x.sav"), "s");
    let steam = drive.path().join("Steam");
    libraries(&steam, &[]);

    // neither installed: ask
    let report = scan(
        &Machine::windows(drive.path(), &home, Some(&steam)),
        &manifest(),
    );
    assert_eq!(
        find(&report, "Twin").locations[0].confidence,
        Confidence::Low
    );
    assert_eq!(
        find(&report, "Twin").locations[0].alternatives,
        ["Twin Deluxe"]
    );
    assert!(report.detections.iter().all(|d| d.title != "Too Wide"));
    // the folder nobody has a rule for is offered, at Low
    let other = find(&report, "Other");
    assert_eq!(other.game_uuid, None);
    assert_eq!(other.locations[0].confidence, Confidence::Low);

    // one installed: it is that one
    app(&steam, 11, "Twin", "Twin");
    let report = scan(
        &Machine::windows(drive.path(), &home, Some(&steam)),
        &manifest(),
    );
    assert_eq!(
        find(&report, "Twin").locations[0].confidence,
        Confidence::High
    );
    assert!(report.detections.iter().all(|d| d.title != "Twin Deluxe"));

    // both installed: ask again
    app(&steam, 12, "Twin Deluxe", "Twin Deluxe");
    let report = scan(
        &Machine::windows(drive.path(), &home, Some(&steam)),
        &manifest(),
    );
    assert_eq!(
        find(&report, "Twin").locations[0].confidence,
        Confidence::Low
    );
    assert_eq!(
        find(&report, "Twin Deluxe").locations[0].confidence,
        Confidence::Low
    );
}

#[test]
fn epic_heroic_lutris_and_plain_folders() {
    let home = TempDir::new().unwrap();
    let games = TempDir::new().unwrap();
    let celeste = games.path().join("Celeste");
    put(celeste.join("Celeste.exe"), "x");
    put(celeste.join("Saves/0.celeste"), "s");
    let witcher = games.path().join("The Witcher 3");
    fs::create_dir_all(&witcher).unwrap();
    let prefix = home.path().join("Games/Heroic/Prefixes/W3");
    put(
        prefix.join("pfx/drive_c/users/steamuser/Documents/The Witcher 3/gamesaves/a.sav"),
        "w",
    );
    let heroic = home
        .path()
        .join(".var/app/com.heroicgameslauncher.hgl/config/heroic");
    put(
        heroic.join("gog_store/installed.json"),
        &serde_json::json!({"installed": [{"appName": "1495134320", "install_path": witcher}]})
            .to_string(),
    );
    put(
        heroic.join("GamesConfig/1495134320.json"),
        &serde_json::json!({"1495134320": {"winePrefix": prefix}}).to_string(),
    );
    let mut machine = Machine::linux(home.path());
    machine.add_folder(games.path());
    let report = scan(&machine, &manifest());
    let gog = &find(&report, "The Witcher 3: Wild Hunt").locations[0];
    assert_eq!(gog.confidence, Confidence::High);
    // a plain folder with the right name and the right executable
    let plain = &find(&report, "Celeste").locations[0];
    assert_eq!(plain.confidence, Confidence::High);
    assert!(plain.evidence.contains(&Evidence::Executable));
    // without the executable, the name alone isn't enough
    fs::remove_file(celeste.join("Celeste.exe")).unwrap();
    let report = scan(&machine, &manifest());
    assert_eq!(
        find(&report, "Celeste").locations[0].confidence,
        Confidence::Medium
    );
}

#[test]
fn registry_games_are_named() {
    let home = TempDir::new().unwrap();
    let steam = home.path().join(".local/share/Steam");
    libraries(&steam, &[]);
    app(&steam, 14, "Reg Game", "Reg");
    let report = scan(&Machine::linux(home.path()), &manifest());
    assert_eq!(report.registry_only, ["Reg Game"]);
}

#[test]
fn windows_to_proton_and_back() {
    let drive = TempDir::new().unwrap();
    let home = TempDir::new().unwrap();
    let account = "76561198000000001";
    let windows_home = drive.path().join("Users/me");
    put(
        windows_home.join(format!("AppData/Roaming/EldenRing/{account}/ER0000.sl2")),
        "a",
    );
    let windows = Machine::windows(drive.path(), &windows_home, None);
    let steam = home.path().join(".local/share/Steam");
    libraries(&steam, &[]);
    app(&steam, 1245620, "ELDEN RING", "ELDEN RING");
    let proton_home = user(&steam, 1245620);
    fs::create_dir_all(proton_home.join("AppData/Roaming")).unwrap();
    let linux = Machine::linux(home.path());
    let prefix = linux.environments.iter().find(|e| e.is_prefix).unwrap();
    let manifest = manifest();

    let report = scan(&windows, &manifest);
    let found = find(&report, "ELDEN RING");
    let location = &found.locations[0];
    let game = &manifest.games[manifest.by_steam(1245620).unwrap()];
    let to = |environment, id| target(game, &location.portable, id, environment, None, false);
    let there = proton_home.join(format!("AppData/Roaming/EldenRing/{account}"));
    assert_eq!(to(prefix, Some(account)), Target::Exact(there.clone()));
    assert_eq!(
        to(&windows.environments[0], Some(account)),
        Target::Exact(location.path.clone())
    );

    // the same game has the same id on both
    put(there.join("ER0000.sl2"), "a");
    let linux_report = scan(&Machine::linux(home.path()), &manifest);
    assert_eq!(find(&linux_report, "ELDEN RING").game_uuid, found.game_uuid);

    // another account's folder is never written into
    fs::rename(&there, there.with_file_name("76561198999999999")).unwrap();
    assert_eq!(
        to(prefix, Some(account)),
        Target::ChooseAccount(vec!["76561198999999999".into()])
    );
    // the native Linux build has no place for it
    assert_eq!(to(&linux.environments[0], Some(account)), Target::Unknown);
}

#[test]
fn windows_to_native_linux_asks() {
    let home = TempDir::new().unwrap();
    let linux = Machine::linux(home.path());
    let manifest = manifest();
    let game = &manifest.games[manifest.by_steam(413150).unwrap()];
    assert_eq!(
        target(
            game,
            "<winAppData>/StardewValley/Saves",
            None,
            &linux.environments[0],
            None,
            false
        ),
        Target::Confirm(home.path().join(".config/StardewValley/Saves"))
    );
    for bad in ["<winAppData>/../../etc", "<base>/x", "C:/Users/me/Saves"] {
        assert_eq!(
            target(game, bad, None, &linux.environments[0], None, false),
            match bad {
                "<winAppData>/../../etc" =>
                    Target::Confirm(home.path().join(".config/StardewValley/Saves")),
                _ => Target::Unknown,
            }
        );
    }
    let windows = Machine::windows(home.path(), home.path(), None);
    assert_eq!(
        target(
            game,
            "<winAppData>/../../etc",
            None,
            &windows.environments[0],
            None,
            false
        ),
        Target::Unknown
    );
}

#[test]
fn kinds() {
    let none = Tags::default();
    let save = Tags {
        save: true,
        config: false,
    };
    for (path, tags, kind) in [
        ("slot1.sav", none, FileKind::Save),
        ("slot1.sav.bak", none, FileKind::SaveBackup),
        ("SaveGames/data.bin", none, FileKind::Save),
        ("GameUserSettings.ini", none, FileKind::Config),
        ("world.dat", none, FileKind::Unknown),
        ("world.dat", save, FileKind::Save),
        ("settings.dat", save, FileKind::Save),
        ("ShaderCache/save.bin", save, FileKind::ShaderCache),
        ("Logs/run1.txt", save, FileKind::Log),
        ("Crashes/a.dmp", none, FileKind::CrashDump),
        ("save.tmp", save, FileKind::Temp),
        ("mods/x.pak", save, FileKind::Mod),
        ("Cache/x", none, FileKind::Cache),
    ] {
        assert_eq!(classify(path, tags), kind, "{path}");
    }
}

#[test]
fn hashes_and_settling() {
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("a.sav");
    fs::write(&path, "one").unwrap();
    let files = BTreeMap::from([("a.sav".to_string(), path.clone())]);
    let first = fingerprint(&files).unwrap();
    fs::write(&path, "one").unwrap();
    assert_eq!(first, fingerprint(&files).unwrap(), "times don't count");
    fs::write(&path, "two").unwrap();
    assert_ne!(first.combined, fingerprint(&files).unwrap().combined);

    assert!(is_settled(
        std::slice::from_ref(&path),
        Duration::from_millis(50)
    ));
    let writer = {
        let path = path.clone();
        std::thread::spawn(move || {
            for i in 0..40 {
                fs::write(&path, "x".repeat(i)).unwrap();
                std::thread::sleep(Duration::from_millis(10));
            }
        })
    };
    std::thread::sleep(Duration::from_millis(50));
    assert!(!is_settled(
        std::slice::from_ref(&path),
        Duration::from_millis(150)
    ));
    writer.join().unwrap();
    fs::remove_file(&path).unwrap();
    assert!(!is_settled(&[path], Duration::from_millis(1)));
    assert!(fingerprint(&files).is_err(), "half a save is not a save");
}

#[test]
fn launchers_are_not_games() {
    for name in [
        "steam.exe",
        "EpicGamesLauncher.exe",
        "Battle.net.exe",
        "upc.exe",
        "Hydra Neo.exe",
    ] {
        assert_eq!(process::role(name), Role::Launcher, "{name}");
    }
    for name in ["UnityCrashHandler64.exe", "wineserver", "services.exe"] {
        assert_eq!(process::role(name), Role::Helper, "{name}");
    }
    let make = |pid, parent, name: &str, exe: Option<&str>| Process {
        pid,
        parent,
        name: name.into(),
        executable: exe.map(PathBuf::from),
        shortcut: None,
        steam_app: None,
        prefix: None,
    };
    let all = [
        make(1, None, "EpicGamesLauncher.exe", None),
        make(2, Some(1), "EpicWebHelper.exe", None),
        make(3, Some(1), "Known.exe", Some("/games/Known/bin/Known.exe")),
        make(4, Some(1), "New.exe", Some("/else/New.exe")),
        make(5, None, "Portable.exe", Some("/usb/Portable.exe")),
        make(
            6,
            Some(3),
            "UnityCrashHandler64.exe",
            Some("/games/Known/u.exe"),
        ),
    ];
    let installs = [Install {
        store: Store::Epic,
        id: None,
        title: "Known".into(),
        dir: "/games/Known".into(),
    }];
    let learned = Learned::default();
    let is = |at: usize| process::identify(&all[at], &all, &installs, &learned);
    assert_eq!(is(0), None);
    assert_eq!(is(1), None);
    assert_eq!(is(2), Some(Identity::Install(0)));
    assert_eq!(is(3), Some(Identity::LauncherChild));
    assert_eq!(is(4), Some(Identity::Unknown));
    assert_eq!(is(5), None);
    assert_eq!(process::family(3, &all), [3, 6]);
}

#[test]
fn wine_shows_the_real_game() {
    let command = vec![
        r"Z:\home\me\Games\New Game\game.exe".to_string(),
        "-x".into(),
    ];
    assert_eq!(
        process::real_executable(
            Some(Path::new("/opt/proton/wine64-preloader")),
            &command,
            None
        ),
        Some("/home/me/Games/New Game/game.exe".into())
    );
    assert_eq!(
        process::wine_path(r"C:\Games\g.exe", Some(Path::new("/p"))),
        Some("/p/drive_c/Games/g.exe".into())
    );
    assert_eq!(process::wine_path(r"C:\Games\g.exe", None), None);
}

#[test]
fn learns_an_unknown_game() {
    let drive = TempDir::new().unwrap();
    let home = drive.path().join("Users/me");
    let local = home.join("AppData/LocalLow/Tiny Studio/Moon Garden");
    let roaming = home.join("AppData/Roaming");
    put(local.join("Player.log"), "old");
    put(roaming.join("OtherApp/state.bin"), "1");
    put(roaming.join("Moon Garden/old_slot1.sav"), "moved-content");
    let machine = Machine::windows(drive.path(), &home, None);
    let watched = roots(&[(&machine.environments[0], false)], None);
    let before = Snapshot::take(&watched);

    put(local.join("Saves/slot_01.dat"), "progress");
    put(local.join("Saves/slot_02.dat"), "progress");
    put(local.join("Player.log"), "a longer log");
    put(local.join("ShaderCache/x.bin"), "s");
    put(
        roaming.join("OtherApp/state.bin"),
        "another program wrote this",
    );
    put(roaming.join("Google/save.sav"), "noise");
    fs::rename(
        roaming.join("Moon Garden/old_slot1.sav"),
        roaming.join("Moon Garden/slot9.sav"),
    )
    .unwrap();
    let after = Snapshot::take(&watched);
    let all = changes(&before, &after);
    assert!(
        all.iter()
            .any(|c| matches!(&c.kind, ChangeKind::Moved(from) if from.ends_with("old_slot1.sav")))
    );
    assert!(changes(&after, &after).is_empty());

    let names = vec!["Moon Garden".to_string(), "moongarden".to_string()];
    let found = analyze(&all, &watched, &names, &HashSet::new());
    let saves = found
        .candidates
        .iter()
        .find(|c| c.path.ends_with("Saves"))
        .unwrap();
    assert_eq!(
        saves.portable,
        "<home>/AppData/LocalLow/Tiny Studio/Moon Garden/Saves"
    );
    assert_eq!(saves.confidence, Confidence::Medium);
    assert!(saves.suspected, "nobody was seen writing it");
    assert!(saves.patterns.contains("slot_*.dat"));
    assert!(
        found
            .candidates
            .iter()
            .all(|c| !c.path.to_string_lossy().contains("OtherApp"))
    );
    assert!(
        found
            .candidates
            .iter()
            .all(|c| !c.path.to_string_lossy().contains("Google"))
    );
    assert!(
        found
            .candidates
            .iter()
            .flat_map(|c| &c.files)
            .all(|(n, _)| !n.contains("log"))
    );

    // seen writing: sure
    let written = HashSet::from([local.join("Saves/slot_01.dat")]);
    let found = analyze(&all, &watched, &names, &written);
    let saves = found
        .candidates
        .iter()
        .find(|c| c.path.ends_with("Saves"))
        .unwrap();
    assert_eq!(saves.confidence, Confidence::High);
    assert!(saves.reasons.contains(&Reason::WrittenByGame));

    // remembered across restarts, and the user's decision stays
    let file = drive.path().join("learned.json");
    let mut learned = Learned::load(&file).unwrap();
    let uuid = title_uuid("Moon Garden");
    let exe = Path::new("/games/moon/Moon Garden.exe");
    learned.record(&uuid, "Moon Garden", Some(exe), saves.to_learned(1));
    assert!(learned.decide(&uuid, &saves.portable, Decision::Confirmed));
    learned.record(&uuid, "Moon Garden", Some(exe), saves.to_learned(2));
    learned.save(&file).unwrap();
    let again = Learned::load(&file).unwrap();
    assert_eq!(again, learned);
    let game = again.by_executable(exe).unwrap();
    assert_eq!(game.locations.len(), 1);
    assert_eq!(game.locations[0].decision, Decision::Confirmed);
    assert_eq!(game.locations[0].times_seen, 2);

    // sharing leaves the user out
    let shared = serde_json::to_string(&again.shareable("me-the-user")).unwrap();
    assert!(!shared.contains("games/moon"));
    assert!(
        again.shareable("Tiny").games.is_empty(),
        "a path with the user's name stays home"
    );

    fs::write(&file, "{ broken").unwrap();
    assert!(
        Learned::load(&file).is_err(),
        "a damaged list is not an empty one"
    );
}

#[test]
fn a_games_own_folders_are_looked_through() {
    let home = TempDir::new().unwrap();
    let steam = home.path().join(".local/share/Steam");
    libraries(&steam, &[]);
    app(&steam, 1245620, "ELDEN RING", "ELDEN RING");
    app(&steam, 292030, "The Witcher 3 Wild Hunt", "The Witcher 3");
    let drive = steam.join("steamapps/compatdata/1245620/pfx/drive_c");
    std::fs::create_dir_all(user(&steam, 1245620)).unwrap();
    // where a launcher keeps them, which no list says
    let saves = drive.join("Program Files (x86)/Some Launcher/savegames/8f3a/6100");
    put(saves.join("1.save"), "chapter one");
    put(saves.join("2.save"), "chapter two");
    put(drive.join("windows/system32/saves/x.sav"), "not a game's");
    let machine = Machine::linux(home.path());
    let list = manifest();
    let at = list.by_steam(1245620);
    for report in [scan(&machine, &list), scan_for(&machine, &list, at)] {
        let game = find(&report, "ELDEN RING");
        assert_eq!(game.locations.len(), 1);
        let place = &game.locations[0];
        assert_eq!(
            place.portable,
            "<winDrive>/Program Files (x86)/Some Launcher/savegames"
        );
        assert_eq!(place.saves().count(), 2);
        assert_eq!(place.confidence, Confidence::High);
        assert!(!report.without_saves.contains(&"ELDEN RING".to_string()));
    }
}

/// What Spotify's own browser writes while a game runs is not its save.
#[test]
fn another_programs_browser_is_not_the_games_save() {
    use hub_discovery::learn::{Root, is_everyday};
    use hub_discovery::manifest::Os;
    use hub_discovery::process::{Role, role};
    let home = tempfile::tempdir().unwrap();
    let local = home.path().join("AppData/Local");
    let saved = home.path().join("Saved Games");
    let spotify = local.join("Packages/SpotifyAB.SpotifyMusic_zpdnekdrzrea0/LocalState");
    let game = saved.join("CD Projekt Red/Cyberpunk 2077");
    for folder in [&spotify, &game] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let root = |path: &std::path::Path, portable: &str| Root {
        path: path.into(),
        portable: portable.into(),
        os: Os::Windows,
        own: false,
    };
    let roots = [
        root(&local, "<winLocalAppData>"),
        root(&saved, "<winSavedGames>"),
    ];
    let before = Snapshot::take(&roots);
    let put = |path: std::path::PathBuf| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "x").unwrap();
    };
    put(spotify.join("WebView2/EBWebView/Local State"));
    put(spotify.join("WebView2/EBWebView/Default/EdgeSessions/SessionRestoreLog"));
    put(local.join("Other/WebView2/EBWebView/Default/History"));
    put(local.join("Edge Things/History"));
    put(game.join("EnabledMods.json"));
    let names = ["Cyberpunk 2077".to_string(), "msedgewebview2".to_string()];
    let look = || {
        let found = changes(&before, &Snapshot::take(&roots));
        analyze(&found, &roots, &names, &Default::default()).candidates
    };
    assert!(look().is_empty(), "{:#?}", look());
    put(game.join("ManualSave-0/sav.dat"));
    let found = look();
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(found[0].path.starts_with(&game));

    assert_eq!(role("msedgewebview2.exe"), Role::Helper);
    assert_eq!(role("Cyberpunk2077.exe"), Role::Other);
    let path = std::path::Path::new;
    assert!(is_everyday(path(
        r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application\msedgewebview2.exe"
    )));
    assert!(!is_everyday(path(
        r"D:\Games\Cyberpunk 2077\bin\x64\Cyberpunk2077.exe"
    )));
    assert!(!is_everyday(path(
        r"D:\Steam\steamapps\common\Hades\Hades.exe"
    )));
}
