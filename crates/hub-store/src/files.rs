//! The user's game folders: looking around, moving a game to another drive,
//! and deleting one. Deleted things wait in a bin on their own drive until the
//! user empties it. Only folders of the user's are changed, never the
//! system's, a program's settings or what Steam installed.

use std::path::{Component, Path, PathBuf};

use hub_discovery::machine::{Machine, is_shared};
use hub_discovery::{process, shortcuts};
use serde_json::{Value, json};
use walkdir::WalkDir;

type Result<T> = std::result::Result<T, String>;

pub const BIN: &str = ".gamehub-trash";
const FROM: &str = "from.txt";
const PART: &str = ".gamehub-part";
const MOST_ENTRIES: usize = 400;
/// Copied at a time: how often it can be stopped.
const PIECE: u64 = 16 << 20;
pub const STOPPED: &str = "stopped";

/// Hears done and total; false: stop here.
pub type Tell<'a> = &'a dyn Fn(u64, u64) -> bool;

/// Where the user keeps things: the home folder and every other drive.
#[derive(Clone)]
pub struct Places {
    pub home: PathBuf,
    pub drives: Vec<PathBuf>,
}

impl Places {
    pub fn here() -> Places {
        let home = dirs::home_dir().unwrap_or_default();
        Places {
            home: std::fs::canonicalize(&home).unwrap_or(home),
            drives: drives(Path::new("/run/media")),
        }
    }

    /// The drive a path is on, as far as the user may change it.
    pub fn root_of(&self, path: &Path) -> Option<&PathBuf> {
        self.drives
            .iter()
            .chain([&self.home])
            .find(|root| path.starts_with(root))
    }

    /// The real path, when it may be looked at.
    pub fn visible(&self, path: &Path) -> Result<PathBuf> {
        let path = std::fs::canonicalize(path).map_err(|_| "file-gone".to_string())?;
        self.root_of(&path).ok_or("file-kept: not the user's")?;
        Ok(path)
    }

    /// The real path, when it may be moved or deleted.
    fn own(&self, path: &Path) -> Result<PathBuf> {
        let path = self.visible(path)?;
        let root = self.root_of(&path).ok_or("file-kept")?;
        let below = path.strip_prefix(root).map_err(|e| e.to_string())?;
        let parts: Vec<String> = below
            .components()
            .filter_map(|c| match c {
                Component::Normal(name) => Some(name.to_string_lossy().to_lowercase()),
                _ => None,
            })
            .collect();
        let kept = |why: &str| Err(format!("file-kept: {why}"));
        if parts.is_empty() || path.is_dir() && is_shared(&path) {
            return kept("a folder of many things");
        }
        let in_prefix = parts.iter().position(|p| p == "drive_c");
        if let Some(at) = in_prefix {
            // a game in a prefix, never the prefix's own part
            let inside = &parts[at + 1..];
            let theirs = inside
                .first()
                .is_none_or(|p| matches!(p.as_str(), "windows" | "users" | "programdata"));
            if theirs {
                return kept("Windows' own");
            }
        } else if parts.iter().any(|p| p == "steamapps") || holds_steam(&path) {
            return kept("Steam's");
        } else if parts[0].starts_with('.') {
            return kept("a program's settings");
        }
        if is_running(&path)? {
            return Err("the game is running".into());
        }
        Ok(path)
    }

    /// The real folder, when new things may be put into it.
    fn open_to(&self, folder: &Path) -> Result<PathBuf> {
        let folder = self.visible(folder)?;
        let root = self.root_of(&folder).ok_or("file-kept")?;
        let below = folder.strip_prefix(root).map_err(|e| e.to_string())?;
        let has = |name: &str| below.components().any(|c| c.as_os_str() == name);
        let hidden = below
            .components()
            .next()
            .is_some_and(|c| c.as_os_str().to_string_lossy().starts_with('.'));
        if !folder.is_dir() || !has("drive_c") && (hidden || has("steamapps")) {
            return Err("file-kept: not a place for the user's things".into());
        }
        Ok(folder)
    }
}

