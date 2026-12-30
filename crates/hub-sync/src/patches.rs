//! Translations (and other changes) of a game's files, taken from the
//! computer they were installed on to the one that can't run their installer.
//!
//! Nothing here happens by itself. On the PC the user installs the
//! translation as always; [`found`] shows which files of the game changed and
//! [`send`] puts those in the user's own Drive. On the other device
//! [`install`] puts them in the same game's folder, and then the copy in
//! Drive is deleted.
//!
//! In Drive: `patches/files/<id>/…` with the names they have in the game, and
//! `patches/list/<id>.json`, written last: a list without all files is never
//! offered. In the game's folder [`OWN`] keeps the files that are not in use:
//! `original/` or `patched/`. A file is always in exactly one place, so every
//! step can be run again after a crash.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use hub_discovery::fingerprint::hash_file;
use hub_discovery::machine::{LibraryGame, Machine, install_root, is_shared};
use hub_discovery::manifest::normalize;
use hub_discovery::process;
use serde::{Deserialize, Serialize};

use crate::engine::now_ms;
use crate::model::{FORMAT, Result, is_safe_id, is_safe_relative, read_json, write_json};
use crate::store::Store;

/// Game Hub's folder inside a game's.
const OWN: &str = ".gamehub-patch";
const FILES: &str = "patches/files";
const LIST: &str = "patches/list";
/// Two installers on one day are two groups.
const GAP_MS: u64 = 30 * 60 * 1000;
const FINGERPRINTS: usize = 60;
const MAX_FILES: usize = 400_000;

fn at(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchFile {
    /// Below the game's folder, with `/`.
    pub path: String,
    pub size: u64,
    pub hash: String,
}

/// What is in Drive for one game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Package {
    pub format: u32,
    pub id: String,
    pub title: String,
    pub steam: Option<u64>,
    pub device: String,
    pub created_ms: u64,
    pub size: u64,
    pub files: Vec<PatchFile>,
    /// Files the translation took away.
    pub removed: Vec<String>,
    /// Files it left alone, with their sizes: the same game in the same
    /// version has them too.
    pub same: Vec<(String, u64)>,
}

/// A game with a folder on this computer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Target {
    pub title: String,
    pub steam: Option<u64>,
    pub dir: PathBuf,
}

/// How a transfer goes on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Moving {
    /// `reading`, `sending`, `fetching`, `checking`, `placing`.
    pub step: &'static str,
    pub done: u64,
    pub total: u64,
}

pub type OnMoving<'a> = &'a mut dyn FnMut(Moving);

/// The games here that have a folder of their own.
pub fn targets(folder: &Path, machine: &Machine) -> Vec<Target> {
    let library: Vec<LibraryGame> = read_json(&folder.join("library.json"))
        .ok()
        .flatten()
        .unwrap_or_default();
    let own = library.iter().filter_map(|g| {
        Some(Target {
            title: g.title.clone(),
            steam: g.object_id.parse().ok().filter(|_| g.shop == "steam"),
            dir: install_root(g.executable.as_deref()?, &[])?,
        })
    });
    let found = machine.installs.iter().map(|i| Target {
        title: i.title.clone(),
        steam: (i.store == hub_discovery::machine::Store::Steam)
            .then(|| i.id.as_deref()?.parse().ok())
            .flatten(),
        dir: i.dir.clone(),
    });
    let mut out: Vec<Target> = Vec::new();
    for target in own.chain(found) {
        if target.dir.is_dir()
            && !is_shared(&target.dir)
            && !out.iter().any(|o| o.dir == target.dir)
        {
            out.push(target);
        }
    }
    out.sort_by_key(|t| t.title.to_lowercase());
    out
}

// ---- what a translation changed

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct State {
    size: u64,
    modified_ms: u64,
}

/// Logs and the like: written by the game, never part of a translation.
fn is_noise(path: &str) -> bool {
    let lower = path.to_lowercase();
    let name = lower.rsplit('/').next().unwrap_or_default();
    [".log", ".dmp", ".tmp", ".bak", ".part", ".etl"]
        .iter()
        .any(|end| name.ends_with(end))
        || name.starts_with("unins0")
        || lower.split('/').any(|part| {
            matches!(
                part,
                "logs" | "crashes" | "crashreportclient" | "shadercache"
            )
        })
}

