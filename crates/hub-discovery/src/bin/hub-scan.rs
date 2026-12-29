//! Lists the saves on this computer, or learns where one game keeps its own.
//!
//! ```text
//! hub-scan <manifest.yaml> [--home DIR] [--games DIR]... [--json FILE]
//! hub-scan --learn <program> [--title NAME] [--home DIR] [--db FILE]
//! ```
//!
//! Start `--learn` first, then the game; it reports when the game closes.
//! Only the files named by `--json` and `--db` are written.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hub_discovery::classify::FileKind;
use hub_discovery::learn::{Snapshot, analyze, changes, roots};
use hub_discovery::learned::{Learned, title_uuid};
use hub_discovery::machine::Machine;
use hub_discovery::manifest::Manifest;
use hub_discovery::process;
use hub_discovery::scan::{Confidence, scan};

const USAGE: &str = "usage: hub-scan <manifest.yaml> [--home DIR] [--games DIR]... [--json FILE]\n       hub-scan --learn <program> [--title NAME] [--home DIR] [--db FILE]";

#[derive(Default)]
struct Options {
    manifest: Option<PathBuf>,
    home: Option<PathBuf>,
    games: Vec<PathBuf>,
    json: Option<PathBuf>,
    learn: Option<String>,
    title: Option<String>,
    db: Option<PathBuf>,
}

fn options() -> Result<Options, String> {
    let mut out = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg}: missing value\n{USAGE}"));
        match arg.as_str() {
            "--home" => out.home = Some(value()?.into()),
            "--games" => out.games.push(value()?.into()),
            "--json" => out.json = Some(value()?.into()),
            "--learn" => out.learn = Some(value()?),
            "--title" => out.title = Some(value()?),
            "--db" => out.db = Some(value()?.into()),
            _ if arg.starts_with('-') => return Err(USAGE.into()),
            _ => out.manifest = Some(arg.into()),
        }
    }
    Ok(out)
}

fn machine(options: &Options) -> Result<Machine, String> {
    let mut machine = match &options.home {
        Some(home) => Machine::linux(home),
        None => Machine::current().ok_or("no home folder")?,
    };
    for dir in &options.games {
        machine.add_folder(dir);
    }
    Ok(machine)
}

fn list(options: &Options) -> Result<(), String> {
    let started = std::time::Instant::now();
    let path = options.manifest.as_ref().ok_or(USAGE)?;
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let manifest = Manifest::parse(&text)?;
    let loaded = started.elapsed();
    let machine = machine(options)?;
    let report = scan(&machine, &manifest);
    for level in [Confidence::High, Confidence::Medium, Confidence::Low] {
        println!("\n== {level:?} ==");
        for detection in &report.detections {
            for location in detection.locations.iter().filter(|l| l.confidence == level) {
                println!(
                    "{}\n    {} [{}]\n    save {}, config {}, left out {}  {:?}{}",
                    detection.title,
                    location.path.display(),
                    location.environment,
                    location.saves().count(),
                    location
                        .files
                        .iter()
                        .filter(|f| f.kind == FileKind::Config)
                        .count(),
                    location
                        .files
                        .iter()
                        .filter(|f| f.kind.is_disposable() || f.kind == FileKind::Mod)
                        .count(),
                    location.evidence,
                    if location.alternatives.is_empty() {
                        String::new()
                    } else {
                        format!("  ? {}", location.alternatives.join(" | "))
                    },
                );
            }
        }
    }
    println!("\nNo save found: {}", report.without_saves.join(", "));
    println!("Registry saves only: {}", report.registry_only.join(", "));
    println!(
        "Not in the manifest: {}",
        report.unknown_installs.join(", ")
    );
    println!(
        "{} manifest games ({loaded:.1?}), {} installs, {} environments, total {:.1?}",
        manifest.games.len(),
        machine.installs.len(),
        machine.environments.len(),
        started.elapsed()
    );
    if let Some(path) = &options.json {
        let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

fn learn(options: &Options, program: &str) -> Result<(), String> {
    // read first: a damaged list stops here, before anything is learned
    let mut learned = match &options.db {
        Some(db) => Learned::load(db)?,
        None => Learned::default(),
    };
    let machine = machine(options)?;
    let shared: Vec<_> = machine
        .environments
        .iter()
        .filter(|e| e.owner.is_none())
        .map(|e| (e, false))
        .collect();
    let mut watched = roots(&shared, None);
    let mut before = Snapshot::take(&watched);
    println!("{} files watched. Waiting for {program}...", before.len());
    let wanted = program.to_lowercase();
    let (game, mut all) = loop {
        let all = process::list()?;
        if let Some(found) = all.iter().find(|p| p.name.to_lowercase() == wanted) {
            break (found.clone(), all);
        }
        std::thread::sleep(Duration::from_millis(500));
    };
    let install = game
        .executable
        .as_deref()
        .and_then(Path::parent)
        .map(Path::to_path_buf);
    // the install folder is only known now
    let all_roots = roots(&shared, install.as_deref());
    let new: Vec<_> = all_roots
        .iter()
        .filter(|r| r.portable == "<base>")
        .cloned()
        .collect();
    before.extend(Snapshot::take(&new));
    watched = all_roots;
    println!("{} runs (pid {}).", game.name, game.pid);
    let mut written: HashSet<PathBuf> = HashSet::new();
    let mut ticks = 0u32;
    loop {
        let family = process::family(game.pid, &all);
        for pid in &family {
            written.extend(process::open_for_writing(*pid).unwrap_or_default());
        }
        std::thread::sleep(Duration::from_millis(100));
        ticks += 1;
        if ticks.is_multiple_of(10) {
            all = process::list()?;
            if !all.iter().any(|p| p.pid == game.pid && p.name == game.name) {
                break;
            }
        }
    }
    println!("Closed. Waiting for the last writes...");
    let mut after = Snapshot::take(&watched);
    for _ in 0..15 {
        std::thread::sleep(Duration::from_secs(2));
        let next = Snapshot::take(&watched);
        let settled = changes(&after, &next).is_empty();
        after = next;
        if settled {
            break;
        }
    }
    let title = options.title.clone().unwrap_or_else(|| {
        let name = &game.name;
        name.strip_suffix(".exe").unwrap_or(name).to_string()
    });
    let mut names = vec![
        title.clone(),
        game.name.trim_end_matches(".exe").to_string(),
    ];
    names.extend(
        install
            .as_deref()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().to_string()),
    );
    let found = analyze(&changes(&before, &after), &watched, &names, &written);
    println!(
        "Created {}, modified {}, moved {}, deleted {}; left out {}{}",
        found.created,
        found.modified,
        found.moved,
        found.deleted,
        found.left_out,
        if before.incomplete || after.incomplete {
            " (too many files: incomplete)"
        } else {
            ""
        }
    );
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    let uuid = title_uuid(&title);
    for candidate in &found.candidates {
        println!(
            "{:?}{}  {}\n    {:?}  {:?}",
            candidate.confidence,
            if candidate.suspected {
                " (suspected)"
            } else {
                ""
            },
            candidate.path.display(),
            candidate.patterns,
            candidate.reasons
        );
        learned.record(
            &uuid,
            &title,
            game.executable.as_deref(),
            candidate.to_learned(now),
        );
    }
    if let Some(db) = &options.db {
        learned.save(db)?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let done = options().and_then(|options| match &options.learn {
        Some(program) => learn(&options, program),
        None => list(&options),
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
