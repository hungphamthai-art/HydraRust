//! What games that are gone left behind on Linux: Proton prefixes
//! (`compatdata`) and shader caches.
//!
//! A prefix is only offered when nothing uses it, and only deleted after its
//! saves are in the cloud and its users' own files are copied to
//! `old-prefixes`, for what no list of saves knows.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use hub_discovery::classify::{Tags, classify};
use hub_discovery::machine::{LibraryGame, Machine, steam_libraries};
use hub_discovery::manifest::Manifest;
use hub_discovery::shortcuts::{self, Shortcut};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::engine::{Engine, now_ms};
use crate::model::{Result, read_json};

/// More than this of personal files in one prefix isn't copied: the user
/// has to look.
const MAX_KEPT: u64 = 2 << 30;
const KEPT: &str = "old-prefixes";
/// Not in Steam's lists yet, maybe: Steam writes them now and then.
const RECENT_MS: u64 = 24 * 60 * 60 * 1000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Prefix,
    Shaders,
    /// Personal files of a prefix deleted before.
    Kept,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Junk {
    pub path: PathBuf,
    pub kind: Kind,
    /// Steam's number.
    pub id: String,
    pub title: String,
    pub size: u64,
    pub modified_ms: u64,
    /// Folders of programs installed in the prefix: deleted with it.
    pub programs: Vec<String>,
    pub recent: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cleaned {
    pub freed: u64,
    pub deleted: Vec<String>,
    /// The saves that were sent to the cloud first, or already there.
    pub saves: Vec<String>,
    /// (title, why not)
    pub failed: Vec<(String, String)>,
}

/// What is in use, or `Err` when that can't be told.
struct Used {
    ids: BTreeSet<String>,
    shortcuts: Vec<Shortcut>,
    /// Texts that may name a folder: commands, library paths, open programs.
    mentions: String,
}

fn used(machine: &Machine, library: &[LibraryGame], more: &[String]) -> Result<Used> {
    let shortcuts =
        shortcuts::all(&machine.steam_roots).ok_or("Steam's own list of games can't be read")?;
    let mut ids: BTreeSet<String> = more.iter().cloned().collect();
    ids.extend(shortcuts.iter().map(|s| s.id.to_string()));
    for library in libraries(machine) {
        for entry in entries(&library.join("steamapps")) {
            // also of a game that is only half there
            if let Some(id) = name(&entry)
                .strip_prefix("appmanifest_")
                .and_then(|n| n.strip_suffix(".acf"))
            {
                ids.insert(id.to_string());
            }
        }
    }
    let mut mentions = String::new();
    for shortcut in &shortcuts {
        mentions.push_str(&shortcut.command);
    }
    for game in library {
        for path in [&game.executable, &game.prefix].into_iter().flatten() {
            mentions.push_str(&format!("{}/\n", path.display()));
        }
    }
    // Heroic and Lutris can be told to use any folder
    for environment in &machine.environments {
        if let Some(prefix) = environment.prefix()
            && !environment.label.starts_with("Proton ")
        {
            mentions.push_str(&format!("{}/\n", prefix.display()));
        }
    }
    for install in &machine.installs {
        mentions.push_str(&format!("{}/\n", install.dir.display()));
    }
    for process in entries(Path::new("/proc")) {
        // not this program, whose own command names what to delete, under
        // its number, `self` or `thread-self`
        if !name(&process)
            .parse::<u32>()
            .is_ok_and(|n| n != std::process::id())
        {
            continue;
        }
        for file in ["environ", "cmdline"] {
            if let Ok(bytes) = std::fs::read(process.join(file)) {
                mentions.push_str(&String::from_utf8_lossy(&bytes).replace('\0', "/\n"));
            }
        }
        if let Ok(program) = std::fs::read_link(process.join("exe")) {
            mentions.push_str(&format!("{}\n", program.display()));
        }
    }
    // Wine writes Z:\home\… for /home/…
    let mentions = mentions.replace('\\', "/");
    Ok(Used {
        ids,
        shortcuts,
        mentions,
    })
}

fn entries(folder: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

fn name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().to_string())
}

/// The libraries once each: Steam's folder has several names.
fn libraries(machine: &Machine) -> Vec<PathBuf> {
    let mut seen = BTreeSet::new();
    machine
        .steam_roots
        .iter()
        .flat_map(|r| steam_libraries(r))
        .filter(|l| l.canonicalize().is_ok_and(|real| seen.insert(real)))
        .collect()
}

