//! The store as a service: one JSON request per line in, one answer per line
//! out, and events in between. The Decky plugin draws it. Starting a
//! program is Steam's part: only what Steam starts gets the screen in Gaming
//! Mode, and Steam gives every game its own Proton prefix.

use std::collections::{BTreeSet, VecDeque};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use hub_sync::session::{Session, default_folder};
use hydra_core::api::{HydraApi, Options};
use hydra_core::repacks::{self, Downloader, OptionsContext};
use hydra_core::{download_sources, executables, library_actions};
use hydra_db::{Db, keys};
use hydra_downloads::manager::{Event, Manager, Progress, StartPayload};
use hydra_downloads::{installer, layout, removal};
use serde_json::{Map, Value, json};

use crate::files::{self, Places};
use crate::programs;
use crate::sweep::{self, Sweep};

type Answer = Result<Value, String>;

/// Nobody asked for anything and nothing is loading: the memory is the
/// game's.
const IDLE_MS: u64 = 3 * 60_000;
const SOURCES_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// As often as the saves.
const LISTS_EVERY: Duration = Duration::from_secs(10 * 60);
/// There while something loads, so that a restart goes on with it.
const BUSY_MARK: &str = "store-busy";
/// The downloads that were started here. The library may come from a Hydra on
/// this device, and its downloads are not ours: the games may run from them.
const OURS: &str = "store-downloads.json";
/// Version 1.0.15 wrote no such list. What began after it came out is ours.
const FIRST_STORE_MS: f64 = 1_798_628_400_000.0;
const MOST_PROGRAMS: usize = 40;

#[derive(Default)]
struct Now {
    progress: Option<Progress>,
    extraction: Option<(String, f64)>,
    failed: Vec<(String, String)>,
    /// The active download's speeds, a sample every two seconds, and its best.
    speeds: VecDeque<f64>,
    peak: f64,
}

const MOST_SPEEDS: usize = 60;

impl Now {
    fn hear(&mut self, progress: Option<Progress>) {
        let of = |p: &Option<Progress>| p.as_ref().map(|p| p.game_id.clone());
        if progress.is_some() && of(&progress) != of(&self.progress) {
            self.speeds.clear();
            self.peak = 0.0;
        }
        if let Some(progress) = &progress {
            self.speeds.push_back(progress.download_speed);
            self.peak = self.peak.max(progress.download_speed);
            if self.speeds.len() > MOST_SPEEDS {
                self.speeds.pop_front();
            }
        }
        self.progress = progress;
    }
}

/// Copying, moving, packing or unpacking, as the user sees it.
#[derive(Clone, Default)]
struct Moving {
    what: String,
    name: String,
    done: u64,
    /// 100 for what only knows its percentage.
    total: u64,
    /// Bytes in a second, lately.
    speed: u64,
    seen: Option<(std::time::Instant, u64)>,
}

impl Moving {
    fn hear(&mut self, done: u64, total: u64) {
        (self.done, self.total) = (done, total);
        let Some((since, before)) = self.seen else {
            self.seen = Some((std::time::Instant::now(), done));
            return;
        };
        let passed = since.elapsed().as_secs_f64();
        if passed > 1.5 {
            let now = done.saturating_sub(before) as f64 / passed;
            let old = if self.speed == 0 {
                now
            } else {
                self.speed as f64
            };
            self.speed = (old * 0.5 + now * 0.5) as u64;
            self.seen = Some((std::time::Instant::now(), done));
        }
    }
}

pub struct Service {
    db: Arc<Db>,
    api: Arc<HydraApi>,
    manager: Arc<Manager>,
    now: Arc<Mutex<Now>>,
    asked_ms: AtomicU64,
    data: PathBuf,
    refreshing: Mutex<()>,
    ours: Mutex<BTreeSet<String>>,
    /// What is on its way to another place.
    moving: Mutex<Option<Moving>>,
    /// The user holds it, or stops it.
    hold: AtomicBool,
    halt: AtomicBool,
    sweep: Arc<Mutex<Sweep>>,
    sweep_halt: Arc<AtomicBool>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn say(line: &Value) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{line}");
    let _ = out.flush();
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

/// `shop:objectId`, checked: it comes from outside.
fn game_of(with: &Value) -> Result<(String, String), String> {
    let (shop, id) = (text(with, "shop"), text(with, "objectId"));
    if shop.is_empty() || id.is_empty() {
        return Err("no game".into());
    }
    Ok((shop.into(), id.into()))
}

fn path_of(with: &Value, name: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(text(with, name));
    if path.is_absolute() {
        Ok(path)
    } else {
        Err("no folder".into())
    }
}

/// The things of `paths`, or the one of `path`.
fn paths_of(with: &Value) -> Result<Vec<PathBuf>, String> {
    let Some(list) = with["paths"].as_array().filter(|l| !l.is_empty()) else {
        return Ok(vec![path_of(with, "path")?]);
    };
    list.iter()
        .map(|p| {
            p.as_str()
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .ok_or_else(|| "no folder".to_string())
        })
        .collect()
}

/// Opens everything and answers until the input ends or nothing is left to
/// do.
pub fn serve() -> Result<(), String> {
    let data = hydra_db::paths::native_user_data().ok_or("no user folder")?;
    std::fs::create_dir_all(&data).map_err(|e| e.to_string())?;
    hydra_store::init_tls();
    let name = hydra_db::paths::database_name(&hydra_core::config::api_url());
    // the first run takes what the installed Hydra has
    if let Some(hydra) = hydra_db::paths::installed_hydra_user_data()
        && let Err(error) = hydra_db::installed_hydra::import(&data, &hydra, name)
    {
        eprintln!("the installed Hydra's library: {error}");
    }
    let electron = hydra_db::paths::electron_user_data();
    let (db, _) = hydra_db::import::open_or_import(&data, electron.as_deref(), name)
        .map_err(|e| format!("app-open: {e}"))?;
    let db = Arc::new(db);
    let api = Arc::new(HydraApi::new(db.clone(), hydra_store::http_client()));
    let now = Arc::new(Mutex::new(Now::default()));
    let manager = Manager::new(db.clone(), Some(api.clone()), &data, listener(&now));
    manager.set_torrent_bridge(Arc::new(crate::torrent::Engine::default()));
    let ours: BTreeSet<String> = std::fs::read(data.join(OURS))
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_else(|| begun_here(&db));
    leave_alone(&db, &ours);
    let service = Arc::new(Service {
        db,
        api,
        manager,
        now,
        asked_ms: AtomicU64::new(now_ms()),
        data,
        refreshing: Mutex::new(()),
        ours: Mutex::new(ours),
        moving: Mutex::new(None),
        hold: AtomicBool::new(false),
        halt: AtomicBool::new(false),
        sweep: Arc::default(),
        sweep_halt: Arc::default(),
    });
    say(&json!({ "event": "ready" }));
    service.clone().start();
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        service.asked_ms.store(now_ms(), Ordering::Relaxed);
        let service = service.clone();
        std::thread::spawn(move || {
            let answer = service.answer(text(&request, "do"), &request["with"]);
            say(&match answer {
                Ok(answer) => json!({ "id": request["id"], "answer": answer }),
                Err(error) => json!({ "id": request["id"], "error": error }),
            });
        });
    }
    service.manager.pause_active_for_quit();
    Ok(())
}

