//! Game Hub's own marks for every game, also those without achievements:
//! only from the hours it counted itself. They are kept apart from a game's
//! achievements and never count as them.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use chrono::{DateTime, Days, FixedOffset, NaiveDate};
use hub_discovery::manifest::normalize;
use serde::Serialize;

use crate::play::{Entry, Event, Kind};
use crate::trophies::{Definition, GameTrophies};

const HOUR: u64 = 3_600_000;
/// What a name of one begins with.
pub const PREFIX: &str = "hub-";

#[derive(Clone, Copy)]
enum What {
    Hours(u64),
    Days(u64),
    InARow(u64),
    /// So many of a hundred of the game's own achievements.
    Part(u64),
    /// So many of them that few players have.
    Rare(u64),
    All,
}

/// None comes by itself: the first hours of a game have none.
const LIST: &[(&str, &str, &str, What)] = &[
    ("hour-10", "Nhập cuộc", "Chơi 10 giờ", What::Hours(10)),
    (
        "day-7",
        "Theo đuổi",
        "Trở lại trong 7 ngày khác nhau",
        What::Days(7),
    ),
    ("hour-25", "Am hiểu", "Chơi 25 giờ", What::Hours(25)),
    (
        "part-25",
        "Đặt nền móng",
        "Đạt 25% thành tựu của game",
        What::Part(25),
    ),
    (
        "rare-1",
        "Vượt số đông",
        "Đạt một thành tựu dưới 10% người chơi có",
        What::Rare(1),
    ),
    ("row-7", "Bền bỉ", "Chơi 7 ngày liên tiếp", What::InARow(7)),
    ("hour-50", "Thành thạo", "Chơi 50 giờ", What::Hours(50)),
    (
        "part-50",
        "Nửa chặng đường",
        "Đạt 50% thành tựu của game",
        What::Part(50),
    ),
    (
        "day-30",
        "Gắn bó",
        "Trở lại trong 30 ngày khác nhau",
        What::Days(30),
    ),
    ("hour-100", "Tinh thông", "Chơi 100 giờ", What::Hours(100)),
    (
        "rare-5",
        "Tinh hoa",
        "Đạt 5 thành tựu dưới 10% người chơi có",
        What::Rare(5),
    ),
    (
        "part-100",
        "Chinh phục",
        "Đạt mọi thành tựu của game",
        What::Part(100),
    ),
    ("hour-200", "Bậc thầy", "Chơi 200 giờ", What::Hours(200)),
    (
        "all",
        "Huyền thoại",
        "Đạt mọi cột mốc của game này",
        What::All,
    ),
];
/// Fewer players have a rare one, in a hundred.
const RARE: f64 = 10.;

/// What of a game's own achievements was reached.
#[derive(Clone, Debug, Default)]
pub struct Own {
    pub total: usize,
    /// When each was, in order; 0: nobody knows.
    pub at_ms: Vec<u64>,
    /// The same of the rare ones.
    pub rare_ms: Vec<u64>,
}

