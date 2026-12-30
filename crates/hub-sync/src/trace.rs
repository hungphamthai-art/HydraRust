//! What became of each game's save on this device: where it was found, under
//! which account, when that changed, and what was put in its place. For the
//! user to see and to take back.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::engine::now_ms;
use crate::model::{Result, read_json, write_json};

const FILE: &str = "save-history.json";
const MOST: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum What {
    /// The game was seen saving in another folder than before.
    NewPlace,
    /// It may have been, but what lies there doesn't look like its save:
    /// nothing was done.
    Unsure,
    /// It runs as another account.
    NewId,
    /// The save from another place, or another account, was put where the
    /// game looks now.
    Mapped,
    /// A version was put in place.
    Restored,
    /// The save before that is in `backup`.
    BackedUp,
    Conflict,
    /// The user took the last change back.
    TakenBack,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub at_ms: u64,
    pub game: String,
    pub title: String,
    pub what: What,
    /// A folder, an account or a device, by `what`.
    #[serde(default)]
    pub from: String,
    #[serde(default)]
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<String>,
}

pub fn all(folder: &Path) -> Vec<Entry> {
    read_json(&folder.join(FILE))
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// Whether `place` was seen before, and it wasn't sure then: since then the
/// user may have played on in it, so nothing is put there without a word.
pub fn was_unsure(folder: &Path, game: &str, place: &Path) -> bool {
    let place = place.display().to_string();
    all(folder)
        .iter()
        .any(|e| e.game == game && e.what == What::Unsure && e.to == place)
}

/// Never fails a sync: it only tells about one. The same twice in a row is
/// said once.
pub fn note(folder: &Path, entry: Entry) {
    let mut list = all(folder);
    let last = list.iter().rev().find(|e| e.game == entry.game);
    if entry.backup.is_none()
        && last.is_some_and(|l| (l.what, &l.from, &l.to) == (entry.what, &entry.from, &entry.to))
    {
        return;
    }
    list.push(entry);
    let old = list.len().saturating_sub(MOST);
    list.drain(..old);
    if let Err(error) = write_json(&folder.join(FILE), &list) {
        eprintln!("save history: {error}");
    }
}

pub fn entry(game: &str, title: &str, what: What) -> Entry {
    Entry {
        at_ms: now_ms(),
        game: game.into(),
        title: title.into(),
        what,
        from: String::new(),
        to: String::new(),
        backup: None,
    }
}

/// Tells each thing worth a message once, as it comes.
pub struct News(u64);

impl News {
    pub fn from_now() -> News {
        News(now_ms())
    }

    pub fn next(&mut self, folder: &Path) -> Vec<Entry> {
        let mut out: Vec<Entry> = all(folder)
            .into_iter()
            .filter(|e| e.at_ms > self.0)
            .collect();
        if let Some(last) = out.last() {
            self.0 = last.at_ms;
        }
        // an ordinary save that arrived is told by the sync
        out.retain(|e| {
            matches!(
                e.what,
                What::NewPlace | What::NewId | What::Mapped | What::Unsure
            )
        });
        out
    }
}

/// The backups that can still be put back, the last first.
pub fn backups(folder: &Path, game: &str) -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(folder.join("backups").join(game))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("done.json").is_file())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    out.sort();
    out.reverse();
    out
}

fn start_of(path: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(512).read_to_end(&mut out);
    }
    out
}

fn is_text(bytes: &[u8]) -> bool {
    // the last letter may be cut in two
    let end = bytes.len().saturating_sub(3);
    std::str::from_utf8(bytes)
        .or_else(|e| std::str::from_utf8(&bytes[..e.valid_up_to().max(end)]))
        .is_ok_and(|t| {
            !t.chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
        })
}

/// Whether two files called alike can be the same kind of save: by how they
/// begin, since many have no telling name, and some are encrypted. Only what
/// speaks against it counts.
fn can_be_alike(known: &Path, new: &Path) -> bool {
    let (a, b) = (start_of(known), start_of(new));
    if a.len() < 16 || b.len() < 16 {
        return true;
    }
    if is_text(&a) != is_text(&b) {
        return false;
    }
    // most formats begin with letters that name them ("GVAS")
    let mark = |bytes: &[u8]| {
        bytes[..4]
            .iter()
            .all(u8::is_ascii_alphanumeric)
            .then(|| bytes[..4].to_vec())
    };
    if is_text(&a) {
        // JSON stays JSON, and XML stays XML
        let first = |bytes: &[u8]| bytes.iter().copied().find(|b| !b.is_ascii_whitespace());
        let structured = |b: &Option<u8>| matches!(b, Some(b'{' | b'[' | b'<'));
        let (a, b) = (first(&a), first(&b));
        return a == b || !structured(&a) && !structured(&b);
    }
    mark(&a).is_none() && mark(&b).is_none() || mark(&a) == mark(&b)
}

/// Whether the files of `new` can be the save of which `known` are files, in
/// pairs of the same name: most of them have to fit.
pub fn fits(pairs: &[(PathBuf, PathBuf)]) -> bool {
    let good = pairs.iter().filter(|(a, b)| can_be_alike(a, b)).count();
    good * 2 > pairs.len()
}

/// Puts a backup back: what is there now is backed up itself first. The
/// folder of that backup.
pub fn take_back(folder: &Path, game: &str, backup: &str) -> Result<()> {
    if !crate::model::is_safe_id(game) || !backups(folder, game).iter().any(|b| b == backup) {
        return Err("no such version".into());
    }
    let place = folder.join("backups").join(game);
    crate::place::take_back(
        &place.join(backup),
        &place.join(format!("{}-back", now_ms())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_told_apart_by_how_they_begin() {
        let root = tempfile::tempdir().unwrap();
        let put = |name: &str, bytes: &[u8]| {
            let path = root.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let unreal = put("a.sav", b"GVAS\x02\0\0\0\x09\x02\0\0 and more of it");
        let other = put("b.sav", b"GVAS\x03\0\0\0\x0a\x02\0\0 something else ");
        let log = put("c.sav", b"2026-12-30 started the renderer, all is well");
        let secret = put(
            "d",
            &[0x9f, 1, 2, 200, 201, 3, 0, 0, 7, 8, 9, 1, 2, 3, 4, 5, 6],
        );
        let secret2 = put(
            "e",
            &[0x11, 9, 2, 100, 201, 3, 0, 1, 7, 8, 9, 1, 2, 3, 4, 5, 6],
        );
        assert!(can_be_alike(&unreal, &other));
        assert!(!can_be_alike(&unreal, &log));
        assert!(!can_be_alike(&unreal, &secret));
        assert!(can_be_alike(&secret, &secret2));
        assert!(!fits(&[]));
    }
}