/// Every file of the game, with the last moment something was done to it.
fn look(dir: &Path) -> Result<BTreeMap<String, (State, u64)>> {
    let ms = |time: std::io::Result<std::time::SystemTime>| {
        time.ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64)
    };
    let mut out = BTreeMap::new();
    let walk = walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_entry(|e| e.file_name() != OWN);
    for entry in walk {
        let entry = entry.map_err(|e| e.to_string())?;
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let Ok(relative) = entry.path().strip_prefix(dir) else {
            continue;
        };
        let Some(name) = relative
            .components()
            .map(|c| c.as_os_str().to_str())
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let modified_ms = ms(meta.modified());
        // a copied file keeps its old date, but it was made here just now
        let touched = modified_ms.max(ms(meta.created()));
        let state = State {
            size: meta.len(),
            modified_ms,
        };
        out.insert(name.join("/"), (state, touched));
        if out.len() > MAX_FILES {
            return Err("this folder has too many files to be one game".into());
        }
    }
    Ok(out)
}

fn before(folder: &Path, dir: &Path) -> PathBuf {
    let name = uuid::Uuid::from_u128(
        // the folder's name, made short
        dir.to_string_lossy()
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u128, |hash, byte| {
                (hash ^ u128::from(byte)).wrapping_mul(0x0100_0000_0000_0000_0000_013b)
            }),
    );
    folder
        .join("patches")
        .join("before")
        .join(format!("{name}.json"))
}

/// Remembers the game's files, before the user runs the installer.
pub fn remember(folder: &Path, dir: &Path) -> Result<usize> {
    let files: BTreeMap<String, State> = look(dir)?.into_iter().map(|(p, (s, _))| (p, s)).collect();
    write_json(&before(folder, dir), &files)?;
    Ok(files.len())
}

pub fn is_remembered(folder: &Path, dir: &Path) -> bool {
    before(folder, dir).is_file()
}

pub fn forget(folder: &Path, dir: &Path) {
    let _ = std::fs::remove_file(before(folder, dir));
}

/// Files that changed together.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub from_ms: u64,
    pub to_ms: u64,
    pub size: u64,
    /// With their sizes, the biggest first.
    pub files: Vec<(String, u64)>,
    pub removed: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    /// Compared with what [`remember`] saw, not guessed from dates.
    pub exact: bool,
    /// The newest first.
    pub groups: Vec<Group>,
}

fn group(mut files: Vec<(String, u64, u64)>) -> Group {
    files.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Group {
        from_ms: files.iter().map(|f| f.2).min().unwrap_or(0),
        to_ms: files.iter().map(|f| f.2).max().unwrap_or(0),
        size: files.iter().map(|f| f.1).sum(),
        files: files.into_iter().map(|f| (f.0, f.1)).collect(),
        removed: Vec::new(),
    }
}

/// What was changed in the game's folder since it was installed.
pub fn found(folder: &Path, dir: &Path) -> Result<Found> {
    let now = look(dir)?;
    if let Some(old) = read_json::<BTreeMap<String, State>>(&before(folder, dir))? {
        let changed = now
            .iter()
            .filter(|(path, (state, _))| old.get(*path) != Some(state) && !is_noise(path))
            .map(|(path, (state, touched))| (path.clone(), state.size, *touched))
            .collect::<Vec<_>>();
        let removed: Vec<String> = old
            .keys()
            .filter(|path| !now.contains_key(*path) && !is_noise(path))
            .cloned()
            .collect();
        let any = !changed.is_empty() || !removed.is_empty();
        return Ok(Found {
            exact: true,
            groups: any
                .then(|| Group {
                    removed,
                    ..group(changed)
                })
                .into_iter()
                .collect(),
        });
    }
    let mut all: Vec<(String, u64, u64)> = now
        .into_iter()
        .filter(|(path, _)| !is_noise(path))
        .map(|(path, (state, touched))| (path, state.size, touched))
        .collect();
    all.sort_by_key(|f| f.2);
    let mut groups: Vec<Vec<(String, u64, u64)>> = Vec::new();
    for file in all {
        match groups.last_mut() {
            Some(last) if file.2 - last.last().map_or(0, |f| f.2) <= GAP_MS => last.push(file),
            _ => groups.push(vec![file]),
        }
    }
    // the game itself is most of what is there
    let game = (0..groups.len()).max_by_key(|i| groups[*i].iter().map(|f| f.1).sum::<u64>());
    Ok(Found {
        exact: false,
        groups: groups
            .into_iter()
            .enumerate()
            // older than the game: dates that came with it
            .filter(|(i, _)| game.is_some_and(|game| *i > game))
            .map(|(_, files)| group(files))
            .rev()
            .collect(),
    })
}