fn begun_here(db: &Db) -> BTreeSet<String> {
    layout::all(db)
        .iter()
        .filter(|d| {
            d.get("timestamp")
                .and_then(Value::as_f64)
                .is_some_and(|at| at > FIRST_STORE_MS)
        })
        .map(layout::id)
        .collect()
}

/// Nobody here asked for the other downloads: they neither go on nor seed.
fn leave_alone(db: &Db, ours: &BTreeSet<String>) {
    for mut download in layout::all(db) {
        if ours.contains(&layout::id(&download)) {
            continue;
        }
        let before = download.clone();
        if layout::is_active_like(&download) {
            download.insert("status".into(), json!("paused"));
        } else if layout::is_seeding(&download) {
            download.insert("status".into(), json!("complete"));
        }
        for name in ["queued", "shouldSeed", "debridAutoResume"] {
            if download.get(name).and_then(Value::as_bool) == Some(true) {
                download.insert(name.into(), json!(false));
            }
        }
        if download != before {
            layout::put(db, &download);
        }
    }
}

fn listener(now: &Arc<Mutex<Now>>) -> Box<dyn Fn(Event) + Send + Sync> {
    let now = now.clone();
    Box::new(move |event| match event {
        Event::Progress(progress) => lock(&now).hear(progress),
        Event::Updated => say(&json!({ "event": "changed" })),
        Event::ExtractionProgress { game_id, progress } => {
            lock(&now).extraction = Some((game_id, progress));
        }
        Event::ExtractionComplete { game_id, .. } => {
            lock(&now).extraction = None;
            say(&json!({ "event": "unpacked", "game": game_id }));
        }
        Event::Completed { game_id, title } => {
            say(&json!({ "event": "downloaded", "game": game_id, "title": title }));
        }
        Event::ExtractionFailed { game_id, failure } => {
            use hydra_downloads::extraction::Failure;
            let error = match failure {
                Failure::UnsupportedFormat(format) => format!("unpack-format: {format}"),
                Failure::FileNotFound => "unpack-missing".into(),
                _ => "unpack-failed".into(),
            };
            let mut now = lock(&now);
            now.extraction = None;
            now.failed.retain(|(id, _)| *id != game_id);
            now.failed.push((game_id.clone(), error.clone()));
            say(&json!({ "event": "failed", "game": game_id, "error": error }));
        }
        Event::Failed { game_id, error } => {
            let mut now = lock(&now);
            now.failed.retain(|(id, _)| *id != game_id);
            now.failed.push((game_id.clone(), error.clone()));
            say(&json!({ "event": "failed", "game": game_id, "error": error }));
        }
        Event::Halted { game_id, .. } => {
            say(&json!({ "event": "failed", "game": game_id, "error": "disk-full" }));
        }
        // what the archives came in is deleted by the download's own setting
        Event::ArchiveDeletionPrompt(_)
        | Event::SeedingStatus(_)
        | Event::ClassicsFilesReady { .. } => {}
    })
}

