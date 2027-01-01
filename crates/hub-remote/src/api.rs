//! What may be asked. Each of these is one thing that is written here; there
//! is no way to run a command, and what is missing here can't be done.

use std::sync::Arc;
use std::time::Duration;

use hub_discovery::process;
use serde_json::{Value, json};

use crate::desk::{note, now_ms};
use crate::{App, files, http, library, os, screen};

pub enum Answer {
    Json(Value),
    Bytes(Vec<u8>),
    No(String),
}
impl From<Result<Value, String>> for Answer {
    fn from(one: Result<Value, String>) -> Self {
        one.map_or_else(Answer::No, Answer::Json)
    }
}
pub const PROTOCOL: u32 = 1;
fn ok(one: Result<(), String>) -> Result<Value, String> {
    one.map(|()| json!({ "ok": true }))
}

/// What has to be thought of before the PC goes off, or the game.
pub fn holds(app: &App) -> Vec<&'static str> {
    let mut out = Vec::new();
    if app.games().iter().any(|g| g.running) {
        out.push("game");
    }
    if (app.hooks.saving)() {
        out.push("save");
    }
    if app.moving().is_some_and(|t| t.elapsed() < Duration::from_secs(20)) {
        out.push("files");
    }
    out
}

/// Sunshine's number, which Moonlight knows this PC by.
fn sunshine() -> Value {
    use std::io::{Read, Write};
    let ask = || -> Option<String> {
        let mut line = std::net::TcpStream::connect_timeout(&([127, 0, 0, 1], 47989).into(), Duration::from_millis(400)).ok()?;
        line.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
        line.write_all(b"GET /serverinfo HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").ok()?;
        let mut text = String::new();
        line.take(64 << 10).read_to_string(&mut text).ok()?;
        Some(text)
    };
    let Some(text) = ask() else {
        return json!({ "on": false });
    };
    let tag = |name: &str| text.split_once(&format!("<{name}>")).and_then(|(_, r)| r.split_once('<')).map(|(v, _)| v.to_string());
    json!({ "on": true, "uuid": tag("uniqueid"), "busy": tag("state").is_some_and(|s| s.ends_with("_BUSY")) })
}

pub fn state(app: &App) -> Value {
    let games = app.games();
    let now: Vec<Value> = games.iter().filter(|g| g.running).map(|g| json!({ "id": g.id, "title": g.title })).collect();
    let sound = os::volume().ok().map(|(level, mute)| json!({ "level": level, "mute": mute }));
    json!({
        "protocol": PROTOCOL, "version": app.version, "name": app.name(), "atMs": now_ms(), "locked": os::is_locked(),
        "games": now, "sunshine": sunshine(), "stats": os::stats(), "sound": sound, "screens": os::screens(),
        "held": screen::held(&app.folder).map(|h| json!({ "before": h.before, "during": h.during })),
        "saving": (app.hooks.saving)(), "holds": holds(app),
    })
}

fn launch(app: &App, id: &str) -> Result<Value, String> {
    let game = app.games().into_iter().find(|g| g.id == id).ok_or("no-game")?;
    if game.running {
        // the one that runs is the one that is wanted
        return Ok(json!({ "ok": true, "running": true, "title": game.title }));
    }
    if os::is_locked() {
        return Err("locked".into());
    }
    if game.lost {
        return Err("program-gone".into());
    }
    if !app.once(&format!("launch {id}"), Duration::from_secs(20)) {
        return Ok(json!({ "ok": true, "sent": true, "title": game.title }));
    }
    if let Some(done) = (app.hooks.launch)(&game.id) {
        // the app's own games start the way they do from its page
        done?;
    } else if game.open.is_empty() {
        let program = game.program.ok_or("no-program")?;
        let mut one = std::process::Command::new(&program);
        if let Some(folder) = program.parent() {
            one.current_dir(folder);
        }
        one.spawn().map_err(|e| format!("start: {e}"))?;
    } else {
        os::open(&game.open)?;
    }
    Ok(json!({ "ok": true, "sent": true, "title": game.title }))
}
/// As the cross of its window does. What the game asks then is seen in the
/// picture; nothing is ended by force.
fn quit(app: &App, id: &str) -> Result<Value, String> {
    let game = app.games().into_iter().find(|g| g.id == id).ok_or("no-game")?;
    let pids = library::pids(&game, &process::list()?);
    let windows: Vec<_> = os::windows().into_iter().filter(|w| pids.contains(&w.pid)).collect();
    if windows.is_empty() {
        return Err(if pids.is_empty() { "not-running" } else { "no-window" }.into());
    }
    for one in windows {
        os::close(one.id)?;
    }
    Ok(json!({ "ok": true, "asked": true }))
}

