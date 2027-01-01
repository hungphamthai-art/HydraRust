//! The PC's screen in another size while it is streamed, and back again. A
//! process of its own watches over it: when the app or the other device goes
//! without a word, it still gives the screen back.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::desk::{now_ms, put};
use crate::os::{self, Mode};

/// Without a word from the device for so long the screen goes back. A line
/// that is gone for a moment doesn't turn it over and over.
pub const PATIENCE_MS: u64 = 180_000;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Held {
    pub screen: String,
    pub before: Mode,
    pub during: Mode,
    pub until_ms: u64,
}
fn file(folder: &Path) -> PathBuf {
    folder.join("screen.json")
}
pub fn held(folder: &Path) -> Option<Held> {
    serde_json::from_slice(&std::fs::read(file(folder)).ok()?).ok()
}

/// The size that was asked for, as often as the screen can show it, and no
/// more often than was asked. None: the screen has no such size.
pub fn fit(all: &[Mode], width: u32, height: u32, hz: u32) -> Option<Mode> {
    let of: Vec<Mode> = all.iter().copied().filter(|m| m.width == width && m.height == height).collect();
    of.iter().copied().filter(|m| m.hz <= hz + 1).max_by_key(|m| m.hz).or_else(|| of.into_iter().min_by_key(|m| m.hz))
}

pub fn begin(folder: &Path, width: u32, height: u32, hz: u32) -> Result<Held, String> {
    if let Some(mut one) = held(folder) {
        // the same session goes on
        one.until_ms = now_ms() + PATIENCE_MS;
        put(&file(folder), &serde_json::to_vec(&one).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        return Ok(one);
    }
    let all = os::screens();
    let main = all.iter().find(|s| s.main).ok_or("no-screen")?;
    let during = fit(&os::modes(&main.name), width, height, hz).ok_or("no-size")?;
    let one = Held { screen: main.name.clone(), before: main.mode, during, until_ms: now_ms() + PATIENCE_MS };
    if during == main.mode {
        return Ok(one);
    }
    // written down first: whatever happens now can be taken back
    put(&file(folder), &serde_json::to_vec(&one).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if let Err(error) = watch(folder).and_then(|()| os::set_mode(&one.screen, during)) {
        let _ = std::fs::remove_file(file(folder));
        return Err(error);
    }
    Ok(one)
}
pub fn beat(folder: &Path) {
    if let Some(mut one) = held(folder) {
        one.until_ms = now_ms() + PATIENCE_MS;
        if let Ok(bytes) = serde_json::to_vec(&one) {
            let _ = put(&file(folder), &bytes);
        }
    }
}
/// Only what we changed: a size the user chose meanwhile stays.
pub fn end(folder: &Path) -> Result<bool, String> {
    let Some(one) = held(folder) else {
        return Ok(false);
    };
    let now = os::screens().into_iter().find(|s| s.name == one.screen).map(|s| s.mode);
    let ours = now == Some(one.during);
    if ours {
        os::set_mode(&one.screen, one.before)?;
    }
    let _ = std::fs::remove_file(file(folder));
    Ok(ours)
}

fn watch(folder: &Path) -> Result<(), String> {
    let own = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(own).arg("--guard").arg(std::process::id().to_string()).arg(folder).spawn().map(|_| ()).map_err(|e| e.to_string())
}
/// What that process does.
pub fn guard(parent: u32, folder: &Path) {
    let began = Instant::now();
    while let Some(one) = held(folder) {
        if now_ms() > one.until_ms || !os::is_alive(parent) {
            // the screen may be busy changing: more than once
            for _ in 0..10 {
                if end(folder).is_ok() {
                    return;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            return;
        }
        std::thread::sleep(Duration::from_secs(2));
        if began.elapsed() > Duration::from_secs(24 * 3600) {
            let _ = end(folder);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_size_that_fits_is_taken() {
        let m = |width, height, hz| Mode { width, height, hz };
        let all = [m(1920, 1080, 60), m(1920, 1080, 120), m(1920, 1080, 240), m(3440, 1440, 175)];
        assert_eq!(fit(&all, 1920, 1080, 120), Some(m(1920, 1080, 120)));
        assert_eq!(fit(&all, 1920, 1080, 90), Some(m(1920, 1080, 60)));
        assert_eq!(fit(&all, 1920, 1080, 30), Some(m(1920, 1080, 60)));
        assert_eq!(fit(&all, 1280, 720, 60), None);
    }
}
