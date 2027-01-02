//! Game Hub's save sync inside the app: one [`Session`] on worker threads,
//! and what the Save games page shows of it.
//!
//! It syncs when the app starts, after a library game closes, before one
//! starts, and every ten minutes in between.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use hub_discovery::machine::{LibraryGame, Machine};
use hub_discovery::process;
use hub_sync::companion::{Companion, Note, Step, sync_games};
use hub_sync::engine::{Live, Outcome, Phase, Status};
use hub_sync::finder::{self, Finding, Step as FindStep};
use hub_sync::guard;
use hub_sync::model::{read_json, write_json};
use hub_sync::near::Near;
use hub_sync::patches;
use hub_sync::play::{self, Games};
use hub_sync::report::{self, Scan};
use hub_sync::session::{Session, cached, default_folder};
use hub_sync::store::Store;
use hub_sync::trace;
pub use hub_sync::trace::What;
use hub_sync::{epic, outside, packs, support, trophies};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

use crate::app::{tr, tr_with};
use crate::components::toast;
use crate::ui_thread;

const CONSOLES_EVERY: Duration = Duration::from_secs(3);
const SYNC_EVERY: Duration = Duration::from_secs(10 * 60);
/// The game's own last writes come first.
/// A game that seems to be closed is looked at again this soon.
const SOON: Duration = Duration::from_millis(1_200);
/// What came from the other device at home is put in place this soon.
const NEAR_LOOK: Duration = Duration::from_secs(1);
const AFTER_GAME: Duration = Duration::from_secs(3);
/// What the other devices sent is looked for this often: it should be here
/// before the user is.
const NEWS_EVERY: Duration = Duration::from_secs(60);
const GAMES_AGE: Duration = Duration::from_secs(60);
/// The Decky plugin may be syncing on this device.
const BUSY_RETRIES: usize = 20;
/// How long a game's start waits for a sync that is under way.
const LAUNCH_PATIENCE: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Scanning,
    Syncing,
}

#[derive(Clone, Default)]
pub struct View {
    pub connected: bool,
    pub auto: bool,
    pub signing_in: bool,
    pub work: Option<Work>,
    /// How the running sync goes on.
    pub live: Option<Live>,
    pub outcome: Option<Arc<Outcome>>,
    /// The game being followed to find its save, or the last one.
    pub finding: Option<Finding>,
    pub learning: Option<Learning>,
    pub error: Option<String>,
}

#[derive(Clone)]
pub struct Learning {
    pub game: String,
    pub system: String,
    pub version: String,
    pub since: u64,
    pub busy: bool,
    pub message: String,
    pub preview: Option<hub_sync::engine::learn::Preview>,
}

struct Shared {
    db: Arc<Db>,
    folder: PathBuf,
    /// Held for a whole sync: one at a time.
    session: Mutex<Session>,
    view: Mutex<View>,
    /// The conflicts already told, so that each is said once.
    told: Mutex<Vec<String>>,
    near: Mutex<Option<Arc<Near>>>,
}

static SHARED: OnceLock<Shared> = OnceLock::new();

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn view() -> View {
    SHARED
        .get()
        .map(|s| lock(&s.view).clone())
        .unwrap_or_default()
}

fn change(shared: &Shared, edit: impl FnOnce(&mut View)) {
    edit(&mut lock(&shared.view));
    ui_thread::invoke(crate::pages::saves::changed);
}

/// The library as the sync knows it: what each game's executable and prefix
/// are says where its saves can be.
fn library(db: &Db) -> Vec<LibraryGame> {
    let prefs: Option<Value> = db.get(keys::USER_PREFERENCES);
    let games = db.entries::<Value>(keys::GAMES).unwrap_or_default();
    games
        .iter()
        .filter_map(|(_, game)| {
            let text = |key: &str| {
                game.get(key)
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            };
            if game.get("isDeleted").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            let object_id = text("objectId")?;
            let executable = text("executablePath");
            let prefix = executable
                .as_deref()
                .filter(|e| cfg!(target_os = "linux") && hydra_launch::is_windows_executable(e))
                .and_then(|_| {
                    hydra_launch::compatibility_context(
                        game.as_object(),
                        prefs.as_ref().and_then(Value::as_object),
                        &object_id,
                    )
                    .wine_prefix
                });
            Some(LibraryGame {
                shop: text("shop")?,
                title: text("title")?,
                object_id,
                executable: executable.map(PathBuf::from),
                prefix,
            })
        })
        .collect()
}

pub fn start(db: Arc<Db>) {
    let session = default_folder().and_then(|folder| Ok((folder.clone(), Session::new(folder)?)));
    let (folder, session) = match session {
        Ok(session) => session,
        Err(error) => return log::error!("[Save sync] {error}"),
    };
    let auto = read_json::<Value>(&folder.join("settings.json"))
        .ok()
        .flatten()
        .and_then(|s| s.get("auto")?.as_bool())
        .unwrap_or(true);
    // what the last looks found: the page has something at once
    let known = cached(&folder).checked();
    let first = View {
        connected: session.is_connected(),
        auto,
        outcome: (known.full_ms > 0).then(|| Arc::new(known.outcome)),
        ..View::default()
    };
    let shared = Shared {
        db,
        folder,
        session: Mutex::new(session),
        view: Mutex::new(first),
        told: Mutex::default(),
        near: Mutex::default(),
    };
    if SHARED.set(shared).is_err() {
        return;
    }
    if let Some(shared) = SHARED.get() {
        lock(&shared.session).hours_later = true;
        lock(&shared.session).on_live = Some(Arc::new(|live| {
            let live = live.clone();
            change(shared, |v| {
                if !live.outcome.games.is_empty() {
                    v.outcome = Some(Arc::new(live.outcome.clone()));
                }
                v.live = (live.phase != Phase::Done).then_some(live);
            });
        }));
    }
    let counting = std::thread::Builder::new()
        .name("play-time".into())
        .spawn(count_play_time);
    if let Err(error) = counting {
        log::error!("[Play time] start: {error}");
    }
    let started = std::thread::Builder::new()
        .name("save-sync".into())
        .spawn(|| {
            // the app's own start comes first
            std::thread::sleep(Duration::from_secs(5));
            keep_watch();
        });
    if let Err(error) = started {
        log::error!("[Save sync] start: {error}");
    }
}