fn power(app: &App, asked: &Value) -> Result<Value, String> {
    let what = match asked["what"].as_str().unwrap_or_default() {
        "lock" => os::Power::Lock,
        "sleep" => os::Power::Sleep,
        "restart" => os::Power::Restart,
        "off" => os::Power::Off,
        _ => return Err("bad".into()),
    };
    if what != os::Power::Lock {
        let holds = holds(app);
        // said once more, with what was true when it was asked
        let sure = asked["sure"].as_array().is_some_and(|s| holds.iter().all(|h| s.iter().any(|one| one == h)));
        if !sure {
            return Ok(json!({ "confirm": true, "holds": holds }));
        }
        if !app.once("power", Duration::from_secs(10)) {
            return Err("already".into());
        }
        // back to how it was: nothing is there to do it later
        let _ = screen::end(&app.folder);
    }
    if what == os::Power::Sleep {
        // the answer goes out first
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(700));
            let _ = os::power(what);
        });
        return Ok(json!({ "ok": true }));
    }
    ok(os::power(what))
}

/// What needs which right. None: there is no such thing.
fn right(what: &str) -> Option<&'static str> {
    Some(match what {
        "state" | "bye" => "",
        "library" | "launch" | "quit" => "play",
        "screen/begin" | "screen/beat" | "screen/end" => "screen",
        "sound" => "sound",
        "windows" | "window/focus" | "window/close" => "apps",
        "keys" | "text" => "keys",
        "power" | "power/cancel" => "power",
        "folders" | "files/list" | "files/about" | "files/read" | "files/begin" | "files/write" | "files/finish" => "files",
        "shot" => "shot",
        _ => return None,
    })
}

