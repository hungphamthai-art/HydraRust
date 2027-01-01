//! One save for every copy of a game on this device. Another copy may run as
//! another account, or keep its save where its own emulator does (Goldberg,
//! RUNE, CODEX): each place a game is known to save in gets the same save, and
//! whichever of them was played in is where the newest comes from.
//!
//! A place is only written over when what lies there is known: nothing, what
//! was put there last, or a version that is in the cloud. Anything else is
//! somebody's progress, and stays until the user says so.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

use hub_discovery::classify::is_settings;
use hub_discovery::expand::is_account_id;
use hub_discovery::fingerprint::hash_file;
use walkdir::WalkDir;

use super::{Engine, History, Local, Outcome, Status, is_steams, key, now_ms};
use crate::inside;
use crate::model::{Own, Result, Together, is_account};
use crate::place::{self, NewFile};
use crate::trace::{self, What};

/// No save is bigger: such a folder is something else.
const MOST_FILES: usize = 3_000;
const MOST_BYTES: u64 = 2 << 30;

type Files = BTreeMap<String, String>;

/// The save in a folder, by name and hash. `None`: too big, or unreadable.
fn read(folder: &Path) -> Option<Files> {
    let (mut out, mut size) = (Files::new(), 0);
    if !folder.is_dir() {
        return Some(out);
    }
    for entry in WalkDir::new(folder).follow_links(false) {
        let entry = entry.ok()?;
        if !entry.file_type().is_file() {
            continue;
        }
        let below = entry.path().strip_prefix(folder).ok()?;
        let name = below.to_str()?.replace('\\', "/");
        if is_settings(&name) {
            continue;
        }
        size += entry.metadata().ok()?.len();
        if out.len() >= MOST_FILES || size > MOST_BYTES {
            return None;
        }
        out.insert(name, hash_file(entry.path()).ok()?);
    }
    Some(out)
}

fn hashes<'a>(files: impl Iterator<Item = &'a String>) -> Vec<&'a str> {
    let mut all: Vec<&str> = files.map(String::as_str).collect();
    all.sort_unstable();
    all
}

fn nested(a: &Path, b: &Path) -> bool {
    a.starts_with(b) || b.starts_with(a)
}

/// The two accounts, when `a` and `b` are the same place under each.
fn numbers(a: &Path, b: &Path) -> Option<(String, String)> {
    let text = |p: &Path| -> Vec<String> {
        p.components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect()
    };
    let (a, b) = (text(a), text(b));
    let mut differ = a.iter().zip(&b).filter(|(a, b)| a != b);
    match (differ.next(), differ.next()) {
        (Some((one, two)), None)
            if a.len() == b.len() && is_account_id(one) && is_account_id(two) =>
        {
            Some((one.clone(), two.clone()))
        }
        _ => None,
    }
}

/// The save as it is called at `to`: some files have the account's number in
/// their name.
fn called(files: &Files, from: &Path, to: &Path) -> Files {
    let Some((old, new)) = numbers(from, to) else {
        return files.clone();
    };
    let part = |part: &str| match part.split_once('.') {
        _ if part == old => new.clone(),
        Some((stem, ending)) if stem == old => format!("{new}.{ending}"),
        _ => part.to_string(),
    };
    files
        .iter()
        .map(|(name, hash)| {
            let name: Vec<String> = name.split('/').map(part).collect();
            (name.join("/"), hash.clone())
        })
        .collect()
}

/// `other`, or the one folder in it that has the save: an account's or a
/// slot's, where the two don't keep it at the same depth. `None`: nothing in
/// it is called as this save is, so it isn't known to be one.
fn aligned(root: &Path, files: &Files, other: PathBuf) -> Option<PathBuf> {
    let there = read(&other)?;
    if there.is_empty() {
        return Some(other);
    }
    let fits = |at: &Path, names: Vec<&str>| {
        let wanted = called(files, root, at);
        names.into_iter().any(|name| wanted.contains_key(name))
    };
    if fits(&other, there.keys().map(String::as_str).collect()) {
        return Some(other);
    }
    let (first, _) = there.keys().next()?.split_once('/')?;
    let below = format!("{first}/");
    let inner = other.join(first);
    (there.keys().all(|name| name.starts_with(&below))
        && fits(
            &inner,
            there.keys().map(|name| &name[below.len()..]).collect(),
        ))
    .then_some(inner)
}

/// The folder that is the whole save, when it is one.
fn root_of(local: &Local) -> Option<PathBuf> {
    let [one] = local.locations.as_slice() else {
        return None;
    };
    if one.only.is_some() {
        return None;
    }
    let own = local.own.get(&format!("{}/", one.portable));
    match own {
        Some(id) if one.user_id.is_none() => Some(one.path.join(id)),
        _ => Some(one.path.clone()),
    }
}