// ---- to Drive

/// Sends the files the user agreed to.
pub fn send(
    folder: &Path,
    store: &dyn Store,
    target: &Target,
    paths: &[String],
    removed: &[String],
    device: &str,
    on: OnMoving,
) -> Result<Package> {
    if paths.is_empty() {
        return Err("nothing was picked".into());
    }
    let now = look(&target.dir)?;
    let sizes = paths
        .iter()
        .map(|path| {
            let (state, _) = now.get(path).ok_or(format!("{path} is not there"))?;
            if is_safe_relative(path) && !path.contains(['\n', '\r']) {
                Ok(state.size)
            } else {
                Err(format!("{path}: this name can't be sent"))
            }
        })
        .collect::<Result<Vec<u64>>>()?;
    let total: u64 = sizes.iter().sum();
    if let Some(free) = store.free()?
        && free < total + total / 50
    {
        return Err(format!("drive-full: {total} {free}"));
    }
    let mut files = Vec::new();
    let mut done = 0;
    for (path, size) in paths.iter().zip(&sizes) {
        on(Moving {
            step: "reading",
            done,
            total,
        });
        let real = target.dir.join(path);
        files.push(PatchFile {
            path: path.clone(),
            size: *size,
            hash: hash_file(&real).map_err(at(&real))?,
        });
        done += size;
    }
    let sent: BTreeSet<&String> = paths.iter().collect();
    let mut same: Vec<(String, u64)> = now
        .iter()
        .filter(|(path, _)| !sent.contains(path) && !is_noise(path) && is_safe_relative(path))
        .map(|(path, (state, _))| (path.clone(), state.size))
        .collect();
    same.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    same.truncate(FINGERPRINTS);
    let package = Package {
        format: FORMAT,
        id: uuid::Uuid::new_v4().to_string(),
        title: target.title.clone(),
        steam: target.steam,
        device: device.to_string(),
        created_ms: now_ms(),
        size: total,
        files,
        removed: removed.to_vec(),
        same,
    };
    let to = format!("{FILES}/{}", package.id);
    let sent = store.push_files(&target.dir, paths, &to, &mut |done| {
        on(Moving {
            step: "sending",
            done: done.min(total),
            total,
        });
    });
    let sent = sent.and_then(|()| {
        // the game or its installer wrote meanwhile: what is in Drive may be
        // half of one and half of the other
        let after = look(&target.dir)?;
        match paths
            .iter()
            .find(|p| after.get(*p).map(|f| f.0) != now.get(*p).map(|f| f.0))
        {
            Some(path) => Err(format!("{path} changed while it was sent")),
            None => Ok(()),
        }
    });
    if let Err(error) = sent {
        let _ = store.remove(&to);
        return Err(error);
    }
    let staging = folder.join("patches").join("sending");
    let _ = std::fs::remove_dir_all(&staging);
    write_json(&staging.join(format!("{}.json", package.id)), &package)?;
    let listed = store.push(&staging, LIST);
    let _ = std::fs::remove_dir_all(&staging);
    listed?;
    forget(folder, &target.dir);
    Ok(package)
}

