//! Game Hub's own achievements for a game, with a rule for each that says
//! what in a save, or in the hours that were counted, proves it. The packs
//! are made for the user's games and fetched without a new version of the
//! app. What nothing proves is never unlocked.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use hub_discovery::manifest::normalize;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::facts::{self, Facts, word_fits};
use crate::model::{Result, read_json, write_json};
use crate::play::{self, Event};
use crate::trophies::Definition;

const FOLDER: &str = "packs";
const INDEX: &str = "index.json";
const FROM: &str =
    "https://raw.githubusercontent.com/hungphamthai-art/HydraRust/gamehub/packs/packs";
/// Saves that are read for a game, the newest first.
const MOST_FILES: usize = 40;
const LOOK_EVERY: Duration = Duration::from_secs(3);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Raw {
    /// The bytes right behind this text.
    pub after: String,
    pub skip: usize,
    /// `u8`, `u16`, `u32`, `i32`, `f32`, `u64`.
    #[serde(rename = "as")]
    pub kind: String,
}

/// What has to be so. Of the fields one says what is asked, the rest how.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Rule {
    pub all: Vec<Rule>,
    pub any: Vec<Rule>,
    pub not: Option<Box<Rule>>,
    /// A name in the save, with `*` and `**`.
    pub fact: Option<String>,
    /// In a file nothing else can read.
    pub raw: Option<Raw>,
    /// `is`, `least`, `most`, `has`, `count`, `sum`, `max`. Without one: it
    /// is there and not nothing.
    pub op: String,
    pub value: Option<Value>,
    /// For `count` and `sum`: this many. For `least` the value itself.
    pub need: Option<f64>,
    /// Only in saves with this name.
    pub file: Option<String>,
    pub hours: Option<f64>,
    pub days: Option<f64>,
    pub sessions: Option<f64>,
    /// Others of the same game that were reached.
    pub reached: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Goal {
    /// The same name as on the game's own list: then it is that one.
    #[serde(flatten)]
    pub definition: Definition,
    pub rule: Option<Rule>,
}

/// What the user can do so that more is read.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Way {
    pub title: String,
    pub text: String,
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Pack {
    pub format: u32,
    pub title: String,
    pub steam: Option<u64>,
    /// Other names of the game.
    pub names: Vec<String>,
    pub version: u32,
    /// Names of the saves; empty: all of them.
    pub files: Vec<String>,
    /// More places, for logs and games that keep things elsewhere: below
    /// `<install>`, `<appdata>`, `<localappdata>`, `<locallow>`,
    /// `<documents>` or `<savedgames>`.
    pub places: Vec<String>,
    /// How the game hides them, see [`facts::open`].
    pub unpack: Vec<String>,
    pub goals: Vec<Goal>,
    pub ways: Vec<Way>,
}

/// The newest kind of pack this version understands.
const FORMAT: u32 = 1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Listed {
    file: String,
    version: u32,
}

fn is_plain(name: &str) -> bool {
    name.ends_with(".json")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Gets the packs that are new. How many.
pub fn fetch(folder: &Path) -> Result<usize> {
    let index: Vec<Listed> =
        serde_json::from_slice(&crate::trophies::get(folder, &format!("{FROM}/{INDEX}"))?)
            .map_err(|e| e.to_string())?;
    let own = folder.join(FOLDER);
    std::fs::create_dir_all(&own).map_err(|e| e.to_string())?;
    let known: HashMap<String, u32> = read_json::<Vec<Listed>>(&own.join(INDEX))
        .ok()
        .flatten()
        .unwrap_or_default()
        .into_iter()
        .map(|l| (l.file, l.version))
        .collect();
    let mut count = 0;
    let mut have = Vec::new();
    for one in index.into_iter().filter(|l| is_plain(&l.file)) {
        let path = own.join(&one.file);
        if known.get(&one.file) != Some(&one.version) || !path.is_file() {
            let bytes = crate::trophies::get(folder, &format!("{FROM}/{}", one.file))?;
            let pack: Pack =
                serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", one.file))?;
            // a later version of the app reads it
            if pack.format > FORMAT {
                continue;
            }
            write_json(&path, &pack)?;
            count += 1;
        }
        have.push(one);
    }
    write_json(&own.join(INDEX), &have)?;
    Ok(count)
}

pub fn all(folder: &Path) -> Vec<Pack> {
    // the user's own come first
    let files = [OWN, FOLDER].map(|own| {
        let mut files: Vec<PathBuf> = std::fs::read_dir(folder.join(own))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "json"))
            .filter(|p| p.file_name().is_none_or(|n| n != INDEX))
            .collect();
        files.sort();
        files
    });
    files
        .concat()
        .iter()
        .filter_map(|f| read_json(f).ok().flatten())
        .chain(BUILT_IN.iter().filter_map(|p| serde_json::from_str(p).ok()))
        .collect()
}

