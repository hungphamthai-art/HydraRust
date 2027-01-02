//! `gamehub-sync`: the save sync without a window, for the Decky plugin. The
//! app itself uses the library.
//!
//! ```text
//! gamehub-sync status | sync [game]           what each save is; bring all up to date
//! gamehub-sync choose <game> <system> [id]    settle a conflict or bring a version back
//! gamehub-sync pin <version> on|off [note]    keep a version for good
//! gamehub-sync keep [count]                   how many are kept without that
//! gamehub-sync compare <game> <system> <version> <version>
//! gamehub-sync confirm|ignore <game>
//! gamehub-sync connect [client_secret.json]   sign in to Google Drive
//! gamehub-sync folders <game> [path]...       its save is these; none: find it again
//! gamehub-sync find <game> | finding | stop-finding   find it while it is played
//! gamehub-sync copy <game> <prefix>           which of several saves is the game's
//! gamehub-sync repair [plan|undo]             places wrongly taken for a save
//! gamehub-sync clean [path]...                list old prefixes and shaders; delete
//! gamehub-sync live                           how the running sync goes on
//! gamehub-sync watch                          sync when games close
//! gamehub-sync timeline [delete <id>...]      what was played, on every device
//! gamehub-sync timeline settings [on|off on|off]   count play time; note syncs
//! gamehub-sync scan [last]                    look at everything, for a report
//! gamehub-sync trophies [scan]                achievements; look for them now
//! gamehub-sync trophies mark <title> <steam|-> <name> on|off   by hand
//! gamehub-sync patches                        translations here and in Drive
//! gamehub-sync patches before|found <dir>     what an installer changes
//! gamehub-sync patches send <title> <steam|-> <dir>    the newest group
//! gamehub-sync patches install <id> <dir> keep|replace
//! gamehub-sync patches switch <dir> on|off; delete <id>; uninstall <dir>
//! gamehub-sync track                          only count play time
//! ```
//!
//! Options: `--json`, `--home DIR`, `--state DIR`, `--store DIR` (a folder
//! instead of Google Drive), `--name NAME`, `--in-use ID,ID` (never cleaned).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use hub_discovery::machine::Machine;
use hub_discovery::process;
use hub_sync::accounts;
use hub_sync::check;
use hub_sync::clean;
use hub_sync::companion::{Arrivals, Closed, Companion, Finished, Note, settle, sync_games};
use hub_sync::engine::{Outcome, Phase, Status, live};
use hub_sync::epic;
use hub_sync::finder;
use hub_sync::guard;
use hub_sync::model::{Result, read_json};
use hub_sync::near::Near;
use hub_sync::patches::{self, Moving};
use hub_sync::pins;
use hub_sync::play::{self, Games, Tracker};
use hub_sync::session::{Session, cached, computer_name, default_folder};
use hub_sync::trace;
use hub_sync::{milestones, outside, packs, repair, report, support, trophies};
use serde_json::json;

const LEARN_AFTER: Duration = Duration::from_secs(90);
const LEARN_EVERY: Duration = Duration::from_secs(12 * 60 * 60);
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// Entries of the history the page gets.
const SHOWN: usize = 300;
const CONSOLES_EVERY: Duration = Duration::from_secs(3);
const SYNC_EVERY: Duration = Duration::from_secs(10 * 60);
const GAMES_AGE: Duration = Duration::from_secs(60);
/// Another sync on this device may take minutes.
const BUSY_RETRIES: usize = 60;
/// Steam's own cloud and the game's last writes come first.
/// A game that seems to be closed is looked at again this soon.
const SOON: Duration = Duration::from_millis(1_200);
const NEAR_EVERY: Duration = Duration::from_secs(5 * 60);
const AFTER_GAME: Duration = Duration::from_secs(3);
/// Then until its save stays the same this long, and no longer than that.
const SETTLE_EVERY: Duration = Duration::from_secs(1);
const SETTLE_MOST: Duration = Duration::from_secs(30);
/// What the other devices sent is looked for this often: it should be here
/// before the user is.
const NEWS_EVERY: Duration = Duration::from_secs(60);

#[derive(Default)]
struct Options {
    words: Vec<String>,
    json: bool,
    home: Option<PathBuf>,
    state: Option<PathBuf>,
    store: Option<PathBuf>,
    name: Option<String>,
    in_use: Vec<String>,
}

fn options() -> Result<Options> {
    let mut out = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg}: missing value"));
        match arg.as_str() {
            "--json" => out.json = true,
            "--home" => out.home = Some(value()?.into()),
            "--state" => out.state = Some(value()?.into()),
            "--store" => out.store = Some(value()?.into()),
            "--in-use" => out.in_use = value()?.split(',').map(str::to_string).collect(),
            "--name" => out.name = Some(value()?),
            _ if arg.starts_with("--") => return Err(format!("unknown option {arg}")),
            _ => out.words.push(arg),
        }
    }
    Ok(out)
}

