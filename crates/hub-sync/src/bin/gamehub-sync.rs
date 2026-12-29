//! `gamehub-sync`: the save sync without a window. The Decky plugin and the
//! Windows app run it; without arguments it is a small menu.
//!
//! ```text
//! gamehub-sync status | sync [game]           what each save is; bring all up to date
//! gamehub-sync choose <game> <system> [id]    settle a conflict or bring a version back
//! gamehub-sync confirm|ignore <game>
//! gamehub-sync connect [client_secret.json]   sign in to Google Drive
//! gamehub-sync watch [--parent PID]           sync when games close
//! ```
//!
//! Options: `--json`, `--home DIR`, `--state DIR`, `--store DIR` (a folder
//! instead of Google Drive), `--name NAME`.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use hub_discovery::machine::Machine;
use hub_discovery::manifest::Manifest;
use hub_discovery::process::{self, Process, Role};
use hub_sync::engine::{Engine, Outcome, Status};
use hub_sync::model::Result;
use hub_sync::store::{Client, Folder, Rclone, Store, rclone_program};
use serde_json::json;

const MANIFEST_URL: &str =
    "https://raw.githubusercontent.com/mtkennerly/ludusavi-manifest/master/data/manifest.yaml";
const MANIFEST_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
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
    parent: Option<u32>,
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
            "--parent" => out.parent = value()?.parse().ok(),
            _ if arg.starts_with("--") => return Err(format!("unknown option {arg}")),
            _ => out.words.push(arg),
        }
    }
    Ok(out)
}

fn computer_name() -> String {
    std::env::var("COMPUTERNAME")
        .ok()
        .or_else(|| std::fs::read_to_string("/etc/hostname").ok())
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "?".into())
}

struct App {
    options: Options,
    folder: PathBuf,
    manifest: Option<Manifest>,
}

impl App {
    fn new(options: Options) -> Result<App> {
        let folder = match &options.state {
            Some(folder) => folder.clone(),
            None => dirs::config_dir()
                .ok_or("no config folder")?
                .join("gamehub")
                .join("sync"),
        };
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        Ok(App {
            options,
            folder,
            manifest: None,
        })
    }

    fn drive(&self) -> Rclone {
        Rclone::drive(self.folder.join("rclone.conf"))
    }

    fn store(&self) -> Result<Box<dyn Store>> {
        if let Some(folder) = &self.options.store {
            return Ok(Box::new(Folder(folder.clone())));
        }
        let drive = self.drive();
        if !drive.is_connected() {
            return Err("not-connected: sign in to Google Drive first".into());
        }
        Ok(Box::new(drive))
    }

