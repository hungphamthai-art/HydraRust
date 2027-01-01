//! Matches this machine against the manifest and scores every match.
//!
//! Only [`Confidence::High`] may be linked without asking: the store's own id
//! (or the title and the executable together) says which game it is, the
//! manifest says the path is a save, and no other installed game claims it.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::classify::{FileKind, Tags, classify, looks_like_save};
use crate::expand::{Fill, Folders, Match, Places, expand, split_template};
use crate::machine::{Install, Machine, Store};
use crate::manifest::{Game, Manifest, Os};

pub const MAX_FILES: usize = 5_000;
const MAX_DEPTH: usize = 12;
/// More rivals than this say nothing more.
const MAX_ALTERNATIVES: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Confidence {
    Low,
    Medium,
    High,
}

/// Why a match has its confidence, for the UI and the log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Evidence {
    /// The store's id names the game (install or prefix).
    StoreId,
    /// The install folder has the executable the manifest names.
    Executable,
    /// Only a title or folder name matches.
    NameOnly,
    /// The manifest marks the path as a save.
    SaveRule,
    /// The manifest marks the path as settings only.
    ConfigRule,
    /// The manifest has the path but doesn't say what it is.
    UntaggedRule,
    NotInstalled,
    /// Other games claim the same files.
    SharedPath,
    /// No rule: the folder only looks like a save.
    LooksLikeSave,
    /// The user picked the folder.
    ChosenByUser,
    /// Too many files: the list is cut and must not be backed up as it is.
    Truncated,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundFile {
    /// Below the location, with `/`.
    pub relative: String,
    #[serde(skip)]
    pub path: PathBuf,
    pub size: u64,
    pub modified_ms: u64,
    pub kind: FileKind,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    pub environment: String,
    /// Its index in [`Machine::environments`].
    #[serde(skip)]
    pub environment_index: usize,
    pub path: PathBuf,
    /// Means the same thing on another device (see [`crate::mapping`]).
    pub portable: String,
    pub user_id: Option<String>,
    /// Only these files in the folder are the game's (`*.sav`); `None`:
    /// everything in it.
    pub only: Option<String>,
    pub files: Vec<FoundFile>,
    pub confidence: Confidence,
    pub evidence: Vec<Evidence>,
    /// Other games that claim these files.
    pub alternatives: Vec<String>,
}

impl Location {
    /// The files a backup takes: everything that isn't settings, a mod or
    /// something the game makes again.
    pub fn saves(&self) -> impl Iterator<Item = &FoundFile> {
        self.files.iter().filter(|f| f.kind.is_progress())
    }

