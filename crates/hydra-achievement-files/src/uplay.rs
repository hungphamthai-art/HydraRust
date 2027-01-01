//! Where a game of Ubisoft's writes its achievements, and how: its own client,
//! and three stand-ins for it. They call a game by Ubisoft's number and an
//! achievement by a number too; which game of Steam's that is comes from a
//! table (from PSerban93/Achievements, MIT), never from a guess.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use crate::achievement_files::{AchievementFile, AchievementSource, Folders, Unlock};
use crate::achievement_formats::split_trailing_number;

fn table() -> &'static BTreeMap<String, u64> {
    static TABLE: OnceLock<BTreeMap<String, u64>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("../assets/uplay-steam.json")).unwrap_or_default()
    })
}

/// Ubisoft's numbers of a game: one for each shop and part of the world.
pub fn ids_of(steam: &str) -> Vec<&'static str> {
    let Ok(steam) = steam.parse::<u64>() else {
        return Vec::new();
    };
    table()
        .iter()
        .filter(|(_, to)| **to == steam)
        .map(|(id, _)| id.as_str())
        .collect()
}

fn folders_in(path: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.path())
        .collect()
}

/// The files the user pointed at, where several players have one.
static CHOSEN: RwLock<Vec<PathBuf>> = RwLock::new(Vec::new());

pub fn choose(files: Vec<PathBuf>) {
    // one home can go by two names (/home and /var/home)
    let files = files
        .into_iter()
        .filter_map(|f| f.canonicalize().ok())
        .collect();
    if let Ok(mut chosen) = CHOSEN.write() {
        *chosen = files;
    }
}

fn is_chosen(path: &Path) -> bool {
    CHOSEN.read().is_ok_and(|chosen| {
        !chosen.is_empty() && path.canonicalize().is_ok_and(|p| chosen.contains(&p))
    })
}

/// The files there are for a game. Where each player has a folder and more
/// than one has this game, only the one the user chose is taken: whose it is
/// can't be told.
pub fn files(steam: &str, folders: &Folders) -> Vec<AchievementFile> {
    let mut out = Vec::new();
    for id in ids_of(steam) {
        for name in ["Goldberg UplayEmu Saves", "R1 UplayEmu Saves"] {
            let folder = folders.app_data.join(name).join(id);
            let path = folder.join("achievements.json");
            if path.is_file() {
                out.push(AchievementFile {
                    source: AchievementSource::UplayJson,
                    path,
                });
            }
        }
        let mut one_player = |source, found: Vec<PathBuf>| {
            let one = match found.as_slice() {
                [path] => Some(path),
                several => several.iter().find(|p| is_chosen(p)),
            };
            if let Some(path) = one {
                out.push(AchievementFile {
                    source,
                    path: path.clone(),
                });
            }
        };
        one_player(
            AchievementSource::UplayCfg,
            [&folders.documents, &folders.public_documents]
                .iter()
                .flat_map(|d| folders_in(&d.join("RUNE/Ubisoft Connect/achievements")))
                .map(|user| user.join(id).join("achievements.cfg"))
                .filter(|p| p.is_file())
                .collect(),
        );
        let spool = folders.local_app_data.join("Ubisoft Game Launcher/spool");
        one_player(
            AchievementSource::UplaySpool,
            folders_in(&spool)
                .into_iter()
                .map(|user| user.join(format!("{id}.spool")))
                .filter(|p| p.is_file())
                .collect(),
        );
    }
    out
}

#[derive(Debug, PartialEq)]
enum Word {
    Open,
    Close,
    Text(String),
}

/// The words of Valve's text form: quoted strings and braces.
fn words(text: &str) -> Option<Vec<Word>> {
    let mut out = Vec::new();
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {}
            '{' => out.push(Word::Open),
            '}' => out.push(Word::Close),
            '/' if chars.peek() == Some(&'/') => {
                chars.by_ref().find(|c| *c == '\n');
            }
            '"' => {
                let mut value = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => value.push(chars.next()?),
                        c => value.push(c),
                    }
                }
                out.push(Word::Text(value));
            }
            _ => return None,
        }
        if out.len() > 100_000 {
            return None;
        }
    }
    Some(out)
}

