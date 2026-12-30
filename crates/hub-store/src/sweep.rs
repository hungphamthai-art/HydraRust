//! What nothing on the device needs any more: folders of games that are gone,
//! what they were installed from, caches, old logs, empty folders.
//!
//! Nothing is judged by its name or age alone. A folder that a shortcut, a
//! launcher, a running program or a save belongs to is never offered, and it
//! is looked at again right before it goes. What a person may miss goes to
//! the bin; only what programs make again is deleted.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use hub_discovery::machine::{Machine, Store, is_shared, steam_libraries};
use hub_discovery::manifest::normalize;
use hub_discovery::{process, shortcuts};
use hub_sync::session::Session;
use serde::Serialize;
use walkdir::WalkDir;

use crate::files::{self, Places, modified_ms};
use crate::programs::{self, Role};

type Result<T> = std::result::Result<T, String>;

pub const LOG: &str = "cleanup.log";
const MB: u64 = 1 << 20;
const DAY: u64 = 24 * 60 * 60 * 1000;
/// Smaller things aren't worth a question.
const SMALLEST: u64 = 5 * MB;
/// Something the user got lately may still be wanted.
const OLD_DOWNLOAD: u64 = 30 * DAY;
const OLD_PART: u64 = 3 * DAY;
const OLD_LOG: u64 = 14 * DAY;
const MOST_MENTIONS: u64 = 64 * MB;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A game's folder that nothing starts.
    Leftover,
    /// Archives, installers and half downloads.
    Download,
    Cache,
    /// Logs, crash dumps, temporary files, empty folders.
    Temp,
    Trash,
}

/// How it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum How {
    /// The user may want it back.
    Bin,
    /// What is in it; the folder stays.
    Inside,
    /// The files in it that nobody wrote to since then.
    Before(u64),
    /// Folders without a file: only ever removed while they are empty.
    Empty,
    Flatpak,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub path: PathBuf,
    pub kind: Kind,
    /// Programs make it again, or nothing is in it: ticked from the start.
    pub safe: bool,
    /// A save is in it: shown, never touched.
    pub kept: bool,
    /// Goes to the bin first.
    pub bin: bool,
    pub title: String,
    /// `unused`, `twin`, `no-manifest`, `unpacked`, `installed`, `old`,
    /// `part`, `cache`, `flatpak-gone`, `flatpak-unused`, `logs`, `dumps`,
    /// `temp`, `empty`, `trash`; `about` says which.
    pub why: &'static str,
    pub about: String,
    pub size: u64,
    pub modified_ms: u64,
    #[serde(skip)]
    how: How,
    /// Everything that goes with it, `path` too.
    #[serde(skip)]
    parts: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    #[default]
    Idle,
    Looking,
    Cleaning,
    Done,
}

/// How far it is, for the user.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sweep {
    pub step: Step,
    pub at: String,
    pub folders: u64,
    pub items: Vec<Item>,
    pub part: f64,
    /// Bytes that are free now, and those that wait in the bin.
    pub freed: u64,
    pub binned: u64,
    pub gone: u64,
    pub failed: Vec<(String, String)>,
    pub error: Option<String>,
    pub stopped: bool,
}

impl Sweep {
    pub fn begin(step: Step) -> Sweep {
        Sweep {
            step,
            ..Sweep::default()
        }
    }

    pub fn is_busy(&self) -> bool {
        matches!(self.step, Step::Looking | Step::Cleaning)
    }

    pub fn end(&mut self, error: Option<String>) {
        self.step = Step::Done;
        self.error = error;
    }