/// `<media>/<drive>` or `<media>/<user>/<drive>`: what is mounted.
fn drives(media: &Path) -> Vec<PathBuf> {
    let mounts = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut out: Vec<PathBuf> = mounts
        .lines()
        .filter_map(|l| l.split(' ').nth(1))
        .map(|p| PathBuf::from(p.replace("\\040", " ")))
        .filter(|p| p.starts_with(media) && p.is_dir())
        .collect();
    out.sort();
    out.dedup();
    out
}

fn holds_steam(path: &Path) -> bool {
    WalkDir::new(path)
        .max_depth(3)
        .into_iter()
        .flatten()
        .any(|e| e.file_name().eq_ignore_ascii_case("steamapps"))
}

fn is_running(path: &Path) -> Result<bool> {
    Ok(process::list()?
        .iter()
        .any(|p| p.executable.as_ref().is_some_and(|e| e.starts_with(path))))
}

pub fn size(path: &Path) -> u64 {
    WalkDir::new(path)
        .into_iter()
        .flatten()
        .filter_map(|e| e.metadata().ok().filter(std::fs::Metadata::is_file))
        .map(|m| m.len())
        .sum()
}

/// What is in a folder, folders first.
pub fn list(places: &Places, path: &Path) -> Result<Value> {
    let path = places.visible(path)?;
    let mut entries: Vec<(bool, String, u64, u64)> = std::fs::read_dir(&path)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| (e.path(), e.file_name().to_string_lossy().into_owned()))
        .filter(|(_, name)| !name.starts_with('.'))
        .filter_map(|(path, name)| {
            let data = std::fs::metadata(path).ok()?;
            Some((
                data.is_dir(),
                name,
                if data.is_file() { data.len() } else { 0 },
                modified_ms(&data),
            ))
        })
        .collect();
    entries.sort_by_key(|(dir, name, ..)| (!dir, name.to_lowercase()));
    let more = entries.len() > MOST_ENTRIES;
    entries.truncate(MOST_ENTRIES);
    let up = path
        .parent()
        .filter(|p| places.root_of(p).is_some())
        .map(Path::to_path_buf);
    Ok(json!({
        "path": path, "up": up, "more": more,
        "entries": entries.iter().map(|(dir, name, size, modified)| json!({
            "name": name, "path": path.join(name), "dir": dir, "size": size,
            "modifiedMs": modified,
        })).collect::<Vec<_>>(),
    }))
}

/// The Steam shortcuts that run something in `path`: `{id, program}`, the
/// program where it is after a move to `to`.
pub fn shortcuts_in(path: &Path, to: Option<&Path>) -> Vec<Value> {
    let Some(machine) = Machine::current() else {
        return Vec::new();
    };
    shortcuts::all(&machine.steam_roots)
        .unwrap_or_default()
        .iter()
        .filter_map(|shortcut| {
            let program = shortcut.command.trim_start().strip_prefix('"')?;
            let program = PathBuf::from(program.split('"').next()?);
            let program = std::fs::canonicalize(&program).unwrap_or(program);
            let below = program.strip_prefix(path).ok()?;
            Some(json!({
                "id": shortcut.id,
                "program": to.map_or(program.clone(), |to| to.join(below)),
            }))
        })
        .collect()
}