/// For saves only this version can read. A fetched one of the same game wins.
const BUILT_IN: &[&str] = &[include_str!("../packs/elden-ring.json")];

/// Packs the user brought, beside those that are fetched.
const OWN: &str = "own-packs";

/// Takes a pack from a file, for the user's own games. Its title.
pub fn import(folder: &Path, file: &Path) -> Result<String> {
    if std::fs::metadata(file).map_err(|e| e.to_string())?.len() > 8 << 20 {
        return Err("too big for a pack".into());
    }
    let pack: Pack = read_json(file)?.ok_or("no such file")?;
    if pack.title.trim().is_empty() || pack.goals.is_empty() && pack.ways.is_empty() {
        return Err("not a pack".into());
    }
    if pack.format > FORMAT {
        return Err("a later version of Game Hub reads this".into());
    }
    let name = pack.steam.map_or_else(
        || format!("n-{}", normalize(&pack.title)),
        |s| format!("s-{s}"),
    );
    let name: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    write_json(&folder.join(OWN).join(format!("{name}.json")), &pack)?;
    Ok(pack.title)
}

/// Every place of a game that a pack may name.
pub fn more_places(
    pack: &Pack,
    install: Option<&Path>,
    user: Option<&Path>,
    out: &mut Vec<PathBuf>,
) {
    for place in &pack.places {
        let (root, rest) = place.split_once('/').unwrap_or((place, ""));
        // nothing outside the game's own
        if rest.split(['/', '\\']).any(|p| p == "..") {
            continue;
        }
        let below = match root {
            "<appdata>" => "AppData/Roaming",
            "<localappdata>" => "AppData/Local",
            "<locallow>" => "AppData/LocalLow",
            "<documents>" => "Documents",
            "<savedgames>" => "Saved Games",
            _ => "",
        };
        let root = match (root, below) {
            ("<install>", _) => install.map(Path::to_path_buf),
            (_, "") => None,
            (_, below) => user.map(|u| u.join(below)),
        };
        // a whole folder of the user's is no place of a game
        if let Some(root) = root.filter(|_| !rest.is_empty()) {
            out.push(root.join(rest));
        }
    }
}

impl Pack {
    fn asks_bytes(&self) -> bool {
        fn asks(rule: &Rule) -> bool {
            rule.raw.is_some()
                || rule.all.iter().chain(&rule.any).any(asks)
                || rule.not.as_ref().is_some_and(|r| asks(r))
        }
        self.goals.iter().filter_map(|g| g.rule.as_ref()).any(asks)
    }

    pub fn is_for(&self, title: &str, steam: Option<u64>) -> bool {
        let title = normalize(title);
        steam.is_some() && self.steam == steam
            || !title.is_empty()
                && (normalize(&self.title) == title
                    || self.names.iter().any(|n| normalize(n) == title))
    }
}

pub fn of(folder: &Path, title: &str, steam: Option<u64>) -> Option<Pack> {
    all(folder).into_iter().find(|p| p.is_for(title, steam))
}

// ---- the rules

/// How far one is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Far {
    pub have: f64,
    pub need: f64,
    pub done: bool,
    /// The save that says so; empty: the hours.
    pub proof: String,
}

impl Far {
    fn of(have: f64, need: f64, proof: &str) -> Far {
        Far {
            have,
            need,
            done: have >= need,
            proof: proof.into(),
        }
    }