impl Own {
    pub fn of(game: &GameTrophies) -> Own {
        let own = || game.trophies.iter().filter(|t| !t.hub && !t.own);
        let times = |rare: bool| {
            let mut out: Vec<u64> = own()
                .filter(|t| !rare || t.definition.percent.is_some_and(|p| p < RARE))
                .filter_map(|t| Some(t.unlock.as_ref()?.at_ms))
                .collect();
            out.sort_unstable();
            out
        };
        Own {
            // a list that isn't whole says nothing of parts
            total: if game.complete { own().count() } else { 0 },
            at_ms: times(false),
            rare_ms: times(true),
        }
    }
}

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
pub fn of(events: &[&Event], own: &Own) -> Vec<Milestone> {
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
            // a game without achievements isn't asked for any
            What::Part(_) | What::Rare(_) if own.total == 0 => continue,
            What::Part(part) => {
                let need = (own.total as u64 * part).div_ceil(100).max(1);
                let at = own.at_ms.get(need as usize - 1).copied();
                (own.at_ms.len() as u64, need, at)
            }
            What::Rare(need) => (
                own.rare_ms.len() as u64,
                need,
                own.rare_ms.get(need as usize - 1).copied(),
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
pub fn all(entries: &[Entry], trophies: &[GameTrophies]) -> BTreeMap<String, Vec<Milestone>> {
    let mut seen = BTreeSet::new();
    let mut out = BTreeMap::new();
    for entry in entries {
        let event = &entry.event;
        if !matches!(event.kind, Kind::Played | Kind::Earlier)
            || !seen.insert(normalize(&event.title))
        {
            continue;
        }
        let played: Vec<&Event> = entries
            .iter()
            .map(|e| &e.event)
            .filter(|e| is_of(e, &event.title, event.steam))
            .collect();
        let own = trophies
            .iter()
            .find(|t| {
                event.steam.is_some() && t.steam == event.steam
                    || normalize(&t.title) == normalize(&event.title)
            })
            .map(Own::of)
            .unwrap_or_default();
        out.insert(event.title.clone(), of(&played, &own));
    }
    out
}

/// A running game, so that a mark is said when it is reached.
pub struct Running {
    before: Vec<Event>,
    /// As it was when the game began: a new achievement is told by itself.
    own: Own,
    told: HashSet<String>,
}

impl Running {
    pub fn new(entries: Vec<Entry>, trophies: &[GameTrophies], now: &Event) -> Running {
        let before: Vec<Event> = entries
            .into_iter()
            .map(|e| e.event)
            .filter(|e| e.id != now.id && is_of(e, &now.title, now.steam))
            .collect();
        let own = trophies
            .iter()
            .find(|t| {
                now.steam.is_some() && t.steam == now.steam
                    || normalize(&t.title) == normalize(&now.title)
            })
            .map(Own::of)
            .unwrap_or_default();
        let told = of(&before.iter().collect::<Vec<_>>(), &own)
            .into_iter()
            .filter(|m| m.at_ms.is_some())
            .map(|m| m.name)
            .collect();
        Running { before, own, told }
    }

    pub fn reached(&mut self, now: &Event) -> Vec<Milestone> {
        let mut played: Vec<&Event> = self.before.iter().collect();
        played.push(now);
        of(&played, &self.own)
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
    fn hours_days_and_achievements_are_marked_when_they_are_full() {
        let events: Vec<Event> = (0..7).map(|day| session(day, 2)).collect();
        let events: Vec<&Event> = events.iter().collect();
        let list = of(&events, &Own::default());
        assert_eq!(names(&list), ["hub-hour-10", "hub-day-7", "hub-row-7"]);
        // nothing is asked of a game that has none
        assert!(!list.iter().any(|m| m.name.contains("part")));
        let ten = &list[0];
        assert_eq!(ten.at_ms, Some(events[4].ended_ms));
        let own = Own {
            total: 9,
            at_ms: vec![0, 5, 8, 9, 10],
            rare_ms: vec![9],
        };
        let list = of(&events, &own);
        let at = |name: &str| list.iter().find(|m| m.name == name).unwrap();
        assert_eq!(
            (at("hub-part-25").at_ms, at("hub-part-25").need),
            (Some(8), 3)
        );
        assert_eq!(at("hub-part-50").at_ms, Some(10));
        assert_eq!(at("hub-part-100").at_ms, None);
        assert_eq!(at("hub-rare-1").at_ms, Some(9));
        assert_eq!((at("hub-rare-5").have, at("hub-rare-5").need), (1, 5));
    }

    #[test]
    fn one_is_said_once_while_playing() {
        let mut now = session(5, 0);
        let mut running = Running::new(Vec::new(), &[], &now);
        assert!(running.reached(&now).is_empty());
        now.played_ms = 10 * HOUR;
        assert_eq!(names(&running.reached(&now)), ["hub-hour-10"]);
        now.played_ms = 11 * HOUR;
        assert!(running.reached(&now).is_empty());
    }
}