/// Counts how long games are played, whoever started them.
fn count_play_time() {
    let Some(shared) = SHARED.get() else {
        return;
    };
    let list = library(&shared.db);
    if let Err(error) = write_json(&shared.folder.join("library.json"), &list)
        .and_then(|()| play::note_earlier(&shared.folder, &earlier(&shared.db, list)))
    {
        log::warn!("[Play time] {error}");
    }
    ui_thread::invoke(crate::pages::timeline::changed);
    // which games' achievements are read, before one opens; and what Steam
    // knows of its own
    let state = shared.folder.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let machine = Machine::current();
        if let Err(error) = packs::fetch(&state) {
            log::warn!("[Achievements] packs: {error}");
        }
        let _ = trophies::learn_all(&state, machine.as_ref());
        if let Err(error) = trophies::scan(&state, machine.as_ref()) {
            log::warn!("[Achievements] {error}");
        }
        support::all(&state, machine.as_ref());
        ui_thread::invoke(crate::pages::timeline::changed);
        if let Some(home) = machine.and_then(|m| m.home) {
            follow_consoles(&state, &home);
        }
    });
    play::Tracker::new(&shared.folder).follow(
        Machine::current,
        || {
            ui_thread::invoke(crate::pages::timeline::changed);
            std::thread::spawn(sync_history);
        },
        |news| {
            ui_thread::invoke(move |cx| {
                crate::pages::timeline::changed(cx);
                // what the game's files say Hydra shows itself, with its picture
                if news.earlier || !news.from_save {
                    return;
                }
                super::achievements::play_sound();
                let names: Vec<&str> = news.trophies.iter().map(|t| t.title.as_str()).collect();
                super::notify::over_games_of(
                    names.join(", "),
                    crate::app::tr_with_string(
                        "hub_timeline.reached",
                        &[("game", news.game.clone().into())],
                    ),
                    false,
                    Some(news.steam).filter(|id| *id > 0),
                );
            });
        },
        |one| {
            log::info!("[Achievements] {}: {:?}", one.title, one.step);
        },
    );
}

/// Trophies of emulators, when their files change.
fn follow_consoles(folder: &std::path::Path, home: &std::path::Path) {
    let changed = || outside::changed(home).max(epic::changed(home));
    let mut seen = changed();
    loop {
        std::thread::sleep(CONSOLES_EVERY * if seen.is_some() { 1 } else { 20 });
        let now = changed();
        if now == seen {
            continue;
        }
        seen = now;
        let mut list = outside::all(&[], Some(home));
        list.extend(epic::read(folder, &[], Some(home)));
        for news in trophies::take_in(folder, &list).unwrap_or_default() {
            if news.earlier {
                continue;
            }
            super::achievements::play_sound();
            let names: Vec<&str> = news.trophies.iter().map(|t| t.title.as_str()).collect();
            super::notify::over_games(names.join(", "), news.game, false);
        }
        ui_thread::invoke(crate::pages::timeline::changed);
    }
}

/// What the app counted before: (game, milliseconds, last time).
fn earlier(db: &Db, list: Vec<LibraryGame>) -> Vec<(LibraryGame, u64, u64)> {
    list.into_iter()
        .filter_map(|game| {
            let record: Value = db.get_in(keys::GAMES, &keys::game(&game.shop, &game.object_id))?;
            let played = record.get("playTimeInMilliseconds")?.as_f64()?;
            let last = record.get("lastTimePlayed")?.as_str()?;
            let last = chrono::DateTime::parse_from_rfc3339(last).ok()?;
            Some((game, played as u64, last.timestamp_millis() as u64))
        })
        .collect()
}

/// Sends what was played, and gets the other devices' part.
pub fn sync_history() {
    let Some(shared) = SHARED.get().filter(|_| view().connected) else {
        return;
    };
    // not the shared session: that one may be sending saves for minutes
    if let Err(error) = Session::new(shared.folder.clone()).and_then(|s| s.sync_history()) {
        log::warn!("[Play time] {error}");
    }
    ui_thread::invoke(crate::pages::timeline::changed);
}

pub fn folder() -> Option<PathBuf> {
    SHARED.get().map(|s| s.folder.clone())
}

/// Writes the library down now, for what else runs on this device.
pub fn keep_library() {
    let Some(shared) = SHARED.get() else {
        return;
    };
    let known = Session::new(shared.folder.clone())
        .and_then(|session| session.set_library(&library(&shared.db)));
    if let Err(error) = known {
        log::warn!("[Save sync] library: {error}");
    }
}