    fn part(&self) -> f64 {
        if self.done {
            1.
        } else if self.need > 0. {
            (self.have / self.need).clamp(0., 0.999)
        } else {
            0.
        }
    }
}

/// A save as it was read.
pub struct Read {
    pub name: String,
    pub modified_ms: u64,
    facts: Facts,
    bytes: Vec<u8>,
}

/// What was counted of a game.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counted {
    pub hours: f64,
    pub days: f64,
    pub sessions: f64,
}

impl Counted {
    pub fn of(events: &[&Event]) -> Counted {
        let earlier = events
            .iter()
            .filter(|e| e.kind == play::Kind::Earlier)
            .map(|e| e.played_ms)
            .max()
            .unwrap_or(0);
        let played: Vec<_> = events
            .iter()
            .filter(|e| e.kind == play::Kind::Played)
            .collect();
        let total = earlier + played.iter().map(|e| e.played_ms).sum::<u64>();
        let days: std::collections::BTreeSet<i64> = played
            .iter()
            .map(|e| (e.started_ms as i64 + i64::from(e.offset_minutes) * 60_000) / 86_400_000)
            .collect();
        Counted {
            hours: total as f64 / 3_600_000.,
            days: days.len() as f64,
            sessions: played.len() as f64,
        }
    }
}

fn raw_number(raw: &Raw, bytes: &[u8]) -> Option<f64> {
    let mark = raw.after.as_bytes();
    let start = if mark.is_empty() {
        0
    } else {
        bytes.windows(mark.len()).position(|w| w == mark)? + mark.len()
    };
    let rest = bytes.get(start.checked_add(raw.skip)?..)?;
    Some(match raw.kind.as_str() {
        // the text itself is the proof
        "" => 1.,
        "u8" => f64::from(*rest.first()?),
        "u16" => f64::from(u16::from_le_bytes(rest.get(..2)?.try_into().ok()?)),
        "u32" => f64::from(u32::from_le_bytes(rest.get(..4)?.try_into().ok()?)),
        "i32" => f64::from(i32::from_le_bytes(rest.get(..4)?.try_into().ok()?)),
        "f32" => f64::from(f32::from_le_bytes(rest.get(..4)?.try_into().ok()?)),
        "u64" => u64::from_le_bytes(rest.get(..8)?.try_into().ok()?) as f64,
        _ => return None,
    })
}

impl Rule {
    fn names_a_file(&self) -> bool {
        self.file.is_some()
            || self.all.iter().chain(&self.any).any(Rule::names_a_file)
            || self.not.as_ref().is_some_and(|r| r.names_a_file())
    }

    /// `None`: nothing here can say.
    fn ask(&self, saves: &[&Read], counted: Counted, done: &dyn Fn(&str) -> bool) -> Option<Far> {
        if !self.all.is_empty() {
            let parts: Vec<Far> = self
                .all
                .iter()
                .map(|r| r.ask(saves, counted, done))
                .collect::<Option<_>>()?;
            if let [one] = parts.as_slice() {
                return Some(one.clone());
            }
            let reached = parts.iter().filter(|p| p.done).count() as f64;
            let proof = parts
                .iter()
                .map(|p| p.proof.as_str())
                .find(|p| !p.is_empty());
            return Some(Far::of(
                reached,
                parts.len() as f64,
                proof.unwrap_or_default(),
            ));
        }
        if !self.any.is_empty() {
            return self
                .any
                .iter()
                .filter_map(|r| r.ask(saves, counted, done))
                .max_by(|a, b| a.part().total_cmp(&b.part()));
        }
        if let Some(rule) = &self.not {
            let far = rule.ask(saves, counted, done)?;
            return Some(Far::of(f64::from(u8::from(!far.done)), 1., &far.proof));
        }
        for (need, have) in [
            (self.hours, counted.hours),
            (self.days, counted.days),
            (self.sessions, counted.sessions),
        ] {
            if let Some(need) = need {
                return Some(Far::of(have, need, ""));
            }
        }
        if !self.reached.is_empty() {
            let have = self.reached.iter().filter(|n| done(n)).count();
            return Some(Far::of(have as f64, self.reached.len() as f64, ""));
        }
        if self.fact.is_none() && self.raw.is_none() {
            return None;
        }
        saves
            .iter()
            .filter(|s| {
                self.file
                    .as_ref()
                    .is_none_or(|f| word_fits(&f.to_lowercase(), &s.name.to_lowercase()))
            })
            .filter_map(|s| self.ask_one(s))
            .max_by(|a, b| a.part().total_cmp(&b.part()))
    }