    /// Ludusavi's list: the downloaded one, else the one in the package.
    fn load_manifest(&mut self) -> Result<()> {
        if self.manifest.is_some() {
            return Ok(());
        }
        let own = self.folder.join("manifest.yaml");
        let fresh = std::fs::metadata(&own)
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age < MANIFEST_MAX_AGE));
        if !fresh && self.options.store.is_none() {
            let new = self.folder.join("manifest.new");
            let done = std::process::Command::new(rclone_program())
                .args([
                    "copyurl",
                    MANIFEST_URL,
                    "--contimeout",
                    "10s",
                    "--retries",
                    "1",
                ])
                .arg(&new)
                .output();
            // only a list that reads replaces the old one
            if done.is_ok_and(|o| o.status.success())
                && let Ok(text) = std::fs::read_to_string(&new)
                && let Ok(manifest) = Manifest::parse(&text)
                && manifest.games.len() > 1_000
            {
                let _ = std::fs::rename(&new, &own);
                self.manifest = Some(manifest);
                return Ok(());
            }
            let _ = std::fs::remove_file(&new);
        }
        let packaged = std::env::current_exe()
            .ok()
            .and_then(|e| Some(e.parent()?.join("manifest.yaml")));
        for path in [Some(own), packaged].into_iter().flatten() {
            if let Ok(text) = std::fs::read_to_string(&path)
                && let Ok(manifest) = Manifest::parse(&text)
            {
                self.manifest = Some(manifest);
                return Ok(());
            }
        }
        Err("the game list could not be downloaded".into())
    }

    fn machine(&self) -> Result<Machine> {
        match &self.options.home {
            Some(home) => Some(Machine::linux(home)),
            None => Machine::current(),
        }
        .ok_or_else(|| "no home folder".into())
    }

    fn with_engine<T>(&mut self, work: impl FnOnce(&mut Engine) -> Result<T>) -> Result<T> {
        self.load_manifest()?;
        let store = self.store()?;
        let machine = self.machine()?;
        let manifest = self.manifest.as_ref().ok_or("no game list")?;
        let mut engine = Engine::open(
            &self.folder,
            store.as_ref(),
            &machine,
            manifest,
            process::list()?,
        )?;
        if let Some(name) = &self.options.name {
            engine.state.device_name = name.clone();
        } else if engine.state.device_name.is_empty() {
            engine.state.device_name = computer_name();
        }
        work(&mut engine)
    }

    fn sync(&mut self, only: Option<&str>, act: bool) -> Result<Outcome> {
        self.with_engine(|engine| engine.sync(only, act))
    }

    fn connect(&self, file: Option<&str>) -> Result<()> {
        let file = match file {
            Some(file) => PathBuf::from(file),
            None => dirs::download_dir()
                .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
                .and_then(|d| Client::find(&d))
                .ok_or("no client_secret….json in the Downloads folder")?,
        };
        let client = Client::read(&file)?;
        let json = self.options.json;
        self.drive().connect(&client, |url| {
            if json {
                println!("{}", json!({ "open": url }));
            } else {
                println!("Mở trang này để đăng nhập Google:\n{url}");
                open_page(url);
            }
            let _ = std::io::stdout().flush();
        })
    }

    fn watch(&mut self) -> Result<()> {
        let mut playing = false;
        let mut next = Instant::now();
        loop {
            let all = process::list()?;
            if let Some(parent) = self.options.parent
                && !all.iter().any(|p| p.pid == parent)
            {
                return Ok(());
            }
            if self.options.store.is_none() && !self.drive().is_connected() {
                std::thread::sleep(LOOK_EVERY);
                continue;
            }
            let now = self.machine().is_ok_and(|m| is_playing(&all, &m));
            if playing && !now {
                std::thread::sleep(AFTER_GAME);
                next = Instant::now();
            }
            playing = now;
            if !playing && Instant::now() >= next {
                match self.sync(None, true) {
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

fn open_page(url: &str) {
    #[cfg(windows)]
    let done = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(not(windows))]
    let done = std::process::Command::new("xdg-open").arg(url).spawn();
    drop(done);
}

fn word(status: Status) -> &'static str {
    match status {
        Status::Synced => "Đã đồng bộ",
        Status::LocalNewer => "Có save mới trên máy này",
        Status::CloudNewer => "Có save mới trên Drive",
        Status::Conflict => "XUNG ĐỘT: cần bạn chọn",
        Status::LocalMissing => "Save trên máy này đã mất (Drive vẫn còn)",
        Status::NotInstalled => "Chưa cài game trên máy này",
        Status::NeedsConfirmation => "Cần xác nhận đúng game",
        Status::Ignored => "Bỏ qua",
        Status::Busy => "Game đang chạy hoặc đang ghi save",
        Status::Blocked => "Chưa làm được",
    }
}

fn show(outcome: &Outcome) {
    if let Some(error) = &outcome.offline {
        println!("Không vào được Google Drive: {error}");
    }
    for (number, game) in outcome.games.iter().enumerate() {
        println!(
            "{:3}. {} [{}] - {}{}",
            number + 1,
            game.title,
            game.system,
            word(game.status),
            game.message
                .as_deref()
                .map_or_else(String::new, |m| format!(" ({m})"))
        );
        for place in &game.places {
            println!("       {}", place.display());
        }
    }
    println!(
        "{} save, tải lên {}, lấy về {}.",
        outcome.games.len(),
        outcome.uploaded.len(),
        outcome.restored.len()
    );
}

fn ask(question: &str) -> Option<String> {
    print!("{question}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    match std::io::stdin().read_line(&mut line) {
        Ok(read) if read > 0 => Some(line.trim().to_string()),
        _ => None,
    }
}

fn menu(app: &mut App) -> Result<()> {
    loop {
        let connected = app.options.store.is_some() || app.drive().is_connected();
        println!(
            "\nGame Hub - đồng bộ save ({})\n 1. Xem save trên máy\n 2. Đồng bộ ngay\n 3. Xử lý xung đột / chọn bản save\n 4. Xác nhận save của một game\n 5. Đăng nhập Google Drive\n 6. Tự đồng bộ khi đóng game (để cửa sổ này mở)\n 0. Thoát",
            if connected {
                "đã nối Google Drive"
            } else {
                "chưa nối Google Drive"
            }
        );
        let done = match ask("Chọn: ").as_deref() {
            Some("1") => app.sync(None, false).map(|o| show(&o)),
            Some("2") => app.sync(None, true).map(|o| show(&o)),
            Some("3") => pick(app, true),
            Some("4") => pick(app, false),
            Some("5") => app.connect(None).map(|()| println!("Đã nối Google Drive.")),
            Some("6") => app.watch(),
            Some("0") | None => return Ok(()),
            _ => Ok(()),
        };
        if let Err(error) = done {
            println!("Lỗi: {error}");
        }
    }
}

fn pick(app: &mut App, version: bool) -> Result<()> {
    let outcome = app.sync(None, false)?;
    show(&outcome);
    let Some(game) = ask("Số của game: ")
        .and_then(|n| n.parse::<usize>().ok())
        .and_then(|n| outcome.games.get(n.checked_sub(1)?))
    else {
        return Ok(());
    };
    if !version {
        return app.with_engine(|engine| {
            engine.state.ignored.remove(&game.game);
            engine.state.confirmed.insert(game.game.clone());
            engine.save_state()
        });
    }
    println!("  0. Giữ save trên máy này");
    for (number, version) in game.versions.iter().enumerate() {
        println!(
            "  {}. {} - {} file, {} KB, {} phút trước{}",
            number + 1,
            version.device,
            version.files,
            version.size / 1024,
            hub_sync::engine::now_ms().saturating_sub(version.created_ms) / 60_000,
            if version.newest {
                " (mới nhất)"
            } else {
                ""
            }
        );
    }
    let Some(number) = ask("Chọn bản: ").and_then(|n| n.parse::<usize>().ok()) else {
        return Ok(());
    };
    let id = match number.checked_sub(1) {
        None => None,
        Some(at) => Some(game.versions.get(at).ok_or("không có bản này")?.id.clone()),
    };
    app.with_engine(|engine| engine.choose(&game.game, &game.system, id.as_deref()))?;
    println!("Xong. Các bản khác vẫn còn trên Drive.");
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
        [] => menu(app),
        ["info"] => {
            println!(
                "{}",
                json!({
                    "connected": app.options.store.is_some() || app.drive().is_connected(),
                    "device": app.options.name.clone().unwrap_or_else(computer_name),
                    "folder": app.folder,
                })
            );
            Ok(())
        }
        ["status"] => {
            let outcome = app.sync(None, false)?;
            print(app, outcome)
        }
        ["sync"] => {
            let outcome = app.sync(None, true)?;
            print(app, outcome)
        }
        ["sync", game] => {
            let outcome = app.sync(Some(game), true)?;
            print(app, outcome)
        }
        ["choose", game, system] => app.with_engine(|e| e.choose(game, system, None)),
        ["choose", game, system, id] => app.with_engine(|e| e.choose(game, system, Some(id))),
        [action @ ("confirm" | "ignore"), game] => app.with_engine(|engine| {
            let state = &mut engine.state;
            let (to, from) = if *action == "confirm" {
                (&mut state.confirmed, &mut state.ignored)
            } else {
                (&mut state.ignored, &mut state.confirmed)
            };
            from.remove(*game);
            to.insert((*game).to_string());
            engine.save_state()
        }),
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
