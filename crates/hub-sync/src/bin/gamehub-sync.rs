//! `gamehub-sync`: the save sync without a window, for the Decky plugin. The
//! app itself uses the library.
//!
//! ```text
//! gamehub-sync status | sync [game]           what each save is; bring all up to date
//! gamehub-sync choose <game> <system> [id]    settle a conflict or bring a version back
//! gamehub-sync confirm|ignore <game>
//! gamehub-sync connect [client_secret.json]   sign in to Google Drive
//! gamehub-sync watch                          sync when games close
//! ```
//!
//! Options: `--json`, `--home DIR`, `--state DIR`, `--store DIR` (a folder
//! instead of Google Drive), `--name NAME`.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use hub_discovery::machine::Machine;
use hub_discovery::process::{self, Process, Role};
use hub_sync::engine::{Outcome, Status};
use hub_sync::model::Result;
use hub_sync::session::{Session, computer_name, default_folder};
use serde_json::json;

const LOOK_EVERY: Duration = Duration::from_secs(5);
const SYNC_EVERY: Duration = Duration::from_secs(10 * 60);
/// Steam's own cloud and the game's last writes come first.
const AFTER_GAME: Duration = Duration::from_secs(8);

#[derive(Default)]
struct Options {
    words: Vec<String>,
    json: bool,
    home: Option<PathBuf>,
    state: Option<PathBuf>,
    store: Option<PathBuf>,
    name: Option<String>,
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

    fn watch(&mut self) -> Result<()> {
        let mut playing = false;
        let mut next = Instant::now();
        loop {
            if !self.session.is_connected() {
                std::thread::sleep(LOOK_EVERY);
                continue;
            }
            let all = process::list()?;
            let now = self.session.machine().is_ok_and(|m| is_playing(&all, &m));
            if playing && !now {
                std::thread::sleep(AFTER_GAME);
                next = Instant::now();
            }
            playing = now;
            if !playing && Instant::now() >= next {
                match self.session.sync(None, true) {
                    Ok(outcome) => {
                        let conflicts = titles(&outcome, Status::Conflict);
                        println!(
                            "{}",
                            json!({
                                "uploaded": outcome.uploaded,
                                "restored": outcome.restored,
                                "conflicts": conflicts,
                                "offline": outcome.offline,
                            })
                        );
                    }
                    Err(error) => println!("{}", json!({ "error": error })),
                }
                let _ = std::io::stdout().flush();
                next = Instant::now() + SYNC_EVERY;
            }
            std::thread::sleep(LOOK_EVERY);
        }
    }
}

fn is_playing(all: &[Process], machine: &Machine) -> bool {
    all.iter().any(|p| {
        process::role(&p.name) == Role::Other
            && (p.steam_app.is_some()
                || p.executable.as_deref().is_some_and(|e| {
                    machine
                        .installs
                        .iter()
                        .any(|i| process::is_inside(e, &i.dir))
                }))
    })
}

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
        ["status"] => {
            let outcome = app.session.sync(None, false)?;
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
        ["choose", game, system] => app.session.with_engine(|e| e.choose(game, system, None)),
        ["choose", game, system, id] => app
            .session
            .with_engine(|e| e.choose(game, system, Some(id))),
        ["confirm", games @ ..] if !games.is_empty() => games
            .iter()
            .try_for_each(|game| app.session.link(game, true)),
        ["ignore", game] => app.session.link(game, false),
        ["connect"] => app.connect(None),
        ["connect", file] => app.connect(Some(file)),
        ["watch"] => app.watch(),
        _ => Err("unknown command".into()),
    }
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