/// The games of this computer with a folder a translation can be in.
pub fn patch_targets() -> Vec<patches::Target> {
    let Some(shared) = SHARED.get() else {
        return Vec::new();
    };
    // it may have changed since the last sync
    keep_library();
    patches::targets(&shared.folder, &Machine::current().unwrap_or_default())
}

/// The sources, the library and the debrid accounts, for the user's other
/// device; how many sources and games. Blocking.
pub fn send_setup() -> Result<(usize, usize), String> {
    let shared = SHARED.get().ok_or("no folder")?;
    with_drive(|folder, store| hub_store::setup::send(&shared.db, folder, store))
}

/// Adds what another device sent. Nothing that is here is replaced.
fn take_setup(shared: &'static Shared) {
    let taken = with_drive(|folder, store| hub_store::setup::take(&shared.db, folder, store));
    let taken = match taken {
        Ok(Some(taken)) => taken,
        Ok(None) => return,
        Err(error) => return log::warn!("[Setup] {error}"),
    };
    ui_thread::invoke(move |cx| {
        crate::shell::reload_library(cx);
        toast::success(
            tr_with(
                "hub_saves.setup_taken",
                &[
                    ("device", taken.device.into()),
                    ("sources", taken.sources.to_string().into()),
                    ("games", taken.games.to_string().into()),
                ],
            ),
            cx,
        );
        fetch_sources();
    });
}

/// Reads the new sources, off the UI thread.
fn fetch_sources() {
    let (db, api) = (crate::app::db(), crate::app::api());
    std::thread::spawn(move || {
        if let Err(error) = hydra_core::download_sources::refresh(&db, &api) {
            log::warn!("[Setup] sources: {error}");
        }
        ui_thread::invoke(crate::shell::reload_library);
    });
}

/// The sources and the library of every device: see [`hub_store::shared`].
fn share_lists(shared: &'static Shared) {
    match with_drive(|folder, store| hub_store::shared::sync(&shared.db, folder, store)) {
        Ok(changed) if changed.any() => {
            log::info!(
                "[Lists] {} sources and {} games from the other devices",
                changed.sources,
                changed.games
            );
            ui_thread::invoke(crate::shell::reload_library);
            if changed.sources > 0 {
                fetch_sources();
            }
        }
        Ok(_) => {}
        Err(error) => log::warn!("[Lists] {error}"),
    }
}

/// Works with Drive beside a running sync: a translation takes long.
pub fn with_drive<T>(
    work: impl FnOnce(&std::path::Path, &dyn Store) -> Result<T, String>,
) -> Result<T, String> {
    let folder = folder().ok_or("no folder")?;
    let store = Session::new(folder.clone())?.open_store()?;
    work(&folder, store.as_ref())
}

/// How the last scan went.
pub fn last_scan() -> Option<Scan> {
    report::last(&folder()?)
}

static SCANNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Looks at every game, save and achievement again, and writes the report
/// Claude makes achievements from. `asking`: the other devices should too.
/// Blocking, for minutes.
pub fn scan_everything(asking: bool, tell: &dyn Fn(&Scan)) -> Result<Scan, String> {
    use std::sync::atomic::Ordering;
    let shared = SHARED.get().ok_or("no folder")?;
    if SCANNING.swap(true, Ordering::Relaxed) {
        return Err("busy: scanning".into());
    }
    keep_library();
    let done = Session::new(shared.folder.clone()).and_then(|mut session| {
        let machine = session.machine()?;
        report::scan(&mut session, Some(&machine), asking, tell)
    });
    SCANNING.store(false, Ordering::Relaxed);
    done?;
    ui_thread::invoke(crate::pages::timeline::changed);
    last_scan().ok_or_else(|| "no result".into())
}

/// What the watch has for the thread that syncs.
enum Todo {
    Games(Vec<String>),
    /// Every game: once a day.
    Everything,
}

/// Follows the games that run: see [`Companion`]. It has a session of its own,
/// since a sync of many games takes minutes and a game that starts meanwhile
/// has to be seen.
fn watch_games(todo: &std::sync::mpsc::Sender<Todo>) {
    let Some(shared) = SHARED.get() else {
        return;
    };
    let Ok(mut session) = Session::new(shared.folder.clone()) else {
        return;
    };
    let mut companion = Companion::default();
    let mut games = Games::default();
    let mut read: Option<Instant> = None;
    let mut told = trace::News::from_now();
    loop {
        std::thread::sleep(if companion.is_closing() {
            SOON
        } else {
            play::LOOK_EVERY
        });
        for entry in told.next(&shared.folder) {
            log::info!(
                "[Save sync] {}: {:?} {} > {}",
                entry.title,
                entry.what,
                entry.from,
                entry.to
            );
            // the rest is on the page of the game's save
            if entry.what == What::Unsure {
                ui_thread::invoke(move |_| {
                    let text = crate::app::tr_string("hub_saves.popup_unsure");
                    super::notify::over_games(entry.title, text, true);
                });
            }
        }
        let now = view();
        if !now.connected {
            continue;
        }
        session.near = lock(&shared.near).clone();
        let fresh = read.is_none_or(|t| t.elapsed() > GAMES_AGE);
        if fresh {
            if let Err(error) = session.set_library(&library(&shared.db)) {
                log::warn!("[Save sync] library: {error}");
            }
            games = Games::of(&shared.folder, Machine::current());
            read = Some(Instant::now());
        }
        // an error is not "the game closed"
        let Ok(processes) = process::list() else {
            continue;
        };
        let closed = companion.look(&mut session, &processes, &games, &tell_game);
        if now.auto {
            for sent in companion.send(&mut session) {
                match sent {
                    Ok(title) => log::info!("[Save sync] sent while playing: {title}"),
                    Err(error) => log::warn!("[Save sync] while playing: {error}"),
                }
            }
        }
        let mut due: Vec<String> = closed.into_iter().filter_map(|c| c.game).collect();
        if !due.is_empty() {
            std::thread::sleep(AFTER_GAME);
        }
        if fresh && !companion.is_playing() {
            let more = companion.due(&mut session, &games);
            if more.all {
                let _ = todo.send(Todo::Everything);
            }
            due.extend(more.games);
        }
        if !due.is_empty() {
            let _ = todo.send(Todo::Games(due));
        }
    }
}