    pub fn may_link_automatically(&self) -> bool {
        self.confidence == Confidence::High
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    /// The same on every device, or `None` for a folder no rule names.
    pub game_uuid: Option<String>,
    pub title: String,
    pub steam_id: Option<u64>,
    pub gog_id: Option<u64>,
    pub installed: bool,
    pub locations: Vec<Location>,
}

impl Detection {
    fn is_guess(&self) -> bool {
        self.locations
            .iter()
            .all(|l| l.evidence.contains(&Evidence::LooksLikeSave))
    }
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub detections: Vec<Detection>,
    /// Installed games no save was found for.
    pub without_saves: Vec<String>,
    /// Installed games whose saves are in the registry, which this version
    /// doesn't read.
    pub registry_only: Vec<String>,
    /// Installs the manifest doesn't know.
    pub unknown_installs: Vec<String>,
}

/// The same id for a game on every device: from its Steam id, else its GOG
/// id, else its manifest title.
pub fn game_uuid(game: &Game) -> String {
    let key = match (game.steam, game.gog) {
        (Some(id), _) => format!("steam:{id}"),
        (None, Some(id)) => format!("gog:{id}"),
        _ => format!("title:{}", crate::manifest::normalize(&game.name)),
    };
    let space = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, b"universal-game-hub/game");
    uuid::Uuid::new_v5(&space, key.as_bytes()).to_string()
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tie {
    None,
    Name,
    Strong,
}

pub fn by_store_id(manifest: &Manifest, store: Store, id: &str) -> Option<usize> {
    match store {
        Store::Steam | Store::Hydra => manifest.by_steam(id.parse().ok()?),
        Store::Gog => manifest.by_gog(id.parse().ok()?),
        Store::Lutris => manifest.by_lutris(id),
        Store::Epic | Store::Folder => None,
    }
}

/// The game an install is, and how sure that is.
fn identify(
    manifest: &Manifest,
    folders: &Folders,
    install: &Install,
) -> Option<(usize, Tie, Evidence)> {
    if let Some(at) = install
        .id
        .as_deref()
        .and_then(|id| by_store_id(manifest, install.store, id))
    {
        return Some((at, Tie::Strong, Evidence::StoreId));
    }
    // Steam said which app it is and the manifest doesn't know it: a similar
    // name would be another game.
    if install.store == Store::Steam {
        return None;
    }
    let folder = install.dir.file_name()?.to_string_lossy();
    let at = manifest
        .by_name(&install.title)
        .or_else(|| manifest.by_dir(&folder))
        .or_else(|| manifest.by_name(&folder))?;
    let executable = manifest.games[at]
        .executables
        .iter()
        .any(|exe| folders.find(&install.dir, exe, true).is_some());
    Some(if executable {
        (at, Tie::Strong, Evidence::Executable)
    } else {
        (at, Tie::Name, Evidence::NameOnly)
    })
}

/// A matched file as its folder and the file pattern in it.
fn as_folder(found: Match, template: &str) -> (Match, Option<String>) {
    let (Some(folder), Some((portable, _))) =
        (found.path.parent(), found.portable.rsplit_once('/'))
    else {
        return (found, None);
    };
    let only = template
        .replace('\\', "/")
        .rsplit('/')
        .next()
        .map(str::to_string);
    let folder = Match {
        path: folder.to_path_buf(),
        portable: portable.to_string(),
        user_id: found.user_id,
    };
    (folder, only)
}

struct Hit {
    game: usize,
    environment: usize,
    at: Match,
    only: Option<String>,
    save: bool,
    config: bool,
    tie: Tie,
    evidence: Evidence,
    files: Vec<FoundFile>,
    truncated: bool,
}

fn relative_text(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn read_files(root: &Path, tags: Tags) -> (Vec<FoundFile>, bool) {
    let mut out = Vec::new();
    for entry in WalkDir::new(root)
        .max_depth(MAX_DEPTH)
        .sort_by_file_name()
        .into_iter()
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        if out.len() == MAX_FILES {
            return (out, true);
        }
        let Ok(meta) = entry.metadata() else { continue };
        let relative = match entry.path().strip_prefix(root) {
            Ok(p) if !p.as_os_str().is_empty() => relative_text(p),
            _ => entry.file_name().to_string_lossy().to_string(),
        };
        out.push(FoundFile {
            kind: match classify(&relative, tags) {
                // the rule or the user names this very file as the save
                FileKind::Config if tags.save && entry.path() == root => FileKind::Save,
                kind => kind,
            },
            relative,
            path: entry.path().to_path_buf(),
            size: meta.len(),
            modified_ms: meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_millis() as u64),
        });
    }
    (out, false)
}

pub fn scan(machine: &Machine, manifest: &Manifest) -> Report {
    scan_for(machine, manifest, None)
}

/// Where a rule starts, and the folders its path names before the first
/// pattern, in lowercase.
struct Beginning<'a> {
    placeholder: &'a str,
    named: Vec<String>,
}

impl Beginning<'_> {
    fn of(template: &str) -> Option<Beginning<'_>> {
        let (placeholder, relative) = split_template(template)?;
        let named = relative
            .split(['/', '\\'])
            .filter(|p| !p.is_empty() && *p != ".")
            .take_while(|p| !p.contains(['<', '*', '?', '[', '{']) && *p != "..")
            .map(str::to_lowercase)
            .collect();
        Some(Beginning { placeholder, named })
    }
}

/// What is in a folder by its lowercase name, each folder read when a rule
/// first asks for something in it. Tens of thousands of rules are held
/// against every prefix, and nearly all of them name what isn't there: that
/// has to be told without going through the whole of a rule.
struct Tree {
    path: PathBuf,
    /// Another one differs only in its case: both have to be looked at.
    twins: bool,
    below: Option<HashMap<String, Tree>>,
}

impl Tree {
    fn new(path: PathBuf) -> Tree {
        Tree {
            path,
            twins: false,
            below: None,
        }
    }

    /// Whether something with these names may be there, whatever its case.
    fn has(&mut self, folders: &Folders, named: &[String]) -> bool {
        let Some((first, rest)) = named.split_first() else {
            return true;
        };
        if self.twins {
            return true;
        }
        let path = &self.path;
        let below = self.below.get_or_insert_with(|| {
            let mut out: HashMap<String, Tree> = HashMap::new();
            for name in folders.names(path) {
                out.entry(name.to_lowercase())
                    .and_modify(|t| t.twins = true)
                    .or_insert_with(|| Tree::new(path.join(&name)));
            }
            out
        });
        below
            .get_mut(first)
            .is_some_and(|next| next.has(folders, rest))
    }
}