/// Moves a folder or file into the folder `to`. `tell` hears done and total
/// bytes while it is copied to another drive. `both`: takes another name where
/// there is one already.
pub fn move_to(
    places: &Places,
    path: &Path,
    to: &Path,
    both: bool,
    tell: Tell,
) -> Result<(PathBuf, PathBuf, Vec<Value>)> {
    let from = places.own(path)?;
    let to = places.open_to(to)?;
    if to.starts_with(&from) {
        return Err("file-into-itself".into());
    }
    let name = from.file_name().ok_or("no name")?;
    let mut target = to.join(name);
    if target.symlink_metadata().is_ok() {
        // moved to where it is
        if target == from || !both {
            return Err("file-there".into());
        }
        target = unused(&to, &name.to_string_lossy());
    }
    let shortcuts = shortcuts_in(&from, Some(&target));
    if std::fs::rename(&from, &target).is_ok() {
        return Ok((from, target, shortcuts));
    }
    // another drive: a whole copy first, and only then is the old one gone
    copy_whole(&from, &target, tell)?;
    // on the other drive for sure, not only in memory: a card may be pulled
    let _ = std::process::Command::new("sync")
        .arg("-f")
        .arg(&target)
        .status();
    remove(&from)?;
    Ok((from, target, shortcuts))
}

/// Copies `from` to the new place `target`: all of it, or nothing is there.
fn copy_whole(from: &Path, target: &Path, tell: Tell) -> Result<()> {
    let to = target.parent().ok_or("no folder")?;
    let name = target.file_name().ok_or("no name")?;
    let total = size(from);
    if fs2::available_space(to).is_ok_and(|free| free < total + total / 50) {
        return Err("disk-full".into());
    }
    let part = to.join(format!("{}{PART}", name.to_string_lossy()));
    // of a copy the power went away from
    remove(&part)?;
    let copied = copy(from, &part, total, tell).and_then(|()| {
        if size(&part) != total {
            return Err("file-copy: not everything arrived".into());
        }
        std::fs::rename(&part, target).map_err(|e| format!("file-copy: {e}"))
    });
    if copied.is_err() {
        let _ = remove(&part);
    }
    copied
}

/// `name` in `folder`, with a number when that is taken.
fn unused(folder: &Path, name: &str) -> PathBuf {
    let (stem, ending) = match name.rsplit_once('.') {
        Some((stem, ending)) if !stem.is_empty() && ending.len() <= 8 => {
            (stem, format!(".{ending}"))
        }
        _ => (name, String::new()),
    };
    std::iter::once(folder.join(name))
        .chain((2..).map(|n| folder.join(format!("{stem} ({n}){ending}"))))
        .find(|p| p.symlink_metadata().is_err())
        .unwrap_or_else(|| folder.join(name))
}

/// Copies a folder or file into the folder `to`.
pub fn copy_to(places: &Places, path: &Path, to: &Path, tell: Tell) -> Result<PathBuf> {
    let from = places.visible(path)?;
    let to = places.open_to(to)?;
    if to.starts_with(&from) {
        return Err("file-into-itself".into());
    }
    let name = from.file_name().ok_or("no name")?.to_string_lossy();
    let target = unused(&to, &name);
    copy_whole(&from, &target, tell)?;
    Ok(target)
}

pub fn is_name(name: &str) -> bool {
    !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\'])
}

/// Another name in the same folder; as [`move_to`].
pub fn rename(places: &Places, path: &Path, name: &str) -> Result<(PathBuf, PathBuf, Vec<Value>)> {
    let from = places.own(path)?;
    if !is_name(name) {
        return Err("file-name".into());
    }
    let target = from.parent().ok_or("no folder")?.join(name);
    if target.symlink_metadata().is_ok() {
        return Err("file-there".into());
    }
    let shortcuts = shortcuts_in(&from, Some(&target));
    std::fs::rename(&from, &target).map_err(|e| format!("file-copy: {e}"))?;
    Ok((from, target, shortcuts))
}