/// The same place under the other accounts that have a folder there.
fn accounts(local: &Local, root: &Path) -> Vec<PathBuf> {
    let Some(one) = local.locations.first() else {
        return Vec::new();
    };
    let own = local.own.get(&format!("{}/", one.portable));
    // where the rule says an account is, any number is one
    let (id, by_rule) = match (&one.user_id, own) {
        (Some(id), _) => (id, true),
        (None, Some(id)) => (id, false),
        _ => return Vec::new(),
    };
    let parts: Vec<Component> = root.components().collect();
    let Some(at) = parts
        .iter()
        .rposition(|p| p.as_os_str().to_str() == Some(id.as_str()))
    else {
        return Vec::new();
    };
    let parent: PathBuf = parts[..at].iter().collect();
    let rest: PathBuf = parts[at + 1..].iter().collect();
    std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            name != *id
                && !name.starts_with('0')
                && (is_account(&name) || by_rule && is_account_id(&name))
        })
        .map(|e| {
            if rest.as_os_str().is_empty() {
                e.path()
            } else {
                e.path().join(&rest)
            }
        })
        .collect()
}

impl Engine<'_> {
    /// Where emulators of Steam keep what a game saves through Steam: only
    /// those that hold files called as this save's are.
    fn emulators(&self, local: &Local, files: &Files) -> Vec<PathBuf> {
        let (Some(steam), Some(one)) = (local.steam_id, local.locations.first()) else {
            return Vec::new();
        };
        let places = &self.machine.environments[one.environment_index].places;
        [
            ("winPublic", "Documents/Steam/RUNE"),
            ("winPublic", "Documents/Steam/CODEX"),
            ("winAppData", "Steam/CODEX"),
            ("winAppData", "Goldberg SteamEmu Saves"),
            ("winAppData", "GSE Saves"),
        ]
        .into_iter()
        .filter_map(|(base, below)| {
            let folder = places
                .get(base)?
                .join(below)
                .join(steam.to_string())
                .join("remote");
            let there = read(&folder)?;
            there
                .keys()
                .any(|name| files.contains_key(name))
                .then_some(folder)
        })
        .collect()
    }

    fn prefix_with(&self, path: &Path) -> Option<&Path> {
        self.machine
            .environments
            .iter()
            .filter_map(|e| e.prefix())
            .find(|prefix| path.starts_with(prefix))
    }

    /// Whether `folder` already has the same save as the game's own place.
    pub fn is_together(&self, game: &str, folder: &Path) -> bool {
        self.state.together.iter().any(|(key, known)| {
            key.split('/').next() == Some(game)
                && known.others.iter().any(|one| nested(one, folder))
        })
    }

    /// `files` are called as they lie at `from`.
    fn put(&self, game: &str, from: &Path, files: &Files, to: &Path) -> Result<()> {
        let names: Vec<(String, String)> = files
            .keys()
            .map(|name| {
                let one = Files::from([(name.clone(), String::new())]);
                let there = called(&one, from, to).into_keys().next();
                (name.clone(), there.unwrap_or_default())
            })
            .collect();
        let new = names
            .iter()
            .map(|(name, as_there)| {
                let source = from.join(name);
                let modified_ms = source
                    .metadata()
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or_else(now_ms, |d| d.as_millis() as u64);
                NewFile {
                    target: to.join(as_there),
                    source,
                    hash: files[name].clone(),
                    modified_ms,
                }
            })
            .collect::<Vec<_>>();
        let there = read(to).ok_or("this folder can't be a save folder")?;
        let remove: Vec<PathBuf> = there
            .keys()
            .filter(|name| !names.iter().any(|(_, as_there)| as_there == *name))
            .map(|name| to.join(name))
            .collect();
        let folder = self.folder.join("backups").join(game);
        // several places may be written in the same moment
        let backup = (0..)
            .map(|n| folder.join(format!("{}-together{n}", now_ms())))
            .find(|path| !path.exists())
            .unwrap_or_default();
        place::replace(&new, &remove, &backup)?;
        trace::note(
            &self.folder,
            trace::Entry {
                from: from.display().to_string(),
                to: to.display().to_string(),
                backup: backup
                    .file_name()
                    .filter(|_| !there.is_empty())
                    .map(|n| n.to_string_lossy().to_string()),
                ..trace::entry(game, &self.title_of(game), What::Mapped)
            },
        );
        Ok(())
    }

    /// Before a sync: a copy that keeps its save elsewhere was played, and the
    /// place that is synced wasn't. What is new comes to where it is looked at.
    pub(super) fn gather(&mut self, only: Option<&str>) -> Result<()> {
        let keys: Vec<String> = self.state.together.keys().cloned().collect();
        let mut changed = false;
        for key in keys {
            let game = key.split('/').next().unwrap_or_default().to_string();
            if only.is_some_and(|o| o != game) || self.runs(&game) {
                continue;
            }
            let Some(known) = self.state.together.get(&key).cloned() else {
                continue;
            };
            let Some(here) = read(&known.root) else {
                continue;
            };
            // gone altogether is for the sync to see
            if here.is_empty() {
                continue;
            }
            let mut new: BTreeMap<PathBuf, Files> = BTreeMap::new();
            for other in &known.others {
                match read(other).map(|files| called(&files, other, &known.root)) {
                    Some(files) if !files.is_empty() && files != known.files && files != here => {
                        new.insert(other.clone(), files);
                    }
                    _ => {}
                }
            }
            let mut kinds: Vec<&Files> = new.values().collect();
            kinds.sort();
            kinds.dedup();
            let [files] = kinds.as_slice() else {
                continue;
            };
            // both went on: two saves, and only the user knows which
            if here != known.files {
                continue;
            }
            let (from, files) = (new.keys().next().cloned().unwrap_or_default(), *files);
            self.put(
                &game,
                &from,
                &called(files, &known.root, &from),
                &known.root,
            )?;
            // it is still this account's save that is synced
            if let Some(accounts) = self.state.accounts.get_mut(&game) {
                for own in accounts.values_mut() {
                    *own = Own {
                        since_ms: now_ms(),
                        ..own.clone()
                    };
                }
            }
            let files = files.clone();
            if let Some(known) = self.state.together.get_mut(&key) {
                known.files = files;
            }
            changed = true;
        }
        if changed {
            self.save_state()?;
        }
        Ok(())
    }

    /// The user says that the save that is synced is the one, for every place:
    /// what the others had goes to backups. How many have it now.
    pub fn share(&mut self, game: &str) -> Result<usize> {
        if self.runs(game) {
            return Err("the game is running".into());
        }
        let mut outcome = self.sync(Some(game), true)?;
        let index = self.index_of(game).ok_or("unknown game")?;
        let report = super::scan_for(self.machine, self.manifest, Some(index));
        let local = self.local(report.detections, Some(game));
        let histories = self.histories();
        self.spread(&mut outcome, &local, &histories, &[], true)?;
        let mut count = None;
        for one in &outcome.games {
            if one.status == Status::Synced {
                count = Some(count.unwrap_or(0) + one.together.len());
            }
        }
        count.ok_or_else(|| "choose which save to keep first".into())
    }

    /// After a sync: the save goes to the other places of the game. `force`:
    /// the user said that this is the one, also over what isn't known.
    pub(super) fn spread(
        &mut self,
        outcome: &mut Outcome,
        local: &BTreeMap<String, Local>,
        histories: &BTreeMap<String, History>,
        steams: &[String],
        force: bool,
    ) -> Result<()> {
        for at in 0..outcome.games.len() {
            let status = &outcome.games[at];
            let (game, key) = (status.game.clone(), key(&status.game, &status.system));
            if status.status != Status::Synced || steams.contains(&key) || self.runs(&game) {
                continue;
            }
            let Some(here) = local.get(&key) else {
                continue;
            };
            let Some(root) = root_of(here).filter(|root| !is_steams(root)) else {
                continue;
            };
            let Some(files) = read(&root).filter(|files| !files.is_empty()) else {
                continue;
            };
            // one that names its owner inside is for `shift::carry`
            let owned = files.keys().any(|name| {
                inside::may(name)
                    && std::fs::read(root.join(name)).is_ok_and(|b| inside::owner(&b).is_some())
            });
            if owned {
                continue;
            }
            let before = self.state.together.get(&key).cloned().unwrap_or_default();
            let mut all: BTreeSet<PathBuf> = before.others.iter().cloned().collect();
            all.insert(before.root.clone());
            all.extend(before.parted.iter().cloned());
            all.extend(accounts(here, &root));
            all.extend(self.emulators(here, &files));
            let (mut others, mut parted) = (Vec::new(), Vec::new());
            for other in all {
                if other.as_os_str().is_empty()
                    || nested(&other, &root)
                    || is_steams(&other)
                    // which prefix's save is the game's is `pick_copy`'s, and
                    // the user's: the others are left as they were
                    || self.prefix_with(&other) != self.prefix_with(&root)
                    // that copy of the game was removed
                    || !other.is_dir() && !other.parent().is_some_and(Path::is_dir)
                {
                    continue;
                }
                let Some(other) = aligned(&root, &files, other) else {
                    continue;
                };
                let Some(there) = read(&other).map(|f| called(&f, &other, &root)) else {
                    continue;
                };
                if others.contains(&other) || nested(&other, &root) {
                    continue;
                }
                if there == files {
                    others.push(other);
                    continue;
                }
                let in_cloud = || {
                    histories.get(&key).is_some_and(|history| {
                        history.versions.values().any(|v| {
                            let saved = v.files.iter().filter(|f| !is_settings(&f.relative));
                            hashes(saved.map(|f| &f.hash)) == hashes(there.values())
                        })
                    })
                };
                // (the place that is synced may be another one than before)
                let was_put = (before.others.contains(&other) || before.root == other)
                    && there == called(&before.files, &before.root, &root);
                if !(force || there.is_empty() || was_put || in_cloud()) {
                    parted.push(other);
                    continue;
                }
                match self.put(&game, &root, &files, &other) {
                    Ok(()) => others.push(other),
                    Err(error) => {
                        eprintln!("{game}: {error}");
                        parted.push(other);
                    }
                }
            }
            outcome.games[at].together = others.clone();
            outcome.games[at].parted = parted.clone();
            parted.dedup();
            let now = Together {
                root,
                files,
                others,
                parted,
            };
            if now != before {
                self.state.together.insert(key, now);
                self.save_state()?;
            }
        }
        Ok(())
    }
}
