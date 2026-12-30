//! A translation goes from a PC to another device and leaves Drive again.

use std::path::Path;

use hub_sync::patches::{self, Target};
use hub_sync::store::{Folder, Rclone, Store};

fn write(dir: &Path, name: &str, text: &str) {
    let path = dir.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn read(dir: &Path, name: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(name)).ok()
}

fn game(dir: &Path) {
    write(dir, "Game.exe", "engine");
    write(dir, "Data/levels.pak", "levels levels levels");
    write(dir, "Data/text_en.pak", "hello");
    write(dir, "Data/old.dat", "old");
}

struct Both {
    root: tempfile::TempDir,
    store: Folder,
}

impl Both {
    fn new() -> Both {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("drive")).unwrap();
        let store = Folder(root.path().join("drive"));
        let both = Both { root, store };
        game(&both.pc());
        game(&both.deck());
        both
    }
    fn path(&self, name: &str) -> std::path::PathBuf {
        self.root.path().join(name)
    }
    fn pc(&self) -> std::path::PathBuf {
        self.path("pc/My Game")
    }
    fn deck(&self) -> std::path::PathBuf {
        self.path("deck/My Game")
    }
    /// Installs the translation on the PC and sends it.
    fn send(&self) -> patches::Package {
        let state = self.path("pc-state");
        patches::remember(&state, &self.pc()).unwrap();
        write(&self.pc(), "Data/text_en.pak", "xin chào");
        write(&self.pc(), "Data/Fonts/viet.ttf", "font");
        write(&self.pc(), "logs/run.log", "noise");
        std::fs::remove_file(self.pc().join("Data/old.dat")).unwrap();
        let found = patches::found(&state, &self.pc()).unwrap();
        assert!(found.exact);
        let group = &found.groups[0];
        let mut names: Vec<String> = group.files.iter().map(|f| f.0.clone()).collect();
        names.sort();
        assert_eq!(names, ["Data/Fonts/viet.ttf", "Data/text_en.pak"]);
        assert_eq!(group.removed, ["Data/old.dat"]);
        let target = Target {
            title: "My Game".into(),
            steam: None,
            dir: self.pc(),
        };
        let mut steps = Vec::new();
        let package = patches::send(
            &state,
            &self.store,
            &target,
            &names,
            &group.removed,
            "PC",
            &mut |m| steps.push(m.step),
        )
        .unwrap();
        assert!(steps.contains(&"sending"));
        package
    }
    fn offered(&self) -> Vec<patches::Package> {
        patches::offered(&self.path("deck-state"), &self.store).unwrap()
    }
    fn install(&self, package: &patches::Package, keep: bool) -> Result<(), String> {
        patches::install(
            &self.path("deck-state"),
            &self.store,
            package,
            &self.deck(),
            keep,
            &mut |_| {},
        )
        .map(|(_, left)| assert_eq!(left, None))
    }
}

fn is_original(dir: &Path) {
    assert_eq!(read(dir, "Data/text_en.pak").as_deref(), Some("hello"));
    assert_eq!(read(dir, "Data/old.dat").as_deref(), Some("old"));
    assert_eq!(read(dir, "Data/Fonts/viet.ttf"), None);
    assert_eq!(read(dir, "Game.exe").as_deref(), Some("engine"));
}

fn is_translated(dir: &Path) {
    assert_eq!(read(dir, "Data/text_en.pak").as_deref(), Some("xin chào"));
    assert_eq!(read(dir, "Data/Fonts/viet.ttf").as_deref(), Some("font"));
    assert_eq!(read(dir, "Data/old.dat"), None);
    assert_eq!(read(dir, "Game.exe").as_deref(), Some("engine"));
}

#[test]
fn goes_over_can_be_switched_and_leaves_drive() {
    let both = Both::new();
    both.send();
    let package = both.offered().remove(0);
    let other = both.path("deck/Other");
    write(&other, "Other.exe", "x");
    let target = |title: &str, dir| Target {
        title: title.into(),
        steam: None,
        dir,
    };
    let found = patches::matches(
        &package,
        &[target("Other", other), target("Tên lạ", both.deck())],
    );
    assert_eq!(found.len(), 1);
    assert!(found[0].sure && found[0].dir == both.deck());
    both.install(&package, true).unwrap();
    is_translated(&both.deck());
    // nothing of it is left in Drive
    assert!(both.offered().is_empty());
    assert!(!both.path("drive/patches/files").join(&package.id).exists());
    patches::switch(&both.deck(), false).unwrap();
    is_original(&both.deck());
    patches::switch(&both.deck(), false).unwrap();
    is_original(&both.deck());
    patches::switch(&both.deck(), true).unwrap();
    is_translated(&both.deck());
    assert_eq!(patches::installed(&both.path("deck-state")).len(), 1);
    patches::uninstall(&both.path("deck-state"), &both.deck()).unwrap();
    is_original(&both.deck());
    assert!(!both.deck().join(".gamehub-patch").exists());
}

#[test]
fn without_the_originals_nothing_extra_stays() {
    let both = Both::new();
    let package = both.send();
    both.install(&package, false).unwrap();
    is_translated(&both.deck());
    let own = both.deck().join(".gamehub-patch");
    assert!(!own.join("original").exists() && !own.join("patched").exists());
    assert!(patches::switch(&both.deck(), false).is_err());
    is_translated(&both.deck());
}