/// Syncs what the watch says, what other devices sent, and the rest every
/// ten minutes.
fn keep_watch() {
    let Some(shared) = SHARED.get() else {
        return;
    };
    let (tell, todo) = std::sync::mpsc::channel();
    let watch = std::thread::Builder::new()
        .name("save-watch".into())
        .spawn(move || watch_games(&tell));
    if let Err(error) = watch {
        log::error!("[Save sync] watch: {error}");
    }
    super::power_down::watch(
        || view().auto && !guard::unsent(&shared_folder()).is_empty(),
        send_before_off,
    );
    // it went off without a word the last time
    let mut due = guard::unsent(&shared.folder);
    let mut next = Instant::now();
    let mut news_next = Instant::now();
    let mut near_next = Instant::now();
    loop {
        let mut everything = false;
        match todo.recv_timeout(NEAR_LOOK) {
            Ok(Todo::Games(games)) => due.extend(games),
            Ok(Todo::Everything) => everything = true,
            Err(_) => {}
        }
        while let Ok(more) = todo.try_recv() {
            match more {
                Todo::Games(games) => due.extend(games),
                Todo::Everything => everything = true,
            }
        }
        let now = view();
        if !now.connected {
            continue;
        }
        let near = lock(&shared.near).clone();
        if let Some(near) = &near {
            due.extend(near.arrived());
        }
        if now.auto && near.is_none() && Instant::now() >= near_next {
            near_next = Instant::now() + SYNC_EVERY;
            // Windows would ask about a program that others connect to: there
            // it is the one that connects
            match lock(&shared.session).meet(cfg!(target_os = "linux")) {
                Ok(near) => *lock(&shared.near) = Some(near),
                Err(error) => log::warn!("[Save sync] at home: {error}"),
            }
        }
        // what the game closed with goes first
        if due.is_empty() && !everything {
            if Instant::now() >= next {
                next = Instant::now() + SYNC_EVERY;
                take_setup(shared);
                if now.auto {
                    // what was played on the other devices meanwhile
                    sync_history();
                    share_lists(shared);
                    report::lay_out(&shared.folder);
                    // the user pressed it on another device
                    if report::is_asked(&shared.folder)
                        && let Err(error) = scan_everything(false, &|_| {})
                    {
                        log::warn!("[Scan] {error}");
                    }
                }
            }
            if now.auto && Instant::now() >= news_next {
                news_next = Instant::now() + NEWS_EVERY;
                match in_session(shared, |s| s.news()) {
                    Ok(news) => due.extend(news),
                    Err(error) => log::warn!("[Save sync] {error}"),
                }
            }
        }
        due.sort();
        due.dedup();
        if everything {
            due.clear();
            run(now.auto, None);
        } else if !due.is_empty() {
            run_some(shared, std::mem::take(&mut due), now.auto, None);
            sync_history();
        }
    }
}

fn shared_folder() -> PathBuf {
    folder().unwrap_or_default()
}

/// The computer goes off: what was played goes to the device at home and to
/// Drive.
fn send_before_off() {
    let Some(shared) = SHARED.get() else {
        return;
    };
    let Ok(mut session) = Session::new(shared.folder.clone()) else {
        return;
    };
    session.near = lock(&shared.near).clone();
    let sent = session.send_unsent();
    log::info!(
        "[Save sync] before the computer goes off: {}",
        sent.join(", ")
    );
}

/// What the user should know about the game that runs: over the game, as a
/// notification of the system.
fn tell_game(note: &Note) {
    let key = match note.step {
        Step::Ready if note.synced => "game_ready",
        Step::Ready => "game_ready_local",
        Step::Searching => "game_searching",
        Step::Found => "game_found",
        Step::Fresh => "game_fresh",
        Step::NeedsYou => "game_needs_you",
        Step::Written => "game_written",
        Step::Missing => "game_missing",
        Step::Closed => return,
    };
    log::info!("[Save sync] {}: {key}", note.title);
    // nothing the user has to know while playing
    if matches!(note.step, Step::Searching | Step::Found | Step::Written) {
        return;
    }
    let steam = note.steam;
    let ready = note.step == Step::Ready;
    let title = note.title.clone();
    let warn = matches!(note.step, Step::NeedsYou | Step::Missing);
    ui_thread::invoke(move |_| {
        let text = crate::app::tr_string(&format!("hub_saves.{key}"));
        let counted = steam
            .filter(|_| ready)
            .and_then(|id| support::last(&folder()?, id))
            .map(|s| crate::app::tr_string(&format!("hub_saves.{}", support_key(s.step))));
        let text = match counted {
            Some(more) => format!("{text}\n{more}"),
            None => text,
        };
        super::notify::over_games_of(title, text, warn, steam);
    });
}