    fn ask_one(&self, save: &Read) -> Option<Far> {
        let value = self.value.as_ref();
        let wanted = value.and_then(Value::as_f64);
        if let Some(raw) = &self.raw {
            let number = raw_number(raw, &save.bytes);
            return Some(match (self.op.as_str(), number) {
                (_, None) => Far::of(0., 1., &save.name),
                ("is", Some(n)) => Far::of(f64::from(u8::from(Some(n) == wanted)), 1., &save.name),
                (_, Some(n)) => Far::of(n, wanted.unwrap_or(1.), &save.name),
            });
        }
        let pattern = self.fact.as_deref()?;
        let mut found = save.facts.like(pattern).map(|f| &f.1).peekable();
        // another kind of save has other names: that isn't a no
        let there = found.peek().is_some();
        let yes = |yes: bool| Far::of(f64::from(u8::from(yes)), 1., &save.name);
        let numbers = |found: &mut dyn Iterator<Item = &facts::Fact>| -> Vec<f64> {
            found.filter_map(facts::Fact::number).collect()
        };
        Some(match self.op.as_str() {
            "count" => {
                let have = found
                    .filter(|f| value.map_or_else(|| f.holds(), |v| f.is(v)))
                    .count();
                Far::of(have as f64, self.need.unwrap_or(1.), &save.name)
            }
            "sum" => {
                let have = numbers(&mut found).iter().sum();
                Far::of(have, self.need.or(wanted).unwrap_or(1.), &save.name)
            }
            _ if !there => Far {
                need: self.need.or(wanted).unwrap_or(1.),
                ..Far::default()
            },
            "is" => yes(value.is_some_and(|v| found.any(|f| f.is(v)))),
            "has" => {
                let word = value.and_then(Value::as_str)?.to_lowercase();
                yes(found
                    .any(|f| matches!(f, facts::Fact::Text(t) if t.to_lowercase().contains(&word))))
            }
            "least" | "max" => {
                let have = numbers(&mut found).into_iter().fold(f64::MIN, f64::max);
                Far::of(have.max(0.), wanted.or(self.need)?, &save.name)
            }
            "most" => {
                let wanted = wanted?;
                yes(numbers(&mut found).iter().any(|n| *n <= wanted))
            }
            "" => yes(found.any(facts::Fact::holds)),
            _ => return None,
        })
    }

    /// One save has to say all of it: two of them are two ways through a
    /// game. A rule that names its files asks each of its own.
    pub fn far(
        &self,
        saves: &[&Read],
        counted: Counted,
        done: &dyn Fn(&str) -> bool,
    ) -> Option<Far> {
        if saves.is_empty() || self.names_a_file() {
            return self.ask(saves, counted, done);
        }
        saves
            .iter()
            .filter_map(|s| self.ask(&[s], counted, done))
            .max_by(|a, b| a.part().total_cmp(&b.part()))
    }

    /// Whether a save is needed to tell.
    pub fn is_of_saves(&self) -> bool {
        self.fact.is_some()
            || self.raw.is_some()
            || self.all.iter().chain(&self.any).any(Rule::is_of_saves)
            || self.not.as_ref().is_some_and(|r| r.is_of_saves())
    }
}

/// The saves of a game that a pack asks, read again when they change.
#[derive(Default)]
pub struct Saves {
    read: Vec<(PathBuf, SystemTime, Option<Read>)>,
    looked: Option<Instant>,
}

/// The files below a game's save places, the newest first.
pub fn files(places: &[PathBuf]) -> Vec<(PathBuf, SystemTime, u64)> {
    let mut out: Vec<_> = places
        .iter()
        .flat_map(|place| {
            walkdir::WalkDir::new(place)
                .max_depth(7)
                .into_iter()
                .flatten()
                .take(5_000)
        })
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            Some((e.into_path(), meta.modified().ok()?, meta.len()))
        })
        .collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