/// Seconds or milliseconds, in milliseconds.
fn time_of(number: i64) -> i64 {
    if number < 10_000_000_000 {
        number.max(0) * 1000
    } else {
        number
    }
}

/// RUNE's: `"achievements" { "12" { "earned" "1" "time" "1700000000" } }`.
/// `None`: it isn't whole, or no file of this kind.
pub fn read_cfg(text: &str) -> Option<Vec<Unlock>> {
    let words = words(text)?;
    let mut at = words.iter();
    let mut path: Vec<String> = Vec::new();
    let mut found: BTreeMap<String, (bool, i64)> = BTreeMap::new();
    let mut is_one = false;
    let mut key: Option<String> = None;
    loop {
        match (at.next(), key.take()) {
            (Some(Word::Text(value)), None) => key = Some(value.clone()),
            (Some(Word::Open), Some(name)) => {
                path.push(name);
                if path.len() > 16 {
                    return None;
                }
                is_one |= path == ["achievements"];
            }
            (Some(Word::Close), None) => {
                path.pop()?;
            }
            (Some(Word::Text(value)), Some(name)) => {
                if let [root, id] = path.as_slice()
                    && root == "achievements"
                {
                    let one = found.entry(id.clone()).or_default();
                    match name.as_str() {
                        "earned" => {
                            one.0 = matches!(value.to_lowercase().as_str(), "1" | "true" | "yes");
                        }
                        "time" | "earned_time" => {
                            one.1 = time_of(value.trim().parse().unwrap_or(0));
                        }
                        _ => {}
                    }
                }
            }
            (None, None) if path.is_empty() => break,
            _ => return None,
        }
    }
    is_one.then(|| {
        found
            .into_iter()
            .filter(|(_, (earned, _))| *earned)
            .map(|(name, (_, unlock_time))| Unlock { name, unlock_time })
            .collect()
    })
}

/// Google's wire form, as far as it is needed.
struct Proto<'a>(&'a [u8]);

enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
}