fn support_key(step: support::Step) -> &'static str {
    match step {
        support::Step::Works | support::Step::Ready | support::Step::Live => "support_yes",
        support::Step::Off => "support_off",
        support::Step::OnWindows | support::Step::None => "support_no",
        support::Step::Without => "support_without",
    }
}

/// What became of a save, in a sentence.
pub fn describe(entry: &trace::Entry) -> gpui::SharedString {
    let key = match entry.what {
        What::NewPlace => "trace_new_place",
        What::Unsure => "trace_unsure",
        What::NewId => "trace_new_id",
        What::Mapped => "trace_mapped",
        What::Restored => "trace_restored",
        What::BackedUp => "trace_backed_up",
        What::Conflict => "trace_conflict",
        What::TakenBack => "trace_taken_back",
    };
    // the end of a folder says which one it is
    let short = |text: &str| -> String {
        let parts: Vec<&str> = text.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
        parts[parts.len().saturating_sub(3)..].join("/")
    };
    tr_with(
        &format!("hub_saves.{key}"),
        &[
            ("from", short(&entry.from).into()),
            ("to", short(&entry.to).into()),
        ],
    )
}

/// What became of one game's save, the last first.
pub fn traces(game: &str) -> Vec<trace::Entry> {
    let Some(folder) = folder() else {
        return Vec::new();
    };
    let there = trace::backups(&folder, game);
    let mut list = trace::all(&folder);
    list.retain(|e| e.game == game);
    list.reverse();
    for entry in &mut list {
        entry.backup = entry.backup.take().filter(|b| there.contains(b));
    }
    list
}

/// What this device's save was before `backup` was made is there again.
pub fn take_back(game: String, backup: String) {
    act(vec![game.clone()], move |s| s.take_back(&game, &backup));
}

/// Follows a game from before its start, because the user asked. The page
/// shows how it goes on.
pub fn find(game: String) {
    if view().learning.is_none() {
        start_finding(game);
    }
}

pub fn learn(game: String, system: String, version: String) {
    let Some(shared) = SHARED.get() else { return };
    let now = view();
    if now.work.is_some() || now.learning.is_some() || now.finding.is_some() {
        ui_thread::invoke(|cx| toast::warning("Chờ đồng bộ xong và đóng lượt dò cũ trước.", cx));
        return;
    }
    if let Err(e) = write_json(&shared.folder.join("settings.json"), &json!({"auto":false})) {
        ui_thread::invoke(move |cx| toast::error(explain(&e), cx));
        return;
    }
    change(shared, |v| {
        v.auto = false;
        v.learning = Some(Learning {
            game: game.clone(),
            system,
            version,
            since: hub_sync::engine::now_ms(),
            busy: false,
            message: "Chờ báo sẵn sàng. Lưu vào slot trống rồi thoát hẳn game.".into(),
            preview: None,
        });
    });
    start_finding(game);
}

pub fn learn_check(token: Option<String>) {
    let Some(shared) = SHARED.get() else { return };
    let Some(task) = view().learning.filter(|s| !s.busy) else {
        return;
    };
    if token.is_some() && task.preview.as_ref().map(|p| &p.token) != token.as_ref() {
        return;
    }
    change(shared, |v| {
        if let Some(s) = &mut v.learning {
            s.busy = true;
            s.preview = None;
            s.message = "Đang kiểm tra. Không mở game trong lúc này.".into();
        }
    });
    std::thread::spawn(move || {
        let result = in_session(shared, |session| {
            session.with_engine(|engine| {
                engine.learn_save(
                    &task.game,
                    &task.system,
                    &task.version,
                    task.since,
                    token.as_deref(),
                )
            })
        });
        change(shared, |v| {
            if let Some(s) = &mut v.learning {
                s.busy = false;
                match result{
                Err(e)=>s.message=e,
                Ok(_) if token.is_some()=>s.message="Đã chép và kiểm tra file. Mở Load Game để thử. Bản cũ nằm trong lịch sử save.".into(),
                Ok(p)=>{
                    s.message=if p.changes.is_empty(){"File trùng khớp. Không chép lại.".into()}else{format!("{} → {} • Thay {} / {} file • {}",p.device,p.root.display(),p.changes.len(),p.count,p.changes.iter().take(4).cloned().collect::<Vec<_>>().join(", "))};
                    s.preview=Some(p);
                }
            }
            }
        });
    });
}

fn start_finding(game: String) {
    let Some(shared) = SHARED.get() else {
        return;
    };
    change(shared, |v| v.finding = Some(Finding::default()));
    std::thread::spawn(move || {
        if finder::is_busy(&shared.folder) {
            finder::stop(&shared.folder);
            // it sees the stop at its next look
            std::thread::sleep(finder::LOOK_EVERY + Duration::from_secs(1));
        }
        let step = Mutex::new(FindStep::Preparing);
        let result = Session::new(shared.folder.clone()).and_then(|mut session| {
            finder::find(&mut session, &game, |now| {
                let before = std::mem::replace(&mut *lock(&step), now.step);
                if before != now.step {
                    tell_step(now);
                }
                change(shared, |v| {
                    if v.finding.is_some() {
                        v.finding = Some(now.clone());
                    }
                });
            })
        });
        if let Err(error) = result {
            change(shared, |v| v.finding = None);
            ui_thread::invoke(move |cx| toast::error(explain(&error), cx));
        }
    });
}