/// What is in Drive.
pub fn offered(folder: &Path, store: &dyn Store) -> Result<Vec<Package>> {
    // read whole each time: a deleted one must not stay
    let cache = folder.join("patches").join("list");
    let _ = std::fs::remove_dir_all(&cache);
    store.pull(LIST, &cache)?;
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&cache).into_iter().flatten().flatten() {
        if entry.path().extension().is_none_or(|e| e != "json") {
            continue;
        }
        let Some(package) = read_json::<Package>(&entry.path())? else {
            continue;
        };
        let fine = package.format == FORMAT
            && is_safe_id(&package.id)
            && package
                .files
                .iter()
                .map(|f| &f.path)
                .chain(&package.removed)
                .chain(package.same.iter().map(|s| &s.0))
                .all(|p| is_safe_relative(p) && !p.contains(['\n', '\r']) && !is_own(p));
        if fine {
            out.push(package);
        }
    }
    out.sort_by_key(|p| std::cmp::Reverse(p.created_ms));
    Ok(out)
}

fn is_own(path: &str) -> bool {
    path.split('/').any(|part| part.eq_ignore_ascii_case(OWN))
}

/// Deletes a package from Drive.
pub fn delete(store: &dyn Store, id: &str) -> Result<()> {
    if !is_safe_id(id) {
        return Err("unknown package".into());
    }
    // first the list: nobody may start with files that are going
    store.remove(&format!("{LIST}/{id}.json"))?;
    store.remove(&format!("{FILES}/{id}"))
}

// ---- into the game

/// A folder that could be the package's game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub title: String,
    pub dir: PathBuf,
    /// Of the files the translation left alone: how many are here, and how
    /// many of them have the same size.
    pub here: usize,
    pub equal: usize,
    pub of: usize,
    /// The same version of the game, as far as one can tell.
    pub sure: bool,
}

/// `path` below `dir` as it is really spelled there: Windows and Wine don't
/// care about capitals, this disk may. `None`: a link leads out of the game.
fn resolve(dir: &Path, path: &str) -> Option<PathBuf> {
    let mut out = dir.to_path_buf();
    for part in path.split('/') {
        let plain = out.join(part);
        let next = if plain.symlink_metadata().is_ok() {
            plain
        } else {
            std::fs::read_dir(&out)
                .into_iter()
                .flatten()
                .flatten()
                .find(|e| {
                    e.file_name()
                        .to_str()
                        .is_some_and(|n| n.to_lowercase() == part.to_lowercase())
                })
                .map_or(plain, |e| e.path())
        };
        if next.symlink_metadata().is_ok_and(|m| m.is_symlink()) {
            return None;
        }
        out = next;
    }
    Some(out)
}

fn compare(package: &Package, title: &str, dir: &Path) -> Match {
    let mut out = Match {
        title: title.to_string(),
        dir: dir.to_path_buf(),
        here: 0,
        equal: 0,
        of: package.same.len(),
        sure: false,
    };
    for (path, size) in &package.same {
        if let Some(meta) = resolve(dir, path).and_then(|p| p.metadata().ok()) {
            out.here += 1;
            out.equal += usize::from(meta.len() == *size);
        }
    }
    out.sure = out.of > 0 && out.equal * 10 >= out.of * 9;
    out
}

/// Where the package's game is here, the best first. By its files, not its
/// name: the user may call it anything.
pub fn matches(package: &Package, targets: &[Target]) -> Vec<Match> {
    let mut out: Vec<Match> = Vec::new();
    for target in targets {
        // the folder above or below may be what the other computer called
        // the game's
        let mut dirs = vec![target.dir.clone()];
        dirs.extend(
            std::fs::read_dir(&target.dir)
                .into_iter()
                .flatten()
                .flatten()
                .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && e.file_name() != OWN)
                .map(|e| e.path()),
        );
        if let Some(up) = target.dir.parent().filter(|up| !is_shared(up)) {
            dirs.push(up.to_path_buf());
        }
        let best = dirs
            .iter()
            .map(|dir| compare(package, &target.title, dir))
            .max_by_key(|m| (m.equal, m.here));
        if let Some(best) = best
            && best.of > 0
            && best.here * 2 >= best.of
            && !out.iter().any(|o| o.dir == best.dir)
        {
            out.push(best);
        }
    }
    let named = |m: &Match| normalize(&m.title) == normalize(&package.title);
    out.sort_by_key(|m| std::cmp::Reverse((m.equal, m.here, named(m))));
    out
}