/// Bytes on disk. Links are not followed: a prefix links to the whole disk.
fn size_of(path: &Path) -> u64 {
    WalkDir::new(path)
        .into_iter()
        .flatten()
        .filter_map(|e| e.metadata().ok())
        .map(|m| {
            #[cfg(unix)]
            {
                std::os::unix::fs::MetadataExt::blocks(&m) * 512
            }
            #[cfg(not(unix))]
            {
                m.len()
            }
        })
        .sum()
}

fn modified(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// Programs that didn't come with Wine or Windows' own setups.
fn programs(prefix: &Path) -> Vec<String> {
    const WINE: &[&str] = &[
        "common files",
        "internet explorer",
        "windows media player",
        "windows nt",
        "windowspowershell",
        "microsoft.net",
        "nvidia corporation",
        "openal",
        "microsoft",
        "windows",
        "users",
        "programdata",
        "program files",
        "program files (x86)",
        "vkd3d-proton.cache",
        "openxr",
        "proton_shortcuts",
        "steam",
    ];
    let drive = prefix.join("drive_c");
    ["", "Program Files", "Program Files (x86)"]
        .iter()
        .flat_map(|part| entries(&drive.join(part)))
        .filter(|p| p.is_dir() && !p.is_symlink())
        .filter(|p| !WINE.contains(&name(p).to_lowercase().as_str()))
        .filter(|p| {
            WalkDir::new(p).max_depth(6).into_iter().flatten().any(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("exe"))
            })
        })
        .map(|p| name(&p))
        .collect()
}

fn windows_root(folder: &Path) -> PathBuf {
    let inner = folder.join("pfx");
    if inner.join("drive_c").is_dir() {
        inner
    } else {
        folder.to_path_buf()
    }
}

/// What the prefix was for, as well as it can be told.
fn title(id: &str, folder: &Path, used: &Used, machine: &Machine, manifest: &Manifest) -> String {
    let number: Option<u64> = id.parse().ok();
    if let Some(at) = number.and_then(|n| manifest.by_steam(n)) {
        return manifest.games[at].name.clone();
    }
    if let Some(shortcut) = used.shortcuts.iter().find(|s| s.id.to_string() == id) {
        return shortcut.title.clone();
    }
    let root = windows_root(folder);
    // the game whose save is in it
    let only = Machine {
        home: None,
        steam_roots: Vec::new(),
        installs: Vec::new(),
        shortcuts: Vec::new(),
        environments: machine
            .environments
            .iter()
            .filter(|e| e.prefix() == Some(&root))
            .cloned()
            .collect(),
    };
    if only.environments.is_empty() {
        return String::new();
    }
    let mut best: Option<(u64, String)> = None;
    for detection in hub_discovery::scan::scan(&only, manifest).detections {
        let newest = detection
            .locations
            .iter()
            .flat_map(|l| l.saves())
            .map(|f| f.modified_ms)
            .max();
        if let Some(newest) = newest
            && best.as_ref().is_none_or(|b| newest > b.0)
        {
            best = Some((newest, detection.title));
        }
    }
    best.map_or_else(String::new, |b| b.1)
}

fn find(
    folder: &Path,
    machine: &Machine,
    manifest: &Manifest,
    more: &[String],
    measure: bool,
) -> Result<Vec<Junk>> {
    let library: Vec<LibraryGame> = read_json(&folder.join("library.json"))?.unwrap_or_default();
    let used = used(machine, &library, more)?;
    let mut out = Vec::new();
    for library in libraries(machine) {
        for (kind, part) in [(Kind::Prefix, "compatdata"), (Kind::Shaders, "shadercache")] {
            for path in entries(&library.join("steamapps").join(part)) {
                let id = name(&path);
                // 0 is Steam's own; a link's target may be anything
                if !id.parse::<u64>().is_ok_and(|n| n > 0)
                    || !path.is_dir()
                    || path.is_symlink()
                    || used.ids.contains(&id)
                    || (kind == Kind::Prefix && is_mentioned(&path, &used.mentions))
                {
                    continue;
                }
                let modified_ms = modified(&path)
                    .max(modified(&path.join("pfx.lock")))
                    .max(modified(&windows_root(&path).join("user.reg")));
                out.push(Junk {
                    title: if measure {
                        title(&id, &path, &used, machine, manifest)
                    } else {
                        id.clone()
                    },
                    size: if measure { size_of(&path) } else { 0 },
                    programs: if kind == Kind::Prefix && measure {
                        programs(&windows_root(&path))
                    } else {
                        Vec::new()
                    },
                    recent: modified_ms + RECENT_MS > now_ms(),
                    modified_ms,
                    kind,
                    id,
                    path,
                });
            }
        }
    }
    for path in entries(&folder.join(KEPT)) {
        let full = name(&path);
        let (id, title) = full.split_once(' ').unwrap_or((&full, ""));
        out.push(Junk {
            id: id.to_string(),
            title: title.to_string(),
            size: if measure { size_of(&path) } else { 0 },
            modified_ms: modified(&path),
            kind: Kind::Kept,
            programs: Vec::new(),
            recent: false,
            path,
        });
    }
    out.sort_by_key(|j| std::cmp::Reverse(j.size));
    Ok(out)
}