/// Unpacks an archive into a new folder in `to`, or beside it. The archive
/// stays.
pub fn unpack(places: &Places, path: &Path, to: Option<&Path>, tell: Tell) -> Result<PathBuf> {
    let archive = places.visible(path)?;
    let folder = places.open_to(to.or(archive.parent()).ok_or("no folder")?)?;
    let name = archive.file_stem().ok_or("no name")?.to_string_lossy();
    // game.part1.rar, game.7z.001
    let name = name
        .trim_end_matches(".part1")
        .trim_end_matches(".part01")
        .trim_end_matches(".7z");
    let target = unused(&folder, name);
    let done = hydra_archive::seven_zip::extract_while(&archive, &target, &|percent| {
        tell(percent as u64, 100)
    });
    if let Err(error) = done {
        let _ = remove(&target);
        if error == hydra_archive::seven_zip::STOPPED {
            return Err(STOPPED.into());
        }
        return Err(format!("unpack-failed: {error}"));
    }
    Ok(target)
}

/// Packs what lies in one folder into a .zip or .7z beside it.
pub fn pack(places: &Places, paths: &[PathBuf], ending: &str, tell: Tell) -> Result<PathBuf> {
    let paths: Vec<PathBuf> = paths
        .iter()
        .map(|p| places.visible(p))
        .collect::<Result<_>>()?;
    let first = paths.first().ok_or("no folder")?;
    let folder = places.open_to(first.parent().ok_or("no folder")?)?;
    if paths.iter().any(|p| p.parent() != Some(&folder)) || !["zip", "7z"].contains(&ending) {
        return Err("file-kept: not in one folder".into());
    }
    let names: Vec<String> = paths
        .iter()
        .filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned()))
        .collect();
    let base = match names.as_slice() {
        [one] if first.is_dir() => one.clone(),
        [one] => one.rsplit_once('.').map_or(one.as_str(), |(s, _)| s).into(),
        _ => folder
            .file_name()
            .map_or_else(|| "files".into(), |n| n.to_string_lossy().into_owned()),
    };
    let target = unused(&folder, &format!("{base}.{ending}"));
    let done = hydra_archive::seven_zip::pack_while(&folder, &names, &target, &|percent| {
        tell(percent as u64, 100)
    });
    if let Err(error) = done {
        let _ = remove(&target);
        return Err(if error == hydra_archive::seven_zip::STOPPED {
            STOPPED.into()
        } else {
            format!("pack-failed: {error}")
        });
    }
    Ok(target)
}