struct App {
    options: Options,
    session: Session,
}

impl App {
    fn new(options: Options) -> Result<App> {
        let folder = match &options.state {
            Some(folder) => folder.clone(),
            None => default_folder()?,
        };
        let mut session = Session::new(folder)?;
        session.home = options.home.clone();
        session.store = options.store.clone();
        session.name = options.name.clone();
        Ok(App { options, session })
    }

    fn connect(&self, file: Option<&str>) -> Result<()> {
        let file = file
            .map(PathBuf::from)
            .or_else(Session::find_client)
            .ok_or("no client_secret….json in the Downloads folder")?;
        self.session.connect(&file, |url| {
            println!("{}", json!({ "open": url }));
            let _ = std::io::stdout().flush();
        })
    }

    /// Counts how long games are played, on a thread of its own: a sync takes
    /// minutes.
    fn track(&self) -> Arc<AtomicBool> {
        let played = Arc::new(AtomicBool::new(false));
        let tell = played.clone();
        let folder = self.session.folder.clone();
        let home = self.session.home.clone();
        std::thread::spawn(move || {
            Tracker::new(&folder).follow(
                || match &home {
                    Some(home) => Some(Machine::linux(home)),
                    None => Machine::current(),
                },
                || {
                    tell.store(true, Ordering::Relaxed);
                    println!("{}", json!({ "played": true }));
                    let _ = std::io::stdout().flush();
                },
                |news| {
                    println!("{}", json!({ "reached": news }));
                    let _ = std::io::stdout().flush();
                },
                |one| {
                    println!("{}", json!({ "support": one }));
                    let _ = std::io::stdout().flush();
                },
            );
        });
        played
    }

    /// Every game's list of achievements, and what of it was reached, without
    /// being asked.
    fn learn(&self) {
        self.follow_consoles();
        let folder = self.session.folder.clone();
        let home = self.session.home.clone();
        std::thread::spawn(move || {
            // the saves come first
            std::thread::sleep(LEARN_AFTER);
            rest::behind_games();
            loop {
                // the computer is the game's while one runs
                while play::is_running(&folder) {
                    std::thread::sleep(GAMES_AGE);
                }
                let machine = match &home {
                    Some(home) => Some(Machine::linux(home)),
                    None => Machine::current(),
                };
                // without a network what is known does
                let _ = packs::fetch(&folder);
                let _ = trophies::learn_all(&folder, machine.as_ref());
                for news in trophies::scan(&folder, machine.as_ref()).unwrap_or_default() {
                    println!("{}", json!({ "reached": news }));
                    let _ = std::io::stdout().flush();
                }
                drop(machine);
                rest::give_back();
                std::thread::sleep(LEARN_EVERY);
            }
        });
    }

    /// Trophies of emulators, when their files change. Without an emulator
    /// this looks at a few folders that aren't there.
    fn follow_consoles(&self) {
        let folder = self.session.folder.clone();
        let home = self.session.home.clone();
        std::thread::spawn(move || {
            let Some(home) = home.or_else(|| Machine::current()?.home) else {
                return;
            };
            let mut seen = None;
            loop {
                let now = outside::changed(&home).max(epic::changed(&home));
                if now != seen {
                    seen = now;
                    let mut list = outside::all(&[], Some(&home));
                    list.extend(epic::read(&folder, &[], Some(&home)));
                    for news in trophies::take_in(&folder, &list).unwrap_or_default() {
                        println!("{}", json!({ "reached": news }));
                        let _ = std::io::stdout().flush();
                    }
                }
                std::thread::sleep(if now.is_some() {
                    CONSOLES_EVERY
                } else {
                    CONSOLES_EVERY * 20
                });
            }
        });
    }

    fn steam_roots(&self) -> Vec<PathBuf> {
        match &self.session.home {
            Some(home) => Some(Machine::linux(home)),
            None => Machine::current(),
        }
        .map(|m| m.steam_roots)
        .unwrap_or_default()
    }

    fn scan(&mut self, asking: bool) -> Result<()> {
        self.session.machine()?;
        let machine = match &self.session.home {
            Some(home) => Some(Machine::linux(home)),
            None => Machine::current(),
        };
        let news = report::scan(&mut self.session, machine.as_ref(), asking, &|now| {
            println!("{}", json!({ "scan": now }));
            let _ = std::io::stdout().flush();
        })?;
        for one in news {
            println!("{}", json!({ "reached": one }));
        }
        let _ = std::io::stdout().flush();
        Ok(())
    }