#[test]
fn a_damaged_download_changes_nothing() {
    let both = Both::new();
    let package = both.send();
    let file = format!("drive/patches/files/{}/Data/text_en.pak", package.id);
    std::fs::write(both.path(&file), "broken").unwrap();
    assert!(
        both.install(&package, true)
            .unwrap_err()
            .contains("damaged")
    );
    is_original(&both.deck());
    assert_eq!(both.offered().len(), 1);
}

#[test]
fn a_switch_that_was_cut_off_goes_on() {
    let both = Both::new();
    let package = both.send();
    both.install(&package, true).unwrap();
    // the power went after the first half of one file
    let own = both.deck().join(".gamehub-patch");
    std::fs::create_dir_all(own.join("patched/Data")).unwrap();
    std::fs::rename(
        both.deck().join("Data/text_en.pak"),
        own.join("patched/Data/text_en.pak"),
    )
    .unwrap();
    patches::switch(&both.deck(), false).unwrap();
    is_original(&both.deck());
    patches::switch(&both.deck(), true).unwrap();
    is_translated(&both.deck());
}

#[cfg(unix)]
#[test]
fn capitals_and_links() {
    let both = Both::new();
    let package = both.send();
    std::fs::rename(both.deck().join("Data"), both.deck().join("data")).unwrap();
    both.install(&package, true).unwrap();
    assert_eq!(
        read(&both.deck(), "data/text_en.pak").as_deref(),
        Some("xin chào")
    );
    assert!(!both.deck().join("Data").exists());
    // a link out of the game is never written through
    let two = Both::new();
    let package = two.send();
    let outside = two.path("outside");
    std::fs::rename(two.deck().join("Data"), &outside).unwrap();
    std::os::unix::fs::symlink(&outside, two.deck().join("Data")).unwrap();
    assert!(two.install(&package, true).unwrap_err().contains("link"));
    assert_eq!(read(&outside, "text_en.pak").as_deref(), Some("hello"));
}

#[test]
fn a_list_from_drive_cannot_leave_the_game() {
    let both = Both::new();
    let mut package = both.send();
    package.files[0].path = "../../evil.txt".into();
    let list = both.path("list");
    write(
        &list,
        &format!("{}.json", package.id),
        &serde_json::to_string(&package).unwrap(),
    );
    both.store.remove("patches/list").unwrap();
    both.store.push(&list, "patches/list").unwrap();
    assert!(both.offered().is_empty());
}

#[test]
fn an_earlier_install_is_found_by_its_time() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("a/b/My Game");
    game(&dir);
    let day = std::time::Duration::from_secs(86_400);
    let later = std::time::SystemTime::now() + day;
    write(&dir, "Data/text_vi.pak", "xin");
    std::fs::File::options()
        .write(true)
        .open(dir.join("Data/text_vi.pak"))
        .unwrap()
        .set_modified(later)
        .unwrap();
    let found = patches::found(&root.path().join("state"), &dir).unwrap();
    assert!(!found.exact);
    assert_eq!(found.groups.len(), 1);
    assert_eq!(found.groups[0].files, [("Data/text_vi.pak".to_string(), 3)]);
}

/// The same through rclone itself, with a folder as its far side: run with
/// `GAMEHUB_RCLONE=/path/to/rclone`.
#[test]
fn through_rclone() {
    let Some(program) = std::env::var_os("GAMEHUB_RCLONE") else {
        return;
    };
    let both = Both::new();
    let store = Rclone {
        program: program.into(),
        config: both.path("rclone.conf"),
        root: both.path("drive").to_string_lossy().into(),
        quick: false,
    };
    assert!(store.free().unwrap().is_some_and(|free| free > 0));
    assert!(store.free_here(&both.deck()).unwrap().is_some());
    let big = "x".repeat(30_000_000);
    write(&both.pc(), "Data/voice.pak", "old voice");
    write(&both.deck(), "Data/voice.pak", "old voice");
    let state = both.path("pc-state");
    patches::remember(&state, &both.pc()).unwrap();
    write(&both.pc(), "Data/voice.pak", &big);
    write(&both.pc(), "Data/Tiếng Việt [1] #.txt", "xin");
    let names: Vec<String> = patches::found(&state, &both.pc()).unwrap().groups[0]
        .files
        .iter()
        .map(|f| f.0.clone())
        .collect();
    let target = Target {
        title: "My Game".into(),
        steam: None,
        dir: both.pc(),
    };
    let mut most = 0;
    let package = patches::send(&state, &store, &target, &names, &[], "PC", &mut |m| {
        most = most.max(m.done);
    })
    .unwrap();
    assert!(most > 0);
    let list = patches::offered(&both.path("deck-state"), &store).unwrap();
    assert_eq!(list, std::slice::from_ref(&package));
    let (_, left) = patches::install(
        &both.path("deck-state"),
        &store,
        &package,
        &both.deck(),
        true,
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(left, None);
    assert_eq!(read(&both.deck(), "Data/voice.pak"), Some(big));
    assert!(
        patches::offered(&both.path("deck-state"), &store)
            .unwrap()
            .is_empty()
    );
    assert!(!both.path("drive/patches/files").join(&package.id).exists());
    // deleting what is gone is fine
    patches::delete(&store, &package.id).unwrap();
}