/// As [`scan`], for one game (its index in the manifest): its own prefixes,
/// its folder and its rules. The other installed games are only looked at to
/// see that they don't claim the same files.
pub fn scan_for(machine: &Machine, manifest: &Manifest, only: Option<usize>) -> Report {
    let folders = Folders::default();
    let mut report = Report::default();

    let mut ties: HashMap<usize, (Tie, Evidence)> = HashMap::new();
    let mut bases: HashMap<usize, Vec<&Install>> = HashMap::new();
    for install in &machine.installs {
        match identify(manifest, &folders, install) {
            Some((at, tie, evidence)) => {
                let entry = ties.entry(at).or_insert((tie, evidence));
                if tie > entry.0 {
                    *entry = (tie, evidence);
                }
                bases.entry(at).or_default().push(install);
            }
            None => report.unknown_installs.push(install.title.clone()),
        }
    }

    let mut hits: Vec<Hit> = Vec::new();
    // the same for every environment
    let mut beginnings: Vec<Option<Vec<Option<Beginning>>>> = Vec::new();
    beginnings.resize_with(manifest.games.len(), || None);
    for (index, environment) in machine.environments.iter().enumerate() {
        // A prefix made for one game holds that game's saves only.
        let owner = environment.owner.as_ref().map(|(store, id, title)| {
            by_store_id(manifest, *store, id)
                .map(|at| (at, Tie::Strong, Evidence::StoreId))
                .or_else(|| {
                    let at = manifest.by_name(title)?;
                    let (tie, evidence) = ties
                        .get(&at)
                        .copied()
                        .unwrap_or((Tie::Name, Evidence::NameOnly));
                    Some((at, tie, evidence))
                })
        });
        let games: Vec<usize> = match owner {
            Some(Some((at, ..))) if only.is_none_or(|o| o == at) => vec![at],
            Some(_) => continue,
            None => match only {
                None => (0..manifest.games.len()).collect(),
                // the user's own folders are shared with the other games
                Some(only) if !environment.is_prefix => {
                    let mut games: Vec<usize> = ties.keys().copied().collect();
                    games.push(only);
                    games.sort_unstable();
                    games.dedup();
                    games
                }
                Some(only) => vec![only],
            },
        };
        // this environment's folders, by placeholder
        let mut there: HashMap<&str, Tree> = HashMap::new();
        for at in games {
            let game = &manifest.games[at];
            let installed = ties.get(&at).copied();
            let (tie, evidence) = match owner.flatten() {
                Some((_, tie, evidence)) => (tie, evidence),
                // A shared environment only ties to a game installed here;
                // an unowned prefix could belong to any game.
                None if !environment.is_prefix => {
                    installed.unwrap_or((Tie::None, Evidence::NotInstalled))
                }
                None => (Tie::None, Evidence::NotInstalled),
            };
            let beginnings = beginnings[at].get_or_insert_with(|| {
                let of = game.rules.iter().map(|r| Beginning::of(&r.template));
                of.collect()
            });
            for (rule, beginning) in game.rules.iter().zip(beginnings) {
                let Some(Beginning { placeholder, named }) = beginning else {
                    continue;
                };
                let placeholder = *placeholder;
                if !matches!(placeholder, "base" | "root")
                    && let Some(folder) = environment.places.get(placeholder)
                    && !there
                        .entry(placeholder)
                        .or_insert_with(|| Tree::new(folder.clone()))
                        .has(&folders, named)
                {
                    continue;
                }
                // Install and Steam folders are the machine's: look once.
                let starts: Vec<(PathBuf, Option<&Install>)> = match placeholder {
                    "base" | "root" if index != 0 => continue,
                    "base" => bases
                        .get(&at)
                        .into_iter()
                        .flatten()
                        .map(|i| (i.dir.clone(), Some(*i)))
                        .collect(),
                    "root" => machine
                        .steam_roots
                        .iter()
                        .map(|r| (r.clone(), None))
                        .collect(),
                    _ if !rule.applies_to(environment.os) => continue,
                    _ => match environment.places.get(placeholder) {
                        Some(folder) => vec![(folder.clone(), None)],
                        None => continue,
                    },
                };
                for (start, install) in starts {
                    // On Linux a Windows build runs through Proton, so its
                    // install folder follows the Windows rules too.
                    if placeholder == "base"
                        && environment.os == Os::Windows
                        && !rule.applies_to(Os::Windows)
                    {
                        continue;
                    }
                    let mut places = Places::default();
                    if let Some((key, _)) = environment.places.folders.get_key_value(placeholder) {
                        places.folders.insert(key, start);
                    } else {
                        let key = if placeholder == "base" {
                            "base"
                        } else {
                            "root"
                        };
                        places.folders.insert(key, start);
                    }
                    let fill = Fill {
                        places: &places,
                        store_game_id: game.steam.map(|id| id.to_string()),
                        game_dir: install
                            .and_then(|i| i.dir.file_name())
                            .map(|n| n.to_string_lossy().to_string()),
                        ignore_case: environment.os == Os::Windows
                            || matches!(placeholder, "base" | "root"),
                    };
                    let mut by_folder: BTreeMap<PathBuf, usize> = BTreeMap::new();
                    for found in expand(&folders, &rule.template, &fill) {
                        let tags = Tags {
                            save: rule.save,
                            config: rule.config,
                        };
                        let (files, truncated) = read_files(&found.path, tags);
                        if files.is_empty() {
                            continue;
                        }
                        // `gamesaves/*.sav` is one place, the folder: the
                        // next save the game makes belongs to it too.
                        let (found, only) = if found.path.is_file() {
                            as_folder(found, &rule.template)
                        } else {
                            (found, None)
                        };
                        if let Some(&known) = by_folder.get(&found.path) {
                            let hit: &mut Hit = &mut hits[known];
                            hit.files.extend(files);
                            hit.truncated |= truncated;
                            continue;
                        }
                        by_folder.insert(found.path.clone(), hits.len());
                        hits.push(Hit {
                            game: at,
                            environment: index,
                            at: found,
                            only,
                            save: rule.save,
                            config: rule.config,
                            tie,
                            evidence,
                            files,
                            truncated,
                        });
                    }
                }
            }
        }
    }

    // One file belongs to a game's most exact rule: `Game` (config) keeps
    // nothing that `Game/Saves` (save) has.
    let mut owner_of: HashMap<(usize, PathBuf), (usize, usize)> = HashMap::new();
    for (at, hit) in hits.iter().enumerate() {
        // a file pattern is more exact than its whole folder
        let depth = hit.at.path.components().count() + usize::from(hit.only.is_some());
        let length = depth * 2 + usize::from(hit.save);
        for file in &hit.files {
            let real = file
                .path
                .canonicalize()
                .unwrap_or_else(|_| file.path.clone());
            let entry = owner_of.entry((hit.game, real)).or_insert((at, length));
            if length > entry.1 {
                *entry = (at, length);
            }
        }
    }
    for (at, hit) in hits.iter_mut().enumerate() {
        let game = hit.game;
        hit.files.retain(|file| {
            let real = file
                .path
                .canonicalize()
                .unwrap_or_else(|_| file.path.clone());
            owner_of.get(&(game, real)).is_some_and(|o| o.0 == at)
        });
    }
    hits.retain(|h| !h.files.is_empty());

    // Who else claims each file.
    let mut claims: HashMap<&Path, BTreeSet<usize>> = HashMap::new();
    for hit in &hits {
        for file in &hit.files {
            claims.entry(&file.path).or_default().insert(hit.game);
        }
    }
    let mut strong: HashSet<(usize, usize)> = HashSet::new();
    for (at, hit) in hits.iter().enumerate() {
        if hit.tie == Tie::Strong {
            strong.insert((at, hit.game));
        }
    }
    let strong_games: HashSet<usize> = strong.iter().map(|(_, g)| *g).collect();

    let mut by_game: BTreeMap<usize, Vec<Location>> = BTreeMap::new();
    let mut claimed: Vec<PathBuf> = Vec::new();
    for hit in &hits {
        claimed.push(hit.at.path.clone());
        let rivals: BTreeSet<usize> = hit
            .files
            .iter()
            .flat_map(|f| claims[f.path.as_path()].iter().copied())
            .filter(|g| *g != hit.game)
            .collect();
        let strong_rival = rivals.iter().any(|g| strong_games.contains(g));
        // The installed game with the store's id explains these files.
        if hit.tie != Tie::Strong && strong_rival {
            continue;
        }
        let mut evidence = vec![hit.evidence];
        evidence.push(match (hit.save, hit.config) {
            (true, _) => Evidence::SaveRule,
            (false, true) => Evidence::ConfigRule,
            (false, false) => Evidence::UntaggedRule,
        });
        let ambiguous = if hit.tie == Tie::Strong {
            strong_rival
        } else {
            !rivals.is_empty()
        };
        if ambiguous {
            evidence.push(Evidence::SharedPath);
        }
        if hit.truncated {
            evidence.push(Evidence::Truncated);
        }
        let confidence = if ambiguous || hit.truncated {
            Confidence::Low
        } else {
            match (hit.tie, hit.save || hit.config) {
                (Tie::Strong, true) => Confidence::High,
                (Tie::Strong, false) | (_, true) => Confidence::Medium,
                (_, false) => Confidence::Low,
            }
        };
        by_game.entry(hit.game).or_default().push(Location {
            environment: machine.environments[hit.environment].label.clone(),
            environment_index: hit.environment,
            path: hit.at.path.clone(),
            portable: hit.at.portable.clone(),
            user_id: hit.at.user_id.clone(),
            only: hit.only.clone(),
            files: hit.files.clone(),
            confidence,
            evidence,
            alternatives: if ambiguous {
                rivals
                    .iter()
                    .take(MAX_ALTERNATIVES)
                    .map(|g| manifest.games[*g].name.clone())
                    .collect()
            } else {
                Vec::new()
            },
        });
    }

    for (at, mut locations) in by_game {
        locations.sort_by(|a, b| b.confidence.cmp(&a.confidence).then(a.path.cmp(&b.path)));
        let game = &manifest.games[at];
        report.detections.push(Detection {
            game_uuid: Some(game_uuid(game)),
            title: game.name.clone(),
            steam_id: game.steam,
            gog_id: game.gog,
            installed: ties.contains_key(&at),
            locations,
        });
    }

    let with_saves: HashSet<&str> = report
        .detections
        .iter()
        .filter(|d| d.locations.iter().any(|l| l.saves().next().is_some()))
        .map(|d| d.title.as_str())
        .collect();
    let mut installed: Vec<usize> = ties.keys().copied().collect();
    installed.sort_unstable();
    for at in installed {
        let game = &manifest.games[at];
        if with_saves.contains(game.name.as_str()) {
            continue;
        }
        if game.has_registry && !game.rules.iter().any(|r| r.save) {
            report.registry_only.push(game.name.clone());
        } else {
            report.without_saves.push(game.name.clone());
        }
    }

    match only {
        None => unclaimed(machine, manifest, &folders, &claimed, &mut report),
        Some(only) => {
            let title = &manifest.games[only].name;
            report.detections.retain(|d| d.title == *title);
            report.without_saves.retain(|t| t == title);
            report.registry_only.retain(|t| t == title);
        }
    }
    in_own_folders(machine, manifest, &mut report);
    report
}

