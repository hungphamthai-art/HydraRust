//! Achievements others keep on this device: Steam for its own games (also
//! those not installed any more), and the trophies of PS3, PS4 and Xbox 360
//! emulators. Only read. Where the files are and how they are built was
//! learnt from RPCS3, shadPS4 and PSerban93/Achievements (MIT).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::facts::{self, Fact};
use crate::trophies::Definition;

/// One game as its keeper has it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outside {
    pub title: String,
    pub steam: Option<u64>,
    /// `Steam`, `RPCS3`, `shadPS4`, `Xenia`.
    pub source: &'static str,
    /// Of Steam's: whose they are.
    pub account: Option<u64>,
    pub list: Vec<Definition>,
    /// Names and when they were reached, in milliseconds; 0: nobody knows.
    pub reached: Vec<(String, u64)>,
}

// ---- Steam

/// Steam's binary `KeyValues`.
#[derive(Debug, Default)]
struct Node {
    text: String,
    number: Option<i64>,
    below: Vec<(String, Node)>,
}

impl Node {
    fn get(&self, name: &str) -> Option<&Node> {
        self.below
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, node)| node)
    }

    fn count(&self) -> Option<i64> {
        self.number.or_else(|| self.text.parse().ok())
    }

    fn said(&self, name: &str) -> &str {
        self.get(name).map_or("", |n| n.text.as_str())
    }

    /// A text, or one a language.
    fn in_words(&self, name: &str) -> String {
        let Some(node) = self.get(name) else {
            return String::new();
        };
        ["vietnamese", "english"]
            .iter()
            .map(|l| node.said(l))
            .find(|t| !t.is_empty())
            .unwrap_or(&node.text)
            .to_string()
    }
}

fn nodes(bytes: &[u8], at: &mut usize, depth: usize) -> Option<Vec<(String, Node)>> {
    fn word(bytes: &[u8], at: &mut usize) -> Option<String> {
        let length = bytes.get(*at..)?.iter().position(|b| *b == 0)?;
        let text = String::from_utf8_lossy(&bytes[*at..*at + length]).into_owned();
        *at += length + 1;
        Some(text)
    }
    if depth > 16 {
        return None;
    }
    let mut out = Vec::new();
    while let Some(kind) = bytes.get(*at) {
        *at += 1;
        if *kind == 8 {
            return Some(out);
        }
        let name = word(bytes, at)?;
        let mut node = Node::default();
        match kind {
            0 => node.below = nodes(bytes, at, depth + 1)?,
            1 => node.text = word(bytes, at)?,
            2 | 3 | 4 | 6 => {
                let four: [u8; 4] = bytes.get(*at..*at + 4)?.try_into().ok()?;
                node.number = Some(i64::from(i32::from_le_bytes(four)));
                *at += 4;
            }
            7 | 10 => {
                let eight: [u8; 8] = bytes.get(*at..*at + 8)?.try_into().ok()?;
                node.number = Some(i64::from_le_bytes(eight));
                *at += 8;
            }
            _ => return None,
        }
        out.push((name, node));
    }
    // the outermost one has no end of its own in some files
    (depth == 0).then_some(out)
}

fn tree(file: &Path) -> Option<Node> {
    let bytes = std::fs::read(file).ok()?;
    let below = nodes(&bytes, &mut 0, 0)?;
    // the root's own name says nothing
    match <[_; 1]>::try_from(below) {
        Ok([(_, only)]) if !only.below.is_empty() => Some(only),
        Ok(one) => Some(Node {
            below: one.into(),
            ..Node::default()
        }),
        Err(below) => Some(Node {
            below,
            ..Node::default()
        }),
    }
}