impl Service {
    fn start(self: Arc<Self>) {
        let service = self.clone();
        std::thread::spawn(move || {
            service.manager.bootstrap();
            service.manager.spawn_watch_loop();
        });
        let service = self.clone();
        std::thread::spawn(move || {
            let mut refreshed: Option<std::time::Instant> = None;
            loop {
                let new = service.take_setup() | service.share_lists();
                if new || refreshed.is_none_or(|t| t.elapsed() > SOURCES_EVERY) {
                    service.refresh_sources();
                    refreshed = Some(std::time::Instant::now());
                }
                std::thread::sleep(LISTS_EVERY);
            }
        });
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_secs(5));
                let busy = self.is_busy();
                let mark = self.data.join(BUSY_MARK);
                if busy {
                    let _ = std::fs::write(&mark, "");
                    continue;
                }
                let _ = std::fs::remove_file(&mark);
                if now_ms().saturating_sub(self.asked_ms.load(Ordering::Relaxed)) > IDLE_MS {
                    std::process::exit(0);
                }
            }
        });
    }

    fn is_busy(&self) -> bool {
        self.manager.has_active_download()
            || lock(&self.moving).is_some()
            || lock(&self.sweep).is_busy()
            || layout::all(&self.db).iter().any(|d| {
                self.is_ours(&layout::id(d))
                    && (layout::is_active_like(d)
                        || layout::is_queued(d)
                        || d.get("extracting").and_then(Value::as_bool) == Some(true))
            })
    }

    fn is_ours(&self, key: &str) -> bool {
        lock(&self.ours).contains(key)
    }

    fn check_ours(&self, key: &str) -> Result<(), String> {
        if self.is_ours(key) {
            return Ok(());
        }
        Err("not-ours: this download is another program's".into())
    }

    fn set_ours(&self, key: &str, on: bool) -> Result<(), String> {
        let mut ours = lock(&self.ours);
        if on {
            ours.insert(key.into());
        } else {
            ours.remove(key);
        }
        let text = serde_json::to_vec(&*ours).map_err(|e| e.to_string())?;
        std::fs::write(self.data.join(OURS), text).map_err(|e| e.to_string())
    }

    /// The game's program, when it is there.
    fn program(&self, key: &str) -> Option<PathBuf> {
        let game: Value = self.db.get_in(keys::GAMES, key)?;
        Some(PathBuf::from(text(&game, "executablePath"))).filter(|p| p.is_file())
    }

    /// Works with the user's Drive; `None` before the sign-in.
    fn with_drive<T>(
        &self,
        work: impl FnOnce(&Path, &dyn hub_sync::store::Store) -> Result<T, String>,
    ) -> Result<Option<T>, String> {
        let folder = default_folder()?;
        let session = Session::new(folder.clone())?;
        if !session.is_connected() {
            return Ok(None);
        }
        let store = session.open_store()?;
        work(&folder, store.as_ref()).map(Some)
    }

    /// What the app on another device sent: see [`crate::setup`]. Whether
    /// there was something.
    fn take_setup(&self) -> bool {
        let taken = self.with_drive(|folder, store| crate::setup::take(&self.db, folder, store));
        match taken.map(Option::flatten) {
            Ok(Some(taken)) => {
                say(&json!({
                    "event": "setup", "device": taken.device,
                    "sources": taken.sources, "games": taken.games,
                }));
                true
            }
            Ok(None) => false,
            Err(error) => {
                eprintln!("setup: {error}");
                false
            }
        }
    }

    /// The lists of every device: see [`crate::shared`]. Whether something
    /// changed here.
    fn share_lists(&self) -> bool {
        let done = self.with_drive(|folder, store| crate::shared::sync(&self.db, folder, store));
        match done {
            Ok(Some(changed)) => changed.any(),
            Ok(None) => false,
            Err(error) => {
                eprintln!("lists: {error}");
                false
            }
        }
    }

    fn refresh_sources(&self) {
        let _one = lock(&self.refreshing);
        if let Err(error) = download_sources::refresh(&self.db, &self.api) {
            eprintln!("sources: {error}");
        }
        say(&json!({ "event": "changed" }));
    }

    fn prefs(&self) -> Value {
        self.db
            .get(keys::USER_PREFERENCES)
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    }

    fn set_pref(&self, name: &str, value: Value) -> Result<(), String> {
        let mut prefs = self.prefs();
        prefs[name] = value;
        self.db
            .put(keys::USER_PREFERENCES, &prefs)
            .map_err(|e| e.to_string())
    }

    fn answer(&self, what: &str, with: &Value) -> Answer {
        match what {
            "state" => Ok(self.state()),
            "home" => self.home(text(with, "list")),
            "search" => self.search(text(with, "text")),
            "options" => self.options(with),
            "start" => self.start_download(with),
            "downloads" => Ok(self.downloads()),
            "pause" | "resume" | "cancel" | "unpack" => self.control(what, with),
            "library" => self.library(),
            "forget" => self.forget(with),
            "plan" => self.plan(with),
            "files" => self.files(with),
            "unattended" => unattended(with),
            "installed" => self.installed(with),
            "choose" => self.choose(with),
            "clean" => self.clean(with),
            "places" => Ok(self.folders()),
            "list" => files::list(&Places::here(), &path_of(with, "path")?),
            "size" => {
                let path = path_of(with, "path")?;
                Ok(json!({ "size": files::size(&path) }))
            }
            "make-folder" => {
                let name = text(with, "name").trim();
                if !files::is_name(name) {
                    return Err("file-name".into());
                }
                let places = Places::here();
                files::list(&places, &path_of(with, "path")?)?;
                std::fs::create_dir(path_of(with, "path")?.join(name))
                    .map_err(|e| e.to_string())?;
                files::list(&places, &path_of(with, "path")?)
            }
            "move" | "copy" | "unpack-file" | "pack" => self.long_work(what, with),
            "hold" | "go-on" => {
                self.hold.store(what == "hold", Ordering::Relaxed);
                Ok(json!({}))
            }
            "stop" => {
                self.halt.store(true, Ordering::Relaxed);
                Ok(json!({}))
            }
            "programs" => {
                let path = Places::here().visible(&path_of(with, "path")?)?;
                Ok(json!({ "programs": programs::list(&path, text(with, "title")) }))
            }
            "shortcuts" => {
                let path = path_of(with, "path")?;
                let path = std::fs::canonicalize(&path).unwrap_or(path);
                Ok(json!({ "shortcuts": files::shortcuts_in(&path, None) }))
            }
            "sweep" => self.sweep(with["deep"].as_bool() == Some(true)),
            "sweep-state" => Ok(json!(&*lock(&self.sweep))),
            "sweep-stop" => {
                self.sweep_halt.store(true, Ordering::Relaxed);
                Ok(json!({}))
            }
            "sweep-clean" => self.sweep_clean(with),
            "rename" => {
                let path = path_of(with, "path")?;
                self.keep_folder(&path)?;
                let name = text(with, "name").trim();
                let (from, now, shortcuts) = files::rename(&Places::here(), &path, name)?;
                self.moved(&from, Some(&now));
                Ok(json!({ "path": now, "shortcuts": shortcuts }))
            }
            "trash" => {
                let paths = paths_of(with)?;
                let (mut gone, mut failed) = (Vec::new(), Vec::new());
                for path in &paths {
                    let done = self
                        .keep_folder(path)
                        .and_then(|()| files::trash(&Places::here(), path, now_ms()));
                    match done {
                        Ok((from, shortcuts)) => {
                            self.moved(&from, None);
                            gone.extend(shortcuts);
                        }
                        Err(error) if paths.len() == 1 => return Err(error),
                        Err(error) => failed.push(json!([
                            path.file_name().map(|n| n.to_string_lossy().into_owned()),
                            error
                        ])),
                    }
                }
                Ok(json!({ "shortcuts": gone, "failed": failed }))
            }
            "bin" => Ok(json!(files::bin(&Places::here()))),
            "restore" => {
                files::restore(&Places::here(), &path_of(with, "id")?)?;
                Ok(json!({}))
            }
            "empty" => {
                let one = path_of(with, "id").ok();
                files::empty(&Places::here(), one.as_deref())?;
                Ok(json!({}))
            }
            "speed" => Ok(self.speed()),
            "record" => self.record(),
            "add-source" => self.add_source(text(with, "url")),
            "remove-source" => {
                download_sources::remove(
                    &self.db,
                    Some(text(with, "id")).filter(|i| !i.is_empty()),
                )
                .map_err(|e| e.to_string())?;
                Ok(self.state())
            }
            "sync" => {
                self.take_setup();
                self.share_lists();
                self.refresh_sources();
                Ok(self.state())
            }
            "folder" => {
                let folder = PathBuf::from(text(with, "path"));
                if !folder.is_absolute() {
                    return Err("no folder".into());
                }
                std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
                self.set_pref("downloadsPath", json!(folder))?;
                Ok(self.state())
            }
            "real-debrid" => {
                self.set_pref("realDebridApiToken", json!(text(with, "token").trim()))?;
                Ok(self.state())
            }
            _ => Err(format!("unknown request: {what}")),
        }
    }

    // ---- what there is

    fn folder(&self) -> PathBuf {
        let prefs = self.prefs();
        let chosen = text(&prefs, "downloadsPath");
        if !chosen.is_empty() {
            return PathBuf::from(chosen);
        }
        dirs::home_dir().unwrap_or_default().join("Games/Game Hub")
    }

    fn state(&self) -> Value {
        let prefs = self.prefs();
        let sources: Vec<Value> = download_sources::stored(&self.db)
            .iter()
            .map(|s| {
                json!({
                    "id": download_sources::id_of(s),
                    "name": s["name"], "url": s["url"],
                    "count": s["downloadCount"],
                    "pending": download_sources::is_pending(s),
                    "status": s["status"],
                })
            })
            .collect();
        let folder = self.folder();
        json!({
            "sources": sources,
            // never the token itself
            "realDebrid": !text(&prefs, "realDebridApiToken").is_empty(),
            "folder": folder,
            "free": free(&folder),
            "places": places(&folder),
        })
    }

    fn cards(&self, list: Value) -> Value {
        let mut games = match list {
            Value::Array(list) => list,
            _ => Vec::new(),
        };
        download_sources::set_names(&self.db, &mut games);
        games
            .iter()
            .filter(|g| text(g, "shop") == "steam")
            .map(|g| {
                json!({
                    "shop": "steam", "objectId": g["objectId"], "title": g["title"],
                    "sources": g["downloadSources"],
                })
            })
            .collect()
    }

    fn home(&self, list: &str) -> Answer {
        let list = match list {
            "hot" | "weekly" | "achievements" => list,
            _ => "hot",
        };
        let query = [("take", "24".to_string()), ("skip", "0".into())];
        let games = self
            .api
            .get(&format!("/catalogue/{list}"), &query, Options::public())
            .map_err(|e| format!("offline: {e:?}"))?;
        Ok(self.cards(games))
    }

    fn search(&self, wanted: &str) -> Answer {
        let query = [
            ("query", wanted.trim().to_string()),
            ("limit", "20".into()),
            ("shop", "steam".into()),
        ];
        let games = self
            .api
            .get("/catalogue/search/suggestions", &query, Options::public())
            .map_err(|e| format!("offline: {e:?}"))?;
        Ok(self.cards(games))
    }

    /// Every download the user's sources have of the game.
    fn repacks(&self, shop: &str, id: &str) -> Vec<Value> {
        let all = download_sources::downloads(&self.db, shop, id);
        repacks::filter_downloadable(all, true, &Downloader::ALL)
    }

    fn ways(&self, repack: &Map<String, Value>) -> Vec<repacks::DownloadOption> {
        let prefs = self.prefs();
        let has = |name: &str| !text(&prefs, name).is_empty();
        let context = OptionsContext {
            real_debrid_token: has("realDebridApiToken"),
            premiumize_token: has("premiumizeApiToken"),
            all_debrid_token: has("allDebridApiToken"),
            torbox_token: has("torBoxApiToken"),
            subscription: false,
        };
        repacks::download_options(repack, &context, &Downloader::ALL)
    }

    fn options(&self, with: &Value) -> Answer {
        let (shop, id) = game_of(with)?;
        let list: Vec<Value> = self
            .repacks(&shop, &id)
            .iter()
            .filter_map(|repack| {
                let ways = self.ways(repack.as_object()?);
                let open: Vec<Downloader> = ways
                    .iter()
                    .filter(|w| w.available)
                    .map(|w| w.downloader)
                    .collect();
                Some(json!({
                    "id": repack["id"], "title": repack["title"],
                    "source": repack["downloadSourceName"],
                    "size": repack["fileSize"], "date": repack["uploadDate"],
                    "best": repacks::default_downloader(&open).map(|d| d as i64),
                    "ways": ways.iter().filter(|w| w.available || w.not_configured).map(|w| json!({
                        "id": w.downloader as i64, "name": w.downloader.name(),
                        "ready": w.available,
                    })).collect::<Vec<_>>(),
                }))
            })
            .collect();
        Ok(json!({
            "options": list,
            "pending": download_sources::stored(&self.db).iter().any(download_sources::is_pending),
        }))
    }

    // ---- downloading

    fn start_download(&self, with: &Value) -> Answer {
        let (shop, object_id) = game_of(with)?;
        let wanted = text(with, "option");
        let repack = self
            .repacks(&shop, &object_id)
            .into_iter()
            .find(|r| text(r, "id") == wanted)
            .ok_or("this download is gone")?;
        let map = repack.as_object().ok_or("no download")?;
        let downloader = with
            .get("way")
            .and_then(Value::as_i64)
            .and_then(Downloader::from_i64)
            .ok_or("no way to download")?;
        let uri = repacks::uri_for(map, downloader).ok_or("no link")?;
        let parts = repack["uriGroups"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_array)
            .find(|g| g.first().and_then(Value::as_str) == Some(uri.as_str()))
            .map(|g| {
                g.iter()
                    .filter_map(|p| p.as_str().map(str::to_string))
                    .collect()
            });
        let key = keys::game(&shop, &object_id);
        if self.is_ours(&key)
            && self.program(&key).is_none()
            && layout::get(&self.db, &key).is_some()
        {
            return Err("already-loading".into());
        }
        let folder = self.folder();
        std::fs::create_dir_all(&folder).map_err(|e| format!("folder: {e}"))?;
        let size = map.get("fileSize").and_then(Value::as_str);
        // the archive and what comes out of it
        if let (Some(size), Some(free)) = (size.and_then(repacks::parse_bytes), free(&folder))
            && size > free
        {
            return Err("disk-full".into());
        }
        lock(&self.now)
            .failed
            .retain(|(id, _)| *id != keys::game(&shop, &object_id));
        let payload = StartPayload {
            title: text(with, "title").into(),
            object_id: object_id.clone(),
            shop: shop.clone(),
            download_path: folder.to_string_lossy().into_owned(),
            downloader,
            uri,
            parts,
            automatically_extract: true,
            automatically_delete_archive_files: true,
            file_size: size.map(str::to_string),
            file_indices: None,
            selected_files_size: None,
        };
        // an entry the library is missing would lose its name
        let _ = library_actions::add_to_library(
            &self.db,
            &self.api,
            &shop,
            &object_id,
            &payload.title,
            None,
        );
        self.set_ours(&key, true)?;
        let started = if self.manager.has_active_download() {
            self.manager.add_game_to_queue(payload)
        } else {
            self.manager.start_game_download(payload)
        };
        if let Err(error) = started {
            let _ = self.set_ours(&key, false);
            return Err(error);
        }
        Ok(self.downloads())
    }

    fn downloads(&self) -> Value {
        let now = lock(&self.now);
        let mut all = layout::all(&self.db);
        let begun = |d: &layout::Download| d.get("timestamp").and_then(Value::as_i64);
        all.sort_by_key(|d| std::cmp::Reverse(begun(d)));
        let mut list: Vec<Value> = all
            .iter()
            // a game that runs from its download is a game now
            .filter(|d| {
                let id = layout::id(d);
                self.is_ours(&id) && !(layout::is_completed_like(d) && self.program(&id).is_some())
            })
            .map(|d| {
                let id = layout::id(d);
                let game: Value = self.db.get_in(keys::GAMES, &id).unwrap_or_default();
                let live = now.progress.as_ref().filter(|p| p.game_id == id);
                let field = |name: &str| d.get(name).cloned().unwrap_or_default();
                let on = |name: &str| field(name).as_bool() == Some(true);
                let unpacking = now.extraction.as_ref().filter(|(of, _)| *of == id);
                let error = now.failed.iter().find(|(of, _)| *of == id);
                json!({
                    "shop": d.get("shop"), "objectId": d.get("objectId"),
                    "title": game["title"],
                    "step": if on("extracting") { "unpacking" }
                        else if layout::is_completed_like(d) { "done" }
                        else if on("awaitingDebrid") { "waiting" }
                        else if layout::is_queued(d) { "queued" }
                        else if layout::is_active_like(d) { "loading" }
                        else { "paused" },
                    "part": unpacking.map(|(_, part)| *part)
                        .or(live.map(|p| p.progress))
                        .or(field("progress").as_f64()),
                    "speed": live.map(|p| p.download_speed),
                    "speeds": live.map(|_| &now.speeds),
                    "peak": live.map(|_| now.peak),
                    "server": live.and_then(|_| hydra_downloads::connections::now()).map(|n| n.0),
                    "links": live.and_then(|_| hydra_downloads::connections::now()).map(|n| n.1),
                    "seeds": live.map(|p| p.num_seeds),
                    "peers": live.map(|p| p.num_peers),
                    "note": live.and_then(|p| {
                        if p.is_reconnecting { Some("reconnecting") }
                        else if p.is_checking_files || p.is_recovering { Some("checking") }
                        else if p.is_downloading_metadata { Some("metadata") }
                        else { None }
                    }),
                    // one file that came unpacked lies in the shared folder
                    "folder": installer::download_folder_path(d)
                        .and_then(|p| if p.is_dir() { Some(p) } else { Some(p.parent()?.to_path_buf()) })
                        .filter(|p| p.is_dir()),
                    "leftMs": live.map(|p| p.time_remaining).filter(|t| t.is_finite() && *t > 0.0),
                    "size": field("fileSize"),
                    "way": field("downloader").as_i64().and_then(Downloader::from_i64)
                        .map(Downloader::name),
                    "error": error.map(|(_, e)| e.clone()),
                    "program": game["executablePath"],
                })
            })
            .collect();
        const ORDER: [&str; 6] = [
            "loading",
            "unpacking",
            "waiting",
            "queued",
            "paused",
            "done",
        ];
        list.sort_by_key(|d| ORDER.iter().position(|step| *step == text(d, "step")));
        json!(list)
    }

    fn control(&self, what: &str, with: &Value) -> Answer {
        let (shop, id) = game_of(with)?;
        let key = keys::game(&shop, &id);
        self.check_ours(&key)?;
        match what {
            "pause" => {
                self.manager.pause_by_id_confirmed(&shop, &id, true);
            }
            "resume" => {
                lock(&self.now).failed.retain(|(of, _)| *of != key);
                self.manager
                    .resume_checked(&shop, &id, "interruptActive", None)
                    .map_err(|e| e.message())?;
            }
            "unpack" => {
                lock(&self.now).failed.retain(|(of, _)| *of != key);
                self.manager.extract_game_download(&key);
            }
            _ => {
                let runs_from_it = self
                    .program(&key)
                    .zip(self.download_folder(&key))
                    .is_some_and(|(program, folder)| program.starts_with(folder));
                if runs_from_it {
                    return Err("not-ours: the game runs from this folder".into());
                }
                self.manager.cancel_by_id(&shop, &id);
                removal::delete_game_folder(&self.db, &key, true)?;
                self.set_ours(&key, false)?;
            }
        }
        Ok(self.downloads())
    }

    // ---- the library

    fn library(&self) -> Answer {
        let games = self
            .db
            .entries::<Value>(keys::GAMES)
            .map_err(|e| e.to_string())?;
        let machine = hub_discovery::machine::Machine::current();
        let shortcuts: Vec<String> = machine
            .and_then(|m| hub_discovery::shortcuts::all(&m.steam_roots))
            .unwrap_or_default()
            .into_iter()
            .map(|s| s.command.to_lowercase())
            .collect();
        let mut list: Vec<Value> = games
            .into_iter()
            .filter(|(_, g)| g["isDeleted"].as_bool() != Some(true) && text(g, "shop") == "steam")
            .map(|(_, g)| {
                let program = text(&g, "executablePath");
                let steams = hub_sync::play::in_steam(Path::new(program));
                let added = !program.is_empty()
                    && shortcuts
                        .iter()
                        .any(|s| s.contains(&program.to_lowercase()));
                json!({
                    "inSteam": steams || added,
                    "shop": g["shop"], "objectId": g["objectId"], "title": g["title"],
                    "program": (!program.is_empty() && Path::new(program).is_file())
                        .then_some(program),
                    "sources": download_sources::names(&self.db, "steam", text(&g, "objectId")),
                })
            })
            .collect();
        list.sort_by_key(|g| text(g, "title").to_lowercase());
        Ok(json!(list))
    }

    /// Out of the library; its files stay.
    fn forget(&self, with: &Value) -> Answer {
        let (shop, id) = game_of(with)?;
        library_actions::update_game_record(&self.db, &keys::game(&shop, &id), |game| {
            game.insert("isDeleted".into(), json!(true));
            game.insert("executablePath".into(), Value::Null);
        })
        .map_err(|e| e.to_string())?;
        Ok(json!({}))
    }

    // ---- installing: Steam runs what this finds

    fn download_folder(&self, key: &str) -> Option<PathBuf> {
        layout::get(&self.db, key)
            .as_ref()
            .and_then(installer::download_folder_path)
    }

    /// What to run for a finished download: `installer`, else the game itself
    /// in `program`, else `programs` for the user to pick from.
    fn plan(&self, with: &Value) -> Answer {
        let (shop, id) = game_of(with)?;
        let key = keys::game(&shop, &id);
        self.check_ours(&key)?;
        let folder = self
            .download_folder(&key)
            .filter(|f| f.exists())
            .ok_or("the download's files are gone")?;
        // one file that is the installer
        if folder.is_file() {
            let is_program = folder
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            return if is_program {
                Ok(json!({ "installer": folder }))
            } else {
                Err("not-unpacked".into())
            };
        }
        let download = layout::get(&self.db, &key);
        if let Some(installer) = installer::find_download_installer(download.as_ref()) {
            return Ok(json!({ "installer": installer }));
        }
        if let Some(program) = executables::search_and_bind(&self.db, &self.api, &shop, &id) {
            return Ok(json!({ "program": program }));
        }
        Ok(json!({ "programs": programs(&[folder]) }))
    }

    /// Every program of a finished download, installers first: the user picks
    /// when the right one wasn't seen.
    fn files(&self, with: &Value) -> Answer {
        let (shop, id) = game_of(with)?;
        let folder = self
            .download_folder(&keys::game(&shop, &id))
            .filter(|f| f.is_dir())
            .ok_or("the download's files are gone")?;
        let is_installer = |path: &Path| {
            let name = path.file_name().map(|n| n.to_string_lossy().to_lowercase());
            name.is_some_and(|n| n.contains("setup") || n.contains("install"))
        };
        let mut files: Vec<PathBuf> = walkdir::WalkDir::new(&folder)
            .max_depth(6)
            .into_iter()
            .flatten()
            .filter(|e| e.file_type().is_file())
            .map(walkdir::DirEntry::into_path)
            .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")))
            .collect();
        files.sort_by_key(|p| (!is_installer(p), p.components().count(), p.clone()));
        files.truncate(MOST_PROGRAMS);
        Ok(json!({ "files": files.iter().map(|p| json!({
            "path": p, "installer": is_installer(p),
        })).collect::<Vec<_>>() }))
    }

    /// After the installer closed: the program it put into the prefix of the
    /// Steam shortcut `app`.
    fn installed(&self, with: &Value) -> Answer {
        let (shop, id) = game_of(with)?;
        let app = with
            .get("app")
            .and_then(Value::as_u64)
            .ok_or("no shortcut")?;
        let since = with.get("since").and_then(Value::as_i64).unwrap_or(0);
        let Some(prefix) = prefix(app) else {
            return Ok(json!({ "programs": [] }));
        };
        let key = keys::game(&shop, &id);
        self.keep_game(with, &key);
        // the user said where
        if let Ok(to) = path_of(with, "to") {
            let programs = programs(&[to]);
            if let [only] = programs.as_slice() {
                return self.bind(&key, only);
            }
            if !programs.is_empty() {
                return Ok(json!({ "programs": programs }));
            }
        }
        // knows the names of the game's programs, for the search below
        executables::fetch_game(&self.api, &shop, &id);
        if installer::search_and_bind_installed_executable(
            &self.db,
            &self.api,
            &shop,
            &id,
            since,
            Some(&prefix),
        ) {
            let game: Value = self.db.get_in(keys::GAMES, &key).unwrap_or_default();
            return Ok(json!({ "program": game["executablePath"] }));
        }
        let own = self.download_folder(&key);
        let folders = installer::folders_changed_since(
            &installer::installer_target_directories("", Some(&prefix)),
            since,
            &own.into_iter().collect::<Vec<_>>(),
        );
        let programs = programs(&folders);
        // one program big enough to be a game needs no question
        if let [only] = programs.as_slice() {
            return self.bind(&key, only);
        }
        Ok(json!({ "programs": programs }))
    }

    fn bind(&self, key: &str, program: &Path) -> Answer {
        library_actions::update_game_record(&self.db, key, |game| {
            game.insert("executablePath".into(), json!(program));
        })
        .map_err(|e| e.to_string())?;
        Ok(json!({ "program": program }))
    }

    fn choose(&self, with: &Value) -> Answer {
        let (shop, id) = game_of(with)?;
        let program = PathBuf::from(text(with, "program"));
        if !program.is_file() {
            return Err("the program is gone".into());
        }
        let key = keys::game(&shop, &id);
        self.keep_game(with, &key);
        self.bind(&key, &program)
    }

    /// The game is installed: what it was installed from isn't needed.
    /// `cleaned` is false when the game runs from the download itself.
    fn clean(&self, with: &Value) -> Answer {
        let (shop, id) = game_of(with)?;
        let key = keys::game(&shop, &id);
        if !self.is_ours(&key) {
            return Ok(json!({ "cleaned": false }));
        }
        let game: Value = self.db.get_in(keys::GAMES, &key).unwrap_or_default();
        let program = std::fs::canonicalize(text(&game, "executablePath"))
            .map_err(|_| "the game isn't installed")?;
        let Some(folder) = self
            .download_folder(&key)
            .and_then(|f| std::fs::canonicalize(f).ok())
        else {
            return Ok(json!({ "cleaned": false }));
        };
        if program.starts_with(&folder) {
            return Ok(json!({ "cleaned": false }));
        }
        removal::delete_game_folder(&self.db, &key, true)?;
        self.set_ours(&key, false)?;
        Ok(json!({ "cleaned": true }))
    }

    /// Why it is slow: see [`crate::speed`]. The download rests meanwhile.
    fn speed(&self) -> Value {
        let (active, size, now) = {
            let state = lock(&self.now);
            let recent: Vec<f64> = state.speeds.iter().rev().take(10).copied().collect();
            let speed = recent.iter().sum::<f64>() / recent.len().max(1) as f64;
            let size = state
                .progress
                .as_ref()
                .and_then(|p| p.download.get("fileSize")?.as_u64());
            (self.manager.active_download_id(), size, speed)
        };
        let address = active
            .as_ref()
            .and_then(|_| hydra_downloads::connections::address());
        let game = active.as_deref().and_then(|id| id.split_once(':'));
        if let Some((shop, id)) = game {
            self.manager.pause_by_id_confirmed(shop, id, true);
        }
        let folder = self.folder();
        let _ = std::fs::create_dir_all(&folder);
        let address = address.as_ref().map(|(url, _)| url.as_str());
        let answer = crate::speed::test(address, size, &folder, now);
        if let Some((shop, id)) = game
            && let Err(error) = self
                .manager
                .resume_checked(shop, id, "interruptActive", None)
        {
            eprintln!("after the speed test: {}", error.message());
        }
        answer
    }

    // ---- the user's folders

    fn folders(&self) -> Value {
        let places = Places::here();
        let chosen = self.folder();
        let mut roots = vec![("Thư mục tải", chosen), ("Máy", places.home.clone())];
        roots.extend(places.drives.iter().map(|d| ("Ổ", d.clone())));
        let machine = hub_discovery::machine::Machine::current();
        let games: Vec<Value> = default_folder()
            .ok()
            .zip(machine)
            .map(|(folder, machine)| hub_sync::patches::targets(&folder, &machine))
            .unwrap_or_default()
            .into_iter()
            .filter(|t| !hub_sync::play::in_steam(&t.dir.join("x")))
            .map(|t| {
                json!({
                    "title": t.title, "path": t.dir, "steam": t.steam,
                    "shortcuts": files::shortcuts_in(
                        &std::fs::canonicalize(&t.dir).unwrap_or(t.dir.clone()), None),
                })
            })
            .collect();
        json!({
            "roots": roots.iter().filter(|(_, p)| p.is_dir()).map(|(name, path)| json!({
                "name": name, "path": path, "free": free(path),
            })).collect::<Vec<_>>(),
            "games": games,
            "moving": lock(&self.moving).as_ref().map(|m| json!({
                "what": m.what, "name": m.name, "done": m.done, "total": m.total,
                "speed": m.speed, "held": self.hold.load(Ordering::Relaxed),
            })),
        })
    }

    /// The folder everything is downloaded into stays where it is.
    fn keep_folder(&self, path: &Path) -> Result<(), String> {
        if self.folder().starts_with(path) {
            return Err("file-kept: games are downloaded into it".into());
        }
        Ok(())
    }

    /// Moving, copying, packing or unpacking, one at a time; [`Self::folders`]
    /// says how far it is. One thing in `path`, or several in `paths`.
    fn long_work(&self, what: &str, with: &Value) -> Answer {
        let paths = paths_of(with)?;
        if what == "move" {
            paths.iter().try_for_each(|p| self.keep_folder(p))?;
        }
        let name = |path: &Path| {
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        {
            let mut moving = lock(&self.moving);
            if moving.is_some() {
                return Err("already-moving".into());
            }
            self.hold.store(false, Ordering::Relaxed);
            self.halt.store(false, Ordering::Relaxed);
            *moving = Some(Moving {
                what: what.into(),
                name: name(&paths[0]),
                ..Moving::default()
            });
        }
        let done = self.work_on(what, with, &paths, &name);
        *lock(&self.moving) = None;
        done
    }

    fn work_on(
        &self,
        what: &str,
        with: &Value,
        paths: &[PathBuf],
        name: &dyn Fn(&Path) -> String,
    ) -> Answer {
        let places = Places::here();
        let both = with["both"].as_bool() == Some(true);
        let to = path_of(with, "to");
        let bytes = matches!(what, "move" | "copy");
        let all: u64 = if bytes && paths.len() > 1 {
            paths.iter().map(|p| files::size(p)).sum()
        } else {
            0
        };
        let mut before = 0;
        let (mut there, mut shortcuts, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        if what == "pack" {
            let tell = |done, total| self.go_on(done, total);
            let now = files::pack(&places, paths, text(with, "ending"), &tell)?;
            return Ok(json!({ "path": now }));
        }
        for path in paths {
            let size = if all > 0 { files::size(path) } else { 0 };
            if let Some(moving) = &mut *lock(&self.moving) {
                moving.name = name(path);
            }
            let tell = |done: u64, total: u64| self.go_on(before + done, all.max(total));
            let done = match what {
                "move" => to
                    .clone()
                    .and_then(|to| files::move_to(&places, path, &to, both, &tell))
                    .map(|(from, now, list)| {
                        self.moved(&from, Some(&now));
                        shortcuts.extend(list);
                        now
                    }),
                "copy" => to
                    .clone()
                    .and_then(|to| files::copy_to(&places, path, &to, &tell)),
                _ => files::unpack(&places, path, to.as_deref().ok(), &tell),
            };
            before += size;
            match done {
                Ok(now) => there.push(now),
                Err(error) if paths.len() == 1 || error == files::STOPPED => {
                    // what went before is where it should be: Steam has to know
                    if there.is_empty() {
                        return Err(error);
                    }
                    failed.push(json!([name(path), error]));
                    break;
                }
                Err(error) => failed.push(json!([name(path), error])),
            }
        }
        Ok(json!({
            "path": there.last(), "paths": there, "shortcuts": shortcuts, "failed": failed,
        }))
    }

    /// Notes how far the work is, and waits while the user holds it. False:
    /// they stopped it.
    fn go_on(&self, done: u64, total: u64) -> bool {
        if let Some(moving) = &mut *lock(&self.moving) {
            moving.hear(done, total);
        }
        let mut held = false;
        while self.hold.load(Ordering::Relaxed) && !self.halt.load(Ordering::Relaxed) {
            held = true;
            std::thread::sleep(Duration::from_millis(200));
        }
        if held && let Some(moving) = &mut *lock(&self.moving) {
            moving.seen = None;
        }
        !self.halt.load(Ordering::Relaxed)
    }

    // ---- what isn't needed any more, on the whole device

    /// What is in use, as this program knows it.
    fn used(&self) -> Result<sweep::Used, String> {
        let folder = default_folder()?;
        let mut session = Session::new(folder)?;
        let machine = session.machine()?;
        let games = self.db.entries::<Value>(keys::GAMES).unwrap_or_default();
        let linked = games
            .iter()
            .filter(|(_, g)| g["isDeleted"].as_bool() != Some(true))
            .map(|(_, g)| (text(g, "title").to_string(), text(g, "executablePath")))
            .filter(|(_, p)| !p.is_empty())
            .map(|(title, p)| (title, PathBuf::from(p)))
            .collect();
        let loading = layout::all(&self.db)
            .iter()
            .filter(|d| {
                layout::is_active_like(d)
                    || layout::is_queued(d)
                    || layout::is_seeding(d)
                    || d.get("status").and_then(Value::as_str) == Some("paused")
                    || d.get("extracting").and_then(Value::as_bool) == Some(true)
            })
            .filter_map(installer::download_folder_path)
            .chain([self.data.clone()])
            .collect();
        sweep::Used::of(&machine, &mut session, linked, loading, self.folder())
    }

    fn sweep(self: &Service, deep: bool) -> Answer {
        {
            let mut now = lock(&self.sweep);
            if now.is_busy() {
                return Err("already-sweeping".into());
            }
            *now = Sweep::begin(sweep::Step::Looking);
        }
        self.sweep_halt.store(false, Ordering::Relaxed);
        let used = match self.used() {
            Ok(used) => used,
            Err(error) => {
                lock(&self.sweep).end(Some(error.clone()));
                return Err(error);
            }
        };
        let (shown, halt) = (self.sweep.clone(), self.sweep_halt.clone());
        std::thread::spawn(move || sweep::look(&Places::here(), &used, deep, &shown, &halt));
        Ok(json!({}))
    }

    fn sweep_clean(&self, with: &Value) -> Answer {
        let paths = paths_of(with)?;
        let items = {
            let mut now = lock(&self.sweep);
            if now.is_busy() {
                return Err("already-sweeping".into());
            }
            let items = now.take(&paths);
            now.step = sweep::Step::Cleaning;
            items
        };
        self.sweep_halt.store(false, Ordering::Relaxed);
        // looked at again: a game may have been added or started since
        let used = match self.used() {
            Ok(used) => used,
            Err(error) => {
                lock(&self.sweep).end(Some(error.clone()));
                return Err(error);
            }
        };
        let (shown, halt) = (self.sweep.clone(), self.sweep_halt.clone());
        let log = default_folder()?.join(sweep::LOG);
        std::thread::spawn(move || {
            sweep::clean(&Places::here(), &used, &items, &log, &shown, &halt);
        });
        Ok(json!({}))
    }

    /// The library follows a folder that went elsewhere, or away.
    fn moved(&self, from: &Path, to: Option<&Path>) {
        let games = self.db.entries::<Value>(keys::GAMES).unwrap_or_default();
        for (key, game) in games {
            let program = Path::new(text(&game, "executablePath"));
            let Ok(below) = program.strip_prefix(from) else {
                continue;
            };
            let program = to.map(|to| to.join(below));
            let _ = library_actions::update_game_record(&self.db, &key, |game| {
                game.insert("executablePath".into(), json!(program));
            });
        }
        for mut download in layout::all(&self.db) {
            if installer::download_folder_path(&download).as_deref() != Some(from) {
                continue;
            }
            match to.and_then(Path::parent) {
                Some(parent) => {
                    download.insert("downloadPath".into(), json!(parent));
                    layout::put(&self.db, &download);
                }
                None => {
                    let id = layout::id(&download);
                    let _ = self.db.delete_in(keys::DOWNLOADS, &id);
                    layout::remove(&self.db, &id, &layout::all(&self.db));
                    let _ = self.set_ours(&id, false);
                }
            }
        }
        say(&json!({ "event": "changed" }));
    }

    /// A program the user picked is a game of the library from now on.
    fn keep_game(&self, with: &Value, key: &str) {
        let known = self.db.get_in::<Value>(keys::GAMES, key);
        if known.is_some_and(|g| g["isDeleted"].as_bool() != Some(true)) {
            return;
        }
        let (shop, id) = (text(with, "shop"), text(with, "objectId"));
        let title = text(with, "title");
        let _ = library_actions::add_to_library(&self.db, &self.api, shop, id, title, None);
    }

    /// Achievements are only written down by a game's stand-in for Steam when
    /// it knows which there are: gives it the list where that is missing.
    /// Says for every game how it stands: `on` now, `was` already, or `none`
    /// when nothing in the game would write them.
    fn record(&self) -> Answer {
        use hydra_core::achievement_game_files::find_steam_settings_directories as settings;
        let folder = default_folder()?;
        let machine = hub_discovery::machine::Machine::current();
        let lists = hub_sync::trophies::all(&folder);
        let mut seen = std::collections::HashSet::new();
        let mut games = Vec::new();
        for place in hub_sync::trophies::places(&folder, machine.as_ref()) {
            let Some(program) = place.executable.filter(|p| p.is_file()) else {
                continue;
            };
            if !seen.insert(program.clone()) {
                continue;
            }
            let there = settings(&program);
            let missing = there
                .iter()
                .filter(|d| !d.join("achievements.json").is_file())
                .count();
            let known = || {
                let own = lists
                    .iter()
                    .find(|g| g.steam == Some(place.steam) && g.complete);
                let own = own.map(|g| {
                    g.trophies
                        .iter()
                        .map(|t| {
                            json!({
                                "name": t.definition.name, "displayName": t.definition.title,
                                "description": t.definition.description,
                                "icon": t.definition.icon, "hidden": t.definition.hidden,
                            })
                        })
                        .collect::<Vec<_>>()
                });
                own.filter(|list| !list.is_empty()).map_or_else(
                    || {
                        let path = format!("/games/steam/{}/achievements", place.steam);
                        self.api
                            .get(&path, &[("language", "en".into())], Options::public())
                            .map(|list| list.as_array().cloned().unwrap_or_default())
                            .map_err(|e| format!("{e:?}"))
                    },
                    Ok,
                )
            };
            if missing > 0 {
                let id = place.steam.to_string();
                hydra_core::achievement_metadata::generate("steam", &id, &program, known, &|| {
                    false
                })?;
            }
            let written = there.iter().all(|d| d.join("achievements.json").is_file());
            games.push(json!({
                "title": place.title, "steam": place.steam,
                "step": if there.is_empty() { "none" }
                    else if missing == 0 { "was" }
                    else if written { "on" }
                    else { "failed" },
            }));
        }
        Ok(json!({ "games": games }))
    }

    fn add_source(&self, url: &str) -> Answer {
        use download_sources::AddError;
        download_sources::add(&self.db, &self.api, url.trim()).map_err(|e| match e {
            AddError::AlreadyAdded => "source-known".to_string(),
            AddError::Failed(error) => format!("source: {error}"),
        })?;
        Ok(self.state())
    }
}

/// The free space of the drive `folder` is, or will be, on.
fn free(folder: &Path) -> Option<u64> {
    let there = folder.ancestors().find(|f| f.exists())?;
    fs2::available_space(there).ok()
}

/// Where games may go: the user's own folder and every other drive.
fn places(chosen: &Path) -> Vec<Value> {
    let mut list = vec![dirs::home_dir().unwrap_or_default().join("Games/Game Hub")];
    let user = |root: &str| {
        std::fs::read_dir(root)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect::<Vec<_>>()
    };
    // /run/media/<drive> or /run/media/<user>/<drive>
    for one in user("/run/media") {
        let below = user(&one.to_string_lossy());
        let is_drive = one.join("steamapps").exists() || one.join("SteamLibrary").exists();
        for drive in if is_drive { vec![one] } else { below } {
            // a drive that can't be written to is no use
            if std::fs::metadata(&drive).is_ok_and(|m| !m.permissions().readonly()) {
                list.push(drive.join("Game Hub"));
            }
        }
    }
    if !list.iter().any(|p| p == chosen) {
        list.insert(0, chosen.to_path_buf());
    }
    list.iter()
        .map(|p| json!({ "path": p, "free": free(p) }))
        .collect()
}

/// How `installer` runs on its own into a folder below `to`: nothing to click.
/// `args` is missing when it is of a kind that can't.
fn unattended(with: &Value) -> Answer {
    let installer = path_of(with, "installer")?;
    if !is_inno(&installer) {
        return Ok(json!({}));
    }
    let Ok(place) = path_of(with, "to") else {
        return Ok(json!({ "can": true }));
    };
    let name: String = text(with, "title")
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.()".contains(c) {
                c
            } else {
                ' '
            }
        })
        .collect();
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() {
        return Err("no name".into());
    }
    let folder = place.join(name);
    let shown = folder.to_string_lossy().to_string();
    // Steam hands the line to a shell
    if shown.contains(['"', '$', '`', '\\', '\n']) {
        return Err("this folder's name can't be used".into());
    }
    std::fs::create_dir_all(&folder).map_err(|e| format!("{shown}: {e}"))?;
    Ok(json!({
        "can": true,
        "to": folder,
        "args": format!(
            "/SILENT /SP- /SUPPRESSMSGBOXES /NOCANCEL /NORESTART /DIR=\"Z:{}\"",
            shown.replace('/', "\\")
        ),
    }))
}