pub fn modified_ms(data: &std::fs::Metadata) -> u64 {
    data.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// One file, a piece at a time, with its times and rights.
fn copy_file(from: &Path, to: &Path, tell: &dyn Fn(u64) -> bool) -> std::io::Result<u64> {
    use std::io::Read;
    let mut source = std::fs::File::open(from)?;
    let mut target = std::fs::File::create(to)?;
    let data = source.metadata()?;
    let mut done = 0;
    loop {
        let bytes = std::io::copy(&mut (&mut source).take(PIECE), &mut target)?;
        done += bytes;
        if !tell(done) {
            return Err(std::io::Error::other(STOPPED));
        }
        if bytes == 0 {
            break;
        }
    }
    // a card formatted for Windows keeps no rights
    let _ = target.set_permissions(data.permissions());
    if let Ok(time) = data.modified() {
        let _ = target.set_modified(time);
    }
    Ok(done)
}

fn copy(from: &Path, to: &Path, total: u64, tell: Tell) -> Result<()> {
    let failed =
        |path: &Path, e: &dyn std::fmt::Display| format!("file-copy: {}: {e}", path.display());
    let mut done = 0;
    for entry in WalkDir::new(from) {
        let entry = entry.map_err(|e| failed(from, &e))?;
        let below = entry.path().strip_prefix(from).map_err(|e| e.to_string())?;
        let target = if below.as_os_str().is_empty() {
            to.to_path_buf()
        } else {
            to.join(below)
        };
        let kind = entry.file_type();
        let result = if kind.is_dir() {
            std::fs::create_dir_all(&target)
        } else if kind.is_symlink() {
            link(entry.path(), &target)
        } else {
            copy_file(entry.path(), &target, &|part| tell(done + part, total))
                .map(|bytes| done += bytes)
        };
        result.map_err(|e| {
            if e.to_string() == STOPPED {
                STOPPED.into()
            } else {
                failed(&target, &e)
            }
        })?;
        if !tell(done, total) {
            return Err(STOPPED.into());
        }
    }
    Ok(())
}

#[cfg(unix)]
fn link(from: &Path, to: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
}

#[cfg(not(unix))]
fn link(_: &Path, _: &Path) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

pub fn remove(path: &Path) -> Result<()> {
    let done = if path.is_dir() && !path.is_symlink() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    match done {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Into the bin of its drive; the shortcuts that ran it.
pub fn trash(places: &Places, path: &Path, now_ms: u64) -> Result<(PathBuf, Vec<Value>)> {
    let from = places.own(path)?;
    let shortcuts = shortcuts_in(&from, None);
    into_bin(places, &from, now_ms)?;
    Ok((from, shortcuts))
}

/// The same for what was looked at already: nothing is checked here.
pub fn into_bin(places: &Places, from: &Path, now_ms: u64) -> Result<()> {
    let root = places.root_of(from).ok_or("file-kept")?;
    // several in one moment
    let slot = (now_ms..)
        .map(|n| root.join(BIN).join(n.to_string()))
        .find(|slot| !slot.exists())
        .ok_or("no bin")?;
    let name = from.file_name().ok_or("no name")?;
    let moved = std::fs::create_dir_all(slot.join("item"))
        .and_then(|()| std::fs::write(slot.join(FROM), from.to_string_lossy().as_bytes()))
        .and_then(|()| std::fs::rename(from, slot.join("item").join(name)));
    if let Err(error) = moved {
        let _ = remove(&slot);
        return Err(format!("file-copy: {error}"));
    }
    Ok(())
}

fn slots(places: &Places) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = places
        .drives
        .iter()
        .chain([&places.home])
        .filter_map(|root| std::fs::read_dir(root.join(BIN)).ok())
        .flat_map(|entries| entries.flatten().map(|e| e.path()))
        .filter(|slot| slot.join(FROM).is_file())
        .collect();
    out.sort();
    out.reverse();
    out
}

fn item(slot: &Path) -> Option<PathBuf> {
    let mut inside = std::fs::read_dir(slot.join("item")).ok()?.flatten();
    inside.next().map(|e| e.path())
}

pub fn bin(places: &Places) -> Vec<Value> {
    slots(places)
        .iter()
        .filter_map(|slot| {
            let item = item(slot)?;
            Some(json!({
                "id": slot, "name": item.file_name()?.to_string_lossy(),
                "from": std::fs::read_to_string(slot.join(FROM)).ok()?,
                "size": size(&item),
            }))
        })
        .collect()
}

fn slot_of(places: &Places, id: &Path) -> Result<PathBuf> {
    slots(places)
        .into_iter()
        .find(|slot| slot == id)
        .ok_or_else(|| "file-gone".into())
}

/// Back to where it was.
pub fn restore(places: &Places, id: &Path) -> Result<()> {
    let slot = slot_of(places, id)?;
    let item = item(&slot).ok_or("file-gone")?;
    let from = std::fs::read_to_string(slot.join(FROM)).map_err(|e| e.to_string())?;
    let from = PathBuf::from(from);
    if from.symlink_metadata().is_ok() {
        return Err("file-there".into());
    }
    if let Some(parent) = from.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::rename(item, from).map_err(|e| e.to_string())?;
    remove(&slot)
}

/// For good: one thing in the bin, or all of them.
pub fn empty(places: &Places, id: Option<&Path>) -> Result<()> {
    match id {
        Some(id) => remove(&slot_of(places, id)?),
        None => slots(places).iter().try_for_each(|slot| remove(slot)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn only_the_users_own_folders_change() {
        let root = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(root.path()).unwrap();
        let places = Places {
            home: root.join("home"),
            drives: vec![root.join("sd")],
        };
        let prefix = "home/.local/share/Steam/steamapps/compatdata/7/pfx/drive_c";
        for file in [
            "home/Games/Celeste/c.exe",
            "home/.config/x/a",
            "sd/steamapps/common/G/g.exe",
            "sd/Big/Hades/h.exe",
            "other/x",
        ] {
            write(&root.join(file), "x");
        }
        write(&root.join(format!("{prefix}/Games/Elden/e.exe")), "x");
        write(&root.join(format!("{prefix}/windows/system32/k.dll")), "x");
        let may = |path: &str| places.own(&root.join(path)).is_ok();
        assert!(may("home/Games/Celeste") && may("sd/Big/Hades"));
        assert!(may(&format!("{prefix}/Games/Elden")));
        for kept in [
            "home",
            "home/Games",
            "home/.config",
            "home/.config/x",
            "home/.local/share/Steam",
            "sd",
            "sd/steamapps",
            "sd/steamapps/common/G",
            "other",
            "home/Games/Celeste/../../../other",
        ] {
            assert!(!may(kept), "{kept}");
        }
        let into = |path: &str| places.open_to(&root.join(path)).is_ok();
        assert!(into("home") && into("home/Games") && into("sd/Big"));
        assert!(into(&format!("{prefix}/Games")));
        assert!(!into("home/.config") && !into("sd/steamapps") && !into("other"));
        assert!(!may(prefix) && !may(&format!("{prefix}/windows/system32")));
        assert!(!may(&format!("{prefix}/Games")));
    }

    #[test]
    fn a_move_never_replaces_and_a_deleted_folder_comes_back() {
        let root = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(root.path()).unwrap();
        let places = Places {
            home: root.join("home"),
            drives: vec![root.join("sd")],
        };
        let game = root.join("home/Games/Celeste");
        write(&game.join("data/c.exe"), "abc");
        write(&root.join("sd/Celeste/old"), "keep");
        std::fs::create_dir_all(root.join("sd/New")).unwrap();
        let tell = |_, _| true;
        assert_eq!(
            move_to(&places, &game, &root.join("sd"), false, &tell).unwrap_err(),
            "file-there"
        );
        assert!(move_to(&places, &game, &game.join("data"), false, &tell).is_err());
        let (_, now, _) = move_to(&places, &game, &root.join("sd/New"), false, &tell).unwrap();
        assert_eq!(std::fs::read(now.join("data/c.exe")).unwrap(), b"abc");
        assert!(!game.exists());
        // the way to another drive
        copy(&now, &root.join("sd/copy"), 3, &tell).unwrap();
        assert_eq!(size(&root.join("sd/copy")), 3);

        // stopped halfway: nothing is left, and the first is whole
        let error = copy_to(&places, &now, &root.join("sd"), &|_, _| false).unwrap_err();
        assert_eq!(error, STOPPED);
        assert!(!root.join("sd/Celeste (2)").exists());
        assert_eq!(std::fs::read_dir(root.join("sd")).unwrap().count(), 3);

        let second = copy_to(&places, &now, &root.join("sd"), &tell).unwrap();
        assert_eq!(second, root.join("sd/Celeste (2)"));
        assert_eq!(size(&second), 3);
        assert!(copy_to(&places, &now, &now.join("data"), &tell).is_err());
        let (_, third, _) = rename(&places, &second, "Other").unwrap();
        assert!(third.join("data/c.exe").is_file() && !second.exists());
        assert!(rename(&places, &third, "Celeste").is_err());
        assert!(rename(&places, &third, "../x").is_err());

        trash(&places, &now, 1).unwrap();
        assert!(!now.exists());
        let there = bin(&places);
        assert_eq!((there.len(), there[0]["size"].as_u64()), (1, Some(3)));
        restore(&places, Path::new(there[0]["id"].as_str().unwrap())).unwrap();
        assert!(now.join("data/c.exe").is_file() && bin(&places).is_empty());
        assert!(empty(&places, Some(&root.join("sd/Celeste"))).is_err());
    }
}