/// What `appcache/stats` says of every game Steam ever showed here.
fn steam(root: &Path) -> Vec<Outside> {
    let folder = root.join("appcache/stats");
    let mut out: BTreeMap<(u64, u64), Outside> = BTreeMap::new();
    for file in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let Some((account, app)) = name
            .strip_prefix("UserGameStats_")
            .and_then(|n| n.strip_suffix(".bin"))
            .and_then(|n| {
                let (account, app) = n.split_once('_')?;
                Some((account.parse::<u64>().ok()?, app.parse::<u64>().ok()?))
            })
        else {
            continue;
        };
        let schema = folder.join(format!("UserGameStatsSchema_{app}.bin"));
        let (Some(own), Some(schema)) = (tree(&file.path()), tree(&schema)) else {
            continue;
        };
        let one = out.entry((account, app)).or_insert_with(|| Outside {
            title: schema.said("gamename").to_string(),
            steam: Some(app),
            source: "Steam",
            account: Some(account),
            ..Outside::default()
        });
        let stats = schema.get("stats").map(|s| s.below.as_slice());
        for (number, stat) in stats.unwrap_or_default() {
            let Some(bits) = stat.get("bits") else {
                continue;
            };
            let state = own.get(number);
            let data = state
                .and_then(|s| s.get("data")?.count())
                .unwrap_or_default() as u32;
            for (bit, trophy) in &bits.below {
                let name = trophy.said("name").to_string();
                let Some(at) = bit.parse::<u32>().ok().filter(|b| *b < 32) else {
                    continue;
                };
                if name.is_empty() {
                    continue;
                }
                if !one.list.iter().any(|d| d.name == name)
                    && let Some(display) = trophy.get("display")
                {
                    let icon = display.said("icon");
                    one.list.push(Definition {
                        name: name.clone(),
                        title: display.in_words("name"),
                        description: display.in_words("desc"),
                        icon: if icon.is_empty() {
                            String::new()
                        } else {
                            format!("{}/{app}/{icon}", crate::trophies::STEAM_PICTURES)
                        },
                        hidden: display.get("hidden").and_then(Node::count) == Some(1),
                        ..Definition::default()
                    });
                }
                if data & (1 << at) != 0 && !one.reached.iter().any(|r| r.0 == name) {
                    let time = state
                        .and_then(|s| s.get("AchievementTimes")?.get(bit)?.count())
                        .and_then(|t| u64::try_from(t).ok())
                        .unwrap_or(0);
                    one.reached.push((name, time * 1000));
                }
            }
        }
    }
    out.into_values()
        .filter(|o| !o.list.is_empty() && !o.title.is_empty())
        .collect()
}

// ---- PlayStation

/// Microseconds since the year 1.
fn from_ticks(ticks: u64) -> u64 {
    (ticks / 1000).saturating_sub(62_135_596_800_000)
}

/// `TROPCONF.SFM`, and shadPS4's own copy of it that also says what was
/// reached.
fn trophy_list(bytes: &[u8]) -> Option<Outside> {
    let text = String::from_utf8_lossy(bytes);
    // a signature stands before it
    let facts = facts::of(text[text.find('<')?..].as_bytes())?;
    let mut out = Outside::default();
    let mut last: Option<String> = None;
    let mut reached: BTreeMap<String, (bool, u64)> = BTreeMap::new();
    for (path, fact) in &facts.all {
        let Some(what) = path.strip_prefix("trophyconf/") else {
            continue;
        };
        let said = match fact {
            Fact::Text(text) => text.clone(),
            Fact::Number(n) => n.to_string(),
            Fact::Yes(yes) => yes.to_string(),
        };
        match what {
            "title-name" => out.title = said,
            "trophy/@id" => {
                let id = fact.number()?.to_string();
                out.list.push(Definition {
                    name: id.clone(),
                    ..Definition::default()
                });
                last = Some(id);
            }
            _ => {
                let (Some(trophy), Some(id)) = (out.list.last_mut(), &last) else {
                    continue;
                };
                match what {
                    "trophy/name" => trophy.title = said,
                    "trophy/detail" => trophy.description = said,
                    "trophy/@hidden" => trophy.hidden = fact.holds(),
                    "trophy/@ttype" => {
                        trophy.rarity = match said.as_str() {
                            "P" => "platinum",
                            "G" => "gold",
                            "S" => "silver",
                            _ => "bronze",
                        }
                        .into();
                    }
                    "trophy/@unlockstate" => {
                        reached.entry(id.clone()).or_default().0 = fact.holds();
                    }
                    "trophy/@timestamp" => {
                        reached.entry(id.clone()).or_default().1 =
                            fact.number().unwrap_or(0.) as u64;
                    }
                    _ => {}
                }
            }
        }
    }
    out.reached = reached
        .into_iter()
        .filter(|(_, (yes, _))| *yes)
        .map(|(id, (_, at))| {
            // seconds since 1970, or the console's clock
            let at = match at {
                0..100_000_000_000 => at * 1000,
                at => from_ticks(at),
            };
            (id, at)
        })
        .collect();
    (!out.list.is_empty() && !out.title.is_empty()).then_some(out)
}