/// What a deep look reads at most in one game's folders.
const MAX_DEEP: usize = 60_000;

/// For the games no save was found for: everything in the prefix that is only
/// theirs and in their install folder. Launchers and copies of games write to
/// places no list has, like `Program Files (x86)/<Launcher>/savegames`.
fn in_own_folders(machine: &Machine, manifest: &Manifest, report: &mut Report) {
    let missing: Vec<String> = report
        .without_saves
        .iter()
        .chain(&report.registry_only)
        .cloned()
        .collect();
    for title in missing {
        let Some(at) = manifest.games.iter().position(|g| g.name == title) else {
            continue;
        };
        let is_it = |name: &str| manifest.by_name(name) == Some(at);
        // (environment, folder, its name on every device)
        let mut roots: Vec<(usize, PathBuf, &str)> = Vec::new();
        for (index, environment) in machine.environments.iter().enumerate() {
            let owned = match &environment.owner {
                Some((store, id, name)) => {
                    by_store_id(manifest, *store, id).map_or_else(|| is_it(name), |i| i == at)
                }
                None => machine
                    .shortcuts
                    .iter()
                    .any(|(name, prefix)| environment.prefix() == Some(prefix) && is_it(name)),
            };
            if environment.is_prefix
                && owned
                && let Some(drive) = environment.places.get("winDrive")
            {
                roots.push((index, drive.clone(), "<winDrive>"));
            }
        }
        let drives = roots.len();
        for install in &machine.installs {
            let named = install
                .id
                .as_deref()
                .and_then(|id| by_store_id(manifest, install.store, id))
                .map_or_else(|| is_it(&install.title), |i| i == at);
            let inside = roots[..drives]
                .iter()
                .any(|r| install.dir.starts_with(&r.1));
            if named && !inside && install.dir.is_dir() {
                let index = roots.first().map_or(0, |r| r.0);
                roots.push((index, install.dir.clone(), "<base>"));
            }
        }
        // the save played last, of all these folders
        let mut best: Option<(u64, Location)> = None;
        for (index, root, portable) in roots {
            // named like another game: it is that one's, put here by hand
            let others = |part: &str| {
                const COMMON: &[&str] = &[
                    "steamuser",
                    "documents",
                    "my games",
                    "appdata",
                    "locallow",
                    "roaming",
                    "public",
                    "program files",
                    "program files (x86)",
                    "programdata",
                    "ubisoft",
                ];
                part.len() > 5
                    && !COMMON.contains(&part.to_lowercase().as_str())
                    && !crate::classify::is_save_folder(part)
                    && manifest
                        .by_name(part)
                        .or_else(|| manifest.by_dir(part))
                        .is_some_and(|i| i != at)
            };
            if let Some((newest, mut location)) = deep(&root, portable, &others)
                && best.as_ref().is_none_or(|b| newest > b.0)
            {
                location.environment = machine.environments[index].label.clone();
                location.environment_index = index;
                // on one of the user's own folders the known name is better:
                // it is the same on Windows
                let places = &machine.environments[index].places.folders;
                let known = places
                    .iter()
                    .filter(|(name, _)| portable == "<winDrive>" && **name != "winDrive")
                    .filter_map(|(name, folder)| {
                        let below = location.path.strip_prefix(folder).ok()?;
                        Some((folder.components().count(), name, relative_text(below)))
                    })
                    .filter(|(_, _, below)| !below.is_empty())
                    .max();
                if let Some((_, name, below)) = known {
                    location.portable = format!("<{name}>/{below}");
                }
                best = Some((newest, location));
            }
        }
        let Some((_, location)) = best else {
            continue;
        };
        let known = &manifest.games[at];
        report.without_saves.retain(|t| *t != title);
        report.registry_only.retain(|t| *t != title);
        // the same folder isn't also a stranger's
        report.detections.retain(|d| {
            d.game_uuid.is_some()
                || !d.locations.iter().any(|l| {
                    l.path.starts_with(&location.path) || location.path.starts_with(&l.path)
                })
        });
        report.detections.push(Detection {
            game_uuid: Some(game_uuid(known)),
            title: known.name.clone(),
            steam_id: known.steam,
            gog_id: known.gog,
            installed: true,
            locations: vec![location],
        });
    }
}