fn tell_step(now: &Finding) {
    let game = now.title.clone();
    let (key, good) = match now.step {
        FindStep::Waiting => ("hub_saves.find_waiting", true),
        FindStep::Found => ("hub_saves.find_found", true),
        FindStep::Nothing => ("hub_saves.find_nothing", false),
        _ => return,
    };
    ui_thread::invoke(move |cx| {
        say(tr_with(key, &[("game", game.into())]), !good, cx);
    });
}

/// In the app's window when the user looks at it, else over whatever is on
/// the screen: mostly the game.
fn say(text: gpui::SharedString, warn: bool, cx: &mut gpui::App) {
    if !crate::shell::main_window_active(cx) {
        // "God of War: …" has its name on top
        let text = text.to_string();
        let (title, rest) = text.split_once(": ").unwrap_or(("Game Hub", &text));
        super::notify::over_games(title.into(), rest.into(), warn);
    }
    if warn {
        toast::warning(text, cx);
    } else {
        toast::success(text, cx);
    }
}

/// Ends the search, or closes what it found.
pub fn stop_finding() {
    if let Some(shared) = SHARED.get() {
        if view().learning.is_some_and(|s| s.busy) {
            return;
        }
        finder::stop(&shared.folder);
        change(shared, |v| {
            v.finding = None;
            v.learning = None;
        });
    }
}

/// Runs `work` in the session, waiting while the Decky plugin syncs.
fn in_session<T>(
    shared: &Shared,
    work: impl Fn(&mut Session) -> Result<T, String>,
) -> Result<T, String> {
    let mut session = lock(&shared.session);
    if let Err(error) = session.set_library(&library(&shared.db)) {
        log::warn!("[Save sync] library: {error}");
    }
    let mut last = Err(String::new());
    for _ in 0..BUSY_RETRIES {
        last = work(&mut session);
        match &last {
            Err(error) if error.starts_with("busy:") => {
                std::thread::sleep(Duration::from_secs(1));
            }
            _ => break,
        }
    }
    last
}

/// Looks at every save, and with `act` syncs what is safe to. Blocking.
fn run(act: bool, before: Option<Box<dyn Fn(&mut Session) -> Result<(), String>>>) -> bool {
    if view().learning.is_some() {
        return false;
    }
    let Some(shared) = SHARED.get() else {
        return false;
    };
    change(shared, |v| {
        v.work = Some(if act { Work::Syncing } else { Work::Scanning });
    });
    let result = in_session(shared, |session| {
        if let Some(before) = &before {
            before(session)?;
        }
        session.sync(None, act)
    });
    let ok = result.is_ok();
    match &result {
        Ok(outcome) => tell(shared, outcome),
        Err(error) => log::warn!("[Save sync] {error}"),
    }
    change(shared, |v| {
        v.work = None;
        v.live = None;
        match result {
            Ok(outcome) => {
                v.error = outcome.offline.clone();
                v.outcome = Some(Arc::new(outcome));
            }
            Err(error) => v.error = Some(error),
        }
    });
    ok
}

/// As [`run`], for a few games: the others stay as they were found.
fn run_some(
    shared: &Shared,
    games: Vec<String>,
    act: bool,
    before: Option<&dyn Fn(&mut Session) -> Result<(), String>>,
) -> bool {
    if view().learning.is_some() {
        return false;
    }
    change(shared, |v| {
        v.work = Some(if act { Work::Syncing } else { Work::Scanning });
    });
    let result = in_session(shared, |session| {
        if let Some(before) = before {
            before(session)?;
        }
        if act {
            return sync_games(session, &games);
        }
        let looked = games
            .iter()
            .try_for_each(|g| session.sync(Some(g), false).map(|_| ()));
        looked.map(|()| Outcome::default())
    });
    let all = cached(&shared.folder).checked().outcome;
    match &result {
        Ok(done) => tell(
            shared,
            &Outcome {
                uploaded: done.uploaded.clone(),
                restored: done.restored.clone(),
                ..all.clone()
            },
        ),
        Err(error) => log::warn!("[Save sync] {error}"),
    }
    let ok = result.is_ok();
    change(shared, |v| {
        v.work = None;
        v.error = match result {
            Ok(done) => done.offline,
            Err(error) => Some(error),
        };
        v.outcome = Some(Arc::new(all));
    });
    ok
}

/// What a sync did, and a new conflict, as toasts.
fn tell(shared: &Shared, outcome: &Outcome) {
    for title in &outcome.uploaded {
        log::info!("[Save sync] uploaded {title}");
    }
    for title in &outcome.restored {
        log::info!("[Save sync] restored {title}");
    }
    let conflicts: Vec<String> = outcome
        .games
        .iter()
        .filter(|g| g.status == Status::Conflict)
        .map(|g| g.title.clone())
        .collect();
    let new: Vec<String> = {
        let mut told = lock(&shared.told);
        let new = conflicts
            .iter()
            .filter(|t| !told.contains(t))
            .cloned()
            .collect();
        *told = conflicts;
        new
    };
    let uploaded = outcome.uploaded.join(", ");
    ui_thread::invoke(move |cx| {
        if !new.is_empty() {
            say(
                tr_with(
                    "hub_saves.toast_conflict",
                    &[("games", new.join(", ").into())],
                ),
                true,
                cx,
            );
        } else if !uploaded.is_empty() {
            say(
                tr_with("hub_saves.toast_uploaded", &[("games", uploaded.into())]),
                false,
                cx,
            );
        }
    });
}

