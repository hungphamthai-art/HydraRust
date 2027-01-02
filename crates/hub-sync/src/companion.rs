//! What Game Hub says while the user plays: which game was started, whether
//! its save is known and safe, that it is being looked for, that the game has
//! saved, and in the end that the save was sent.
//!
//! Only the game that runs is looked at. Every other one was looked at
//! before, and is again when it runs, is new here, or another device sent
//! something of it.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant, UNIX_EPOCH};

use hub_discovery::classify::{FileKind, Tags, classify};
use hub_discovery::manifest::normalize;
use hub_discovery::process::Process;
use serde::Serialize;
use walkdir::WalkDir;

use crate::engine::{GameStatus, Outcome, Status, now_ms};
use crate::finder::{self, Finder};
use crate::guard;
use crate::model::{Result, alike, kind_of, read_json, write_json};
use crate::play::{Event, Games};
use crate::session::{Session, cached};
use crate::trace;

/// Looks without the game before it counts as closed.
const GONE_LOOKS: u32 = 2;
const WRITTEN_EVERY: Duration = Duration::from_secs(10);
/// Every game again this often, for what nothing else notices.
const FULL_EVERY_MS: u64 = 24 * 60 * 60 * 1000;
const MAX_FILES: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Step {
    /// The game runs and its save is known.
    Ready,
    /// It was added to Steam again and has no save yet: the old one is put
    /// in when it closes.
    Fresh,
    /// It runs and has no known save: it is being looked for.
    Searching,
    /// Found just now.
    Found,
    /// The save is there, and the user has something to decide about it.
    NeedsYou,
    /// The game has saved.
    Written,
    /// It was closed without a save being found.
    Missing,
    /// It was closed; its save is synced next.
    Closed,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    /// One time the game ran: what follows it is about this time only.
    pub session: String,
    pub game: Option<String>,
    pub step: Step,
    pub title: String,
    pub steam: Option<u64>,
    pub shortcut: Option<u32>,
    /// When the save was last written.
    pub modified_ms: u64,
    pub files: usize,
    /// The newest save is in the cloud.
    pub synced: bool,
    pub place: String,
}

struct Playing {
    session: String,
    event: Event,
    /// The sync's id; `None`: a game no list has.
    game: Option<String>,
    save: Option<GameStatus>,
    finder: Option<Finder>,
    found: bool,
    modified_ms: u64,
    looked: Instant,
    /// When its known places were searched again, and what had been written
    /// by then.
    searched: Instant,
    written: usize,
    gone: u32,
    /// The newest file when it was last sent, and when that was.
    sent_ms: u64,
    sent: Option<Instant>,
    /// Its save is known, and nobody has seen this copy of the game write
    /// there yet: the finder looks whether it saves somewhere else.
    doubted: bool,
}

/// When each game was last seen writing where its save is known to be.
const PROOF: &str = "written.json";

fn proofs(session: &Session) -> std::collections::BTreeMap<String, u64> {
    read_json(&session.folder.join(PROOF))
        .ok()
        .flatten()
        .unwrap_or_default()
}

fn prove(session: &Session, game: &str) {
    let mut all = proofs(session);
    all.insert(game.into(), now_ms());
    let _ = write_json(&session.folder.join(PROOF), &all);
}

/// When the program of the game that runs was put on this device.
fn installed_ms(event: &Event, processes: &[Process]) -> u64 {
    processes
        .iter()
        .filter_map(|p| p.executable.as_deref())
        .filter(|e| {
            e.file_name()
                .is_some_and(|n| n.to_string_lossy() == event.detail)
        })
        .filter_map(|e| e.metadata().ok()?.created().ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .max()
        .unwrap_or(0)
}

/// The save's files below `folder`, by name.
fn names_in(folder: &std::path::Path) -> Vec<String> {
    WalkDir::new(folder)
        .max_depth(8)
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let below = e.path().strip_prefix(folder).ok()?.to_string_lossy();
            classify(&below, Tags::default())
                .is_progress()
                .then(|| below.replace('\\', "/"))
        })
        .take(MAX_FILES)
        .collect()
}