/// The save folder below `root` that was written last, and when.
fn deep(root: &Path, portable: &str, others: &dyn Fn(&str) -> bool) -> Option<(u64, Location)> {
    /// Windows' own, and what installers bring (lowercase).
    const SKIP: &[&str] = &[
        "windows",
        "common files",
        "internet explorer",
        "windows nt",
        "windows media player",
        "windowspowershell",
        "microsoft",
        "microsoft.net",
        "nvidia corporation",
        "temp",
        "tmp",
        "cache",
        "caches",
        "logs",
        "crashdumps",
        "shadercache",
        "streamingassets",
        "steam_settings",
        "redist",
        "_commonredist",
        "locales",
        "screenshots",
        "mods",
        "backup",
        "backups",
    ];
    let mut groups: BTreeMap<PathBuf, u64> = BTreeMap::new();
    let walk = WalkDir::new(root)
        .max_depth(MAX_DEPTH)
        .into_iter()
        .filter_entry(|e| {
            e.depth() == 0
                || !e.file_type().is_dir()
                || !SKIP.contains(&e.file_name().to_string_lossy().to_lowercase().as_str())
        });
    for entry in walk
        .flatten()
        .filter(|e| e.file_type().is_file())
        .take(MAX_DEEP)
    {
        let Ok(below) = entry.path().strip_prefix(root) else {
            continue;
        };
        if !looks_like_save(&relative_text(below)) {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        if meta.len() == 0 {
            continue;
        }
        let modified = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_millis() as u64);
        // the outermost save folder, else the folder it is in
        let mut place = root.to_path_buf();
        for part in below.parent()?.components() {
            place.push(part);
            if crate::classify::is_save_folder(&part.as_os_str().to_string_lossy()) {
                break;
            }
        }
        let below = place.strip_prefix(root).unwrap_or(Path::new(""));
        let foreign = below
            .components()
            .any(|c| others(&c.as_os_str().to_string_lossy()));
        if place != root && !foreign {
            let newest = groups.entry(place).or_default();
            *newest = (*newest).max(modified);
        }
    }
    let (path, newest) = groups.into_iter().max_by_key(|(_, newest)| *newest)?;
    let (files, truncated) = read_files(&path, Tags::default());
    if truncated {
        return None;
    }
    let below = relative_text(path.strip_prefix(root).ok()?);
    // a save folder with save files in a folder only this game uses
    let named = path
        .file_name()
        .is_some_and(|n| crate::classify::is_save_folder(&n.to_string_lossy()));
    Some((
        newest,
        Location {
            environment: String::new(),
            environment_index: 0,
            path,
            portable: format!("{portable}/{below}"),
            user_id: None,
            only: None,
            files,
            confidence: if named {
                Confidence::High
            } else {
                Confidence::Medium
            },
            evidence: vec![Evidence::LooksLikeSave, Evidence::StoreId],
            alternatives: Vec::new(),
        },
    ))
}