pub fn far(app: &Arc<App>, device: &str, pc: &str, what: &str, asked: &http::Asked) -> Answer {
    let body = asked.json();
    let text = |name: &str| body[name].as_str().unwrap_or_default();
    match what {
        "hello" => {
            let known = app.desk().device(device).is_some();
            return Answer::Json(json!({ "app": "gamehub-pc", "protocol": PROTOCOL, "paired": known, "paused": app.desk().paused, "name": known.then(|| app.name()) }));
        }
        "pair/begin" => return Answer::from(app.pairing().begin(device, text("name"), text("promise")).map(|n| json!({ "number": n })).map_err(String::from)),
        "pair/reveal" => return Answer::from(app.pairing().reveal(device, text("number"), pc).map(|()| json!({ "ok": true })).map_err(String::from)),
        "pair/wait" => {
            return Answer::Json(json!({ "stage": match app.pairing().stage(device) {
                Some(crate::pair::Stage::Accepted) => "accepted",
                Some(crate::pair::Stage::Refused) => "refused",
                Some(_) => "waiting",
                None => "over",
            } }));
        }
        _ => {}
    }
    let desk = app.desk();
    let Some(known) = desk.device(device).cloned() else {
        return Answer::No("not-paired".into());
    };
    if what == "bye" {
        app.change(|d| d.devices.retain(|one| one.id != device));
        note(&app.folder, &known.name, "bye", "ok");
        return Answer::Json(json!({ "ok": true }));
    }
    if desk.paused {
        return Answer::No("paused".into());
    }
    let Some(need) = right(what) else {
        return Answer::No("unknown".into());
    };
    if !need.is_empty() && !known.rights.get(need).copied().unwrap_or(false) {
        note(&app.folder, &known.name, what, "no-right");
        return Answer::No("no-right".into());
    }
    if now_ms() > known.last_ms + 60_000 {
        app.change(|d| {
            if let Some(one) = d.devices.iter_mut().find(|one| one.id == device) {
                one.last_ms = now_ms();
            }
        });
    }
    let folder = || {
        let id = if asked.head("x-folder").is_empty() { text("folder") } else { asked.head("x-folder") };
        desk.folders.iter().find(|f| f.id == id).ok_or_else(|| "no-folder".to_string())
    };
    let done: Result<Value, String> = match what {
        "state" => {
            let mut out = state(app);
            out["rights"] = json!(known.rights);
            Ok(out)
        }
        "library" => Ok(json!({ "games": app.games() })),
        "launch" => launch(app, text("id")),
        "quit" => quit(app, text("id")),
        "screen/begin" => {
            let number = |name: &str| body[name].as_u64().unwrap_or(0) as u32;
            screen::begin(&app.folder, number("width"), number("height"), number("hz")).map(|h| json!({ "before": h.before, "during": h.during }))
        }
        "screen/beat" => {
            screen::beat(&app.folder);
            Ok(json!({ "ok": true }))
        }
        "screen/end" => screen::end(&app.folder).map(|changed| json!({ "ok": true, "changed": changed })),
        "sound" => ok(os::set_volume(body["level"].as_u64().map(|l| l as u32), body["mute"].as_bool())).map(|_| json!({ "sound": os::volume().ok().map(|(level, mute)| json!({ "level": level, "mute": mute })) })),
        "windows" => Ok(json!({ "windows": os::windows() })),
        "window/focus" => ok(os::focus(body["id"].as_u64().unwrap_or(0))),
        "window/close" => ok(os::close(body["id"].as_u64().unwrap_or(0))),
        "keys" if !os::COMBOS.contains(&text("name")) => Err("no-such-key".into()),
        "keys" | "text" if os::is_locked() => Err("locked".into()),
        "keys" => ok(os::press(text("name"))),
        "text" if text("text").chars().count() > 2000 => Err("too-long".into()),
        "text" => ok(os::write(text("text"))),
        "power" => power(app, &body),
        "power/cancel" => ok(os::cancel_power()),
        "folders" => Ok(json!({ "folders": desk.folders.iter().map(|f| json!({ "id": f.id, "name": f.path.file_name().map_or_else(|| f.path.display().to_string(), |n| n.to_string_lossy().into_owned()), "write": f.write, "there": f.path.is_dir() })).collect::<Vec<_>>() })),
        "files/list" => folder().and_then(|f| if text("path").is_empty() { files::list_root(f) } else { files::list(f, text("path")) }),
        "files/about" => folder().and_then(|f| files::about(f, text("path"))),
        "files/read" => {
            app.moves();
            return match folder().and_then(|f| files::read(f, text("path"), body["from"].as_u64().unwrap_or(0))) {
                Ok(bytes) => Answer::Bytes(bytes),
                Err(error) => Answer::No(error),
            };
        }
        "files/begin" => folder().and_then(|f| files::begin(f, text("path"))).map(|n| json!({ "from": n })),
        "files/write" => {
            app.moves();
            // the path goes in hex: a header has only plain letters
            let path = crate::pair::unhex(asked.head("x-path")).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default();
            folder().and_then(|f| files::write(f, &path, asked.head("x-from").parse().unwrap_or(0), &asked.body)).map(|n| json!({ "from": n }))
        }
        "files/finish" => folder().and_then(|f| files::finish(f, text("path"), text("sha256"))).map(|()| json!({ "ok": true })),
        "shot" => {
            let to = dirs::picture_dir().unwrap_or_else(|| app.folder.clone()).join("Game Hub");
            std::fs::create_dir_all(&to).map_err(|e| e.to_string()).and_then(|()| {
                let name = format!("PC {}.png", now_ms());
                os::shot(&to.join(&name)).map(|()| json!({ "name": name, "where": "Pictures\\Game Hub" }))
            })
        }
        _ => Err("unknown".into()),
    };
    if !matches!(what, "state" | "library" | "windows" | "folders" | "files/list" | "files/write" | "screen/beat" | "sound") {
        note(&app.folder, &known.name, what, done.as_ref().map_or_else(|e| e.as_str(), |v| if v["confirm"] == true { "asked" } else { "ok" }));
    }
    done.into()
}