/// Whether a command, a library or a running program uses the folder, by
/// any of its names (`~/.steam/steam` is a link to Steam's folder).
fn is_mentioned(path: &Path, mentions: &str) -> bool {
    let id = name(path);
    mentions.contains(&format!("compatdata/{id}/"))
        || mentions.contains(&format!("{}/", path.display()))
}

/// Everything that can go. `more`: Steam numbers that are in use for sure.
pub fn list(engine: &Engine, more: &[String]) -> Result<Vec<Junk>> {
    find(&engine.folder, engine.machine, engine.manifest, more, true)
}

/// Deletes `paths`, which must be in [`list`] still.
pub fn delete(engine: &mut Engine, paths: &[PathBuf], more: &[String]) -> Result<Cleaned> {
    let mut out = Cleaned::default();
    for path in paths {
        // looked at again each time: a game may have started
        let known = find(&engine.folder, engine.machine, engine.manifest, more, false)?;
        let Some(junk) = known.into_iter().find(|j| j.path == *path) else {
            out.failed
                .push((name(path), "it is in use, or gone already".into()));
            continue;
        };
        let size = size_of(path);
        let done = match junk.kind {
            Kind::Prefix => delete_prefix(engine, path, &mut out.saves),
            Kind::Shaders | Kind::Kept => remove(path),
        };
        match done {
            Ok(()) => {
                out.freed += size;
                out.deleted.push(junk.id);
            }
            Err(error) => out.failed.push((junk.id, error)),
        }
    }
    out.saves.sort();
    out.saves.dedup();
    Ok(out)
}

fn remove(path: &Path) -> Result<()> {
    std::fs::remove_dir_all(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn delete_prefix(engine: &mut Engine, path: &Path, saves: &mut Vec<String>) -> Result<()> {
    let root = windows_root(path);
    let titles = engine.archive(&root)?;
    let label = titles.first().cloned().unwrap_or_default();
    let label: String = label
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let kept =
        engine
            .folder
            .join(KEPT)
            .join(format!("{}-{} {}", name(path), now_ms(), label.trim()));
    keep_users(&root, &kept)?;
    saves.extend(titles);
    remove(path)?;
    // a choice for a save that is gone
    engine.state.copies.retain(|_, p| *p != root);
    engine.save_state()
}

/// Copies the prefix's users' own files, without what programs make again.
fn keep_users(prefix: &Path, to: &Path) -> Result<()> {
    let from = prefix.join("drive_c/users");
    let mut wanted: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut size = 0;
    for entry in WalkDir::new(&from).into_iter() {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) if e.depth() == 0 => return Ok(()),
            Err(e) => return Err(e.to_string()),
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(&from)
            .map_err(|e| e.to_string())?;
        let text = relative.to_string_lossy();
        let lower = text.to_lowercase();
        let tags = Tags {
            save: false,
            config: false,
        };
        if classify(&text, tags).is_disposable()
            || lower.contains("appdata/local/temp/")
            || lower.contains("appdata/local/microsoft/")
            || lower.contains("appdata/roaming/microsoft/")
        {
            continue;
        }
        size += entry.metadata().map_err(|e| e.to_string())?.len();
        wanted.push((entry.path().to_path_buf(), to.join(relative)));
    }
    if size > MAX_KEPT {
        return Err(format!(
            "it has {} MB of personal files: look at them first",
            size >> 20
        ));
    }
    for (from, to) in wanted {
        if let Some(folder) = to.parent() {
            std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        }
        std::fs::copy(&from, &to).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    Ok(())
}