/// The folder or file the user picked for a game. `<custom>/…` when nothing on another
/// device could stand for it: each device then has its own folder.
pub fn chosen(machine: &Machine, installs: &[&Install], path: &Path) -> Location {
    // one file: its folder is the place, and nothing else in it counts
    let file = path.is_file().then(|| path.to_path_buf());
    let path = match (&file, path.parent()) {
        (Some(_), Some(folder)) => folder,
        _ => path,
    };
    let mut best: Option<(usize, usize, String)> = None;
    for (index, environment) in machine.environments.iter().enumerate() {
        for (place, folder) in &environment.places.folders {
            let depth = folder.components().count();
            if let Ok(below) = path.strip_prefix(folder)
                && !below.as_os_str().is_empty()
                && best.as_ref().is_none_or(|b| depth > b.0)
            {
                best = Some((depth, index, format!("<{place}>/{}", relative_text(below))));
            }
        }
    }
    let in_game = installs.iter().find_map(|install| {
        let below = path.strip_prefix(&install.dir).ok()?;
        (!below.as_os_str().is_empty()).then(|| format!("<base>/{}", relative_text(below)))
    });
    let (environment_index, portable) = match (in_game, best) {
        (Some(portable), _) => (0, portable),
        (None, Some((_, index, portable))) => (index, portable),
        (None, None) => {
            let name = path.file_name().map_or("", |n| n.to_str().unwrap_or(""));
            (0, format!("<custom>/{name}"))
        }
    };
    let tags = Tags {
        save: true,
        config: false,
    };
    let (files, truncated) = read_files(file.as_deref().unwrap_or(path), tags);
    let mut evidence = vec![Evidence::ChosenByUser];
    if truncated {
        evidence.push(Evidence::Truncated);
    }
    Location {
        environment: machine.environments[environment_index].label.clone(),
        environment_index,
        path: path.to_path_buf(),
        portable,
        user_id: None,
        only: file
            .as_ref()
            .and_then(|f| f.file_name())
            .map(|n| n.to_string_lossy().to_string()),
        files,
        confidence: Confidence::High,
        evidence,
        alternatives: Vec::new(),
    }
}