/// `TROPUSR.DAT`: which were reached, and when.
fn trophy_state(bytes: &[u8]) -> Option<Vec<(String, u64)>> {
    let small = |at: usize| {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(four))
    };
    let big = |at: usize| {
        let eight: [u8; 8] = bytes.get(at..at + 8)?.try_into().ok()?;
        Some(u64::from_be_bytes(eight))
    };
    if small(0)? != 0x818F_54AD {
        return None;
    }
    let mut out = Vec::new();
    for table in 0..small(8)?.min(16) as usize {
        let head = 48 + table * 32;
        if small(head)? != 6 {
            continue;
        }
        let offset = usize::try_from(big(head + 16)?).ok()?;
        for entry in 0..small(head + 12)?.min(512) as usize {
            let at = offset.checked_add(entry * (16 + small(head + 4)? as usize))?;
            if small(at + 20)? & 1 == 1 {
                out.push((small(at + 16)?.to_string(), from_ticks(big(at + 32)?)));
            }
        }
    }
    Some(out)
}

fn folders(of: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(of)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect()
}

/// `/dev_hdd0/: …` of RPCS3's `vfs.yml`: the disk may be elsewhere.
fn moved_disk(base: &Path) -> Option<PathBuf> {
    let text = ["config/vfs.yml", "vfs.yml"]
        .iter()
        .find_map(|f| std::fs::read_to_string(base.join(f)).ok())?;
    let value = text
        .lines()
        .find_map(|l| l.strip_prefix("/dev_hdd0/:"))?
        .trim()
        .trim_matches(['"', '\''])
        .to_string();
    let path = match value.strip_prefix("$(EmulatorDir)") {
        Some(rest) => base.join(rest.trim_start_matches(['/', '\\'])),
        None => PathBuf::from(value),
    };
    path.is_absolute().then_some(path)
}

/// Where the emulators keep them. `home`: the user's folder.
fn emulators(home: &Path) -> Vec<(&'static str, PathBuf)> {
    let mut out = Vec::new();
    let mut ps3: Vec<PathBuf> = [
        ".config/rpcs3",
        ".local/share/rpcs3",
        ".var/app/net.rpcs3.RPCS3/config/rpcs3",
        "Emulation/storage/rpcs3",
        "AppData/Local/rpcs3",
        "RPCS3",
        "Desktop/RPCS3",
        "Downloads/RPCS3",
    ]
    .iter()
    .map(|p| home.join(p))
    .collect();
    if cfg!(windows) {
        for drive in ["C:/", "D:/", "E:/", "F:/"] {
            for below in ["RPCS3", "Emulators/RPCS3", "Games/RPCS3"] {
                ps3.push(Path::new(drive).join(below));
            }
        }
    }
    for base in ps3 {
        let disk = if base.join("dev_hdd0").is_dir() || !base.is_dir() {
            base.join("dev_hdd0")
        } else {
            base.clone()
        };
        for disk in [Some(disk), moved_disk(&base)].into_iter().flatten() {
            out.extend(
                folders(&disk.join("home"))
                    .iter()
                    .map(|user| ("RPCS3", user.join("trophy"))),
            );
        }
    }
    for base in [
        ".local/share/shadPS4",
        ".config/shadPS4",
        ".var/app/net.shadps4.shadPS4/data/shadPS4",
        "AppData/Roaming/shadPS4",
        "Emulation/storage/shadps4",
    ] {
        for base in [home.join(base), home.join(base).join("user")] {
            out.push(("shadPS4", base.join("trophy")));
            out.push(("shadPS4", base.join("game_data")));
            out.extend(
                folders(&base.join("home"))
                    .iter()
                    .map(|user| ("shadPS4", user.join("trophy"))),
            );
        }
    }
    for base in [
        "Documents/Xenia",
        ".local/share/Xenia",
        "Emulation/roms/xbox360",
        "Emulation/storage/xenia",
    ] {
        out.push(("Xenia", home.join(base).join("content")));
    }
    out.retain(|(_, p)| p.is_dir());
    out.sort();
    out.dedup();
    out
}