    fn watch(&mut self) -> Result<()> {
        let played = self.track();
        self.learn();
        let mut companion = Companion::default();
        let mut games = Games::default();
        let mut read: Option<Instant> = None;
        let mut next = Instant::now();
        let mut news_next = Instant::now();
        let mut looked = Instant::now();
        let mut arrivals = Arrivals::default();
        let mut near: Option<Arc<Near>> = None;
        let mut near_next = Instant::now();
        let mut begun = false;
        self.session.hours_later = true;
        let mut traces = trace::News::from_now();
        let home = self.session.home.clone();
        let tell = |note: &Note| {
            println!("{}", json!({ "game": note }));
            let _ = std::io::stdout().flush();
        };
        loop {
            let near_news = near.as_ref().map(|n| n.arrived()).unwrap_or_default();
            if near_news.is_empty() {
                std::thread::sleep(if companion.is_closing() {
                    SOON
                } else {
                    LOOK_EVERY
                });
            }
            for news in traces.next(&self.session.folder) {
                println!("{}", json!({ "trace": news }));
                let _ = std::io::stdout().flush();
            }
            let fresh = read.is_none_or(|t| t.elapsed() > GAMES_AGE);
            if fresh {
                let machine = match &home {
                    Some(home) => Some(Machine::linux(home)),
                    None => Machine::current(),
                };
                games = Games::of(&self.session.folder, machine);
                read = Some(Instant::now());
            }
            let connected = self.session.is_connected();
            // an error is not "the game closed"
            let all = process::list()?;
            let closed = if connected {
                companion.look(&mut self.session, &all, &games, &tell)
            } else {
                Vec::new()
            };
            if played.swap(false, Ordering::Relaxed)
                && connected
                && let Err(error) = self.session.sync_history()
            {
                // the next sync tries again
                println!("{}", json!({ "error": error }));
            }
            if !connected {
                continue;
            }
            // a game needs the memory more; what comes up meanwhile reads it
            // again, and is over long before the next look
            if companion.is_playing() && looked.elapsed() > GAMES_AGE {
                looked = Instant::now();
                if self.session.rest() {
                    rest::give_back();
                }
            }
            for sent in companion.send(&mut self.session) {
                match sent {
                    Ok(title) => println!("{}", json!({ "sent": title })),
                    Err(error) => println!("{}", json!({ "offline": error })),
                }
                let _ = std::io::stdout().flush();
            }
            if near.is_none() && near_next <= Instant::now() {
                near_next = Instant::now() + NEAR_EVERY;
                near = self.session.meet(cfg!(target_os = "linux")).ok();
                if let Some(near) = near.clone() {
                    guard_power(&self.session, near);
                }
            }
            let mut due: Vec<String> = closed.iter().filter_map(|c| c.game.clone()).collect();
            if !due.is_empty() {
                std::thread::sleep(AFTER_GAME);
                let places: Vec<PathBuf> = closed.iter().flat_map(|c| c.places.clone()).collect();
                settle(&places, SETTLE_EVERY, SETTLE_MOST);
            }
            // a game closed is a job of its own: what is said of it can't be
            // taken for another's
            let jobs: Vec<(Closed, String)> = closed
                .into_iter()
                .map(|c| (c, uuid::Uuid::new_v4().simple().to_string()))
                .collect();
            for (closed, job) in &jobs {
                println!(
                    "{}",
                    json!({ "job": { "session": closed.session, "job": job, "game": closed.game,
                            "title": closed.title, "status": "uploading" } })
                );
            }
            due.extend(near_news);
            if !std::mem::replace(&mut begun, true) {
                // it went off without a word the last time
                due.extend(guard::unsent(&self.session.folder));
            }
            let mut everything = false;
            if !companion.is_playing() {
                if fresh {
                    let more = companion.due(&mut self.session, &games);
                    everything = more.all;
                    due.extend(more.games);
                }
                if !everything && Instant::now() >= next {
                    next = Instant::now() + SYNC_EVERY;
                    // what was played on the other devices meanwhile
                    if let Ok(true) = self.session.sync_history() {
                        println!("{}", json!({ "hours": true }));
                        let _ = std::io::stdout().flush();
                        report::lay_out(&self.session.folder);
                    }
                    // the user pressed it on another device
                    if report::is_asked(&self.session.folder)
                        && let Err(error) = self.scan(false)
                    {
                        println!("{}", json!({ "error": error }));
                    }
                }
                if !everything && Instant::now() >= news_next {
                    news_next = Instant::now() + NEWS_EVERY;
                    match self.session.news() {
                        Ok(news) => due.extend(news),
                        Err(error) => println!("{}", json!({ "offline": error })),
                    }
                }
            }
            due.sort();
            due.dedup();
            if !everything && due.is_empty() {
                // a game no list has: nothing is synced, and that is said
                for (closed, job) in &jobs {
                    let nothing = Ok(Outcome::default());
                    println!(
                        "{}",
                        json!({ "finished": Finished::of(closed, job, &nothing) })
                    );
                }
                let _ = std::io::stdout().flush();
                continue;
            }
            let mut result = Err(String::new());
            for _ in 0..BUSY_RETRIES {
                result = if everything {
                    self.session.sync(None, true)
                } else {
                    sync_games(&mut self.session, &due)
                };
                // the page is at it: right after it
                match &result {
                    Err(error) if error.starts_with("busy:") => std::thread::sleep(LOOK_EVERY),
                    _ => break,
                }
            }
            for (closed, job) in &jobs {
                println!(
                    "{}",
                    json!({ "finished": Finished::of(closed, job, &result) })
                );
            }
            match result {
                Ok(outcome) => println!(
                    "{}",
                    json!({
                        "uploaded": outcome.uploaded,
                        "restored": arrivals.new_ones(&outcome.restored),
                        "conflicts": titles(&outcome, Status::Conflict),
                        "found": outcome
                            .without_saves
                            .iter()
                            .filter(|m| !m.suggested.is_empty())
                            .map(|m| m.title.as_str())
                            .collect::<Vec<_>>(),
                        "offline": outcome.offline,
                    })
                ),
                Err(error) => println!("{}", json!({ "error": error })),
            }
            let _ = std::io::stdout().flush();
            if let Err(error) = self.session.sync_history() {
                println!("{}", json!({ "offline": error }));
            }
            rest::give_back();
        }
    }
}

