//! Game Hub's own marks for every game, also those without achievements:
//! only from the hours it counted itself. They are kept apart from a game's
//! achievements and never count as them.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use hub_discovery::manifest::normalize;
use serde::Serialize;

use crate::play::{Entry, Event, Kind};
use crate::trophies::Definition;

const HOUR: u64 = 3_600_000;
/// What a name of one begins with.
pub const PREFIX: &str = "hub-";

#[derive(Clone, Copy)]
enum What {
    Hours(u64),
    Days(u64),
    InARow(u64),
    /// Of one sitting.
    Long(u64),
    All,
}

const LIST: &[(&str, &str, &str, What)] = &[
    ("hour-1", "Khởi đầu", "Chơi đủ 1 giờ", What::Hours(1)),
    ("hour-5", "Vào guồng", "Chơi đủ 5 giờ", What::Hours(5)),
    (
        "day-3",
        "Quay lại",
        "Chơi trong 3 ngày khác nhau",
        What::Days(3),
    ),
    (
        "long-3",
        "Mê quá",
        "Chơi 3 giờ trong một phiên",
        What::Long(3),
    ),
    ("hour-10", "Quen tay", "Chơi đủ 10 giờ", What::Hours(10)),
    (
        "row-3",
        "Ba ngày liền",
        "Chơi 3 ngày liên tiếp",
        What::InARow(3),
    ),
    (
        "day-10",
        "Khách quen",
        "Chơi trong 10 ngày khác nhau",
        What::Days(10),
    ),
    ("hour-25", "Dân chuyên", "Chơi đủ 25 giờ", What::Hours(25)),
    (
        "row-7",
        "Trọn tuần",
        "Chơi 7 ngày liên tiếp",
        What::InARow(7),
    ),
    ("hour-50", "Lão làng", "Chơi đủ 50 giờ", What::Hours(50)),
    (
        "hour-100",
        "Huyền thoại",
        "Chơi đủ 100 giờ",
        What::Hours(100),
    ),
    (
        "all",
        "Bạch kim Game Hub",
        "Đạt mọi cột mốc của game này",
        What::All,
    ),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Milestone {
    pub name: String,
    pub title: &'static str,
    pub description: &'static str,
    pub have: u64,
    pub need: u64,
    /// 0: reached before Game Hub counted.
    pub at_ms: Option<u64>,
}

impl Milestone {
    pub fn definition(&self) -> Definition {
        Definition {
            name: self.name.clone(),
            title: self.title.into(),
            description: self.description.into(),
            ..Definition::default()
        }
    }
}

fn day(event: &Event) -> Option<NaiveDate> {
    let zone = FixedOffset::east_opt(event.offset_minutes * 60)?;
    let at = DateTime::from_timestamp_millis(event.started_ms as i64)?;
    Some(at.with_timezone(&zone).date_naive())
}

/// How far one game is. `events`: its own, in any order.
pub fn of(events: &[&Event]) -> Vec<Milestone> {
    // two devices may know the same earlier hours: the most of them counts
    let earlier = events
        .iter()
        .filter(|e| e.kind == Kind::Earlier)
        .map(|e| e.played_ms)
        .max()
        .unwrap_or(0);
    let mut played: Vec<&&Event> = events.iter().filter(|e| e.kind == Kind::Played).collect();
    played.sort_by_key(|e| e.started_ms);
    let days: BTreeMap<NaiveDate, u64> = played.iter().rev().fold(BTreeMap::new(), |mut all, e| {
        if let Some(day) = day(e) {
            all.insert(day, e.ended_ms);
        }
        all
    });
    let total: u64 = earlier + played.iter().map(|e| e.played_ms).sum::<u64>();
    let longest = played.iter().map(|e| e.played_ms).max().unwrap_or(0);
    let run_before = |day: &NaiveDate| {
        (0..)
            .take_while(|back| days.contains_key(&(*day - Days::new(*back))))
            .count() as u64
    };
    let row = days.keys().map(run_before).max().unwrap_or(0);
    let mut out: Vec<Milestone> = Vec::new();
    for (name, title, description, what) in LIST {
        let (have, need, at_ms) = match *what {
            What::Hours(need) => {
                let mut sum = earlier;
                let at = if sum >= need * HOUR {
                    Some(0)
                } else {
                    played.iter().find_map(|e| {
                        sum += e.played_ms;
                        (sum >= need * HOUR).then_some(e.ended_ms)
                    })
                };
                (total / HOUR, need, at)
            }
            What::Days(need) => (
                days.len() as u64,
                need,
                days.values().nth(need as usize - 1).copied(),
            ),
            What::InARow(need) => (
                row,
                need,
                days.iter()
                    .find(|(d, _)| run_before(d) >= need)
                    .map(|(_, at)| *at),
            ),
            What::Long(need) => (
                longest / HOUR,
                need,
                played
                    .iter()
                    .find(|e| e.played_ms >= need * HOUR)
                    .map(|e| e.ended_ms),
            ),
            What::All => {
                let done = out.iter().filter(|m| m.at_ms.is_some()).count();
                let last = out.iter().filter_map(|m| m.at_ms).max();
                (
                    done as u64,
                    out.len() as u64,
                    last.filter(|_| done == out.len()),
                )
            }
        };
        out.push(Milestone {
            name: format!("{PREFIX}{name}"),
            title,
            description,
            have: have.min(need),
            need,
            at_ms,
        });
    }
    out
}

fn is_of(event: &Event, title: &str, steam: Option<u64>) -> bool {
    steam.is_some() && event.steam == steam || normalize(&event.title) == normalize(title)
}

/// Every game that was played, by its title.
pub fn all(entries: &[Entry]) -> BTreeMap<String, Vec<Milestone>> {
    let mut seen = BTreeSet::new();
    let mut out = BTreeMap::new();
    for entry in entries {
        let event = &entry.event;
        if !matches!(event.kind, Kind::Played | Kind::Earlier)
            || !seen.insert(normalize(&event.title))
        {
            continue;
        }
        let own: Vec<&Event> = entries
            .iter()
            .map(|e| &e.event)
            .filter(|e| is_of(e, &event.title, event.steam))
            .collect();
        out.insert(event.title.clone(), of(&own));
    }
    out
}

/// A running game, so that a mark is said when it is reached.
pub struct Running {
    before: Vec<Event>,
    told: HashSet<String>,
}

impl Running {
    pub fn new(entries: Vec<Entry>, now: &Event) -> Running {
        let before: Vec<Event> = entries
            .into_iter()
            .map(|e| e.event)
            .filter(|e| e.id != now.id && is_of(e, &now.title, now.steam))
            .collect();
        let own: Vec<&Event> = before.iter().collect();
        let told = of(&own)
            .into_iter()
            .filter(|m| m.at_ms.is_some())
            .map(|m| m.name)
            .collect();
        Running { before, told }
    }

    pub fn reached(&mut self, now: &Event) -> Vec<Milestone> {
        let mut own: Vec<&Event> = self.before.iter().collect();
        own.push(now);
        of(&own)
            .into_iter()
            .filter(|m| m.at_ms.is_some() && self.told.insert(m.name.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(day: u64, hours: u64) -> Event {
        let start = 1_700_000_000_000 + day * 24 * HOUR;
        Event {
            id: format!("{day}-{hours}"),
            kind: Kind::Played,
            title: "Stray".into(),
            started_ms: start,
            ended_ms: start + hours * HOUR,
            played_ms: hours * HOUR,
            ..Event::now()
        }
    }

    fn names(list: &[Milestone]) -> Vec<&str> {
        list.iter()
            .filter(|m| m.at_ms.is_some())
            .map(|m| m.name.as_str())
            .collect()
    }

    #[test]
    fn hours_and_days_are_marked_when_they_are_full() {
        let events = [session(0, 1), session(1, 1), session(2, 3), session(9, 4)];
        let list = of(&events.iter().collect::<Vec<_>>());
        assert_eq!(
            names(&list),
            [
                "hub-hour-1",
                "hub-hour-5",
                "hub-day-3",
                "hub-long-3",
                "hub-row-3"
            ]
        );
        let five = list.iter().find(|m| m.name == "hub-hour-5").unwrap();
        assert_eq!(five.at_ms, Some(events[2].ended_ms));
        let ten = list.iter().find(|m| m.name == "hub-hour-10").unwrap();
        assert_eq!((ten.have, ten.need, ten.at_ms), (9, 10, None));
    }

    #[test]
    fn one_is_said_once_while_playing() {
        let mut now = session(5, 0);
        let mut running = Running::new(Vec::new(), &now);
        assert!(running.reached(&now).is_empty());
        now.played_ms = HOUR;
        assert_eq!(names(&running.reached(&now)), ["hub-hour-1"]);
        now.played_ms = 2 * HOUR;
        assert!(running.reached(&now).is_empty());
    }
}