/// Inno Setup, which most installers of games are made with.
fn is_inno(program: &Path) -> bool {
    use std::io::Read;
    const MARKS: [&[u8]; 2] = [b"Inno Setup", b"JR.Inno.Setup"];
    let Ok(file) = std::fs::File::open(program) else {
        return false;
    };
    // its loader is at the start; what it installs may be many gigabytes
    let mut start = Vec::new();
    if file.take(4 << 20).read_to_end(&mut start).is_err() {
        return false;
    }
    MARKS
        .iter()
        .any(|mark| start.windows(mark.len()).any(|w| w == *mark))
}

/// The prefix Steam made for a shortcut, wherever Steam lives.
fn prefix(app: u64) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    [
        ".local/share/Steam",
        ".steam/steam",
        ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    ]
    .iter()
    .map(|root| {
        home.join(root)
            .join(format!("steamapps/compatdata/{app}/pfx"))
    })
    .find(|p| p.is_dir())
}

/// Programs that may be the game, the biggest first.
fn programs(folders: &[PathBuf]) -> Vec<PathBuf> {
    const NOT: &[&str] = &[
        "unins", "setup", "install", "redist", "crash", "vc_", "dxsetup", "dotnet", "report",
        "helper", "touchup", "cleanup", "directx",
    ];
    let mut found: Vec<(u64, PathBuf)> = folders
        .iter()
        .flat_map(|folder| {
            walkdir::WalkDir::new(folder)
                .max_depth(6)
                .into_iter()
                .flatten()
                .filter(|e| e.file_type().is_file())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    let below = e.path().strip_prefix(folder).ok()?.to_string_lossy();
                    (name.ends_with(".exe")
                        && !NOT.iter().any(|word| name.contains(word))
                        && !executables::is_redistributable_path(&below))
                    .then(|| (e.metadata().map_or(0, |m| m.len()), e.into_path()))
                })
                .collect::<Vec<_>>()
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    found.truncate(MOST_PROGRAMS);
    found.into_iter().map(|(_, path)| path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_games_program_comes_before_the_small_ones() {
        let root = tempfile::tempdir().unwrap();
        let write = |name: &str, size: usize| {
            let path = root.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, vec![0; size]).unwrap();
        };
        write("Game/unins000.exe", 900);
        write("Game/launcher.exe", 10);
        write("Game/bin/Game.exe", 500);
        write("Game/_CommonRedist/vc.exe", 800);
        write("Game/readme.txt", 1000);
        let names: Vec<String> = programs(&[root.path().join("Game")])
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["Game.exe", "launcher.exe"]);
    }
}