fn playstation(source: &'static str, root: &Path) -> Vec<Outside> {
    let mut out: Vec<Outside> = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .max_depth(5)
        .into_iter()
        .flatten()
        .take(20_000)
        .filter(|e| e.file_type().is_file())
    {
        let name = entry.file_name().to_string_lossy().to_uppercase();
        let one = if source == "RPCS3" && name == "TROPCONF.SFM" {
            std::fs::read(entry.path())
                .ok()
                .and_then(|b| trophy_list(&b))
                .map(|mut one| {
                    let state = entry.path().with_file_name("TROPUSR.DAT");
                    let state = std::fs::read(state).ok().and_then(|b| trophy_state(&b));
                    one.reached = state.unwrap_or_default();
                    one
                })
        } else if source == "shadPS4"
            && (name == "TROP.XML" || name.starts_with("NPWR") && name.ends_with(".XML"))
        {
            std::fs::read(entry.path())
                .ok()
                .and_then(|b| trophy_list(&b))
        } else {
            None
        };
        if let Some(mut one) = one {
            one.source = source;
            out.push(one);
        }
    }
    out
}

// ---- Xbox 360

/// A game's profile file: `XDBF` with an entry an achievement.
fn xbox(bytes: &[u8]) -> Option<Outside> {
    if !bytes.starts_with(b"XDBF") {
        return None;
    }
    // Xenia wrote them in the PC's order for a while
    let first: [u8; 4] = bytes.get(4..8)?.try_into().ok()?;
    let big = (0x1_0000..=0x2_0000).contains(&u32::from_be_bytes(first));
    let n4 = |at: usize| {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(four)
        } else {
            u32::from_le_bytes(four)
        })
    };
    let n2 = |at: usize| {
        let two: [u8; 2] = bytes.get(at..at + 2)?.try_into().ok()?;
        Some(if big {
            u16::from_be_bytes(two)
        } else {
            u16::from_le_bytes(two)
        })
    };
    let n8 = |at: usize| {
        let eight: [u8; 8] = bytes.get(at..at + 8)?.try_into().ok()?;
        Some(if big {
            u64::from_be_bytes(eight)
        } else {
            u64::from_le_bytes(eight)
        })
    };
    let words = |at: &mut usize| {
        let mut units = Vec::new();
        while let Some(pair) = bytes.get(*at..*at + 2) {
            *at += 2;
            match u16::from_be_bytes([pair[0], pair[1]]) {
                0 => break,
                unit => units.push(unit),
            }
        }
        String::from_utf16_lossy(&units)
    };
    let (room, used, free) = (n4(8)? as usize, n4(12)? as usize, n4(16)? as usize);
    let data = 24usize
        .checked_add(room.checked_mul(18)?)?
        .checked_add(free.checked_mul(8)?)?;
    let mut out = Outside {
        source: "Xenia",
        ..Outside::default()
    };
    for entry in 0..used.min(room).min(4096) {
        let head = 24 + entry * 18;
        let (space, id) = (n2(head)?, n8(head + 2)?);
        let at = data.checked_add(n4(head + 10)? as usize)?;
        if space == 5 && id == 0x8000 {
            out.title = words(&mut { at });
        }
        // 1<<32 and 1<<33 only say how it went to the server
        if space != 1 || id >= 1 << 32 || n4(at) != Some(0x1c) {
            continue;
        }
        let name = n4(at + 4)?.to_string();
        let mut text = at + 0x1c;
        let title = words(&mut text);
        let (done, still) = (words(&mut text), words(&mut text));
        if n4(at + 16)? & 0x20000 != 0 {
            let time = n8(at + 20)? / 10_000;
            out.reached
                .push((name.clone(), time.saturating_sub(11_644_473_600_000)));
        }
        out.list.push(Definition {
            name,
            title,
            description: if done.is_empty() { still } else { done },
            points: n4(at + 12).map(i64::from),
            ..Definition::default()
        });
    }
    (!out.list.is_empty() && !out.title.is_empty()).then_some(out)
}