/// What was put into a game, in its folder.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub title: String,
    pub dir: PathBuf,
    pub installed_ms: u64,
    /// The translation is in use, not the original.
    pub on: bool,
    /// The files not in use are kept: it can be switched.
    pub kept: bool,
    /// A switch was begun; run again, it goes on.
    pub busy: bool,
    pub size: u64,
    pub files: Vec<String>,
    pub removed: Vec<String>,
}

fn state(dir: &Path) -> PathBuf {
    dir.join(OWN).join("state.json")
}

fn index(folder: &Path) -> PathBuf {
    folder.join("patches").join("installed.json")
}

/// The games with a translation from here.
pub fn installed(folder: &Path) -> Vec<Installed> {
    let dirs: Vec<PathBuf> = read_json(&index(folder)).ok().flatten().unwrap_or_default();
    dirs.iter()
        .filter_map(|dir| {
            let mut one: Installed = read_json(&state(dir)).ok().flatten()?;
            // the folder may have been moved
            one.dir.clone_from(dir);
            Some(one)
        })
        .collect()
}

fn not_running(dir: &Path) -> Result<()> {
    let runs = process::list()?
        .iter()
        .any(|p| p.executable.as_ref().is_some_and(|e| e.starts_with(dir)));
    if runs {
        return Err("the game is running".into());
    }
    Ok(())
}

fn shift(from: &Path, to: &Path) -> Result<()> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder).map_err(at(folder))?;
    }
    std::fs::rename(from, to).map_err(at(from))
}

/// Moves the files so that the translation, or the original, is in use. Each
/// step looks at what is there, so after a crash the same call goes on.
fn place(one: &Installed, on: bool) -> Result<()> {
    let (patched, original) = (
        one.dir.join(OWN).join("patched"),
        one.dir.join(OWN).join("original"),
    );
    let there = |p: &Path| p.symlink_metadata().is_ok();
    let real = |path: &str| {
        resolve(&one.dir, path).ok_or(format!("{path}: a link leads out of the game's folder"))
    };
    // nothing moves before every name is known to be fine
    for path in one.files.iter().chain(&one.removed) {
        real(path)?;
    }
    for path in &one.files {
        let (game, new, old) = (real(path)?, patched.join(path), original.join(path));
        if on {
            if there(&new) {
                if there(&game) && !there(&old) {
                    shift(&game, &old)?;
                }
                if !there(&game) {
                    shift(&new, &game)?;
                }
            }
        } else {
            if !there(&new) && there(&game) {
                shift(&game, &new)?;
            }
            if there(&old) && !there(&game) {
                shift(&old, &game)?;
            }
        }
    }
    for path in &one.removed {
        let (game, old) = (real(path)?, original.join(path));
        if on && there(&game) && !there(&old) {
            shift(&game, &old)?;
        } else if !on && there(&old) && !there(&game) {
            shift(&old, &game)?;
        }
    }
    Ok(())
}