    /// What the user picked, of what was found.
    pub fn take(&self, paths: &[PathBuf]) -> Vec<Item> {
        self.items
            .iter()
            .filter(|i| !i.kept && paths.contains(&i.path))
            .cloned()
            .collect()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- what is in use

/// Everything that says something is still needed.
#[derive(Debug, Default)]
pub struct Used {
    /// Games' programs and folders, by title.
    games: Vec<(String, PathBuf)>,
    /// What runs right now.
    running: Vec<PathBuf>,
    saves: Vec<PathBuf>,
    /// Downloads that go on, and this program's own folder.
    loading: Vec<PathBuf>,
    /// The folder games are downloaded into.
    downloads: PathBuf,
    /// Shortcuts, launchers' settings and commands: they name folders.
    mentions: String,
    /// Steam's libraries and the folders its games are in.
    libraries: Vec<(PathBuf, HashSet<String>)>,
    steam: Vec<PathBuf>,
    now_ms: u64,
}

/// One way to write a path: Bazzite's /home is a link to /var/home.
fn plain(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/").to_lowercase();
    text.strip_prefix("/var/home/")
        .map_or(text.clone(), |rest| format!("/home/{rest}"))
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

impl Used {
    pub fn of(
        machine: &Machine,
        session: &mut Session,
        linked: Vec<(String, PathBuf)>,
        loading: Vec<PathBuf>,
        downloads: PathBuf,
    ) -> Result<Used> {
        let home = dirs::home_dir().ok_or("no home folder")?;
        let list = shortcuts::all(&machine.steam_roots)
            .ok_or("Steam's own list of games can't be read")?;
        let mut games = linked;
        let mut mentions = String::new();
        for shortcut in &list {
            mentions.push_str(&shortcut.command);
            mentions.push('\n');
            let program = shortcut
                .command
                .trim_start()
                .strip_prefix('"')
                .and_then(|c| c.split('"').next());
            if let Some(program) = program {
                games.push((shortcut.title.clone(), PathBuf::from(program)));
            }
        }
        // a folder somebody only found is no proof that it is used
        games.extend(
            machine
                .installs
                .iter()
                .filter(|i| i.store != Store::Folder)
                .map(|i| (i.title.clone(), i.dir.clone())),
        );
        let running: Vec<PathBuf> = process::list()?
            .into_iter()
            .filter_map(|p| p.executable)
            .map(|p| real(&p))
            .collect();
        read_mentions(&home, &mut mentions);
        let mut seen = BTreeSet::new();
        let libraries = machine
            .steam_roots
            .iter()
            .flat_map(|root| steam_libraries(root))
            .map(|l| real(&l))
            .filter(|l| seen.insert(l.clone()))
            .map(|l| {
                let installed = installed_dirs(&l);
                (l, installed)
            })
            .collect();
        Ok(Used {
            games: games.into_iter().map(|(t, p)| (t, real(&p))).collect(),
            running,
            saves: session.save_places()?.iter().map(|p| real(p)).collect(),
            loading: loading.iter().map(|p| real(p)).collect(),
            downloads: real(&downloads),
            mentions: mentions.replace('\\', "/").to_lowercase(),
            libraries,
            steam: machine.steam_roots.iter().map(|r| real(r)).collect(),
            now_ms: now_ms(),
        })
    }

    /// Whether something starts from the folder, or it is part of a game.
    fn holds(&self, path: &Path) -> bool {
        let of = |used: &Path| {
            used.starts_with(path)
                || path.starts_with(used)
                || used
                    .parent()
                    .is_some_and(|dir| !is_shared(dir) && path.starts_with(dir))
        };
        if self.games.iter().any(|(_, p)| of(p))
            || self.running.iter().any(|p| p.starts_with(path))
            || self
                .loading
                .iter()
                .any(|p| p.starts_with(path) || path.starts_with(p))
        {
            return true;
        }
        self.mentions_it(path)
    }

    fn mentions_it(&self, path: &Path) -> bool {
        let short = plain(path);
        let long = short
            .strip_prefix("/home/")
            .map(|rest| format!("/var/home/{rest}"));
        [Some(short), long].into_iter().flatten().any(|name| {
            self.mentions.match_indices(&name).any(|(at, _)| {
                // …/Hades is not …/Hades II
                let next = self.mentions[at + name.len()..].chars().next();
                next.is_none_or(|c| matches!(c, '/' | '"' | '\'' | '\n' | '\r' | ';' | ',' | '<'))
            })
        })
    }

    fn has_save(&self, path: &Path) -> bool {
        self.saves
            .iter()
            .any(|s| s.starts_with(path) || path.starts_with(s))
    }

    /// The installed game a file's name is about.
    fn game_named(&self, name: &str) -> Option<&(String, PathBuf)> {
        let key = normalize(name);
        self.games
            .iter()
            .filter(|(title, path)| {
                let title = normalize(title);
                title.len() > 3 && key.contains(&title) && path.exists()
            })
            .max_by_key(|(title, _)| title.len())
    }

    fn is_old(&self, ms: u64, age: u64) -> bool {
        ms > 0 && ms + age < self.now_ms
    }
}

/// The folders of Steam's games that are installed in a library.
fn installed_dirs(library: &Path) -> HashSet<String> {
    children(&library.join("steamapps"))
        .iter()
        .filter(|p| name(p).starts_with("appmanifest_"))
        .filter_map(|p| std::fs::read_to_string(p).ok())
        .filter_map(|text| {
            let line = text.lines().find(|l| l.contains("\"installdir\""))?;
            Some(line.split('"').nth(3)?.to_lowercase())
        })
        .collect()
}

/// The settings of Heroic, Lutris, Bottles, Faugus and the desktop: a folder
/// that one of them names is used.
fn read_mentions(home: &Path, out: &mut String) {
    let mut left = MOST_MENTIONS;
    let mut places = vec![
        (home.join(".config"), 6),
        (home.join(".local/share/applications"), 3),
        (home.join(".local/share/lutris"), 4),
        (home.join(".local/share/bottles"), 5),
        (home.join("Desktop"), 1),
        (PathBuf::from("/usr/share/applications"), 1),
    ];
    for app in children(&home.join(".var/app")) {
        places.push((app.join("config"), 6));
        places.push((app.join("data/bottles"), 5));
        places.push((app.join("data/lutris"), 4));
    }
    for (place, depth) in places {
        let walk = WalkDir::new(place).max_depth(depth).into_iter();
        let skip = |e: &walkdir::DirEntry| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            e.file_type().is_dir()
                && ["cache", "gamehub", "steam", "chromium", "google-chrome"]
                    .iter()
                    .any(|w| name.contains(w))
        };
        for entry in walk.filter_entry(|e| !skip(e)).flatten() {
            let ending = entry
                .path()
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase());
            let is_text = matches!(
                ending.as_deref(),
                Some("json" | "yml" | "yaml" | "desktop" | "toml" | "ini" | "conf" | "xml" | "cfg")
            );
            let size = entry.metadata().map_or(0, |m| m.len());
            if !is_text || !entry.file_type().is_file() || size > 4 * MB || size > left {
                continue;
            }
            left -= size;
            if let Ok(text) = std::fs::read(entry.path()) {
                out.push_str(&String::from_utf8_lossy(&text));
                out.push('\n');
            }
        }
    }
}

// ---- looking

fn name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

fn children(folder: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink()))
        .map(|e| e.path())
        .collect();
    out.sort();
    out
}

