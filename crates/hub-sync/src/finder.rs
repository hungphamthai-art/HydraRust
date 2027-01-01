//! Finds a game's save while the user plays: what changes in the places games
//! write to, from before the game starts until it closes.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use hub_discovery::classify::{Tags, classify, looks_like_save};
use hub_discovery::learn::{
    Candidate, Reason, Root, Snapshot, analyze, changes, is_everyday, is_noise, location, roots,
};
use hub_discovery::machine::{Machine, install_root, is_shared, prefix_environments};
use hub_discovery::manifest::{Os, normalize};
use hub_discovery::process::{self, Process, Role};
use hub_discovery::reads::Reads;
use hub_discovery::scan::Confidence;
use serde::{Deserialize, Serialize};

use crate::engine::now_ms;
use crate::model::{Result, read_json, write_json};
use crate::session::Session;

pub const LOOK_EVERY: Duration = Duration::from_secs(3);
/// Nobody started the game.
const PATIENCE_MS: u64 = 15 * 60 * 1000;
/// What a save without a telling name is mostly called.
const DATA: &[&str] = &["dat", "bin", "json", "profile", "data", "gvas", "xml", "db"];
const FILE: &str = "finding.json";
const STOP: &str = "finding.stop";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// Remembering how everything is.
    #[default]
    Preparing,
    /// Start the game now.
    Waiting,
    /// The game runs: save in it.
    Playing,
    /// Found: the game can be closed.
    Found,
    /// The game closed and nothing was found.
    Nothing,
    Stopped,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Finding {
    pub step: Step,
    pub game: String,
    pub title: String,
    pub running: bool,
    /// The best first.
    pub places: Vec<Found>,
    pub at_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub path: PathBuf,
    pub files: Vec<String>,
    /// Sure enough to say so without the user looking for it.
    pub likely: bool,
    /// Its files are named like a save's.
    #[serde(default)]
    pub looks: bool,
    /// The game was seen writing it: no question left.
    pub sure: bool,
    /// There is a slot in it, not only something that was written.
    #[serde(default)]
    pub payload: bool,
}

/// One game being looked at.
pub struct Finder {
    title: String,
    folders: Vec<PathBuf>,
    steam: Option<u64>,
    /// Its number, when the user added it to Steam by hand.
    shortcut: Option<u32>,
    prefix: Option<PathBuf>,
    machine: Machine,
    before: Snapshot,
    roots: Vec<Root>,
    started_ms: u64,
    /// What ran before: not the game.
    others: HashSet<u32>,
    written: HashSet<PathBuf>,
    /// What is opened in its own folders.
    reads: Option<Reads>,
    /// What its programs are called.
    names: HashSet<String>,
    pub seen: bool,
}

impl Finder {
    /// Remembers how everything is now.
    pub fn new(machine: Machine, title: &str, steam: Option<u64>, running: &[Process]) -> Finder {
        let (mut out, prefix) = Finder::bare(machine, title, steam, running);
        out.watch(prefix);
        out
    }

    /// The same for a game that runs, by its number: two may have one name.
    pub fn of_shortcut(
        machine: Machine,
        title: &str,
        steam: Option<u64>,
        shortcut: Option<u32>,
    ) -> Finder {
        let (mut out, mut prefix) = Finder::bare(machine, title, steam, &[]);
        if let Some(id) = shortcut {
            out.shortcut = shortcut;
            let own = out.machine.steam_roots.iter().find_map(|root| {
                let path = root.join(format!("steamapps/compatdata/{id}/pfx"));
                path.join("drive_c").is_dir().then_some(path)
            });
            // without one it is an emulator or a Linux game, whatever else
            // has its name
            prefix = own;
        }
        out.watch(prefix);
        out
    }

    /// Whether one of `running` is the game.
    pub fn runs(machine: Machine, title: &str, steam: Option<u64>, running: &[Process]) -> bool {
        let (mut game, prefix) = Finder::bare(machine, title, steam, &[]);
        game.prefix = prefix;
        running.iter().any(|p| game.is_the_game(p, false))
    }

