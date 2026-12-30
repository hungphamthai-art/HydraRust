//! What a computer that goes off, or a program that is ended, must not lose:
//! which games have a save the cloud doesn't have yet, and the few seconds
//! the system gives before it sleeps or shuts down.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use crate::engine::now_ms;
use crate::model::{read_json, write_json};

const FILE: &str = "unsent.json";
static WRITING: Mutex<()> = Mutex::new(());

fn change(folder: &Path, edit: impl FnOnce(&mut BTreeMap<String, u64>) -> bool) {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let path = folder.join(FILE);
    let mut all: BTreeMap<String, u64> = read_json(&path).ok().flatten().unwrap_or_default();
    if edit(&mut all)
        && let Err(error) = write_json(&path, &all)
    {
        eprintln!("unsent: {error}");
    }
}

/// `game` may write a save from now on. It is on the disk at once: this is
/// read after the computer went off without a word.
pub fn expect(folder: &Path, game: &str) {
    change(folder, |all| {
        if all.contains_key(game) {
            return false;
        }
        all.insert(game.into(), now_ms());
        true
    });
}

/// Its save is the cloud's.
pub fn settled(folder: &Path, game: &str) {
    change(folder, |all| all.remove(game).is_some());
}

/// The games that may have a save nobody has sent.
pub fn unsent(folder: &Path) -> Vec<String> {
    let all: BTreeMap<String, u64> = read_json(&folder.join(FILE))
        .ok()
        .flatten()
        .unwrap_or_default();
    all.into_keys().collect()
}

/// Calls `before` when the computer is about to sleep or go off, and lets it
/// go on after that. The system waits five seconds at most, mostly. Runs until
/// the system's own service is gone.
#[cfg(target_os = "linux")]
pub fn before_power_goes(before: impl Fn()) -> zbus::Result<()> {
    use zbus::blocking::{Connection, MessageIterator, Proxy};
    use zbus::zvariant::OwnedFd;
    const LOGIND: &str = "org.freedesktop.login1";
    const MANAGER: &str = "org.freedesktop.login1.Manager";
    let connection = Connection::system()?;
    let logind = Proxy::new(&connection, LOGIND, "/org/freedesktop/login1", MANAGER)?;
    let hold = || -> zbus::Result<OwnedFd> {
        logind.call(
            "Inhibit",
            &("shutdown:sleep", "Game Hub", "Đang lưu save", "delay"),
        )
    };
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(LOGIND)?
        .interface(MANAGER)?
        .build();
    let signals = MessageIterator::for_match_rule(rule, &connection, Some(16))?;
    let mut held = Some(hold()?);
    for signal in signals {
        let signal = signal?;
        let header = signal.header();
        let member = header.member().map(|m| m.as_str());
        if !matches!(member, Some("PrepareForSleep" | "PrepareForShutdown")) {
            continue;
        }
        let goes: bool = signal.body().deserialize()?;
        if goes {
            before();
            // it goes off when this is closed
            held.take();
        } else if held.is_none() {
            held = hold().ok();
        }
    }
    Ok(())
}