/// Size on disk and the newest file's time. Other drives and network folders
/// that hang in it aren't looked at.
fn measure(path: &Path) -> (u64, u64) {
    let mut out = (0, 0);
    for entry in WalkDir::new(path)
        .same_file_system(true)
        .into_iter()
        .flatten()
    {
        if let Ok(data) = entry.metadata()
            && data.is_file()
        {
            #[cfg(unix)]
            let size = std::os::unix::fs::MetadataExt::blocks(&data) * 512;
            #[cfg(not(unix))]
            let size = data.len();
            out.0 += size;
            out.1 = out.1.max(modified_ms(&data));
        }
    }
    out
}

/// When something was put there, which copying old files doesn't hide.
fn arrived_ms(path: &Path) -> u64 {
    let Ok(data) = std::fs::metadata(path) else {
        return u64::MAX;
    };
    #[cfg(unix)]
    let changed = std::os::unix::fs::MetadataExt::ctime(&data).max(0) as u64 * 1000;
    #[cfg(not(unix))]
    let changed = 0;
    modified_ms(&data).max(changed)
}

/// The user's own pictures, papers and music, and what emulators play.
fn is_personal(name: &str) -> bool {
    matches!(
        normalize(name).as_str(),
        "documents"
            | "pictures"
            | "music"
            | "videos"
            | "templates"
            | "public"
            | "photos"
            | "backup"
            | "backups"
            | "saves"
            | "savegames"
            | "savedgames"
            | "roms"
            | "rom"
            | "bios"
            | "emulation"
            | "emulators"
            | "emudeck"
            | "retrodeck"
            | "mods"
            | "homebrew"
            | "lostfound"
            | "systemvolumeinformation"
            | "steamapps"
    )
}

/// `game` of `game.part2.rar`, `game.7z.001`, `game.r04`; `None`: not packed.
fn packed_stem(file: &str) -> Option<String> {
    let lower = file.to_lowercase();
    let digits = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    let (stem, end) = lower.rsplit_once('.')?;
    let stem = if digits(end) && end.len() == 3 {
        let (stem, kind) = stem.rsplit_once('.')?;
        matches!(kind, "7z" | "zip" | "rar" | "tar").then_some(stem)?
    } else if matches!(end, "zip" | "7z" | "rar" | "iso" | "tar" | "tgz" | "zst")
        || (end.starts_with(['r', 'z']) && end.len() == 3 && digits(&end[1..]))
    {
        stem
    } else if matches!(end, "gz" | "xz" | "bz2") {
        stem.strip_suffix(".tar")?
    } else {
        return None;
    };
    let stem = match stem.rsplit_once(".part") {
        Some((before, number)) if digits(number) => before,
        _ => stem,
    };
    Some(stem.trim_end_matches(".tar").to_string())
}

struct Look<'a> {
    used: &'a Used,
    shown: &'a Mutex<Sweep>,
    halt: &'a AtomicBool,
    /// The biggest program of every game folder: to see twins.
    twins: Vec<(PathBuf, String, u64)>,
    /// Drives' numbers: another one that hangs in a folder isn't entered.
    seen: HashSet<PathBuf>,
}