    fn bare(
        machine: Machine,
        title: &str,
        steam: Option<u64>,
        running: &[Process],
    ) -> (Finder, Option<PathBuf>) {
        // the list writes a name in its way, the user in another
        let wanted = normalize(title);
        let same = |name: &str| name == title || normalize(name) == wanted;
        let folders: Vec<PathBuf> = machine
            .installs
            .iter()
            .filter(|i| same(&i.title) || steam.is_some() && i.id == steam.map(|s| s.to_string()))
            .map(|i| i.dir.clone())
            .filter(|d| d.is_dir())
            .collect();
        let prefix = machine
            .shortcuts
            .iter()
            .find(|(name, _)| same(name))
            .map(|(_, prefix)| prefix.clone())
            .or_else(|| {
                let id = steam?.to_string();
                machine
                    .environments
                    .iter()
                    .find(|e| e.owner.as_ref().is_some_and(|o| o.1 == id))?
                    .prefix()
                    .map(Path::to_path_buf)
            });
        let out = Finder {
            title: title.into(),
            folders,
            steam,
            shortcut: None,
            prefix: None,
            machine,
            before: Snapshot::default(),
            roots: Vec::new(),
            started_ms: now_ms(),
            others: running.iter().map(|p| p.pid).collect(),
            written: HashSet::new(),
            reads: Reads::new(),
            names: HashSet::new(),
            seen: false,
        };
        (out, prefix)
    }

    /// The user's own folders, the game's, and its prefix.
    fn watch(&mut self, prefix: Option<PathBuf>) {
        let list = self.new_roots(prefix.as_deref());
        self.before.extend(Snapshot::take(&list));
        if let Some(reads) = &mut self.reads {
            // the user's own folders are read by everything
            for root in list.iter().filter(|r| r.own) {
                reads.watch(&root.path, &|below| is_noise(root, below));
            }
        }
        self.roots.extend(list);
        self.prefix = prefix.or(self.prefix.take());
    }

    /// Those that aren't watched yet: "Saved Games" may be made by the game.
    fn new_roots(&self, prefix: Option<&Path>) -> Vec<Root> {
        let own: Vec<_> = prefix
            .map(|p| prefix_environments(p, "", None))
            .unwrap_or_default();
        let shared = self.machine.environments.iter().filter(|e| !e.is_prefix);
        let places: Vec<_> = shared
            .map(|e| (e, false))
            .chain(own.iter().map(|e| (e, true)))
            .collect();
        let mut list = roots(&places, self.folders.first().map(PathBuf::as_path));
        if prefix.is_none() && self.shortcut.is_some() {
            // emulators, mostly as Flatpaks
            for environment in self.machine.environments.iter().filter(|e| !e.is_prefix) {
                let Some(home) = environment.places.get("home") else {
                    continue;
                };
                for below in [".var/app", "Emulation/saves", "Emulation/storage"] {
                    let path = home.join(below);
                    if environment.os == Os::Linux && path.is_dir() {
                        list.push(Root {
                            path,
                            portable: format!("<home>/{below}"),
                            os: Os::Linux,
                            own: false,
                        });
                    }
                }
            }
        }
        // what was looked at before keeps its first look
        list.retain(|r| !self.roots.iter().any(|known| known.path == r.path));
        list
    }

    fn is_the_game(&self, process: &Process, guess: bool) -> bool {
        if process::role(&process.name) != Role::Other {
            return false;
        }
        if self.shortcut.is_some() && process.shortcut == self.shortcut {
            return true;
        }
        // in another game's prefix
        if let (Some(own), Some(prefix)) = (&self.prefix, &process.prefix)
            && own != prefix
            && self.machine.shortcuts.iter().any(|(_, p)| p == prefix)
        {
            return false;
        }
        let inside = |folder: &Path| {
            process
                .executable
                .as_deref()
                .is_some_and(|e| process::is_inside(e, folder))
        };
        if self.folders.iter().any(|f| inside(f))
            || self.steam.is_some() && process.steam_app == self.steam
            || self.prefix.is_some() && process.prefix == self.prefix
        {
            return true;
        }
        // the user said the game starts now: a new program in a prefix, or on
        // Windows one that isn't Windows' own
        guess
            && !self.others.contains(&process.pid)
            && if cfg!(windows) {
                process.executable.as_deref().is_some_and(|e| {
                    let path = e.to_string_lossy().to_lowercase();
                    !path.contains("\\windows\\")
                        && !path.contains("\\program files\\")
                        && !is_everyday(e)
                        // where it is installed is known: a copy elsewhere
                        // has its name
                        && (self.folders.is_empty()
                            || normalize(&path).contains(&normalize(&self.title)))
                })
            } else {
                process.prefix.is_some()
                    && process
                        .executable
                        .as_deref()
                        .is_some_and(|e| !e.to_string_lossy().contains("/drive_c/windows/"))
            }
    }

