//! Achievements that a game writes into its own save: for a copy without
//! Steam, or one whose stand-in writes nothing down. Only a record the game
//! itself keeps under that name is read, and only names on the game's list of
//! achievements count: how far the user is says nothing by itself.

use std::path::{Path, PathBuf};

use walkdir::WalkDir;

/// Bigger ones are worlds, not records.
const MOST: u64 = 48 << 20;
const MOST_FILES: usize = 400;
const LONGEST_NAME: usize = 128;
const MOST_ENTRIES: usize = 1_000;

/// The files in the save folders that may hold such a record.
pub fn files(places: &[PathBuf]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = places
        .iter()
        .flat_map(|place| {
            WalkDir::new(place)
                .max_depth(6)
                .into_iter()
                .flatten()
                .take(MOST_FILES * 10)
        })
        .filter(|e| e.file_type().is_file() && e.metadata().is_ok_and(|m| m.len() < MOST))
        .filter(|e| {
            let name = e.file_name().to_string_lossy().to_lowercase();
            // Stardew Valley's have no ending
            name.ends_with(".sav") || name == "savegameinfo"
        })
        .map(walkdir::DirEntry::into_path)
        .take(MOST_FILES)
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The achievements of `list` that `file` says were reached.
pub fn read(file: &Path, list: &[String]) -> Vec<String> {
    let Ok(bytes) = std::fs::read(file) else {
        return Vec::new();
    };
    let (told, sure) = if bytes.starts_with(b"GVAS") {
        unreal(&bytes)
    } else {
        (stardew(&bytes), true)
    };
    let found = on_the_list(&told, list);
    // all of them: more likely the game's own list than a finished game
    if !sure && found.len() >= list.len() {
        return Vec::new();
    }
    found
}

/// The list's own names for `told`: the same, or one that ends in it
/// (`ACH_002` for `002`). One that isn't there makes all of them doubtful.
fn on_the_list(told: &[String], list: &[String]) -> Vec<String> {
    let find = |name: &String| {
        if let Some(same) = list.iter().find(|l| l.eq_ignore_ascii_case(name)) {
            return Some(same.clone());
        }
        let digits = !name.is_empty() && name.chars().all(|c| c.is_ascii_digit());
        let mut ends = list.iter().filter(|l| {
            l.len() > name.len()
                && l.to_lowercase().ends_with(&name.to_lowercase())
                && l[..l.len() - name.len()]
                    .chars()
                    .last()
                    .is_some_and(|c| c == '_' || c == '.' || digits && !c.is_ascii_digit())
        });
        match (ends.next(), ends.next()) {
            (Some(one), None) => Some(one.clone()),
            _ => None,
        }
    };
    told.iter()
        .map(find)
        .collect::<Option<Vec<String>>>()
        .unwrap_or_default()
}

/// `<achievements><int>5</int></achievements>`
fn stardew(bytes: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let Some(inside) = text
        .split_once("<achievements>")
        .and_then(|(_, rest)| rest.split_once("</achievements>"))
        .map(|(inside, _)| inside)
    else {
        return Vec::new();
    };
    inside
        .split("<int>")
        .skip(1)
        .filter_map(|part| Some(part.split_once("</int>")?.0.trim().to_string()))
        .filter(|n| n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty())
        .collect()
}

struct Bytes<'a> {
    all: &'a [u8],
    at: usize,
}

impl Bytes<'_> {
    fn number(&mut self) -> Option<i32> {
        let four = self.all.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(i32::from_le_bytes(four.try_into().ok()?))
    }

    /// Unreal's text: its length with the zero at the end, then the letters.
    fn text(&mut self) -> Option<String> {
        let length = usize::try_from(self.number()?).ok()?;
        if !(2..=LONGEST_NAME).contains(&length) {
            return None;
        }
        let letters = self.all.get(self.at..self.at + length)?;
        let (last, name) = letters.split_last()?;
        if *last != 0 || !name.iter().all(|b| (b' '..=b'~').contains(b)) {
            return None;
        }
        self.at += length;
        Some(String::from_utf8_lossy(name).into_owned())
    }

    fn byte(&mut self) -> Option<u8> {
        let one = *self.all.get(self.at)?;
        self.at += 1;
        Some(one)
    }
}

/// A list, set or map of names in a property that is called after
/// achievements.
/// Also whether they can only be the ones that were reached.
fn unreal(bytes: &[u8]) -> (Vec<String>, bool) {
    const REACHED: [&str; 6] = [
        "unlocked",
        "earned",
        "completed",
        "achieved",
        "obtained",
        "awarded",
    ];
    const WORD: &[u8] = b"chievement";
    let mut from = 0;
    while let Some(found) = bytes[from..].windows(WORD.len()).position(|w| w == WORD) {
        let at = from + found;
        from = at + WORD.len();
        // back to where its name begins
        let start = (4..LONGEST_NAME)
            .filter_map(|back| at.checked_sub(back))
            .find(|start| {
                let mut read = Bytes {
                    all: bytes,
                    at: *start,
                };
                read.text().is_some() && read.at > at
            });
        let Some(start) = start else { continue };
        let mut read = Bytes {
            all: bytes,
            at: start,
        };
        let (name, kind) = (read.text(), read.text());
        let (Some(name), Some(kind)) = (name, kind) else {
            continue;
        };
        // the ones still to do have a name like it
        let lower = name.to_lowercase();
        if ["pending", "locked", "progress", "tracked", "total"]
            .iter()
            .any(|w| lower.contains(w) && !lower.contains("unlocked"))
        {
            continue;
        }
        if let Some(names) = entries(bytes, read.at, &kind) {
            // a map says itself which of them were
            let sure = kind == "MapProperty" || REACHED.iter().any(|w| lower.contains(w));
            return (names, sure);
        }
    }
    (Vec::new(), false)
}