impl Look<'_> {
    fn stopped(&self) -> bool {
        self.halt.load(Ordering::Relaxed)
    }

    fn at(&self, path: &Path) {
        let mut shown = lock(self.shown);
        shown.at = path.to_string_lossy().into_owned();
        shown.folders += 1;
    }

    /// Adds what was found, unless it is in use.
    fn add(&self, mut item: Item) {
        let user_may_miss = item.how == How::Bin;
        if item
            .parts
            .iter()
            .any(|p| user_may_miss && self.used.holds(p))
        {
            return;
        }
        item.kept = item.parts.iter().any(|p| self.used.has_save(p))
            || user_may_miss && item.parts.iter().any(|p| p.is_dir() && looks_like_saves(p));
        if item.kept {
            item.safe = false;
        }
        let mut shown = lock(self.shown);
        if !shown.items.iter().any(|i| i.path == item.path) {
            shown.items.push(item);
        }
    }

    fn found(&self, path: &Path, kind: Kind, why: &'static str, how: How) -> Item {
        let (size, modified) = if how == How::Empty {
            (0, arrived_ms(path))
        } else {
            measure(path)
        };
        Item {
            path: path.to_path_buf(),
            kind,
            safe: how != How::Bin && !matches!(kind, Kind::Trash),
            kept: false,
            bin: how == How::Bin,
            title: name(path),
            why,
            about: String::new(),
            size,
            modified_ms: modified,
            how,
            parts: vec![path.to_path_buf()],
        }
    }

    // ---- caches, logs and bins: their places are known

    fn caches(&self, home: &Path) {
        // another program's unsent files may wait in these
        let kept = ["rclone", "gamehub", "doc", "keyring"];
        for path in children(&home.join(".cache")) {
            if kept.iter().any(|k| name(&path).starts_with(k)) || !path.is_dir() {
                continue;
            }
            self.cache(&path, name(&path));
        }
        for app in children(&home.join(".var/app")) {
            if self.stopped() {
                return;
            }
            self.cache(&app.join("cache"), name(&app));
        }
        for steam in &self.used.steam {
            self.cache(&steam.join("appcache/httpcache"), "Steam".into());
        }
    }

    fn cache(&self, path: &Path, title: String) {
        if !path.is_dir() {
            return;
        }
        self.at(path);
        let mut item = self.found(path, Kind::Cache, "cache", How::Inside);
        // written just now: its program is at it
        if item.size < SMALLEST || !self.used.is_old(item.modified_ms, DAY / 24) {
            return;
        }
        item.title = title;
        self.add(item);
    }

    fn logs(&self, home: &Path) {
        let limit = self.used.now_ms.saturating_sub(OLD_LOG);
        let mut places: Vec<(PathBuf, &'static str, String, u64)> = Vec::new();
        for steam in &self.used.steam {
            places.push((steam.join("logs"), "logs", "Steam".into(), limit));
            places.push((steam.join("dumps"), "dumps", "Steam".into(), limit));
        }
        places.push((home.join("homebrew/logs"), "logs", "Decky".into(), limit));
        for (library, _) in &self.used.libraries {
            for prefix in children(&library.join("steamapps/compatdata")) {
                for user in children(&prefix.join("pfx/drive_c/users")) {
                    let local = user.join("AppData/Local");
                    let game = name(&prefix);
                    places.push((local.join("Temp"), "temp", game.clone(), limit));
                    places.push((local.join("CrashDumps"), "dumps", game, limit));
                }
            }
        }
        for (path, why, title, limit) in places {
            if self.stopped() {
                return;
            }
            if !path.is_dir() || path.is_symlink() {
                continue;
            }
            self.at(&path);
            let files = older(&path, limit);
            let size: u64 = files.iter().map(|(_, size)| size).sum();
            if size < SMALLEST {
                continue;
            }
            let mut item = self.found(&path, Kind::Temp, why, How::Before(limit));
            (item.size, item.title) = (size, title);
            self.add(item);
        }
    }

    fn bins(&self, places: &Places) {
        let mut bins = vec![places.home.join(".local/share/Trash")];
        for drive in &places.drives {
            bins.extend(
                children(drive)
                    .into_iter()
                    .filter(|p| name(p).to_lowercase().starts_with(".trash")),
            );
        }
        bins.extend(
            places
                .drives
                .iter()
                .chain([&places.home])
                .map(|root| root.join(files::BIN)),
        );
        for bin in bins.into_iter().filter(|b| b.is_dir()) {
            let item = self.found(&bin, Kind::Trash, "trash", How::Inside);
            if item.size > 0 {
                self.add(item);
            }
        }
    }

    /// Apps that are gone but left their data, and what no app runs on.
    fn flatpaks(&self, home: &Path) {
        let homes = [
            PathBuf::from("/var/lib/flatpak"),
            home.join(".local/share/flatpak"),
        ];
        let mut there: HashSet<String> = HashSet::new();
        for app in homes.iter().flat_map(|h| children(&h.join("app"))) {
            there.insert(name(&app));
        }
        // no list: nothing can be said to be gone
        if there.is_empty() {
            return;
        }
        for data in children(&home.join(".var/app")) {
            if there.contains(&name(&data)) || !name(&data).contains('.') {
                continue;
            }
            self.at(&data);
            let mut item = self.found(&data, Kind::Leftover, "flatpak-gone", How::Bin);
            // an app is no game folder, whose saves the user knows of
            item.kept = self.used.has_save(&data);
            if item.size >= SMALLEST {
                self.add(item);
            }
        }
        let unused = flatpak_unused();
        if unused.is_empty() {
            return;
        }
        let size = unused
            .iter()
            .flat_map(|(id, branch)| {
                homes
                    .iter()
                    .flat_map(move |h| children(&h.join("runtime").join(id)))
                    .map(move |arch| arch.join(branch))
            })
            .map(|p| measure(&p).0)
            .sum();
        let path = PathBuf::from("/var/lib/flatpak/runtime");
        lock(self.shown).items.push(Item {
            parts: vec![path.clone()],
            path,
            kind: Kind::Cache,
            safe: true,
            kept: false,
            bin: false,
            title: "Flatpak".into(),
            why: "flatpak-unused",
            about: unused
                .iter()
                .map(|(id, branch)| format!("{id} {branch}"))
                .collect::<Vec<_>>()
                .join(", "),
            size,
            modified_ms: 0,
            how: How::Flatpak,
        });
    }

    // ---- games, and what they came in

    /// Folders in Steam's own place that Steam knows nothing of any more.
    fn steam_leftovers(&self) {
        for (library, installed) in &self.used.libraries {
            // without one manifest it isn't known what is installed
            if installed.is_empty() {
                continue;
            }
            for dir in children(&library.join("steamapps/common")) {
                let lower = name(&dir).to_lowercase();
                let steams = ["proton", "steam", "sniper", "soldier", "scout"];
                if !dir.is_dir()
                    || installed.contains(&lower)
                    || steams.iter().any(|s| lower.starts_with(s))
                    || !self.used.is_old(arrived_ms(&dir), DAY)
                {
                    continue;
                }
                self.at(&dir);
                let item = self.found(&dir, Kind::Leftover, "no-manifest", How::Bin);
                self.add(item);
            }
        }
    }

    /// Looks through a folder of the user's. `depth`: how much deeper.
    fn explore(&mut self, dir: &Path, depth: usize) {
        if self.stopped() || !self.seen.insert(dir.to_path_buf()) {
            return;
        }
        self.at(dir);
        let entries = children(dir);
        self.packed(dir, &entries);
        for entry in entries.iter().filter(|e| e.is_dir()) {
            let own = name(entry);
            if own.starts_with('.')
                || own.starts_with('$')
                || is_personal(&own)
                || !same_drive(dir, entry)
                || entry.join(".git").exists()
                || self.used.steam.iter().any(|s| s.starts_with(entry))
            {
                continue;
            }
            if is_empty(entry) {
                // the folders everybody has, and where games will go
                let wanted = is_shared(entry)
                    || self.used.downloads.starts_with(entry)
                    || own == "Game Hub"
                    || !self.used.is_old(arrived_ms(entry), DAY)
                    || self.used.holds(entry);
                if !wanted {
                    self.add(self.found(entry, Kind::Temp, "empty", How::Empty));
                }
                continue;
            }
            match what_is(entry) {
                Inside::Game => self.game(entry),
                Inside::Installer => self.installer(entry),
                Inside::More if depth > 0 => self.explore(entry, depth - 1),
                Inside::More => {}
            }
        }
    }

    fn game(&mut self, dir: &Path) {
        let main = programs::list(dir, "").into_iter().find(|p| p.best);
        let twin = main.as_ref().and_then(|main| {
            let file = name(&main.path).to_lowercase();
            self.twins
                .iter()
                .find(|(_, n, s)| *n == file && *s == main.size)
                .map(|(other, ..)| other.clone())
        });
        if let Some(main) = &main {
            let file = name(&main.path).to_lowercase();
            self.twins.push((dir.to_path_buf(), file, main.size));
        }
        if self.used.holds(dir) || !self.used.is_old(arrived_ms(dir), DAY) {
            return;
        }
        let mut item = self.found(dir, Kind::Leftover, "unused", How::Bin);
        if let Some(other) = twin.or_else(|| self.twin_in_use(main.as_ref())) {
            item.why = "twin";
            item.about = other.to_string_lossy().into_owned();
        }
        if item.size >= SMALLEST {
            self.add(item);
        }
    }

    /// The same program in a folder that is used.
    fn twin_in_use(&self, main: Option<&programs::Program>) -> Option<PathBuf> {
        let main = main?;
        let file = name(&main.path).to_lowercase();
        self.used
            .games
            .iter()
            .filter(|(_, p)| p.is_file() && name(p).to_lowercase() == file)
            .find(|(_, p)| std::fs::metadata(p).is_ok_and(|m| m.len() == main.size))
            .and_then(|(_, p)| Some(p.parent()?.to_path_buf()))
    }

    /// A folder with an installer and what it installs.
    fn installer(&self, dir: &Path) {
        if self.used.holds(dir) {
            return;
        }
        let mut item = self.found(dir, Kind::Download, "old", How::Bin);
        if let Some((title, _)) = self.used.game_named(&name(dir)) {
            (item.why, item.about) = ("installed", title.clone());
        } else if !self.used.is_old(arrived_ms(dir), OLD_DOWNLOAD) {
            return;
        }
        self.add(item);
    }

    /// Archives, installers and half downloads that lie in `dir`.
    fn packed(&self, dir: &Path, entries: &[PathBuf]) {
        let folders: Vec<(String, &PathBuf)> = entries
            .iter()
            .filter(|e| e.is_dir())
            .map(|e| (normalize(&name(e)), e))
            .collect();
        let mut sets: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        for file in entries.iter().filter(|e| e.is_file()) {
            let own = name(file);
            let lower = own.to_lowercase();
            let ending = lower.rsplit_once('.').map_or("", |(_, e)| e);
            if matches!(
                ending,
                "part" | "crdownload" | "aria2" | "!qb" | "opdownload" | "download"
            ) {
                if self.used.is_old(arrived_ms(file), OLD_PART) {
                    self.add(self.found(file, Kind::Download, "part", How::Bin));
                }
            } else if let Some(stem) = packed_stem(&own) {
                sets.entry(stem).or_default().push(file.clone());
            } else if matches!(ending, "exe" | "msi") && programs::role(&own) == Role::Setup {
                sets.entry(lower.clone()).or_default().push(file.clone());
            }
        }
        for (stem, parts) in sets {
            let mut item = self.found(&parts[0], Kind::Download, "old", How::Bin);
            for part in &parts[1..] {
                let (size, modified) = measure(part);
                item.size += size;
                item.modified_ms = item.modified_ms.max(modified);
            }
            item.parts.clone_from(&parts);
            if item.size < SMALLEST {
                continue;
            }
            let key = normalize(&stem);
            let unpacked = folders
                .iter()
                .find(|(n, f)| *n == key && measure(f).0 * 2 > item.size);
            if let Some((_, folder)) = unpacked {
                (item.why, item.about) = ("unpacked", folder.to_string_lossy().into_owned());
            } else if let Some((title, _)) = self.used.game_named(&stem) {
                (item.why, item.about) = ("installed", title.clone());
            } else if !is_shared(dir) || !self.used.is_old(arrived_ms(&parts[0]), OLD_DOWNLOAD) {
                // beside a game it may be the game's own
                continue;
            }
            self.add(item);
        }
    }
}