    /// Whether the game runs; remembers what it writes. Cheap: no folder is
    /// read. `guess`: a new program is the game.
    pub fn note(&mut self, processes: &[Process], guess: bool) -> bool {
        let mut game = process::without_installs(processes);
        game.retain(|p| self.is_the_game(p, guess));
        for process in &game {
            if let Some(prefix) = &process.prefix
                && self.prefix.as_ref() != Some(prefix)
            {
                self.watch(Some(prefix.clone()));
            }
            self.written
                .extend(process::open_for_writing(process.pid).into_iter().flatten());
        }
        if self.folders.is_empty() {
            // where it is installed, from where it runs
            let found = game
                .iter()
                .filter_map(|p| p.executable.as_deref())
                .filter(|e| !e.to_string_lossy().contains("/drive_c/windows/"))
                .filter_map(|e| install_root(e, &[]))
                .find(|d| d.is_dir() && d.components().count() > 3 && !is_shared(d));
            if let Some(folder) = found {
                self.folders.push(folder);
                self.watch(self.prefix.clone());
            }
        }
        for process in &game {
            self.names
                .insert(process.name.trim_end_matches(".exe").to_string());
        }
        if let Some(reads) = &mut self.reads {
            reads.take_in();
            // before the game ran it was somebody else
            if game.is_empty() && !self.seen {
                reads.seen = Default::default();
            }
            self.written.extend(reads.seen.written.iter().cloned());
        }
        self.seen |= !game.is_empty();
        !game.is_empty()
    }

    /// How many files it wrote so far.
    pub fn writes(&self) -> usize {
        self.written.len()
    }

    /// It opened something that looks like a save, or wrote anything.
    pub fn has_read(&self) -> bool {
        !self.written.is_empty() || !self.loaded().is_empty()
    }

    /// What looks like the game's save by now.
    pub fn look(&mut self) -> Vec<Found> {
        if !self.seen {
            return Vec::new();
        }
        let made = self.new_roots(self.prefix.as_deref());
        self.roots.extend(made);
        // a prefix that was made just now has only new files in it: Wine's
        // copies keep their old times, a save doesn't
        let mut all = changes(&self.before, &Snapshot::take(&self.roots));
        all.retain(|c| c.modified_ms + 2_000 >= self.started_ms);
        let mut names = vec![self.title.clone()];
        names.extend(self.names.iter().cloned());
        for folder in &self.folders {
            names.extend(folder.file_name().map(|n| n.to_string_lossy().to_string()));
        }
        let mut found = analyze(&all, &self.roots, &names, &self.written).candidates;
        found.sort_by_key(|c| (!likely(c), std::cmp::Reverse(c.confidence)));
        let mut out: Vec<Found> = found
            .into_iter()
            .take(8)
            .map(|c| Found {
                likely: likely(&c),
                looks: c.reasons.contains(&Reason::LooksLikeSave),
                sure: likely(&c) && c.confidence == Confidence::High,
                payload: c.has_payload(),
                files: c
                    .files
                    .iter()
                    .take(6)
                    .map(|(name, _)| name.clone())
                    .collect(),
                path: c.path,
            })
            .collect();
        // a save it only read so far: nothing changed
        for (path, files) in self.loaded() {
            match out.iter_mut().find(|f| f.path == path) {
                Some(known) => known.likely = true,
                None => out.push(Found {
                    path,
                    files: files.into_iter().take(6).collect(),
                    likely: true,
                    looks: true,
                    sure: false,
                    payload: true,
                }),
            }
        }
        only_the_best(&mut out);
        out
    }

    /// The files that look like saves which were opened in the game's own
    /// folders while it ran, by folder.
    fn loaded(&self) -> BTreeMap<PathBuf, Vec<String>> {
        let mut out: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
        for file in self.reads.iter().flat_map(|r| &r.seen.read) {
            let Some(root) = self
                .roots
                .iter()
                .filter(|r| r.own && file.starts_with(&r.path))
                .max_by_key(|r| r.path.components().count())
            else {
                continue;
            };
            let below = file.strip_prefix(&root.path).unwrap_or(file);
            if root.is_runtime(&below.to_string_lossy()) {
                continue;
            }
            // by any name: only this game keeps data in its prefix
            let data = file
                .extension()
                .is_none_or(|e| DATA.contains(&e.to_string_lossy().to_lowercase().as_str()))
                && !root.portable.contains("Program Files")
                && root.portable != "<base>"
                && classify(&below.to_string_lossy(), Tags::default()).is_progress();
            if !looks_like_save(&below.to_string_lossy()) && !data
                || !std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.len() > 0)
            {
                continue;
            }
            if let Some(place) = location(root, file).filter(|p| *p != root.path) {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                out.entry(place).or_default().push(name.to_string());
            }
        }
        out
    }
}

/// The likely ones first; with one of them, what nothing speaks for but the
/// time it changed is only in the way.
fn only_the_best(found: &mut Vec<Found>) {
    if found.iter().any(|f| f.likely) {
        found.retain(|f| f.likely || f.looks);
    }
    found.sort_by_key(|f| !f.likely);
}