/// Before a library game starts, on the launch's worker thread: its newest
/// save comes down first. False holds the launch: both devices changed the
/// save, and playing on would make it worse.
pub fn before_launch(shop: &str, object_id: &str) -> bool {
    let now = view();
    let Some(shared) = SHARED.get().filter(|_| now.auto && now.connected) else {
        return true;
    };
    let waiting = Instant::now();
    while matches!(shared.session.try_lock(), Err(TryLockError::WouldBlock)) {
        if waiting.elapsed() > LAUNCH_PATIENCE {
            log::warn!("[Save sync] {shop}:{object_id} starts while a sync runs");
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let title = shared
        .db
        .get_in::<Value>(keys::GAMES, &keys::game(shop, object_id))
        .and_then(|g| g.get("title").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default();
    let result = in_session(shared, |session| {
        session.quick = true;
        let result = session.game_id(shop, object_id, &title).and_then(|game| {
            let outcome = session.sync(Some(&game), true)?;
            bring_back(session, &game, outcome)
        });
        session.quick = false;
        result
    });
    match result {
        Ok(outcome) => {
            tell_launch(&outcome);
            let held = outcome.games.iter().any(|g| g.status == Status::Conflict);
            if held {
                // said below, not again by the look that follows
                lock(&shared.told).extend(outcome.games.iter().map(|g| g.title.clone()));
                ui_thread::invoke(move |cx| {
                    toast::warning(
                        tr_with("hub_saves.launch_held", &[("game", title.into())]),
                        cx,
                    );
                    crate::shell::navigate("/saves", cx);
                });
                refresh();
            }
            !held
        }
        // no network is no reason not to play
        Err(error) => {
            log::warn!("[Save sync] before launch: {error}");
            true
        }
    }
}

/// A save this device had and no longer has (the game was removed and
/// installed again) comes back before the game starts: nothing is replaced.
fn bring_back(session: &mut Session, game: &str, outcome: Outcome) -> Result<Outcome, String> {
    let gone: Vec<(String, String)> = outcome
        .games
        .iter()
        .filter(|g| g.status == Status::LocalMissing)
        .filter_map(|g| {
            Some((
                g.system.clone(),
                g.versions.iter().find(|v| v.newest)?.id.clone(),
            ))
        })
        .collect();
    if gone.is_empty() || outcome.offline.is_some() {
        return Ok(outcome);
    }
    for (system, version) in &gone {
        session.choose(game, system, Some(version))?;
    }
    let mut after = session.sync(Some(game), true)?;
    after
        .restored
        .extend(outcome.games.first().map(|g| g.title.clone()));
    Ok(after)
}

fn tell_launch(outcome: &Outcome) {
    // the save is in the cloud, and the game is about to start without it
    if let Some(reason) = outcome
        .games
        .iter()
        .find(|g| g.status == Status::Blocked && !g.versions.is_empty())
        .and_then(|g| g.message.clone())
    {
        return ui_thread::invoke(move |cx| {
            let reason = explain(&reason);
            toast::warning(
                tr_with(
                    "hub_saves.launch_without",
                    &[("reason", reason.to_string().into())],
                ),
                cx,
            )
        });
    }
    if let Some(title) = outcome.restored.first().cloned() {
        ui_thread::invoke(move |cx| {
            say(
                tr_with("hub_saves.toast_restored", &[("games", title.into())]),
                false,
                cx,
            )
        });
    }
}

// ---- the page's actions

/// Looks without changing anything, when nothing was looked at yet.
pub fn refresh() {
    if view().connected && view().work.is_none() && view().outcome.is_none() {
        std::thread::spawn(|| run(false, None));
    }
}

pub fn sync_now() {
    if view().work.is_none() {
        std::thread::spawn(|| run(true, None));
    }
}

/// Does `action` about `games`, then looks at them again (and syncs them,
/// when that is on).
fn act(games: Vec<String>, action: impl Fn(&mut Session) -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        let Some(shared) = SHARED.get() else {
            return;
        };
        if !run_some(shared, games, view().auto, Some(&action)) {
            let error = view().error.unwrap_or_default();
            ui_thread::invoke(move |cx| toast::error(explain(&error), cx));
        }
    });
}

/// This device's save (`None`) or a version becomes the newest.
pub fn choose(game: String, system: String, version: Option<String>) {
    act(vec![game.clone()], move |s| {
        s.choose(&game, &system, version.as_deref())
    });
}

pub fn link(game: String, wanted: bool) {
    act(vec![game.clone()], move |s| s.link(&game, wanted));
}

/// Every one of `games` is what it was taken for.
pub fn confirm_all(games: Vec<String>) {
    act(games.clone(), move |s| {
        games.iter().try_for_each(|game| s.link(game, true))
    });
}

/// The folders and files that are the game's save; none: it is found again.
pub fn set_folders(game: String, paths: Vec<PathBuf>) {
    act(vec![game.clone()], move |s| {
        s.set_folders(&game, paths.clone())
    });
}

/// Which of several Wine prefixes has the game's save.
pub fn use_copy(game: String, prefix: PathBuf) {
    act(vec![game.clone()], move |s| s.use_copy(&game, &prefix));
}

/// The save that is synced is the one, for every copy of the game here.
pub fn share(game: String) {
    act(vec![game.clone()], move |s| s.share(&game).map(|_| ()));
}

pub fn set_auto(auto: bool) {
    if auto && view().learning.is_some() {
        ui_thread::invoke(|cx| toast::warning("Hãy kết thúc học vị trí save trước.", cx));
        return;
    }
    let Some(shared) = SHARED.get() else {
        return;
    };
    if let Err(error) = write_json(
        &shared.folder.join("settings.json"),
        &json!({ "auto": auto }),
    ) {
        log::error!("[Save sync] settings: {error}");
    }
    change(shared, |v| v.auto = auto);
    if auto {
        sync_now();
    }
}

/// Takes the saves of a Ludusavi backup, a .zip, for the games that have
/// none, and syncs them; or the save of the game `only`, beside what it has.
/// Blocking.
pub fn import(
    file: &std::path::Path,
    only: Option<&str>,
) -> Result<hub_sync::import::Imported, String> {
    let shared = SHARED.get().ok_or("no folder")?;
    let folder = shared.folder.join("import-backup");
    let _ = std::fs::remove_dir_all(&folder);
    let unpacked = std::fs::create_dir_all(&folder)
        .and_then(|()| std::fs::File::open(file))
        .map_err(|e| e.to_string())
        .and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string()))
        // names that lead out of the folder are refused
        .and_then(|mut zip| zip.extract(&folder).map_err(|e| e.to_string()));
    let done = unpacked.and_then(|()| {
        let mut session = Session::new(shared.folder.clone())?;
        for _ in 0..BUSY_RETRIES * 6 {
            match session.import(&folder, only) {
                Err(error) if error.starts_with("busy:") => {
                    std::thread::sleep(Duration::from_secs(1));
                }
                done => return done,
            }
        }
        Err("busy:".into())
    });
    let _ = std::fs::remove_dir_all(&folder);
    let done = done?;
    if !done.added.is_empty() {
        std::thread::spawn(|| run(view().auto, None));
    }
    Ok(done)
}