fn older(path: &Path, limit: u64) -> Vec<(PathBuf, u64)> {
    WalkDir::new(path)
        .same_file_system(true)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let data = e.metadata().ok()?;
            (modified_ms(&data) < limit).then(|| (e.path().to_path_buf(), data.len()))
        })
        .collect()
}

#[cfg(unix)]
fn same_drive(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let drive = |p: &Path| std::fs::metadata(p).map(|m| m.dev()).ok();
    drive(a) == drive(b)
}

#[cfg(not(unix))]
fn same_drive(_: &Path, _: &Path) -> bool {
    true
}

fn is_empty(dir: &Path) -> bool {
    WalkDir::new(dir).into_iter().all(|e| {
        // what can't be read isn't empty
        e.is_ok_and(|e| e.file_type().is_dir())
    })
}

/// Files that only a player makes. Better one folder too many is kept.
fn looks_like_saves(dir: &Path) -> bool {
    WalkDir::new(dir)
        .max_depth(8)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .any(|e| {
            let below = e
                .path()
                .strip_prefix(dir)
                .map(|p| p.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let (folders, file) = below.rsplit_once('/').unwrap_or(("", &below));
            file.ends_with(".sav")
                || file.ends_with(".sl2")
                || folders.split('/').any(|part| {
                    matches!(
                        part,
                        "saves" | "save" | "savegames" | "savedgames" | "saved games" | "savedata"
                    )
                })
        })
}

enum Inside {
    Game,
    Installer,
    More,
}

fn what_is(dir: &Path) -> Inside {
    if is_shared(dir) {
        return Inside::More;
    }
    let roles = |dir: &Path| -> Vec<Role> {
        children(dir)
            .iter()
            .filter(|p| p.is_file())
            .map(|p| name(p))
            .filter(|n| {
                let n = n.to_lowercase();
                n.ends_with(".exe") || n.ends_with(".x86_64") || n.ends_with(".msi")
            })
            .map(|n| programs::role(&n))
            .collect()
    };
    let here = roles(dir);
    let plays = |r: &Role| matches!(r, Role::Game | Role::Launcher);
    if here.iter().any(plays) {
        return Inside::Game;
    }
    if here.contains(&Role::Setup) {
        return Inside::Installer;
    }
    let deeper = ["bin", "binaries", "x64", "win64", "game", "bin64"];
    let game = children(dir)
        .iter()
        .filter(|c| c.is_dir() && deeper.contains(&name(c).to_lowercase().as_str()))
        .any(|c| roles(c).iter().any(plays));
    if game { Inside::Game } else { Inside::More }
}

fn flatpak(args: &[&str]) -> Command {
    let mut command = Command::new("flatpak");
    command
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// The runtimes no app needs, as (id, branch). Without a terminal Flatpak
/// takes its own question for a no.
fn flatpak_unused() -> Vec<(String, String)> {
    let Ok(done) = flatpak(&["uninstall", "--unused"]).output() else {
        return Vec::new();
    };
    unused_in(&String::from_utf8_lossy(&done.stdout))
}

fn unused_in(text: &str) -> Vec<(String, String)> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let number = words.next()?.strip_suffix('.')?;
            number.parse::<u32>().ok()?;
            let id = words.find(|w| w.contains('.'))?;
            Some((id.to_string(), words.next()?.to_string()))
        })
        .collect()
}