impl Saves {
    /// Reads what changed. True when something did.
    pub fn look(&mut self, pack: &Pack, places: &[PathBuf]) -> bool {
        if self.looked.is_some_and(|t| t.elapsed() < LOOK_EVERY) {
            return false;
        }
        let first = self.looked.is_none();
        self.looked = Some(Instant::now());
        let wanted: Vec<String> = pack.files.iter().map(|f| f.to_lowercase()).collect();
        let now: Vec<_> = files(places)
            .into_iter()
            .filter(|(path, _, size)| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                // one that isn't named may be anything
                *size
                    <= if wanted.is_empty() {
                        8 << 20
                    } else {
                        facts::MOST
                    }
                    && (wanted.is_empty() || wanted.iter().any(|w| word_fits(w, &name)))
            })
            .take(MOST_FILES)
            .collect();
        let same = now.len() == self.read.len()
            && now
                .iter()
                .all(|(p, t, _)| self.read.iter().any(|r| r.0 == *p && r.1 == *t));
        if same {
            return first;
        }
        let mut old: HashMap<PathBuf, (SystemTime, Option<Read>)> =
            self.read.drain(..).map(|(p, t, r)| (p, (t, r))).collect();
        for (path, time, _) in now {
            let kept = old.remove(&path).filter(|(t, _)| *t == time);
            let read = kept.map_or_else(|| read(&path, time, pack), |(_, r)| r);
            self.read.push((path, time, read));
        }
        true
    }

    fn all(&self) -> Vec<&Read> {
        self.read.iter().filter_map(|r| r.2.as_ref()).collect()
    }
}

fn read(path: &Path, time: SystemTime, pack: &Pack) -> Option<Read> {
    let bytes = facts::open(std::fs::read(path).ok()?, &pack.unpack)?;
    let facts = if bytes.starts_with(b"SQLite format 3\0") {
        facts::read(path, &[])
    } else {
        facts::of(&bytes)
    };
    Some(Read {
        name: path.file_name()?.to_string_lossy().into_owned(),
        modified_ms: time
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64),
        facts: facts.unwrap_or_default(),
        // only a rule that asks for them needs them
        bytes: if pack.asks_bytes() { bytes } else { Vec::new() },
    })
}