/// Without a slot in it nothing is likely, whoever wrote it.
fn likely(found: &Candidate) -> bool {
    let has = |r| found.reasons.contains(&r);
    if !found.has_payload() {
        return false;
    }
    found.confidence >= Confidence::Medium && has(Reason::LooksLikeSave)
        || has(Reason::WrittenByGame) && has(Reason::GamesOwnFolder)
}

/// After a game nobody asked about closed: a sure find becomes its save, a
/// likely one waits for the user's yes. True when there is one of them.
pub fn keep(session: &mut Session, game: &str, places: &[Found]) -> Result<bool> {
    let places: Vec<&Found> = places.iter().filter(|p| p.payload).collect();
    let sure: Vec<PathBuf> = places
        .iter()
        .filter(|p| p.sure)
        .map(|p| p.path.clone())
        .collect();
    if !sure.is_empty() {
        session.set_folders(game, sure)?;
        // found by the app, not picked by the user: see `repair`
        session.with_engine(|engine| {
            engine.state.learned.insert(game.into());
            engine.save_state()
        })?;
        return Ok(true);
    }
    let likely: Vec<PathBuf> = places
        .iter()
        .filter(|p| p.likely)
        .map(|p| p.path.clone())
        .collect();
    // better a question than "not found": what changed while it ran
    let likely = if likely.is_empty() {
        places.iter().take(4).map(|p| p.path.clone()).collect()
    } else {
        likely
    };
    if likely.is_empty() {
        return Ok(false);
    }
    session.with_engine(|engine| {
        engine.state.suggested.insert(game.into(), likely);
        engine.save_state()
    })?;
    Ok(true)
}

/// The user follows a game right now, on the page.
pub fn is_busy(folder: &Path) -> bool {
    let now = finding(folder);
    matches!(
        now.step,
        Step::Preparing | Step::Waiting | Step::Playing | Step::Found
    ) && now.at_ms + PATIENCE_MS > now_ms()
        && (now.step == Step::Waiting || now.running)
}

/// What the page shows.
pub fn finding(folder: &Path) -> Finding {
    read_json(&folder.join(FILE))
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub fn stop(folder: &Path) {
    let _ = std::fs::write(folder.join(STOP), "");
    // nobody may be there to read it
    let mut last = finding(folder);
    if !last.game.is_empty() {
        last.step = Step::Stopped;
        let _ = write_json(&folder.join(FILE), &last);
    }
}

/// Follows one game from before its start: the user asked for it. `tell`
/// hears every step.
pub fn find(session: &mut Session, game: &str, tell: impl Fn(&Finding)) -> Result<Finding> {
    let folder = session.folder.clone();
    let _ = std::fs::remove_file(folder.join(STOP));
    let mut out = Finding {
        game: game.into(),
        ..Finding::default()
    };
    let say = |out: &mut Finding| {
        out.at_ms = now_ms();
        let _ = write_json(&folder.join(FILE), out);
        tell(out);
    };
    say(&mut out);
    let machine = session.machine()?;
    let (title, steam) = session.game(game).ok_or("unknown game")?;
    out.title.clone_from(&title);
    say(&mut out);
    let mut finder = Finder::new(machine, &title, steam, &process::list()?);
    out.step = Step::Waiting;
    say(&mut out);
    let begun = now_ms();
    let mut pause = LOOK_EVERY;
    loop {
        std::thread::sleep(pause);
        if std::fs::remove_file(folder.join(STOP)).is_ok() {
            out.step = Step::Stopped;
            break;
        }
        let running = finder.note(&process::list()?, true);
        if !finder.seen {
            if now_ms() - begun > PATIENCE_MS {
                out.step = Step::Stopped;
                break;
            }
            continue;
        }
        // many files: the game needs the disk more
        let looking = Instant::now();
        out.places = finder.look();
        // the user saved because the page said so: what looks like a save
        // now is it, also in a folder no rule ties to the game
        if !out.places.iter().any(|p| p.likely)
            && let Some(first) = out.places.iter_mut().find(|p| p.looks)
        {
            first.likely = true;
        }
        out.places.sort_by_key(|p| !p.likely);
        pause = LOOK_EVERY.max(looking.elapsed() * 4);
        out.running = running;
        let sure = out.places.iter().any(|p| p.likely);
        out.step = match (sure, running) {
            (true, _) => Step::Found,
            (false, true) => Step::Playing,
            // the last writes come while it closes: this was one more look
            (false, false) => Step::Nothing,
        };
        say(&mut out);
        if !running {
            break;
        }
    }
    say(&mut out);
    Ok(out)
}