/// Looks everywhere, and ends with what was found in `shown`. `deep`: every
/// folder of every drive, not only where downloads and games usually are.
pub fn look(places: &Places, used: &Used, deep: bool, shown: &Mutex<Sweep>, halt: &AtomicBool) {
    let mut look = Look {
        used,
        shown,
        halt,
        twins: Vec::new(),
        seen: HashSet::new(),
    };
    let home = &places.home;
    let part = |part: f64| lock(shown).part = part;
    look.bins(places);
    look.caches(home);
    part(0.2);
    look.logs(home);
    part(0.35);
    look.flatpaks(home);
    look.steam_leftovers();
    part(0.5);
    let mut roots: Vec<(PathBuf, usize)> = vec![(real(&used.downloads), 3)];
    for root in places.drives.iter().chain([home]) {
        for usual in ["Downloads", "Desktop", "Games", "Game Hub", "SteamLibrary"] {
            roots.push((root.join(usual), 3));
        }
        roots.extend(xdg(root).into_iter().map(|p| (p, 3)));
    }
    if deep {
        roots.extend(places.drives.iter().chain([home]).map(|r| (r.clone(), 7)));
    }
    let count = roots.len() as f64;
    for (at, (root, depth)) in roots.into_iter().enumerate() {
        if root.is_dir() && !root.is_symlink() {
            look.explore(&root, depth);
        }
        part(0.5 + 0.5 * (at + 1) as f64 / count);
    }
    let mut now = lock(shown);
    // a folder and something in it: once is enough
    let paths: Vec<PathBuf> = now.items.iter().map(|i| i.path.clone()).collect();
    now.items
        .retain(|i| !paths.iter().any(|p| *p != i.path && i.path.starts_with(p)));
    now.items
        .sort_by_key(|i| (i.kind, std::cmp::Reverse(i.size)));
    now.stopped = halt.load(Ordering::Relaxed);
    now.at.clear();
    now.end(None);
}

/// Downloads and the desktop under the names the user's language gives them.
fn xdg(home: &Path) -> Vec<PathBuf> {
    let text = std::fs::read_to_string(home.join(".config/user-dirs.dirs")).unwrap_or_default();
    text.lines()
        .filter(|l| l.starts_with("XDG_DOWNLOAD_DIR") || l.starts_with("XDG_DESKTOP_DIR"))
        .filter_map(|l| l.split('"').nth(1))
        .filter_map(|p| p.strip_prefix("$HOME/"))
        .filter(|p| !p.is_empty())
        .map(|p| home.join(p))
        .collect()
}

// ---- cleaning

