//! What the user says of the versions of a save: which ones stay for good,
//! what they are, and how many of the others are kept. Each device writes its
//! own words, beside its history, and the last word on a version counts.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::engine::now_ms;
use crate::model::{KEPT, Result, read_json, write_json};
use crate::play;

const FILE: &str = "pins.json";
/// More of them would fill a free Drive with one game.
pub const MOST: usize = 30;
const LONGEST_NOTE: usize = 120;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pin {
    pub on: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub at_ms: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pins {
    pub versions: BTreeMap<String, Pin>,
    /// How many different ones are kept without a pin, and since when.
    pub keep: usize,
    pub keep_ms: u64,
}

impl Pins {
    pub fn has(&self, id: &str) -> bool {
        self.versions.get(id).is_some_and(|p| p.on)
    }

    pub fn note(&self, id: &str) -> Option<&str> {
        self.versions
            .get(id)
            .map(|p| p.note.as_str())
            .filter(|n| !n.is_empty())
    }

    pub fn count(&self) -> usize {
        if self.keep == 0 {
            KEPT
        } else {
            self.keep.clamp(2, MOST)
        }
    }

    fn take(&mut self, other: Pins) {
        for (id, pin) in other.versions {
            let known = self.versions.entry(id).or_default();
            // at the same moment the one that keeps wins: nothing is lost
            if (pin.at_ms, pin.on) > (known.at_ms, known.on) {
                *known = pin;
            }
        }
        if (other.keep_ms, other.keep) > (self.keep_ms, self.keep) {
            (self.keep, self.keep_ms) = (other.keep, other.keep_ms);
        }
    }
}

/// Every device's words together.
pub fn all(folder: &Path) -> Pins {
    let mut out = Pins::default();
    for device in play::device_folders(folder) {
        if let Ok(Some(own)) = read_json::<Pins>(&device.join(FILE)) {
            out.take(own);
        }
    }
    out
}

fn write(folder: &Path, change: impl FnOnce(&mut Pins)) -> Result<()> {
    let own = play::device(folder)?.id;
    play::writing(folder, |base| {
        let path = base.join(own).join(FILE);
        let mut own: Pins = read_json(&path).ok().flatten().unwrap_or_default();
        change(&mut own);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        write_json(&path, &own)
    })
}

pub fn set(folder: &Path, id: &str, on: bool, note: &str) -> Result<()> {
    if !crate::model::is_safe_id(id) {
        return Err("bad version".into());
    }
    let note: String = note.trim().chars().take(LONGEST_NOTE).collect();
    let at_ms = now_ms().max(all(folder).versions.get(id).map_or(0, |p| p.at_ms + 1));
    write(folder, |own| {
        own.versions.insert(id.into(), Pin { on, note, at_ms });
    })
}

pub fn set_count(folder: &Path, keep: usize) -> Result<()> {
    let at = now_ms().max(all(folder).keep_ms + 1);
    write(folder, |own| {
        (own.keep, own.keep_ms) = (keep.clamp(2, MOST), at);
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_word_counts_and_a_tie_keeps() {
        let pin = |on, at_ms| Pin {
            on,
            at_ms,
            ..Pin::default()
        };
        let of = |id: &str, p: Pin| Pins {
            versions: BTreeMap::from([(id.to_string(), p)]),
            ..Pins::default()
        };
        let mut all = of("a", pin(true, 5));
        all.take(of("a", pin(false, 9)));
        assert!(!all.has("a"));
        all.take(of("a", pin(true, 9)));
        assert!(all.has("a"));
        all.take(of("a", pin(false, 3)));
        assert!(all.has("a"));
        assert_eq!(all.count(), KEPT);
        all.take(Pins {
            keep: 900,
            keep_ms: 1,
            ..Pins::default()
        });
        assert_eq!(all.count(), MOST);
    }

    #[test]
    fn it_is_written_beside_the_history() {
        let dir = tempfile::tempdir().unwrap();
        set(dir.path(), "v1", true, "  Trước boss cuối ").unwrap();
        set_count(dir.path(), 9).unwrap();
        let known = all(dir.path());
        assert!(known.has("v1") && !known.has("v2"));
        assert_eq!(known.note("v1"), Some("Trước boss cuối"));
        assert_eq!(known.count(), 9);
        set(dir.path(), "v1", false, "").unwrap();
        assert!(!all(dir.path()).has("v1"));
        assert!(set(dir.path(), "../x", true, "").is_err());
    }
}