/// Puts the package into the game in `dir`, then deletes it from Drive.
/// `keep`: the original files stay beside, so that the user can switch.
/// The package is only deleted after everything is in place; that this last
/// step failed is told by the `Ok`'s second part.
pub fn install(
    folder: &Path,
    store: &dyn Store,
    package: &Package,
    dir: &Path,
    keep: bool,
    on: OnMoving,
) -> Result<(Installed, Option<String>)> {
    not_running(dir)?;
    if !dir.is_dir() || is_shared(dir) {
        return Err(format!("{} is not a game's folder", dir.display()));
    }
    // another one from before: its originals are the game's
    if let Some(mut old) = read_json::<Installed>(&state(dir))? {
        old.dir = dir.to_path_buf();
        if old.id == package.id && !old.busy {
            // only its deletion from Drive had failed
            return Ok((old, delete(store, &package.id).err()));
        }
        if old.id != package.id && old.kept {
            place(&old, false)?;
        }
    }
    if let Some(free) = store.free_here(dir)?
        && free < package.size + package.size / 20
    {
        return Err(format!("disk-full: {} {free}", package.size));
    }
    let own = dir.join(OWN);
    let patched = own.join("patched");
    // an unfinished placing of the same one goes on; anything else starts new
    let begun = read_json::<Installed>(&state(dir))?.filter(|s| s.id == package.id && s.busy);
    let mut one = if let Some(mut one) = begun {
        one.dir = dir.to_path_buf();
        one
    } else {
        let _ = std::fs::remove_file(state(dir));
        for part in ["original", "patched"] {
            let path = own.join(part);
            if path.exists() {
                std::fs::remove_dir_all(&path).map_err(at(&path))?;
            }
        }
        // one that was cut off goes on where it stopped
        let coming = own.join("coming");
        let mark = own.join("coming.txt");
        if std::fs::read_to_string(&mark).ok().as_deref() != Some(&package.id) {
            let _ = std::fs::remove_dir_all(&coming);
        }
        std::fs::create_dir_all(&coming).map_err(at(&coming))?;
        std::fs::write(&mark, &package.id).map_err(at(&mark))?;
        let names: Vec<String> = package.files.iter().map(|f| f.path.clone()).collect();
        let total = package.size;
        store.fetch_files(
            &format!("{FILES}/{}", package.id),
            &names,
            &coming,
            &mut |done| {
                on(Moving {
                    step: "fetching",
                    done: done.min(total),
                    total,
                });
            },
        )?;
        let mut done = 0;
        for file in &package.files {
            on(Moving {
                step: "checking",
                done,
                total,
            });
            let path = coming.join(&file.path);
            if hash_file(&path).map_err(at(&path))? != file.hash {
                let _ = std::fs::remove_file(&path);
                return Err(format!("damaged download: {}", file.path));
            }
            done += file.size;
        }
        not_running(dir)?;
        let one = Installed {
            id: package.id.clone(),
            title: package.title.clone(),
            dir: dir.to_path_buf(),
            installed_ms: now_ms(),
            on: true,
            kept: true,
            busy: true,
            size: total,
            files: names,
            removed: package.removed.clone(),
        };
        std::fs::rename(&coming, &patched).map_err(at(&coming))?;
        let _ = std::fs::remove_file(&mark);
        write_json(&state(dir), &one)?;
        one
    };
    on(Moving {
        step: "placing",
        done: 0,
        total: 0,
    });
    if let Err(error) = place(&one, true) {
        // back to the game as it was
        if place(&one, false).is_ok() {
            let _ = std::fs::remove_file(state(dir));
        }
        return Err(error);
    }
    one.busy = false;
    one.kept = keep;
    write_json(&state(dir), &one)?;
    if !keep {
        let _ = std::fs::remove_dir_all(own.join("original"));
    }
    let _ = std::fs::remove_dir_all(&patched);
    let mut dirs: Vec<PathBuf> = read_json(&index(folder))?.unwrap_or_default();
    if !dirs.contains(&one.dir) {
        dirs.push(one.dir.clone());
        write_json(&index(folder), &dirs)?;
    }
    Ok((one, delete(store, &package.id).err()))
}

/// Uses the translation or the original from now on.
pub fn switch(dir: &Path, on: bool) -> Result<Installed> {
    let mut one: Installed = read_json(&state(dir))?.ok_or("nothing was installed here")?;
    one.dir = dir.to_path_buf();
    if !one.kept {
        return Err("the original files were not kept".into());
    }
    not_running(dir)?;
    one.on = on;
    one.busy = true;
    write_json(&state(dir), &one)?;
    place(&one, on)?;
    one.busy = false;
    write_json(&state(dir), &one)?;
    Ok(one)
}

/// Puts the original back and deletes the translation from this device.
/// Without the originals only Game Hub's own notes go.
pub fn uninstall(folder: &Path, dir: &Path) -> Result<()> {
    if read_json::<Installed>(&state(dir))?.is_some_and(|one| one.kept) {
        switch(dir, false)?;
    }
    let own = dir.join(OWN);
    std::fs::remove_dir_all(&own).map_err(at(&own))?;
    let mut dirs: Vec<PathBuf> = read_json(&index(folder))?.unwrap_or_default();
    dirs.retain(|d| d != dir);
    write_json(&index(folder), &dirs)
}