/// Lets go of what the user picked. Everything is looked at once more.
pub fn clean(
    places: &Places,
    used: &Used,
    items: &[Item],
    log: &Path,
    shown: &Mutex<Sweep>,
    halt: &AtomicBool,
) {
    for (at, item) in items.iter().enumerate() {
        if halt.load(Ordering::Relaxed) {
            lock(shown).stopped = true;
            break;
        }
        {
            let mut now = lock(shown);
            now.at = item.path.to_string_lossy().into_owned();
            now.part = at as f64 / items.len() as f64;
        }
        let done = let_go(places, used, item);
        note(log, item, &done);
        let mut now = lock(shown);
        match done {
            Ok(size) => {
                if item.bin {
                    now.binned += size;
                } else {
                    now.freed += size;
                }
                now.gone += 1;
                now.items.retain(|i| i.path != item.path);
            }
            Err(error) => now.failed.push((item.title.clone(), error)),
        }
    }
    let mut now = lock(shown);
    now.part = 1.0;
    now.end(None);
}

fn let_go(places: &Places, used: &Used, item: &Item) -> Result<u64> {
    if item.parts.iter().any(|p| used.has_save(p)) {
        return Err("has-save".into());
    }
    match item.how {
        How::Bin => {
            if item.parts.iter().any(|p| used.holds(p)) {
                return Err("it is in use".into());
            }
            for part in item.parts.iter().filter(|p| p.exists()) {
                // something was put there since the user looked
                if part.is_dir() && measure(part).1 > item.modified_ms {
                    return Err("changed".into());
                }
                files::into_bin(places, part, now_ms())?;
            }
            Ok(item.size)
        }
        How::Inside => {
            let mut error = None;
            for path in children_and_links(&item.path) {
                if let Err(e) = files::remove(&path) {
                    error = Some(e);
                }
            }
            let left = measure(&item.path).0;
            match error {
                Some(error) if left >= item.size => Err(error),
                _ => Ok(item.size.saturating_sub(left)),
            }
        }
        How::Before(limit) => Ok(older(&item.path, limit)
            .into_iter()
            .filter(|(path, _)| std::fs::remove_file(path).is_ok())
            .map(|(_, size)| size)
            .sum()),
        How::Empty => {
            // only what is empty: a file that came since keeps its folder
            for entry in WalkDir::new(&item.path)
                .contents_first(true)
                .into_iter()
                .flatten()
            {
                std::fs::remove_dir(entry.path()).map_err(|_| "changed".to_string())?;
            }
            Ok(0)
        }
        How::Flatpak => {
            let done = flatpak(&["uninstall", "--unused", "-y", "--noninteractive"])
                .stdout(Stdio::null())
                .status()
                .map_err(|e| e.to_string())?;
            if done.success() {
                Ok(item.size)
            } else {
                Err("flatpak".into())
            }
        }
    }
}

fn children_and_links(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect()
}