// ---- Playnite

/// What its plugin SuccessStory gathered: a file a game.
pub fn playnite(home: &Path) -> Vec<Outside> {
    let data = home.join(
        "AppData/Roaming/Playnite/ExtensionsData/cebe6d32-8c46-4459-b993-5a5189d60788/SuccessStory",
    );
    std::fs::read_dir(data)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| success_story(&std::fs::read(e.path()).ok()?))
        .collect()
}

fn success_story(bytes: &[u8]) -> Option<Outside> {
    use serde_json::Value;
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let whole: Value = serde_json::from_slice(bytes).ok()?;
    let mut out = Outside {
        title: whole.get("Name")?.as_str()?.to_string(),
        source: "Playnite",
        ..Outside::default()
    };
    // marked by hand there: that is no proof here
    if whole.get("IsManual").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    for item in whole.get("Items")?.as_array()? {
        let text = |name: &str| item.get(name).and_then(Value::as_str).unwrap_or_default();
        let name = Some(text("ApiName"))
            .filter(|n| !n.is_empty())
            .unwrap_or(text("Name"));
        if name.is_empty() {
            continue;
        }
        let at = chrono::DateTime::parse_from_rfc3339(text("DateUnlocked"))
            .ok()
            // `0001-01-01` and before consoles had any: not reached
            .filter(|d| d.timestamp() > 1_000_000_000);
        if let Some(at) = at {
            out.reached
                .push((name.into(), at.timestamp_millis() as u64));
        }
        out.list.push(Definition {
            name: name.into(),
            title: text("Name").into(),
            description: text("Description").into(),
            icon: Some(text("UrlUnlocked"))
                .filter(|u| u.starts_with("http"))
                .unwrap_or_default()
                .into(),
            hidden: item.get("IsHidden").and_then(Value::as_bool) == Some(true),
            percent: item.get("Percent").and_then(Value::as_f64),
            ..Definition::default()
        });
    }
    // Steam's page of the game says its number
    out.steam = whole
        .pointer("/SourcesLink/Url")
        .and_then(Value::as_str)
        .filter(|u| u.contains("steam"))
        .and_then(|u| u.split('/').find_map(|p| p.parse::<u64>().ok()))
        .filter(|n| *n < 100_000_000);
    (!out.list.is_empty()).then_some(out)
}

// ----

/// Together: of two profiles of a game, what either reached. Not of two
/// accounts of Steam: they may be two people.
pub fn all(steam_roots: &[PathBuf], home: Option<&Path>) -> Vec<Outside> {
    let mut found: Vec<Outside> = steam_roots.iter().flat_map(|r| steam(r)).collect();
    for (source, root) in home.map(emulators).unwrap_or_default() {
        if source != "Xenia" {
            found.extend(playstation(source, &root));
            continue;
        }
        let files = walkdir::WalkDir::new(&root)
            .max_depth(8)
            .into_iter()
            .flatten()
            .take(100_000)
            .filter(|e| {
                e.path()
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("gpd"))
            });
        found.extend(files.filter_map(|e| xbox(&std::fs::read(e.path()).ok()?)));
    }
    let mut out: Vec<Outside> = Vec::new();
    for one in found {
        let same = out.iter_mut().find(|o| {
            (o.source, o.account, o.steam) == (one.source, one.account, one.steam)
                && o.title == one.title
        });
        match same {
            Some(old) => {
                for (name, at) in one.reached {
                    if !old.reached.iter().any(|r| r.0 == name) {
                        old.reached.push((name, at));
                    }
                }
            }
            None => out.push(one),
        }
    }
    out
}