/// How far every goal of the pack is, by its name.
pub fn far(
    pack: &Pack,
    saves: &Saves,
    counted: Counted,
    reached: &dyn Fn(&str) -> bool,
) -> BTreeMap<String, (Far, u64)> {
    let read = saves.all();
    let time = |name: &str| {
        read.iter()
            .find(|r| r.name == name)
            .map_or(0, |r| r.modified_ms)
    };
    let mut out: BTreeMap<String, (Far, u64)> = BTreeMap::new();
    // those that ask for others come after them
    let (later, first): (Vec<&Goal>, Vec<&Goal>) = pack
        .goals
        .iter()
        .partition(|g| g.rule.as_ref().is_some_and(|r| !r.reached.is_empty()));
    for goal in first.into_iter().chain(later) {
        let Some(rule) = &goal.rule else { continue };
        let done = |name: &str| reached(name) || out.get(name).is_some_and(|f| f.0.done);
        if let Some(far) = rule.far(&read, counted, &done) {
            let at = time(&far.proof);
            out.insert(goal.definition.name.clone(), (far, at));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack() -> Pack {
        serde_json::from_value(serde_json::json!({
            "format": 1, "title": "Stone Path", "version": 1, "files": ["slot*.json"],
            "goals": [
                {"name": "gh-boss", "title": "Boss", "rule": {"fact": "bosses/wolf", "op": "is", "value": true}},
                {"name": "gh-ten", "title": "Ten", "rule": {"fact": "items/*/have", "op": "count", "need": 10}},
                {"name": "gh-rich", "title": "Rich", "rule": {"fact": "gold", "op": "least", "value": 500}},
                {"name": "gh-both", "title": "Both", "rule": {"all": [
                    {"fact": "bosses/wolf"}, {"fact": "deaths", "op": "most", "value": 0}]}},
                {"name": "gh-all", "title": "All", "rule": {"reached": ["gh-boss", "gh-rich"]}},
                {"name": "gh-time", "title": "Time", "rule": {"hours": 10}},
                {"name": "gh-hand", "title": "By hand"},
            ],
        }))
        .unwrap()
    }

    #[test]
    fn a_save_proves_what_it_says() {
        let dir = tempfile::tempdir().unwrap();
        let slot = |n: u32, text: &str| {
            std::fs::write(dir.path().join(format!("slot{n}.json")), text).unwrap();
        };
        slot(
            1,
            r#"{"bosses":{"wolf":true},"gold":120,"deaths":4,"items":[{"have":1},{"have":0},{"have":2}]}"#,
        );
        // the second way through: no boss, no death
        slot(
            2,
            r#"{"bosses":{"wolf":false},"gold":600,"deaths":0,"items":[]}"#,
        );
        std::fs::write(dir.path().join("other.json"), r#"{"gold":9999}"#).unwrap();
        let pack = pack();
        let mut saves = Saves::default();
        assert!(saves.look(&pack, &[dir.path().to_path_buf()]));
        let counted = Counted {
            hours: 4.5,
            ..Counted::default()
        };
        for _ in 0..2 {
            let far = far(&pack, &saves, counted, &|_| false);
            let of = |n: &str| (far[n].0.have, far[n].0.need, far[n].0.done);
            assert_eq!(of("gh-boss"), (1., 1., true));
            assert_eq!(far["gh-boss"].0.proof, "slot1.json");
            assert!(far["gh-boss"].1 > 0);
            assert_eq!(of("gh-ten"), (2., 10., false));
            assert_eq!(of("gh-rich"), (600., 500., true));
            // half of it in each save is not both
            assert_eq!(of("gh-both"), (1., 2., false));
            assert_eq!(of("gh-all"), (2., 2., true));
            assert_eq!(of("gh-time"), (4.5, 10., false));
            assert!(!far.contains_key("gh-hand"));
        }
        assert!(!saves.look(&pack, &[dir.path().to_path_buf()]));
    }

    #[test]
    fn without_a_save_nothing_is_reached() {
        let far = far(&pack(), &Saves::default(), Counted::default(), &|_| false);
        assert!(far.values().all(|f| !f.0.done));
        assert!(!far.contains_key("gh-boss"));
        assert!(is_plain("s-1174180.json") && !is_plain("../x.json"));
    }

    #[test]
    fn a_pack_of_the_users_own() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("mine.json");
        let mut own = pack();
        own.places = [
            "<install>/logs",
            "<appdata>/../x",
            "<documents>",
            "<savedgames>/Stone",
        ]
        .map(String::from)
        .into();
        write_json(&file, &own).unwrap();
        assert_eq!(import(dir.path(), &file).unwrap(), "Stone Path");
        assert_eq!(of(dir.path(), "stone path", None).unwrap(), own);
        let mut places = Vec::new();
        more_places(
            &own,
            Some(Path::new("/g")),
            Some(Path::new("/u")),
            &mut places,
        );
        assert_eq!(
            places,
            [
                PathBuf::from("/g/logs"),
                PathBuf::from("/u/Saved Games/Stone")
            ]
        );
        std::fs::write(&file, r#"{"title":"x"}"#).unwrap();
        assert!(import(dir.path(), &file).is_err());
    }

    #[test]
    fn bytes_behind_a_mark() {
        let read = Read {
            name: "a.dat".into(),
            modified_ms: 1,
            facts: Facts::default(),
            bytes: b"\x01\x02KILLS\x00\x2a\x00\x00\x00".to_vec(),
        };
        let rule = |json: Value| serde_json::from_value::<Rule>(json).unwrap();
        let kills = rule(serde_json::json!(
            {"raw": {"after": "KILLS", "skip": 1, "as": "u32"}, "value": 50}));
        let far = kills.far(&[&read], Counted::default(), &|_| false).unwrap();
        assert_eq!((far.have, far.need, far.done), (42., 50., false));
    }
}