/// What went, when: one line each.
fn note(log: &Path, item: &Item, done: &Result<u64>) {
    let line = serde_json::json!({
        "at": chrono::Local::now().to_rfc3339(), "why": item.why, "paths": item.parts,
        "bin": item.bin, "size": done.as_ref().ok(), "error": done.as_ref().err(),
    });
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log);
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home {
        root: tempfile::TempDir,
        places: Places,
        used: Used,
    }

    impl Home {
        fn new() -> Home {
            let root = tempfile::tempdir().unwrap();
            let base = std::fs::canonicalize(root.path()).unwrap();
            let places = Places {
                home: base.join("home"),
                drives: vec![base.join("sd")],
            };
            Home {
                used: Used {
                    // everything written now is long ago
                    now_ms: now_ms() + 100 * DAY,
                    downloads: places.home.join("Games/Game Hub"),
                    ..Used::default()
                },
                places,
                root,
            }
        }

        fn write(&self, path: &str, mb: u64) -> PathBuf {
            let path = std::fs::canonicalize(self.root.path()).unwrap().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, vec![1; (mb * MB) as usize]).unwrap();
            path
        }

        fn look(&self, deep: bool) -> Mutex<Sweep> {
            let shown = Mutex::new(Sweep::begin(Step::Looking));
            look(
                &self.places,
                &self.used,
                deep,
                &shown,
                &AtomicBool::new(false),
            );
            shown
        }

        /// (path below the root, why, kept)
        fn list(&self, deep: bool) -> Vec<(String, &'static str, bool)> {
            let base = std::fs::canonicalize(self.root.path()).unwrap();
            let shown = self.look(deep).into_inner().unwrap();
            let mut out: Vec<_> = shown
                .items
                .iter()
                .filter(|i| i.why != "flatpak-unused")
                .map(|i| {
                    let below = i.path.strip_prefix(&base).unwrap();
                    (below.to_string_lossy().into_owned(), i.why, i.kept)
                })
                .collect();
            out.sort();
            out
        }
    }

    fn has(list: &[(String, &'static str, bool)], path: &str, why: &str) -> bool {
        list.iter()
            .any(|(p, w, kept)| p == path && *w == why && !kept)
    }

    #[test]
    fn only_games_that_nothing_starts_are_offered() {
        let mut home = Home::new();
        let played = home.write("home/Games/Hades/Hades.exe", 6);
        home.write("home/Games/Hades II/Hades2.exe", 6);
        home.write("home/Games/Heroic/Celeste/Celeste.exe", 6);
        home.write("home/Games/Old Copy/Hades.exe", 6);
        home.write("home/Games/Portable/game.exe", 6);
        home.write("home/Games/Portable/saves/slot1", 0);
        home.write("home/Games/Known/Known.exe", 6);
        home.write("sd/Stuff/deep/Stray/Stray.exe", 6);
        home.write("home/Emulation/roms/x/Doom.exe", 6);
        home.write("home/Documents/Thesis/tool.exe", 6);
        home.used.games = vec![("Hades".into(), played.clone())];
        home.used.saves = vec![home.places.home.join("Games/Known/profile")];
        home.used.mentions = format!(
            "\"install_path\": \"{}\"\n{}",
            plain(&home.places.home.join("Games/Heroic/Celeste")),
            plain(&home.places.home.join("Games/Hades")),
        );
        let list = home.list(false);
        assert!(has(&list, "home/Games/Hades II", "unused"), "{list:?}");
        assert!(has(&list, "home/Games/Old Copy", "twin"), "{list:?}");
        // shown, but not to be taken
        for save in ["home/Games/Portable", "home/Games/Known"] {
            assert!(
                list.iter().any(|(p, _, kept)| p == save && *kept),
                "{list:?}"
            );
        }
        assert_eq!(list.len(), 4, "{list:?}");
        let deep = home.list(true);
        assert!(has(&deep, "sd/Stuff/deep/Stray", "unused"), "{deep:?}");
        assert_eq!(deep.len(), 5, "{deep:?}");
    }

    #[test]
    fn what_a_game_came_in_goes_once_it_is_there() {
        let mut home = Home::new();
        let game = home.write("sd/Games/Sifu/Sifu.exe", 6);
        home.used.games = vec![("Sifu".into(), game)];
        home.write("home/Downloads/Stray.part1.rar", 6);
        home.write("home/Downloads/Stray.part2.rar", 6);
        home.write("home/Downloads/Stray/big.pak", 9);
        home.write("home/Downloads/Sifu-v1.2.zip", 6);
        home.write("home/Downloads/film.mkv.part", 6);
        home.write("home/Downloads/photo.jpg", 6);
        home.write("home/Downloads/Sifu Repack/setup.exe", 1);
        home.write("home/Downloads/Sifu Repack/fg-01.bin", 6);
        // a game's own archive
        home.write("sd/Games/Sifu/data.zip", 9);
        std::fs::create_dir_all(home.places.home.join("Games/Left/a/b")).unwrap();
        std::fs::create_dir_all(home.places.home.join("Games/Game Hub")).unwrap();
        let list = home.list(true);
        assert!(has(&list, "home/Downloads/Stray.part1.rar", "unpacked"));
        assert!(has(&list, "home/Downloads/Sifu-v1.2.zip", "installed"));
        assert!(has(&list, "home/Downloads/Sifu Repack", "installed"));
        assert!(has(&list, "home/Downloads/film.mkv.part", "part"));
        assert!(has(&list, "home/Games/Left", "empty"));
        assert_eq!(list.len(), 5, "{list:?}");
        // fresh things are left alone
        home.used.now_ms = now_ms();
        let now = home.list(true);
        assert!(
            !now.iter()
                .any(|(_, why, _)| ["part", "empty", "old"].contains(why))
        );
    }

    #[test]
    fn cleaning_looks_again_and_a_folder_can_come_back() {
        let mut home = Home::new();
        home.write("home/Games/Gone/Gone.exe", 6);
        home.write("home/Games/Back/Back.exe", 6);
        let cache = home.write("home/.cache/thing/blob", 6);
        home.write("home/.cache/rclone/unsent", 6);
        let shown = home.look(false);
        let all: Vec<PathBuf> = lock(&shown).items.iter().map(|i| i.path.clone()).collect();
        let items = lock(&shown).take(&all);
        assert_eq!(items.len(), 3, "{items:?}");
        assert!(items.iter().all(|i| i.safe == (i.why == "cache")));
        // meanwhile the user added one of them to Steam
        let back = home.places.home.join("Games/Back");
        home.used.games = vec![("Back".into(), back.join("Back.exe"))];
        let log = home.places.home.join("log");
        clean(
            &home.places,
            &home.used,
            &items,
            &log,
            &shown,
            &AtomicBool::new(false),
        );
        let now = shown.into_inner().unwrap();
        assert!(back.is_dir() && !home.places.home.join("Games/Gone").exists());
        assert!(!cache.exists() && cache.parent().unwrap().is_dir());
        assert_eq!((now.gone, now.failed.len()), (2, 1));
        assert!(now.freed >= 6 * MB && now.binned >= 6 * MB);
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 3);
        let bin = files::bin(&home.places);
        files::restore(&home.places, Path::new(bin[0]["id"].as_str().unwrap())).unwrap();
        assert!(home.places.home.join("Games/Gone/Gone.exe").is_file());
    }

    #[test]
    fn names_of_archives_and_flatpaks_answer() {
        for (file, stem) in [
            ("Game.part01.rar", Some("game")),
            ("Game.7z.001", Some("game")),
            ("game.r12", Some("game")),
            ("a.tar.gz", Some("a")),
            ("notes.txt", None),
            ("save.001", None),
        ] {
            assert_eq!(packed_stem(file).as_deref(), stem, "{file}");
        }
        let text = "\nThese runtimes are pinned\n\n 1.\t \torg.kde.Platform\t6.5\tr\n 2.  org.gnome.Platform.Locale  44  r\n\nProceed? n\n";
        assert_eq!(
            unused_in(text),
            [
                ("org.kde.Platform".to_string(), "6.5".to_string()),
                ("org.gnome.Platform.Locale".to_string(), "44".to_string())
            ]
        );
        assert!(unused_in("Nothing unused to uninstall\n").is_empty());
    }
}
