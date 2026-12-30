//! Game Hub's save sync inside the app: one [`Session`] on worker threads,
//! and what the Save games page shows of it.
//!
//! It syncs when the app starts, after a library game closes, before one
//! starts, and every ten minutes in between.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

use hub_discovery::machine::LibraryGame;
use hub_sync::engine::{Live, Outcome, Phase, Status};
use hub_sync::model::{read_json, write_json};
use hub_sync::session::{Session, default_folder};
use hydra_db::{Db, keys};
use hydra_launch::watcher::{self, Lifecycle};
use serde_json::{Value, json};

use crate::app::{tr, tr_with};
use crate::components::toast;
use crate::ui_thread;

const SYNC_EVERY: Duration = Duration::from_secs(10 * 60);
/// The game's own last writes come first.
const AFTER_GAME: Duration = Duration::from_secs(8);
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
    pub error: Option<String>,
}

struct Shared {
    db: Arc<Db>,
    folder: PathBuf,
    /// Held for a whole sync: one at a time.
    session: Mutex<Session>,
    view: Mutex<View>,
    /// The conflicts already told, so that each is said once.
    told: Mutex<Vec<String>>,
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
    let first = View {
        connected: session.is_connected(),
        auto,
        ..View::default()
    };
    let shared = Shared {
        db,
        folder,
        session: Mutex::new(session),
        view: Mutex::new(first),
        told: Mutex::default(),
    };
    if SHARED.set(shared).is_err() {
        return;
    }
    if let Some(shared) = SHARED.get() {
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
    watcher::add_lifecycle_hook(|event, _, _| {
        if event == Lifecycle::Closed {
            std::thread::spawn(|| {
                std::thread::sleep(AFTER_GAME);
                automatic();
            });
        }
    });
    let started = std::thread::Builder::new()
        .name("save-sync".into())
        .spawn(|| {
            // the app's own start comes first
            std::thread::sleep(Duration::from_secs(5));
            if !view().auto {
                refresh();
            }
            loop {
                automatic();
                std::thread::sleep(SYNC_EVERY);
            }
        });
    if let Err(error) = started {
        log::error!("[Save sync] start: {error}");
    }
}

fn automatic() {
    let now = view();
    if now.auto && now.connected {
        run(true, None);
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
    let (restored, uploaded) = (outcome.restored.join(", "), outcome.uploaded.join(", "));
    ui_thread::invoke(move |cx| {
        if !new.is_empty() {
            toast::warning(
                tr_with(
                    "hub_saves.toast_conflict",
                    &[("games", new.join(", ").into())],
                ),
                cx,
            );
        } else if !restored.is_empty() {
            toast::success(
                tr_with("hub_saves.toast_restored", &[("games", restored.into())]),
                cx,
            );
        } else if !uploaded.is_empty() {
            toast::success(
                tr_with("hub_saves.toast_uploaded", &[("games", uploaded.into())]),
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
        session.with_engine(|e| e.choose(game, system, Some(version)))?;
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
            toast::success(
                tr_with("hub_saves.toast_restored", &[("games", title.into())]),
                cx,
            )
        });
    }
}

// ---- the page's actions

/// Looks without changing anything.
pub fn refresh() {
    if view().connected && view().work.is_none() {
        std::thread::spawn(|| run(false, None));
    }
}

pub fn sync_now() {
    if view().work.is_none() {
        std::thread::spawn(|| run(true, None));
    }
}

/// Does `action`, then looks again (and syncs, when that is on).
fn act(action: impl Fn(&mut Session) -> Result<(), String> + Send + 'static) {
    std::thread::spawn(move || {
        if !run(view().auto, Some(Box::new(action))) {
            let error = view().error.unwrap_or_default();
            ui_thread::invoke(move |cx| toast::error(explain(&error), cx));
        }
    });
}

/// This device's save (`None`) or a version becomes the newest.
pub fn choose(game: String, system: String, version: Option<String>) {
    act(move |s| s.with_engine(|e| e.choose(&game, &system, version.as_deref())));
}

pub fn link(game: String, wanted: bool) {
    act(move |s| s.link(&game, wanted));
}

/// Every one of `games` is what it was taken for.
pub fn confirm_all(games: Vec<String>) {
    act(move |s| games.iter().try_for_each(|game| s.link(game, true)));
}

pub fn set_folder(game: String, folder: Option<PathBuf>) {
    act(move |s| s.set_folder(&game, folder.as_deref()));
}

pub fn set_auto(auto: bool) {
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
    let key = if error.starts_with("not-connected") {
        "error_not_connected"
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
    } else if error.contains("too many files") {
        "error_too_many"
    } else if error.starts_with("rclone:") || error.starts_with("offline") {
        "error_offline"
    } else {
        return error.to_string().into();
    };
    tr(&format!("hub_saves.{key}"))
}