/// A game that saves all the time is sent this often while it runs.
const SEND_EVERY: Duration = Duration::from_secs(30);
/// It is done writing.
const STILL_MS: u64 = 6_000;
const SEARCH_EVERY: Duration = Duration::from_secs(25);

fn has_files(status: &GameStatus) -> bool {
    status.local_files > 0
}

/// Follows the games that run.
#[derive(Default)]
pub struct Companion {
    playing: Vec<Playing>,
    /// What could be played at the last look.
    names: Option<HashSet<String>>,
}

/// What there is to do now that a game was closed.
pub struct Closed {
    pub session: String,
    pub game: Option<String>,
    pub title: String,
    pub steam: Option<u64>,
    pub shortcut: Option<u32>,
    /// Where its save is known to be: written last while the game closes.
    pub places: Vec<PathBuf>,
}

/// How one time a game ran ended for its save.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum End {
    /// Sent just now, and the cloud's newest is what is here.
    Synced,
    /// It was the cloud's newest already.
    Unchanged,
    Conflict,
    Offline,
    Failed,
    /// No save of it is known here.
    NoSave,
    /// Steam Cloud, or the user, sees to it.
    NotOurs,
}

/// Said once for every [`Step::Closed`], of that game and no other.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finished {
    pub session: String,
    pub job: String,
    pub game: Option<String>,
    pub title: String,
    pub steam: Option<u64>,
    pub shortcut: Option<u32>,
    pub status: End,
    /// The version in the cloud that is what is here now.
    pub revision: Option<String>,
    pub verified_remote: bool,
    pub message: Option<String>,
}

impl Finished {
    /// Read from what the sync says of this very game. `sent`: a version was
    /// made of it while it ran or now.
    pub fn of(closed: &Closed, job: &str, result: &Result<Outcome>) -> Finished {
        let mut out = Finished {
            session: closed.session.clone(),
            job: job.into(),
            game: closed.game.clone(),
            title: closed.title.clone(),
            steam: closed.steam,
            shortcut: closed.shortcut,
            status: End::NoSave,
            revision: None,
            verified_remote: false,
            message: None,
        };
        let Some(game) = &closed.game else {
            return out;
        };
        let outcome = match result {
            Ok(outcome) => outcome,
            Err(error) => {
                out.status = End::Failed;
                out.message = Some(error.clone());
                return out;
            }
        };
        let mine = outcome.games.iter().filter(|g| g.game == *game);
        let Some(save) = mine.max_by_key(|g| (has_files(g), g.local_modified_ms)) else {
            return out;
        };
        out.message.clone_from(&save.message);
        out.revision = save
            .versions
            .iter()
            .find(|v| v.newest)
            .map(|v| v.id.clone());
        out.status = if save.message.as_deref() == Some("steam-cloud") {
            End::NotOurs
        } else {
            match save.status {
                Status::Ignored => End::NotOurs,
                Status::Conflict | Status::NeedsConfirmation => End::Conflict,
                _ if outcome.offline.is_some() => {
                    out.message.clone_from(&outcome.offline);
                    End::Offline
                }
                Status::Synced if outcome.uploaded.contains(&save.title) => End::Synced,
                Status::Synced => End::Unchanged,
                _ if !has_files(save) => End::NoSave,
                _ => End::Failed,
            }
        };
        out.verified_remote = matches!(out.status, End::Synced | End::Unchanged);
        out
    }
}

/// The game writes its last files while it closes: until two looks a second
/// apart see the same, or `most` is over. Whether they did.
pub fn settle(places: &[PathBuf], every: Duration, most: Duration) -> bool {
    let look = || {
        let mut files: Vec<(PathBuf, u64, Option<std::time::SystemTime>)> = places
            .iter()
            .flat_map(|p| {
                WalkDir::new(p)
                    .max_depth(8)
                    .into_iter()
                    .flatten()
                    .take(MAX_FILES)
            })
            .filter(|e| e.file_type().is_file())
            .filter_map(|e| {
                let meta = e.metadata().ok()?;
                Some((e.into_path(), meta.len(), meta.modified().ok()))
            })
            .collect();
        files.sort();
        files
    };
    let begun = Instant::now();
    let mut before = look();
    loop {
        std::thread::sleep(every);
        let now = look();
        if now == before {
            return true;
        }
        if begun.elapsed() >= most {
            return false;
        }
        before = now;
    }
}