/// The names in the property whose header goes on at `from`. Versions of
/// Unreal differ in the header: the entries themselves say where they begin.
fn entries(bytes: &[u8], from: usize, kind: &str) -> Option<Vec<String>> {
    let is_map = kind == "MapProperty";
    if !is_map && kind != "ArrayProperty" && kind != "SetProperty" {
        return None;
    }
    (from..from + 160).find_map(|at| {
        let mut read = Bytes { all: bytes, at };
        // a map or a set first says how many went
        if kind != "ArrayProperty" && read.number()? != 0 {
            return None;
        }
        let count = usize::try_from(read.number()?).ok()?;
        if !(1..=MOST_ENTRIES).contains(&count) {
            return None;
        }
        let mut names = Vec::new();
        for _ in 0..count {
            let name = read.text()?;
            let reached = !is_map
                || match read.byte()? {
                    0 => false,
                    1 => true,
                    _ => return None,
                };
            // part of the header
            if name.ends_with("Property") || name.starts_with("/Script") {
                return None;
            }
            if reached {
                names.push(name);
            }
        }
        Some(names)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(name: &str) -> Vec<u8> {
        let mut out = (name.len() as i32 + 1).to_le_bytes().to_vec();
        out.extend(name.as_bytes());
        out.push(0);
        out
    }

    fn list(names: &[&str]) -> Vec<String> {
        names.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn unreal_saves_say_what_was_reached() {
        // as Mortal Shell II writes it
        let mut new = b"GVAS....".to_vec();
        new.extend(text("Loot"));
        new.extend(text("EarnedAchievements"));
        new.extend(text("MapProperty"));
        new.extend(2i32.to_le_bytes());
        new.extend(text("StrProperty"));
        new.extend(0i32.to_le_bytes());
        new.extend(text("BoolProperty"));
        new.extend(0i32.to_le_bytes());
        new.extend(26i32.to_le_bytes());
        new.push(0);
        new.extend(0i32.to_le_bytes());
        new.extend(3i32.to_le_bytes());
        for (name, on) in [("002", 1), ("001", 1), ("007", 0)] {
            new.extend(text(name));
            new.push(on);
        }
        new.extend(text("CurrentSpawnLocation"));
        assert_eq!(unreal(&new).0, ["002", "001"]);
        let names = list(&["ACH_001", "ACH_002", "ACH_007", "ACH_0012"]);
        assert_eq!(on_the_list(&unreal(&new).0, &names), ["ACH_002", "ACH_001"]);

        // an older Unreal, with a plain list
        let mut old = b"GVAS".to_vec();
        old.extend(text("UnlockedAchievements"));
        old.extend(text("ArrayProperty"));
        old.extend(40i64.to_le_bytes());
        old.extend(text("NameProperty"));
        old.push(0);
        old.extend(2i32.to_le_bytes());
        old.extend(text("FIRST_BOSS"));
        old.extend(text("ALL_MAPS"));
        assert_eq!(unreal(&old).0, ["FIRST_BOSS", "ALL_MAPS"]);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.sav");
        std::fs::write(&file, &old).unwrap();
        let names = list(&["FIRST_BOSS", "ALL_MAPS"]);
        assert_eq!(read(&file, &names).len(), 2);
        // the same two in a list that doesn't say they were reached
        let from = old.windows(8).position(|w| w == b"Unlocked").unwrap() - 4;
        let mut whole = old[..from].to_vec();
        whole.extend(text("GameAchievements"));
        whole.extend(&old[from + 4 + "UnlockedAchievements".len() + 1..]);
        std::fs::write(&file, &whole).unwrap();
        assert_eq!(unreal(&whole).0.len(), 2);
        assert!(read(&file, &names).is_empty());
        // cut off, or something else of that name
        assert!(unreal(&old[..old.len() - 4]).0.is_empty());
        assert!(unreal(b"GVAS\x10\0\0\0AchievementCount\0").0.is_empty());
    }

    #[test]
    fn a_name_that_is_not_on_the_list_makes_all_doubtful() {
        let names = list(&["ACH_A", "ACH_B"]);
        assert!(on_the_list(&list(&["A", "NEW"]), &names).is_empty());
        assert_eq!(on_the_list(&list(&["a"]), &names), ["ACH_A"]);
        // two could be meant
        assert!(on_the_list(&list(&["X"]), &list(&["A_X", "B_X"])).is_empty());
    }

    #[test]
    fn stardew_valley_numbers_them() {
        let save = b"<player><achievements><int>5</int><int>12</int></achievements></player>";
        assert_eq!(stardew(save), ["5", "12"]);
        assert!(stardew(b"<achievements /><specialItems />").is_empty());
    }
}