/// Folders whose name starts like these are programs', not games'.
const NOT_GAMES: &[&str] = &[
    "microsoft",
    "google",
    "mozilla",
    "bravesoftware",
    "nvidia",
    "amd",
    "intel",
    "discord",
    "spotify",
    "slack",
    "zoom",
    "adobe",
    "packages",
    "temp",
    "tmp",
    "cache",
    "npm",
    "pip",
    "programs",
    "steam",
    "flatpak",
    "containers",
    "trash",
    "baloo",
    "hydralauncher",
    "gamehub",
    "claude",
    "code",
    "obs-studio",
    "kde",
    "plasma",
    "ludusavi",
    "decky",
    "heroic",
    "lutris",
    "bottles",
    "gvfs",
    "pulse",
    "wireplumber",
    "icons",
    "applications",
    "fonts",
    "kaspersky",
    "onedrive",
    "telegram",
    "whatsapp",
    "ms-",
    "crashdumps",
    "virtualstore",
];

/// Saves no rule names, all over the user's folders. A folder named by the
/// Steam number of an installed game is most likely that game's
/// ([`Confidence::Medium`]); the rest is [`Confidence::Low`] and of no game.
/// The user decides on both.
fn unclaimed(
    machine: &Machine,
    manifest: &Manifest,
    folders: &Folders,
    claimed: &[PathBuf],
    report: &mut Report,
) {
    const PLACES: &[(&str, &str, usize)] = &[
        ("home", "Saved Games", 1),
        ("winSavedGames", "", 1),
        ("winDocuments", "My Games", 1),
        ("winDocuments", "", 1),
        ("home", "AppData/LocalLow", 2),
        ("winAppData", "", 4),
        ("winLocalAppData", "", 3),
        ("winProgramData", "", 4),
        ("winPublic", "Documents", 4),
        ("xdgConfig", "", 2),
        ("xdgData", "", 2),
    ];
    let installed: HashMap<String, usize> = machine
        .installs
        .iter()
        .filter_map(|i| {
            let id = i.id.clone().filter(|id| id.parse::<u64>().is_ok())?;
            Some((id.clone(), by_store_id(manifest, i.store, &id)?))
        })
        .collect();
    let is_claimed = |path: &Path| {
        claimed
            .iter()
            .any(|c| c.starts_with(path) || path.starts_with(c))
    };
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut found: Vec<(usize, PathBuf, String, Option<usize>)> = Vec::new();
    for (index, environment) in machine.environments.iter().enumerate() {
        for (place, below, depth) in PLACES {
            let Some(root) = environment
                .places
                .get(place)
                .and_then(|p| folders.find(p, below, true))
            else {
                continue;
            };
            let prefix = if below.is_empty() {
                format!("<{place}>")
            } else {
                format!("<{place}>/{below}")
            };
            let mut level = vec![(root, prefix)];
            for at in 1..=*depth {
                let mut next = Vec::new();
                for (dir, portable) in &level {
                    for name in folders.names(dir) {
                        let path = dir.join(&name);
                        let lower = name.to_lowercase();
                        if at == 1 && NOT_GAMES.iter().any(|n| lower.starts_with(n))
                            || !std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir())
                        {
                            continue;
                        }
                        let portable = format!("{portable}/{name}");
                        if let Some(game) = installed.get(&name) {
                            found.push((index, path, portable, Some(*game)));
                        } else if crate::classify::is_save_folder(&name) && at > 1 {
                            found.push((index, path, portable, None));
                        } else {
                            next.push((path, portable));
                        }
                    }
                }
                level = next;
            }
            // folders without a save folder in them: only where games are
            // the ones that write
            if *depth <= 2 && !place.starts_with("xdg") {
                found.extend(level.into_iter().map(|(p, t)| (index, p, t, None)));
            }
        }
    }
    // the most exact first: "Game/Saves" before "Game"
    found.sort_by_key(|(_, path, _, game)| {
        (game.is_none(), std::cmp::Reverse(path.components().count()))
    });
    let mut taken: Vec<PathBuf> = Vec::new();
    for (index, path, portable, game) in found {
        if is_claimed(&path)
            || taken
                .iter()
                .any(|t| t.starts_with(&path) || path.starts_with(t))
            || !seen.insert(path.canonicalize().unwrap_or_else(|_| path.clone()))
        {
            continue;
        }
        let (files, truncated) = read_files(&path, Tags::default());
        let shaped = files.iter().any(|f| looks_like_save(&f.relative))
            || path
                .file_name()
                .is_some_and(|n| crate::classify::is_save_folder(&n.to_string_lossy()));
        if files.is_empty() || truncated || (!shaped && game.is_none()) {
            continue;
        }
        taken.push(path.clone());
        let name = portable
            .rsplit('/')
            .find(|part| !crate::classify::is_save_folder(part))
            .unwrap_or("")
            .to_string();
        let environment = &machine.environments[index];
        let suggestion = game
            .or_else(|| manifest.by_name(&name))
            .or_else(|| manifest.by_dir(&name));
        let mut evidence = vec![Evidence::LooksLikeSave];
        if game.is_some() {
            evidence.push(Evidence::StoreId);
        } else if suggestion.is_some() {
            evidence.push(Evidence::NameOnly);
        }
        let location = Location {
            environment: environment.label.clone(),
            environment_index: index,
            path,
            portable,
            user_id: None,
            only: None,
            files,
            confidence: if game.is_some() {
                Confidence::Medium
            } else {
                Confidence::Low
            },
            evidence,
            alternatives: suggestion
                .map(|at| manifest.games[at].name.clone())
                .into_iter()
                .collect(),
        };
        let Some(at) = game else {
            report.detections.push(Detection {
                game_uuid: None,
                title: name,
                steam_id: None,
                gog_id: None,
                installed: false,
                locations: vec![location],
            });
            continue;
        };
        let known = &manifest.games[at];
        report.without_saves.retain(|t| *t != known.name);
        let uuid = game_uuid(known);
        // a rule's own find is better than this one
        if !report
            .detections
            .iter()
            .any(|d| d.game_uuid.as_ref() == Some(&uuid) && !d.is_guess())
        {
            report.detections.push(Detection {
                game_uuid: Some(uuid),
                title: known.name.clone(),
                steam_id: known.steam,
                gog_id: known.gog,
                installed: true,
                locations: vec![location],
            });
        }
    }
}