fn of<'a>(outcome: &'a Outcome, event: &Event) -> Option<&'a GameStatus> {
    outcome
        .games
        .iter()
        .filter(|g| {
            event.steam.is_some() && g.steam_id == event.steam
                || normalize(&g.title) == normalize(&event.title)
        })
        .max_by_key(|g| g.local_modified_ms)
}

/// When the newest file in a game's places was written.
fn newest(places: &[PathBuf]) -> u64 {
    places
        .iter()
        .flat_map(|place| {
            WalkDir::new(place)
                .max_depth(8)
                .into_iter()
                .flatten()
                .take(MAX_FILES)
                .filter(|e| e.file_type().is_file())
                .filter(|e| {
                    let below = e.path().strip_prefix(place).unwrap_or(e.path());
                    {
                        let kind = classify(&below.to_string_lossy(), Tags::default());
                        !kind.is_disposable() && kind != FileKind::Program
                    }
                })
                .collect::<Vec<_>>()
        })
        .filter_map(|e| e.metadata().ok()?.modified().ok())
        .filter_map(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .max()
        .unwrap_or(0)
}

fn note(step: Step, playing: &Playing) -> Note {
    let save = playing.save.as_ref();
    Note {
        session: playing.session.clone(),
        game: playing.game.clone(),
        step,
        title: playing.event.title.clone(),
        steam: playing.event.steam,
        shortcut: playing.event.shortcut,
        modified_ms: playing
            .modified_ms
            .max(save.map_or(0, |s| s.local_modified_ms)),
        files: save.map_or(0, |s| s.local_files),
        synced: save.is_some_and(|s| s.status == Status::Synced),
        place: save
            .and_then(|s| s.places.first())
            .map_or_else(String::new, |p| p.display().to_string()),
    }
}

impl Companion {
    /// Sends what the games that run have saved since the last time. What
    /// was sent, and what went wrong; a failure is tried again.
    pub fn send(&mut self, session: &mut Session) -> Vec<Result<String>> {
        let mut out = Vec::new();
        for playing in &mut self.playing {
            let (Some(save), Some(game)) = (&playing.save, &playing.game) else {
                continue;
            };
            if playing.gone > 0
                || !matches!(
                    save.status,
                    Status::Synced | Status::LocalNewer | Status::Busy
                )
                || playing.sent.is_some_and(|t| t.elapsed() < SEND_EVERY)
            {
                continue;
            }
            let last = newest(&save.places);
            if playing.sent_ms == 0 {
                // before it ran: sent then, or by the sync that comes after it
                playing.sent_ms = last.max(1);
            }
            if last <= playing.sent_ms || last + STILL_MS > now_ms() {
                continue;
            }
            playing.sent = Some(Instant::now());
            match session.send_playing(game, playing.event.started_ms) {
                Ok(new) => {
                    playing.sent_ms = last;
                    if new {
                        out.push(Ok(playing.event.title.clone()));
                    }
                }
                Err(error) => out.push(Err(error)),
            }
        }
        out
    }

    /// One of them may have closed just now: worth a look soon.
    pub fn is_closing(&self) -> bool {
        self.playing.iter().any(|p| p.gone > 0)
    }

    pub fn is_playing(&self) -> bool {
        !self.playing.is_empty()
    }

    /// One look at what runs. `tell` hears what the user should know. The
    /// games that were closed are returned: their saves are to be synced.
    pub fn look(
        &mut self,
        session: &mut Session,
        processes: &[Process],
        games: &Games,
        tell: &dyn Fn(&Note),
    ) -> Vec<Closed> {
        let mut now = games.running(processes);
        for playing in &mut self.playing {
            let at = now.iter().position(|e| {
                e.steam.is_some() && e.steam == playing.event.steam
                    || normalize(&e.title) == normalize(&playing.event.title)
            });
            match at {
                Some(at) => {
                    now.remove(at);
                    playing.gone = 0;
                }
                None => playing.gone += 1,
            }
        }
        for event in now {
            let opened = self.open(session, event, processes, tell);
            self.playing.push(opened);
        }
        for playing in &mut self.playing {
            playing.follow(session, processes, tell);
        }
        let mut closed = Vec::new();
        self.playing.retain_mut(|playing| {
            if playing.gone < GONE_LOOKS {
                return true;
            }
            playing.close(session, tell);
            tell(&note(Step::Closed, playing));
            closed.push(Closed {
                session: std::mem::take(&mut playing.session),
                game: playing.game.take(),
                title: std::mem::take(&mut playing.event.title),
                steam: playing.event.steam,
                shortcut: playing.event.shortcut,
                places: playing.save.take().map(|s| s.places).unwrap_or_default(),
            });
            false
        });
        closed
    }

    fn open(
        &self,
        session: &mut Session,
        event: Event,
        processes: &[Process],
        tell: &dyn Fn(&Note),
    ) -> Playing {
        let mut playing = Playing {
            session: uuid::Uuid::new_v4().simple().to_string(),
            save: None,
            finder: None,
            found: false,
            game: None,
            modified_ms: 0,
            looked: Instant::now(),
            searched: Instant::now(),
            written: 0,
            gone: 0,
            sent_ms: 0,
            sent: None,
            doubted: false,
            event,
        };
        let before = cached(&session.folder).checked().outcome;
        playing.save = of(&before, &playing.event).cloned();
        playing.game = playing.save.as_ref().map(|s| s.game.clone()).or_else(|| {
            let steam = playing.event.steam.map(|s| s.to_string());
            session
                .game_id("steam", &steam.unwrap_or_default(), &playing.event.title)
                .ok()
        });
        if let Some(game) = &playing.game {
            guard::expect(&session.folder, game);
        }
        if playing.is_fresh() {
            tell(&note(Step::Fresh, &playing));
            return playing;
        }
        if !playing.save.as_ref().is_some_and(has_files) {
            // the cloud has one, and this device none
            let waits = playing
                .save
                .as_ref()
                .is_some_and(|s| s.local_files == 0 && !s.versions.is_empty());
            let step = if waits { Step::Fresh } else { Step::Searching };
            tell(&note(step, &playing));
            // this game alone, everywhere it can have written
            playing.found = playing.search(session);
        }
        match &playing.save {
            Some(save) if has_files(save) => {
                playing.modified_ms = newest(&save.places);
                let step = match save.status {
                    Status::Conflict | Status::NeedsConfirmation | Status::Blocked => {
                        Step::NeedsYou
                    }
                    Status::CloudNewer | Status::LocalMissing => Step::NeedsYou,
                    _ if playing.found => Step::Found,
                    _ => Step::Ready,
                };
                tell(&note(step, &playing));
                // another copy of the game may save elsewhere
                let proof = playing
                    .game
                    .as_ref()
                    .and_then(|g| proofs(session).get(g).copied())
                    .unwrap_or(0);
                playing.doubted = proof <= installed_ms(&playing.event, processes);
                if playing.doubted
                    && !finder::is_busy(&session.folder)
                    && let Ok(machine) = session.machine()
                {
                    playing.finder = Some(Finder::of_shortcut(
                        machine,
                        &playing.event.title,
                        playing.event.steam,
                        playing.event.shortcut,
                    ));
                }
            }
            _ => {
                // the save it reads now, or the one it writes later
                if !finder::is_busy(&session.folder)
                    && playing.game.is_some()
                    && let Ok(machine) = session.machine()
                {
                    playing.finder = Some(Finder::of_shortcut(
                        machine,
                        &playing.event.title,
                        playing.event.steam,
                        playing.event.shortcut,
                    ));
                }
            }
        }
        if let Some(finder) = &mut playing.finder {
            finder.note(processes, false);
        }
        playing
    }
}

impl Playing {
    /// Its save is known, but not in the prefix it runs in.
    fn is_fresh(&self) -> bool {
        let (Some(save), Some(shortcut)) = (&self.save, self.event.shortcut) else {
            return false;
        };
        if save.local_files == 0 {
            return !save.versions.is_empty() && save.system == "windows";
        }
        let own = format!("/compatdata/{shortcut}/");
        let text = |p: &PathBuf| p.to_string_lossy().to_string();
        save.places.iter().any(|p| text(p).contains("/compatdata/"))
            && !save.places.iter().any(|p| text(p).contains(&own))
            && !save
                .copies
                .iter()
                .any(|c| format!("{}/", c.prefix.display()).contains(&own))
    }

    /// Looks in the places known for this game. True when its save is there.
    fn search(&mut self, session: &mut Session) -> bool {
        let Some(game) = self.game.clone() else {
            return false;
        };
        let Ok(outcome) = session.sync(Some(&game), false) else {
            return false;
        };
        let here = outcome
            .games
            .iter()
            .filter(|g| g.game == game)
            .max_by_key(|g| (has_files(g), g.local_modified_ms));
        if let Some(save) = here.or_else(|| of(&outcome, &self.event)) {
            self.save = Some(save.clone());
        }
        self.save.as_ref().is_some_and(has_files)
    }

    fn follow(&mut self, session: &mut Session, processes: &[Process], tell: &dyn Fn(&Note)) {
        if let Some(finder) = &mut self.finder {
            finder.note(processes, false);
        }
        if self.looked.elapsed() < WRITTEN_EVERY {
            return;
        }
        self.looked = Instant::now();
        if let Some(save) = self.save.as_ref().filter(|s| has_files(s)) {
            let now = newest(&save.places);
            if now > self.modified_ms && self.modified_ms > 0 {
                let first = self.modified_ms < self.event.started_ms;
                if first && let Some(game) = &self.game {
                    prove(session, game);
                    self.doubted = false;
                    self.finder = None;
                }
                self.modified_ms = now;
                // every autosave would be a message a minute
                if first {
                    tell(&note(Step::Written, self));
                }
            }
            return;
        }
        // the first save makes the folder that is known for this game
        let written = self.finder.as_ref().map_or(0, Finder::writes);
        if !self.found && written > self.written && self.searched.elapsed() > SEARCH_EVERY {
            self.searched = Instant::now();
            self.written = written;
            if self.search(session) {
                self.found = true;
                self.finder = None;
                self.modified_ms = self.save.as_ref().map_or(0, |s| s.local_modified_ms);
                tell(&note(Step::Found, self));
                return;
            }
        }
        if !self.found
            && let Some(finder) = &mut self.finder
            && finder.has_read()
            && let Some(place) = finder.look().into_iter().find(|p| p.likely)
        {
            self.found = true;
            let mut found = note(Step::Found, self);
            found.place = place.path.display().to_string();
            found.files = place.files.len();
            found.modified_ms = newest(&[place.path]);
            tell(&found);
        }
    }

    /// Where it saved, when that isn't where its save is known to be: a
    /// folder with files called as the save's are. Only for a save that is
    /// safe in the cloud.
    /// Whether its files also begin as the save's do.
    fn elsewhere(&self, places: &[finder::Found]) -> Option<(PathBuf, bool)> {
        let save = self
            .save
            .as_ref()
            .filter(|s| matches!(s.status, Status::Synced | Status::Busy))?;
        let known: Vec<String> = save.places.iter().flat_map(|p| names_in(p)).collect();
        let known: Vec<&str> = known.iter().map(String::as_str).collect();
        places
            .iter()
            .filter(|p| p.path.is_dir())
            // another account's folder in the same place is seen to by the sync
            .filter(|p| {
                !save
                    .places
                    .iter()
                    .any(|k| p.path.starts_with(k) || k.starts_with(&p.path))
            })
            .filter_map(|p| {
                let names = names_in(&p.path);
                let names: Vec<&str> = names.iter().map(String::as_str).collect();
                let (new, old) = alike(&names, &known)?;
                let mut pairs = Vec::new();
                for name in &names {
                    let Some(below) = name.strip_prefix(&new) else {
                        continue;
                    };
                    let before = format!("{old}{below}");
                    let exact = known.iter().find(|k| **k == before);
                    // another slot is the same kind of file
                    let like = || known.iter().find(|k| kind_of(k) == kind_of(&before));
                    pairs.extend(exact.or_else(like).and_then(|k| {
                        let file = save
                            .places
                            .iter()
                            .map(|p| p.join(k))
                            .find(|k| k.is_file())?;
                        Some((file, p.path.join(name)))
                    }));
                }
                Some((p.path.clone(), trace::fits(&pairs)))
            })
            .max_by_key(|(_, sure)| *sure)
    }

    /// The last writes come while a game closes.
    fn close(&mut self, session: &mut Session, tell: &dyn Fn(&Note)) {
        let (Some(finder), Some(game)) = (&mut self.finder, self.game.clone()) else {
            return;
        };
        let places = finder.look();
        if self.doubted {
            let known = self.save.as_ref().map_or(&[][..], |s| &s.places);
            // it was written where it always is, whatever else was
            let written = places
                .iter()
                .any(|p| known.iter().any(|k| p.path.starts_with(k)));
            if written || newest(known) >= self.event.started_ms {
                return prove(session, &game);
            }
            let Some((there, sure)) = self.elsewhere(&places) else {
                return;
            };
            if !sure || trace::was_unsure(&session.folder, &game, &there) {
                // called as its save, and something else inside
                let mut entry = trace::entry(&game, &self.event.title, trace::What::Unsure);
                entry.to = there.display().to_string();
                trace::note(&session.folder, entry);
                return tell(&note(Step::NeedsYou, self));
            }
            let known = self.save.as_ref().map_or(&[][..], |s| &s.places);
            if session
                .with_engine(|engine| engine.move_place(&game, known, &there))
                .is_ok()
            {
                prove(session, &game);
            }
            return;
        }
        let sure = places.iter().any(|p| p.sure);
        if self.search(session) {
            if !self.found {
                tell(&note(Step::Found, self));
            }
            return;
        }
        match finder::keep(session, &game, &places) {
            Ok(true) if sure && self.found => {}
            Ok(true) if sure => tell(&note(Step::Found, self)),
            Ok(true) => tell(&note(Step::NeedsYou, self)),
            _ => tell(&note(Step::Missing, self)),
        }
    }
}

/// A game played on another device arrives here again and again: said once in
/// a while.
#[derive(Default)]
pub struct Arrivals(std::collections::HashMap<String, Instant>);

impl Arrivals {
    pub fn new_ones(&mut self, titles: &[String]) -> Vec<String> {
        let now = Instant::now();
        let mut out = Vec::new();
        for title in titles {
            let before = self.0.insert(title.clone(), now);
            if before.is_none_or(|t| t.elapsed() > Duration::from_secs(10 * 60)) {
                out.push(title.clone());
            }
        }
        out
    }
}

/// What there is to sync while nobody plays.
#[derive(Debug, Default)]
pub struct Due {
    pub all: bool,
    pub games: Vec<String>,
}

impl Companion {
    /// Games that are new on this device since the last look, and whether it
    /// is time to look at all of them.
    pub fn due(&mut self, session: &mut Session, games: &Games) -> Due {
        let now: HashSet<String> = games.names().into_iter().collect();
        let before = self.names.replace(now.clone());
        let last = cached(&session.folder).full_ms;
        if last + FULL_EVERY_MS < now_ms() {
            return Due {
                all: true,
                games: Vec::new(),
            };
        }
        let Some(before) = before else {
            return Due::default();
        };
        Due {
            all: false,
            games: now
                .difference(&before)
                .filter_map(|title| session.game_id("", "", title).ok())
                .collect(),
        }
    }
}

/// Syncs some games, one after the other, as one outcome.
pub fn sync_games(session: &mut Session, games: &[String]) -> Result<Outcome> {
    let mut out = Outcome::default();
    for game in games {
        let one = session.sync(Some(game), true)?;
        out.uploaded.extend(one.uploaded);
        out.restored.extend(one.restored);
        out.offline = one.offline.or(out.offline);
        out.games.extend(one.games);
        out.without_saves.extend(one.without_saves);
    }
    Ok(out)
}