/// Opens Google's sign-in page in the browser, with the client file given.
pub fn connect(client: PathBuf) {
    let Some(shared) = SHARED.get().filter(|_| !view().signing_in) else {
        return;
    };
    change(shared, |v| {
        v.signing_in = true;
        v.error = None;
    });
    std::thread::spawn(move || {
        // not the shared session: the sign-in may take minutes
        let result = Session::new(shared.folder.clone())
            .and_then(|s| s.connect(&client, super::checkout::open_external));
        let error = result.err();
        change(shared, |v| {
            v.signing_in = false;
            v.connected = error.is_none();
            v.error.clone_from(&error);
        });
        match error {
            None => {
                ui_thread::invoke(|cx| toast::success(tr("hub_saves.connected"), cx));
                run(view().auto, None);
            }
            Some(error) => ui_thread::invoke(move |cx| toast::error(explain(&error), cx)),
        }
    });
}

pub fn disconnect() {
    let Some(shared) = SHARED.get() else {
        return;
    };
    std::thread::spawn(move || {
        if let Err(error) = lock(&shared.session).drive().disconnect() {
            log::error!("[Save sync] disconnect: {error}");
        }
        change(shared, |v| {
            v.connected = false;
            v.outcome = None;
            v.error = None;
        });
    });
}

/// The engine's messages are English codes; the user reads these.
pub fn explain(error: &str) -> gpui::SharedString {
    if error.contains("rclone: drive-auth") {
        return "Phiên Google đã hết hạn hoặc bị thu hồi. Đăng nhập lại bằng đúng tài khoản và ứng dụng Google cũ.".into();
    }
    if error.contains("rclone: drive-quota") {
        return "Google Drive đã hết dung lượng. Giải phóng chỗ rồi thử lại.".into();
    }
    if error.contains("rclone: drive-rate") {
        return "Google đang giới hạn số yêu cầu. Đợi vài phút rồi thử lại.".into();
    }
    if error.contains("rclone: drive-permission") {
        return "Google từ chối truy cập. Kiểm tra quyền và Drive API của ứng dụng đang dùng."
            .into();
    }
    if error.contains("rclone: drive-network") {
        return "Không kết nối được với Google. Kiểm tra mạng và thử lại.".into();
    }

    let key = if error.starts_with("not-connected") {
        "error_not_connected"
    } else if error == "broken-save" {
        "error_broken"
    } else if error == "steam-cloud" {
        "steam_cloud"
    } else if error.starts_with("no-backup") {
        "error_no_backup"
    } else if error.contains("choose-folder") {
        "error_choose_folder"
    } else if error.starts_with("busy:") {
        "error_busy"
    } else if error.contains("Desktop app") || error.contains("client file") {
        "error_client"
    } else if error.contains("sign-in was not finished") {
        "error_sign_in"
    } else if error.contains("start the game once") {
        "error_start_once"
    } else if error.contains("another account") {
        "error_account"
    } else if error.contains("the game is running") || error.contains("still being written") {
        "error_running"
    } else if error.contains("can't be a save folder") {
        "error_folder"
    } else if error.contains("it is not there") {
        "error_gone"
    } else if error.contains("two saves") {
        "error_two"
    } else if error.contains("too many files") {
        "error_too_many"
    } else if error.starts_with("rclone:") || error.starts_with("offline") {
        "error_offline"
    } else {
        return error.to_string().into();
    };
    tr(&format!("hub_saves.{key}"))
}