/// What a program that waits behind every game owes them.
mod rest {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    mod system {
        unsafe extern "C" {
            fn malloc_trim(pad: usize) -> i32;
            fn setpriority(which: i32, who: u32, priority: i32) -> i32;
        }
        /// Only the thread that asks, as Linux counts them.
        const PROCESS: i32 = 0;
        const LOW: i32 = 15;

        pub fn give_back() {
            // SAFETY: it takes no pointer, and any thread may call it.
            unsafe { malloc_trim(0) };
        }

        pub fn behind_games() {
            // SAFETY: numbers only; that it is refused changes nothing.
            unsafe { setpriority(PROCESS, 0, LOW) };
        }
    }
    #[cfg(not(all(target_os = "linux", target_env = "gnu")))]
    mod system {
        pub fn give_back() {}
        pub fn behind_games() {}
    }
    /// This thread works only when nobody else wants to.
    pub use system::behind_games;
    /// Gives the memory that a big piece of work needed to the system again.
    pub use system::give_back;
}

/// Sends what was played before the computer sleeps or goes off.
#[cfg(target_os = "linux")]
fn guard_power(session: &Session, near: Arc<Near>) {
    let (folder, home) = (session.folder.clone(), session.home.clone());
    let (store, name) = (session.store.clone(), session.name.clone());
    std::thread::spawn(move || {
        let done = guard::before_power_goes(|| {
            let Ok(mut session) = Session::new(folder.clone()) else {
                return;
            };
            session.home.clone_from(&home);
            session.store.clone_from(&store);
            session.name.clone_from(&name);
            session.near = Some(near.clone());
            // a sync that runs has the save already, or is about to
            session.send_unsent();
        });
        if let Err(error) = done {
            eprintln!("power: {error}");
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn guard_power(_session: &Session, _near: Arc<Near>) {}

fn titles(outcome: &Outcome, status: Status) -> Vec<&str> {
    outcome
        .games
        .iter()
        .filter(|g| g.status == status)
        .map(|g| g.title.as_str())
        .collect()
}

fn show(outcome: &Outcome) {
    for game in &outcome.games {
        println!(
            "{} [{}] {:?}{}",
            game.title,
            game.system,
            game.status,
            game.message
                .as_deref()
                .map_or_else(String::new, |m| format!(" ({m})"))
        );
    }
    if let Some(error) = &outcome.offline {
        println!("offline: {error}");
    }
}

/// A line a second at most: how a transfer goes on.
fn tell_moving() -> impl FnMut(Moving) {
    let mut last: Option<(&str, Instant)> = None;
    move |moving| {
        let same = last.is_some_and(|(step, time)| {
            step == moving.step && time.elapsed() < Duration::from_millis(900)
        });
        if !same {
            last = Some((moving.step, Instant::now()));
            println!("{}", json!({ "moving": moving }));
            let _ = std::io::stdout().flush();
        }
    }
}

/// What is in Drive with where it would go, and what is installed.
fn patches_page(app: &mut App) -> Result<()> {
    let folder = app.session.folder.clone();
    let installed: Vec<_> = patches::installed(&folder)
        .into_iter()
        .map(|one| {
            json!({ "title": one.title, "dir": one.dir, "on": one.on, "kept": one.kept,
                    "busy": one.busy, "size": one.size, "files": one.files.len(),
                    "installedMs": one.installed_ms })
        })
        .collect();
    let offered = if app.session.is_connected() {
        patches::offered(&folder, app.session.open_store()?.as_ref())
    } else {
        Ok(Vec::new())
    };
    let (offered, error) = match offered {
        Ok(list) => (list, None),
        Err(error) => (Vec::new(), Some(error)),
    };
    let targets = if offered.is_empty() {
        Vec::new()
    } else {
        let machine = app.session.machine()?;
        patches::targets(&folder, &machine)
    };
    let offered: Vec<_> = offered
        .iter()
        .map(|p| {
            json!({ "id": p.id, "title": p.title, "steam": p.steam, "device": p.device,
                    "createdMs": p.created_ms, "size": p.size, "files": p.files.len(),
                    "matches": patches::matches(p, &targets) })
        })
        .collect();
    println!(
        "{}",
        json!({ "installed": installed, "offered": offered, "error": error })
    );
    Ok(())
}

fn run(app: &mut App) -> Result<()> {
    let words = app.options.words.clone();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let print = |app: &App, outcome: Outcome| -> Result<()> {
        if app.options.json {
            println!(
                "{}",
                serde_json::to_string(&outcome).map_err(|e| e.to_string())?
            );
        } else {
            show(&outcome);
        }
        Ok(())
    };
    match words.as_slice() {
        ["info"] => {
            println!(
                "{}",
                json!({
                    "connected": app.session.is_connected(),
                    "device": app.options.name.clone().unwrap_or_else(computer_name),
                    "folder": app.session.folder,
                })
            );
            Ok(())
        }
        // for the page, also while another process syncs
        // what a paired PC knows this device by: made once, kept here alone
        ["device-key", dir] => {
            let made = rcgen::generate_simple_self_signed(vec!["gamehub-device".to_string()])
                .map_err(|e| e.to_string())?;
            let dir = Path::new(dir);
            let own = |name: &str, text: String| {
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create_new(true);
                #[cfg(unix)]
                std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
                options
                    .open(dir.join(name))
                    .and_then(|mut file| file.write_all(text.as_bytes()))
                    .map_err(|e| format!("device-key: {e}"))
            };
            own("device.key", made.signing_key.serialize_pem())?;
            own("device.crt", made.cert.pem())?;
            println!("{}", json!({ "ok": true }));
            Ok(())
        }
        ["live"] => {
            let (running, mut live) = live(&app.session.folder);
            // between two syncs: what is known of every game
            if !running || live.phase == Phase::Done {
                live.phase = Phase::Done;
                live.outcome = cached(&app.session.folder).checked().outcome;
            }
            println!("{}", json!({ "running": running, "live": live }));
            Ok(())
        }
        ["status"] => {
            let outcome = app.session.sync(None, false)?;
            print(app, outcome)
        }
        ["status", game] => {
            let outcome = app.session.sync(Some(game), false)?;
            print(app, outcome)
        }
        ["sync"] => {
            let outcome = app.session.sync(None, true)?;
            print(app, outcome)
        }
        ["sync", game] => {
            let outcome = app.session.sync(Some(game), true)?;
            print(app, outcome)
        }
        ["pin", id, on @ ("on" | "off"), note @ ..] => {
            pins::set(&app.session.folder, id, *on == "on", &note.join(" "))
        }
        ["keep", count] => {
            let count = count.parse().map_err(|_| "how many?")?;
            pins::set_count(&app.session.folder, count)
        }
        ["keep"] => {
            println!(
                "{}",
                json!({ "keep": pins::all(&app.session.folder).count() })
            );
            Ok(())
        }
        ["compare", game, system, older, newer] => {
            let found = app
                .session
                .with_engine(|e| e.compare(game, system, older, newer))?;
            println!("{}", json!(found));
            Ok(())
        }
        // what is in a version, and where it would go; a third word says where
        // instead, as JSON
        ["inside", game, system, id, aim @ ..] => {
            let aim = aim_of(aim)?;
            let found = app
                .session
                .with_engine(|e| e.look_into(game, system, id, &aim))?;
            println!("{}", json!(found));
            Ok(())
        }
        ["choose-into", game, system, id, aim] => {
            let aim = aim_of(&[*aim])?;
            app.session
                .with_engine(|e| e.choose_into(game, system, id, &aim))
        }
        ["choose", game, system] => app.session.choose(game, system, None),
        ["choose", game, system, id] => app.session.choose(game, system, Some(id)),
        ["confirm", games @ ..] if !games.is_empty() => games
            .iter()
            .try_for_each(|game| app.session.link(game, true)),
        // the folders and files that are its save; none: find them again
        ["folders", game, paths @ ..] => app
            .session
            .set_folders(game, paths.iter().map(PathBuf::from).collect()),
        ["learn-save", game, system, version, since, token] => {
            let since = since
                .parse::<u64>()
                .map_err(|_| "invalid learning session")?;
            let preview = app.session.with_engine(|e| {
                e.learn_save(
                    game,
                    system,
                    version,
                    since,
                    (*token != "-").then_some(*token),
                )
            })?;
            println!("{}", json!(preview));
            Ok(())
        }
        ["find", game] => finder::find(&mut app.session, game, |_| {}).map(|_| ()),
        ["finding"] => {
            println!("{}", json!(finder::finding(&app.session.folder)));
            Ok(())
        }
        ["stop-finding"] => {
            finder::stop(&app.session.folder);
            Ok(())
        }
        // which of several prefixes has the game's save
        ["copy", game, prefix] => app.session.use_copy(game, Path::new(prefix)),
        // a save under one account's number goes under another's
        ["ids", game] => {
            println!("{}", json!({ "ids": app.session.ids(game) }));
            Ok(())
        }
        ["carry", game, from, to] => app.session.carry(game, Path::new(from), Path::new(to)),
        // the save that is synced goes to every place of the game here
        ["share", game] => {
            let count = app.session.share(game)?;
            println!("{}", json!({ "places": count }));
            Ok(())
        }
        ["clean"] => {
            let more = app.options.in_use.clone();
            let list = app.session.with_engine(|e| clean::list(e, &more))?;
            println!("{}", json!({ "junk": list }));
            Ok(())
        }
        ["clean", paths @ ..] => {
            let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
            let more = app.options.in_use.clone();
            let done = app
                .session
                .with_engine(|e| clean::delete(e, &paths, &more))?;
            println!("{}", json!(done));
            Ok(())
        }
        ["import", backup, game @ ..] if game.len() < 2 => {
            let only = game.first().copied();
            let done = app.session.import(Path::new(backup), only)?;
            println!("{}", json!(done));
            Ok(())
        }
        ["traces"] => {
            let folder = &app.session.folder;
            let mut list = trace::all(folder);
            list.reverse();
            // a backup that was cleared away can't be put back
            for entry in &mut list {
                if let Some(backup) = &entry.backup
                    && !trace::backups(folder, &entry.game).contains(backup)
                {
                    entry.backup = None;
                }
            }
            println!("{}", json!({ "traces": list }));
            Ok(())
        }
        // what was unlinked, what would be, and all of it back
        ["repair"] => {
            println!("{}", json!({ "repair": repair::last(&app.session.folder) }));
            Ok(())
        }
        ["repair", "plan"] => {
            let state = read_json(&app.session.folder.join("state.json"))?.unwrap_or_default();
            println!("{}", json!({ "plan": repair::plan(&state) }));
            Ok(())
        }
        ["repair", "undo"] => {
            let folder = app.session.folder.clone();
            let back = app
                .session
                .with_engine(|e| repair::undo(&folder, &mut e.state))?;
            println!("{}", json!({ "back": back }));
            Ok(())
        }
        ["take-back", game, backup] => app.session.take_back(game, backup),
        ["ignore", game] => app.session.link(game, false),
        ["drive-check"] => {
            let store = app.session.open_store()?;
            let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
            let src = tmp.path().join("upload");
            let dst = tmp.path().join("readback");
            std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
            std::fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
            let name = format!("{}.json", uuid::Uuid::new_v4());
            let data = json!({"check":uuid::Uuid::new_v4().to_string()}).to_string();
            std::fs::write(src.join(&name), &data).map_err(|e| e.to_string())?;
            store.push_new(&src, "diagnostics")?;
            let result = store.fetch("diagnostics", std::slice::from_ref(&name), &dst);
            let verified = std::fs::read_to_string(dst.join(&name)).is_ok_and(|v| v == data);
            let cleaned = store.remove(&format!("diagnostics/{name}")).is_ok();
            result?;
            if !verified {
                return Err("drive-readback".into());
            }
            println!("{}", json!({"verified":true,"cleaned":cleaned}));
            Ok(())
        }
        ["connect"] => app.connect(None),
        ["connect", file] => app.connect(Some(file)),
        ["watch"] => app.watch(),
        // only the history: the user turned the sync off
        ["track"] => {
            app.track();
            loop {
                std::thread::park();
            }
        }
        ["patches"] => patches_page(app),
        ["patches", "before", dir] => {
            let files = patches::remember(&app.session.folder, Path::new(dir))?;
            println!("{}", json!({ "files": files }));
            Ok(())
        }
        ["patches", "found", dir] => {
            let found = patches::found(&app.session.folder, Path::new(dir))?;
            println!("{}", json!(found));
            Ok(())
        }
        ["patches", "send", title, steam, dir] => {
            let target = patches::Target {
                title: title.to_string(),
                steam: steam.parse().ok(),
                dir: dir.into(),
            };
            let folder = app.session.folder.clone();
            let found = patches::found(&folder, &target.dir)?;
            let group = found.groups.first().ok_or("nothing changed")?;
            let paths: Vec<String> = group.files.iter().map(|f| f.0.clone()).collect();
            let device = app.options.name.clone().unwrap_or_else(computer_name);
            let store = app.session.open_store()?;
            let done = patches::send(
                &folder,
                store.as_ref(),
                &target,
                &paths,
                &group.removed,
                &device,
                &mut tell_moving(),
            )?;
            println!("{}", json!({ "id": done.id, "size": done.size }));
            Ok(())
        }
        ["patches", "install", id, dir, keep] => {
            let store = app.session.open_store()?;
            let folder = app.session.folder.clone();
            let list = patches::offered(&folder, store.as_ref())?;
            let package = list
                .iter()
                .find(|p| p.id == *id)
                .ok_or("this package is no longer in Drive")?;
            let (one, left) = patches::install(
                &folder,
                store.as_ref(),
                package,
                Path::new(dir),
                *keep == "keep",
                &mut tell_moving(),
            )?;
            println!("{}", json!({ "installed": one.title, "left": left }));
            Ok(())
        }
        ["patches", "switch", dir, on] => patches::switch(Path::new(dir), *on == "on").map(|_| ()),
        ["patches", "delete", id] => patches::delete(app.session.open_store()?.as_ref(), id),
        ["patches", "uninstall", dir] => patches::uninstall(&app.session.folder, Path::new(dir)),
        ["timeline"] => {
            let entries = play::history(&app.session.folder);
            let shown: Vec<_> = entries
                .iter()
                .filter(|e| e.event.kind != play::Kind::Earlier)
                .take(SHOWN)
                .collect();
            println!(
                "{}",
                json!({ "summary": play::summary(&entries), "entries": shown })
            );
            Ok(())
        }
        ["scan"] => app.scan(true),
        ["scan", "hand-in", name, file] => {
            report::hand_in(&app.session, name, Path::new(file))?;
            println!("{}", json!({ "sent": true }));
            Ok(())
        }
        ["scan", "last"] => {
            println!("{}", json!({ "scan": report::last(&app.session.folder) }));
            Ok(())
        }
        ["trophies"] => {
            let games = trophies::all(&app.session.folder);
            let marks = milestones::all(&play::history(&app.session.folder), &games);
            println!(
                "{}",
                json!({
                    "games": games,
                    "epic": epic::named(&app.session.folder, &app.steam_roots()),
                    "milestones": marks,
                })
            );
            Ok(())
        }
        // looks at every game now: also what was reached long ago
        ["trophies", "scan"] => {
            app.session.machine()?;
            let machine = match &app.session.home {
                Some(home) => Some(Machine::linux(home)),
                None => Machine::current(),
            };
            // with the lists more files can be told apart
            let learned = trophies::learn_all(&app.session.folder, machine.as_ref());
            let news = trophies::scan(&app.session.folder, machine.as_ref())?;
            println!("{}", json!({ "news": news, "lists": learned.err() }));
            Ok(())
        }
        // which games' achievements are read, and how
        ["trophies", "support"] => {
            let machine = match &app.session.home {
                Some(home) => Some(Machine::linux(home)),
                None => Machine::current(),
            };
            let games = support::all(&app.session.folder, machine.as_ref());
            println!("{}", json!({ "games": games }));
            Ok(())
        }
        ["trophies", "export", dir] => {
            let file = trophies::export(&app.session.folder, Path::new(dir))?;
            println!("{}", json!({ "file": file }));
            Ok(())
        }
        // a pack somebody made
        ["trophies", "import", file] => {
            let title = packs::import(&app.session.folder, Path::new(file))?;
            let news = trophies::scan_packs(&app.session.folder);
            println!("{}", json!({ "title": title, "news": news }));
            Ok(())
        }
        // what Steam says of its own games: a list as JSON
        ["trophies", "steam", list] => {
            let list: Vec<trophies::FromSteam> =
                serde_json::from_str(list).map_err(|e| e.to_string())?;
            let count = trophies::from_client(&app.session.folder, &app.steam_roots(), list)?;
            println!("{}", json!({ "count": count }));
            Ok(())
        }
        // whether playing it now will bring them
        ["trophies", "check", title, steam] => {
            app.session.machine()?;
            let machine = match &app.session.home {
                Some(home) => Some(Machine::linux(home)),
                None => Machine::current(),
            };
            let folder = &app.session.folder;
            let found = check::of(folder, machine.as_ref(), title, steam.parse().ok());
            println!("{}", json!(found));
            Ok(())
        }
        // the list of a game of Epic's, as its store has it
        ["trophies", "epic", sandbox, list] => {
            let list: Vec<trophies::Definition> =
                serde_json::from_str(list).map_err(|e| e.to_string())?;
            epic::keep_list(&app.session.folder, sandbox, &list)?;
            let home = app
                .session
                .home
                .clone()
                .or_else(|| Machine::current()?.home);
            let found = epic::read(&app.session.folder, &app.steam_roots(), home.as_deref());
            let news = trophies::take_in(&app.session.folder, &found)?;
            println!("{}", json!({ "news": news }));
            Ok(())
        }
        // whose achievements in Steam are the user's
        ["trophies", "accounts"] => {
            let list = accounts::list(&app.session.folder, &app.steam_roots())?;
            println!("{}", json!({ "accounts": list }));
            Ok(())
        }
        ["trophies", "accounts", "choose", ids @ ..] => {
            let ids: Vec<u64> = ids.iter().filter_map(|id| id.parse().ok()).collect();
            accounts::choose(&app.session.folder, ids)?;
            // the numbers of the last time do without the list of games
            let _ = app.session.machine();
            let machine = match &app.session.home {
                Some(home) => Some(Machine::linux(home)),
                None => Machine::current(),
            };
            trophies::scan(&app.session.folder, machine.as_ref())?;
            let list = accounts::list(&app.session.folder, &app.steam_roots())?;
            println!("{}", json!({ "accounts": list }));
            Ok(())
        }
        // the whole list of one game
        ["trophies", "rehearse", title, steam, writer] => {
            let steam = steam.parse().map_err(|_| "not a Steam number")?;
            let done = trophies::rehearse(&app.session.folder, title, steam, writer)?;
            println!("{}", json!(done));
            Ok(())
        }
        ["trophies", "learn", title, steam] => {
            let steam = steam.parse().map_err(|_| "not a Steam number")?;
            let machine = match &app.session.home {
                Some(home) => Some(Machine::linux(home)),
                None => Machine::current(),
            };
            let (count, reached) =
                trophies::learn_and_scan(&app.session.folder, machine.as_ref(), title, steam)?;
            println!("{}", json!({ "count": count, "reached": reached }));
            Ok(())
        }
        ["trophies", "mark", title, steam, name, done] => trophies::mark(
            &app.session.folder,
            title,
            steam.parse().ok(),
            name,
            *done == "on",
        ),
        // what Steam counted: a list as JSON
        ["timeline", "steam", list] => {
            let list: Vec<play::SteamTime> =
                serde_json::from_str(list).map_err(|e| e.to_string())?;
            let changed = play::note_steam(&app.session.folder, &list)?;
            println!("{}", json!({ "changed": changed }));
            Ok(())
        }
        ["timeline", "sync"] => {
            let changed = app.session.is_connected() && app.session.sync_history()?;
            println!("{}", json!({ "changed": changed }));
            Ok(())
        }
        ["timeline", "delete", ids @ ..] => {
            let ids: Vec<String> = ids.iter().map(|id| id.to_string()).collect();
            play::edit(&app.session.folder, &ids, |e| e.deleted = true)
        }
        ["timeline", "settings"] => {
            println!("{}", json!(play::settings(&app.session.folder)));
            Ok(())
        }
        ["timeline", "settings", play, saves] => play::set_settings(
            &app.session.folder,
            play::Settings {
                play: *play == "on",
                saves: *saves == "on",
            },
        ),
        _ => Err("unknown command".into()),
    }
}

fn aim_of(words: &[&str]) -> Result<hub_sync::engine::Aim> {
    words.first().map_or_else(
        || Ok(hub_sync::engine::Aim::default()),
        |text| serde_json::from_str(text).map_err(|_| "bad-id".to_string()),
    )
}

fn main() -> ExitCode {
    let (json, done) = match options().and_then(App::new) {
        Ok(mut app) => (app.options.json, run(&mut app)),
        Err(error) => (false, Err(error)),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            if json {
                println!("{}", json!({ "error": error }));
            } else {
                eprintln!("{error}");
            }
            ExitCode::FAILURE
        }
    }
}