impl<'a> Proto<'a> {
    fn number(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0..63).step_by(7) {
            let (byte, rest) = self.0.split_first()?;
            self.0 = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (one, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(one)
    }

    fn field(&mut self) -> Option<(u64, Field<'a>)> {
        let tag = self.number()?;
        let value = match tag & 7 {
            0 => Field::Number(self.number()?),
            1 => Field::Bytes(self.take(8)?),
            2 => {
                let size = usize::try_from(self.number()?).ok()?;
                Field::Bytes(self.take(size)?)
            }
            5 => Field::Bytes(self.take(4)?),
            _ => return None,
        };
        Some((tag >> 3, value))
    }
}

/// The first number of this field, also inside of what it holds.
fn first(bytes: &[u8], wanted: u64, deep: u8) -> Option<u64> {
    let mut proto = Proto(bytes);
    while !proto.0.is_empty() {
        match proto.field()? {
            (field, Field::Number(value)) if field == wanted => return Some(value),
            (_, Field::Bytes(inner)) if deep < 4 => {
                if let Some(value) = first(inner, wanted, deep + 1) {
                    return Some(value);
                }
            }
            _ => {}
        }
    }
    None
}

/// Ubisoft's own: a record for each one reached, with its number and time.
/// `None`: it isn't whole.
pub fn read_spool(bytes: &[u8]) -> Option<Vec<Unlock>> {
    let mut proto = Proto(bytes);
    let mut out: BTreeMap<u64, i64> = BTreeMap::new();
    while !proto.0.is_empty() {
        if let (1, Field::Bytes(record)) = proto.field()?
            && let (Some(id), Some(time)) = (first(record, 1, 0), first(record, 2, 0))
            && id > 0
            && time > 0
        {
            let time = time_of(i64::try_from(time).ok()?);
            let at = out.entry(id).or_insert(time);
            *at = (*at).min(time);
        }
    }
    let one = |(id, unlock_time): (u64, i64)| Unlock {
        name: id.to_string(),
        unlock_time,
    };
    Some(out.into_iter().map(one).collect())
}

/// What Steam's list calls an achievement that Ubisoft calls by its number:
/// the only one that ends in it. `None`: none does, or more than one.
pub fn steams_name<'a>(name: &str, list: &'a [String]) -> Option<&'a str> {
    if let Some(same) = list.iter().find(|one| one.eq_ignore_ascii_case(name)) {
        return Some(same);
    }
    let number = |text: &str| -> Option<u64> {
        let whole = text.parse().ok();
        whole.or_else(|| split_trailing_number(text).map(|(_, n)| n))
    };
    let wanted = number(name)?;
    let mut found = list.iter().filter(|one| number(one) == Some(wanted));
    match (found.next(), found.next()) {
        (Some(one), None) => Some(one),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadows_has_two_numbers() {
        assert_eq!(ids_of("3159330"), ["1081", "8006"]);
        assert!(ids_of("4115450").is_empty() && ids_of("x").is_empty());
    }

    #[test]
    fn runes_file_is_read_whole_or_not_at_all() {
        let text = concat!(
            "\u{feff}\"achievements\"\r\n{\r\n // x\r\n",
            " \"3\" { \"earned\" \"1\" \"time\" \"1700000000\" }\n",
            " \"4\" { \"earned\" \"0\" \"time\" \"0\" }\n}\n"
        );
        let list = read_cfg(text).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "3");
        assert_eq!(list[0].unlock_time, 1_700_000_000_000);
        assert_eq!(read_cfg("\"achievements\" { }"), Some(Vec::new()));
        let half = &text[..text.len() - 4];
        for bad in [half, "\"save\" { \"a\" \"1\" }", "", "{}", "x"] {
            assert_eq!(read_cfg(bad), None, "{bad}");
        }
    }

    #[test]
    fn ubisofts_file_is_read() {
        // { 1: { 1: { 1: id }, 2: time } }, one of them twice
        let time = |mut t: u64| {
            let mut out = vec![0x10];
            while t > 0x7f {
                out.push((t & 0x7f) as u8 | 0x80);
                t >>= 7;
            }
            out.push(t as u8);
            out
        };
        let record = |id: u8, t: u64| {
            let inner = [vec![0x0a, 2, 0x08, id], time(t)].concat();
            [vec![0x0a, inner.len() as u8], inner].concat()
        };
        let all = [
            record(12, 1_700_000_500),
            record(12, 1_700_000_000),
            record(7, 1_700_000_100),
        ]
        .concat();
        let list = read_spool(&all).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[1].name, "12");
        assert_eq!(list[1].unlock_time, 1_700_000_000_000);
        assert_eq!(read_spool(&all[..all.len() - 3]), None, "half written");
        assert_eq!(read_spool(b""), Some(Vec::new()));
    }

    #[test]
    fn a_number_is_only_taken_for_the_one_that_has_it() {
        let list = ["ACH_1", "ACH_12", "ACH_2", "DLC_2"].map(String::from);
        assert_eq!(steams_name("12", &list), Some("ACH_12"));
        assert_eq!(steams_name("Ach_1", &list), Some("ACH_1"));
        assert_eq!(steams_name("2", &list), None, "two end in it");
        assert_eq!(steams_name("9", &list), None);
    }

    #[test]
    fn files_are_found_and_two_players_are_not_mixed() {
        let root = std::env::temp_dir().join(format!("gh-uplay-{}", std::process::id()));
        let folders = Folders::wine(&root, "");
        let put = |path: PathBuf, text: &str| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let goldberg = folders.app_data.join("Goldberg UplayEmu Saves/8006");
        let rune = folders.documents.join("RUNE/Ubisoft Connect/achievements");
        put(goldberg.join("savegame.dat"), "x");
        assert!(files("3159330", &folders).is_empty(), "a folder is nothing");
        put(goldberg.join("achievements.json"), "{}");
        put(rune.join("u1/8006/achievements.cfg"), "\"achievements\" { }");
        assert_eq!(files("3159330", &folders).len(), 2);
        put(rune.join("u2/8006/achievements.cfg"), "\"achievements\" { }");
        assert_eq!(files("3159330", &folders).len(), 1);
        let second = rune.join("u2/8006/achievements.cfg");
        choose(vec![second.clone()]);
        assert_eq!(files("3159330", &folders)[1].path, second);
        choose(Vec::new());
        assert_eq!(files("3159330", &folders).len(), 1);
        std::fs::remove_dir_all(root).unwrap();
    }
}