/// When any of the emulators' files last changed, to look again only then.
pub fn changed(home: &Path) -> Option<SystemTime> {
    let mut seen = BTreeSet::new();
    for (_, root) in emulators(home) {
        for entry in walkdir::WalkDir::new(&root)
            .max_depth(8)
            .into_iter()
            .flatten()
            .take(20_000)
        {
            let name = entry.file_name().to_string_lossy().to_uppercase();
            if (name == "TROPUSR.DAT" || name.ends_with(".XML") || name.ends_with(".GPD"))
                && let Ok(time) = entry
                    .metadata()
                    .map_err(|_| ())
                    .and_then(|m| m.modified().map_err(|_| ()))
            {
                seen.insert(time);
            }
        }
    }
    seen.pop_last()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(kind: u8, name: &str) -> Vec<u8> {
        [&[kind], name.as_bytes(), &[0]].concat()
    }
    fn said(name: &str, text: &str) -> Vec<u8> {
        [word(1, name), text.as_bytes().to_vec(), vec![0]].concat()
    }
    fn count(name: &str, n: i32) -> Vec<u8> {
        [word(2, name), n.to_le_bytes().to_vec()].concat()
    }
    fn under(name: &str, parts: &[Vec<u8>]) -> Vec<u8> {
        [word(0, name), parts.concat(), vec![8]].concat()
    }

    #[test]
    fn steam_keeps_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("appcache/stats");
        std::fs::create_dir_all(&folder).unwrap();
        let bit = |at: &str, name: &str, title: &str| {
            under(
                at,
                &[
                    said("name", name),
                    under(
                        "display",
                        &[
                            under("name", &[said("english", title)]),
                            under("desc", &[said("english", "Do it")]),
                            said("hidden", "1"),
                            said("icon", "abc.jpg"),
                        ],
                    ),
                ],
            )
        };
        let bits = under(
            "bits",
            &[bit("0", "ACH_A", "First"), bit("3", "ACH_B", "Second")],
        );
        let schema = under(
            "319630",
            &[
                said("gamename", "Life is Strange"),
                under("stats", &[under("1", &[said("type", "4"), bits])]),
            ],
        );
        let own = under(
            "cache",
            &[
                count("crc", 1),
                under(
                    "1",
                    &[
                        count("data", 8),
                        under("AchievementTimes", &[count("3", 1_700_000_000)]),
                    ],
                ),
            ],
        );
        std::fs::write(folder.join("UserGameStatsSchema_319630.bin"), schema).unwrap();
        std::fs::write(folder.join("UserGameStats_77_319630.bin"), own).unwrap();
        let found = all(&[dir.path().to_path_buf()], None);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Life is Strange");
        assert_eq!(found[0].account, Some(77));
        assert_eq!(found[0].list.len(), 2);
        assert!(found[0].list[0].hidden && found[0].list[0].icon.ends_with("/319630/abc.jpg"));
        assert_eq!(found[0].reached, [("ACH_B".to_string(), 1_700_000_000_000)]);
    }

    const LIST: &str = "<!--Sce-Np-Trophy-Signature: 00--><trophyconf version=\"1.1\"><npcommid>NPWR1_00</npcommid><title-name>Stone Path</title-name><trophy id=\"000\" hidden=\"no\" ttype=\"P\" pid=\"-1\"><name>All</name><detail>Get all</detail></trophy><trophy id=\"001\" hidden=\"yes\" ttype=\"B\" pid=\"000\"><name>Step</name><detail>Walk</detail></trophy></trophyconf>";

    #[test]
    fn playstation_three_and_four() {
        let dir = tempfile::tempdir().unwrap();
        let set = dir
            .path()
            .join(".config/rpcs3/dev_hdd0/home/00000001/trophy/NPWR1_00");
        std::fs::create_dir_all(&set).unwrap();
        std::fs::write(set.join("TROPCONF.SFM"), LIST).unwrap();
        let mut state = 0x818F_54ADu32.to_be_bytes().to_vec();
        state.extend([0; 4]);
        state.extend(1u32.to_be_bytes());
        state.extend([0; 36]);
        for n in [6u32, 0x60, 1, 2] {
            state.extend(n.to_be_bytes());
        }
        state.extend(80u64.to_be_bytes());
        state.extend([0; 8]);
        for (id, on) in [(0u32, 0u32), (1, 1)] {
            for n in [6, 0x60, id, 0, id, on, 0, 0] {
                state.extend(n.to_be_bytes());
            }
            let ticks = (62_135_596_800_000u64 + 1_700_000_000_000) * 1000;
            state.extend(ticks.to_be_bytes());
            state.extend(ticks.to_be_bytes());
            state.extend([0; 64]);
        }
        std::fs::write(set.join("TROPUSR.DAT"), state).unwrap();

        let set = dir.path().join(".local/share/shadPS4/home/1000/trophy");
        std::fs::create_dir_all(&set).unwrap();
        let own = LIST.replace(
            "<trophy id=\"001\"",
            "<trophy unlockstate=\"true\" timestamp=\"1700000000\" id=\"001\"",
        );
        let own = own.replace(
            "<trophy unlockstate=\"true\" timestamp=\"1700000000\" id=\"001\"",
            "<trophy id=\"001\" unlockstate=\"true\" timestamp=\"1700000000\"",
        );
        std::fs::write(set.join("NPWR1_00.xml"), own).unwrap();

        let found = all(&[], Some(dir.path()));
        assert_eq!(found.len(), 2);
        for one in &found {
            assert_eq!(one.title, "Stone Path");
            assert_eq!(one.reached, [("1".to_string(), 1_700_000_000_000)]);
            assert_eq!(one.list[0].rarity, "platinum");
            assert_eq!(one.list[1].title, "Step");
            assert!(one.list[1].hidden);
        }
        assert!(changed(dir.path()).is_some());
    }

    #[test]
    fn success_story_of_playnite() {
        let file = r#"{"Name":"Stray","IsManual":false,"SourcesLink":{"Url":"https://steamcommunity.com/stats/1332010/achievements"},
            "Items":[{"Name":"Cat","ApiName":"A1","Description":"d","DateUnlocked":"2023-11-14T22:13:20Z","IsHidden":false,"Percent":12.5},
                     {"Name":"Dog","ApiName":"A2","DateUnlocked":"0001-01-01T00:00:00Z"},{"Name":"Bird","ApiName":"A3","DateUnlocked":null}]}"#;
        let one = success_story(file.as_bytes()).unwrap();
        assert_eq!(one.steam, Some(1332010));
        assert_eq!(one.reached, [("A1".to_string(), 1_700_000_000_000)]);
        assert_eq!(one.list.len(), 3);
        assert!(
            success_story(
                &file
                    .replace("false,\"Sources", "true,\"Sources")
                    .into_bytes()
            )
            .is_none()
        );
    }

    #[test]
    fn xbox_360() {
        let text = |t: &str| {
            let mut out: Vec<u8> = t.encode_utf16().flat_map(u16::to_be_bytes).collect();
            out.extend([0, 0]);
            out
        };
        let mut one = Vec::new();
        for n in [0x1cu32, 7, 1, 20, 0x20000] {
            one.extend(n.to_be_bytes());
        }
        one.extend(((1_700_000_000_000u64 + 11_644_473_600_000) * 10_000).to_be_bytes());
        one.extend([text("Hero"), text("You did it"), text("Do it")].concat());
        let title = text("Ring Story");
        let mut file = b"XDBF".to_vec();
        for n in [0x1_0000u32, 2, 2, 0, 0] {
            file.extend(n.to_be_bytes());
        }
        for (space, id, at, size) in [
            (1u16, 7u64, 0, one.len()),
            (5, 0x8000, one.len(), title.len()),
        ] {
            file.extend(space.to_be_bytes());
            file.extend(id.to_be_bytes());
            file.extend((at as u32).to_be_bytes());
            file.extend((size as u32).to_be_bytes());
        }
        file.extend(one);
        file.extend(title);
        let found = xbox(&file).unwrap();
        assert_eq!(found.title, "Ring Story");
        assert_eq!(found.list[0].title, "Hero");
        assert_eq!(found.list[0].points, Some(20));
        assert_eq!(found.reached, [("7".to_string(), 1_700_000_000_000)]);
    }
}
