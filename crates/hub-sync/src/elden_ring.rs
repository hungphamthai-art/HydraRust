//! Which bosses fell in Elden Ring, from its save: it keeps a bit for every
//! event of the world, and its own achievements are given for the same ones.
//! The order of what stands before those bits was learnt from
//! ClayAmore/ER-Save-Editor (MIT, (c) 2024 ClayAmore).

use std::collections::{BTreeMap, BTreeSet};

use crate::facts::Fact;

const MAGIC: &[u8] = b"BND4";
const FIRST_SLOT: usize = 0x300;
const SLOT: usize = 0x28_0000;
const CHECKSUM: usize = 0x10;
const SLOTS: usize = 10;
const FLAGS: usize = 0x1b_f99f;
/// An item of the bag, and how many there is room for in it and in the chest.
const ITEM: usize = 12;
const BAG: (usize, usize) = (0xa80, 0x180);
const CHEST: (usize, usize) = (0x780, 0x80);
const HELD: usize = 0x1400;
const HIGHEST: u32 = 25;

/// The events' numbers, and in which block of 125 bytes they are.
const EVENTS: &[(&str, u32, u32)] = &[
    ("godrick", 10_000_800, 11_067),
    ("margit", 10_000_850, 11_067),
    ("morgott", 11_000_800, 11_103),
    ("godfrey", 11_000_850, 11_103),
    ("hoarah-loux", 11_050_800, 11_112),
    ("dragonkin-nokstella", 12_010_800, 11_166),
    ("gargoyles", 12_020_800, 11_175),
    ("mimic-tear", 12_020_850, 11_175),
    ("fortissax", 12_030_850, 11_184),
    ("astel", 12_040_800, 11_193),
    ("mohg", 12_050_800, 11_202),
    ("ancestor", 12_080_800, 11_229),
    ("regal-ancestor", 12_090_800, 11_238),
    ("maliketh", 13_000_800, 11_247),
    ("placidusax", 13_000_830, 11_247),
    ("godskin-duo", 13_000_850, 11_247),
    ("rennala", 14_000_800, 11_274),
    ("red-wolf", 14_000_850, 11_274),
    ("malenia", 15_000_800, 11_301),
    ("loretta-haligtree", 15_000_850, 11_301),
    ("rykard", 16_000_800, 11_328),
    ("godskin-noble", 16_000_850, 11_328),
    ("mohg-omen", 35_000_800, 11_436),
    ("makar", 39_200_800, 11_463),
    ("loretta", 1_035_500_800, 3_395),
    ("elemer", 1_039_540_800, 4_543),
    ("leonine", 1_043_300_800, 5_495),
    ("niall", 1_051_570_800, 7_924),
    ("fire-giant", 1_052_520_800, 8_169),
    ("radahn", 1_252_380_800, 13_686),
    ("roundtable", 71_190, 21),
];

/// Four of its achievements are for having all of a kind. A spell, a talisman
/// or a rune is in the bag or the chest by its number.
const TALISMAN: u32 = 0xa000_0000;
const GOODS: u32 = 0xb000_0000;
const KIND: u32 = 0xf000_0000;
const ARMAMENTS: &[u32] = &[
    2_140_000,  // Sword of Night and Flame
    3_090_000,  // Dark Moon Greatsword
    3_150_000,  // Marais Executioner's Sword
    3_170_000,  // Golden Order Greatsword
    4_080_000,  // Ruins Greatsword
    4_100_000,  // Grafted Blade Greatsword
    7_100_000,  // Eclipse Shotel
    12_200_000, // Devourer's Scepter
    16_090_000, // Bolt of Gransax
];
/// Comet Azur, Founding Rain of Stars, Stars of Ruin, Ranni's Dark Moon,
/// Flame of the Fell God, Elden Stars, Greyoll's Roar.
const SPELLS: &[u32] = &[4_200, 4_210, 4_220, 4_361, 6_110, 6_720, 7_090];
/// Tiche, Oleg, Finlay, Kristoff, Ogha, Lhutel; the last two digits are how
/// far each was strengthened.
const ASHES: &[u32] = &[200_000, 201_000, 223_000, 256_000, 257_000, 258_000];
/// Erdtree's Favor +2, Radagon's and Marika's Soreseal, Moon of Nokstella, Old
/// Lord's Talisman, Radagon and Godfrey Icon, Dragoncrest Greatshield.
const TALISMANS: &[u32] = &[1_042, 1_051, 1_140, 1_221, 3_060, 3_070, 3_090, 4_003];
/// A great rune that a Divine Tower gave its power back.
const RUNES: std::ops::RangeInclusive<u32> = 191..=196;

/// The graces of Crumbling Farum Azula: nobody comes to them before the fire
/// at the Erdtree took them there. The part that a belfry leads to has none.
const FARUM: std::ops::RangeInclusive<u32> = 71_300..=71_310;
const GRACES: u32 = 21;

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn number(&mut self) -> Option<u32> {
        let four = self.bytes.get(self.at..self.at + 4)?;
        self.at += 4;
        Some(u32::from_le_bytes(four.try_into().ok()?))
    }

    fn skip(&mut self, count: usize) {
        self.at += count;
    }

    /// A number, and as many things of that size.
    fn skip_list(&mut self, size: usize) -> Option<()> {
        let count = self.number()? as usize;
        // more is no list any more
        (count < 0x4000).then(|| self.skip(count * size))
    }

    /// What lies in a bag, by its kind and number.
    fn bag(&mut self, room: (usize, usize), into: &mut BTreeSet<u32>) -> Option<()> {
        for many in [room.0, room.1] {
            self.skip(4);
            for _ in 0..many {
                let (item, count) = (self.number()?, self.number()?);
                self.skip(ITEM - 8);
                if item != 0 && count > 0 {
                    into.insert(item);
                }
            }
        }
        self.skip(8);
        Some(())
    }
}

/// One character.
struct Slot<'a> {
    flags: &'a [u8],
    /// The most an armament was strengthened.
    highest: u32,
    /// Without what they were strengthened by, or made of.
    armaments: BTreeSet<u32>,
    items: BTreeSet<u32>,
}

impl Slot<'_> {
    fn has(&self, kind: u32, number: u32) -> bool {
        self.items.contains(&(kind | number))
    }

    /// How many of each kind it has.
    fn legendary(&self) -> [(&'static str, usize); 5] {
        let goods = |list: &[u32]| list.iter().filter(|n| self.has(GOODS, **n)).count();
        let ashes = ASHES
            .iter()
            .filter(|n| (0..=10).any(|up| self.has(GOODS, **n + up)));
        let talismans = TALISMANS.iter().filter(|n| self.has(TALISMAN, **n));
        let runes = RUNES.filter(|n| self.has(GOODS, *n));
        [
            (
                "armaments",
                ARMAMENTS
                    .iter()
                    .filter(|n| self.armaments.contains(n))
                    .count(),
            ),
            ("spells", goods(SPELLS)),
            ("ashes", ashes.count()),
            ("talismans", talismans.count()),
            ("runes", runes.count()),
        ]
    }
}

fn slot(bytes: &[u8]) -> Option<Slot<'_>> {
    let mut read = Reader { bytes, at: 0 };
    // an empty one
    if read.number()? == 0 {
        return None;
    }
    read.skip(4 + 0x18);
    let mut highest = 0;
    let (mut armaments, mut items) = (BTreeSet::new(), BTreeSet::new());
    for _ in 0..HELD {
        read.skip(4);
        let item = read.number()?;
        match (item, item >> 28) {
            (0, _) => {}
            (_, 0) => {
                let upgrade = item % 100;
                if upgrade <= HIGHEST {
                    highest = highest.max(upgrade);
                }
                armaments.insert(item / 10_000 * 10_000);
                read.skip(13);
            }
            (_, 1) => read.skip(8),
            _ => {}
        }
    }
    // the character, its effects, and three lists of what it wears
    read.skip(0x1b0 + 0xd0 + 88 + 116 + 88);
    read.bag(BAG, &mut items)?;
    // spells, quick items, gestures
    read.skip(116 + 140 + 24);
    read.skip_list(8)?;
    read.skip(156 + 12 + 0x12f);
    read.bag(CHEST, &mut items)?;
    read.skip(0x100);
    read.skip_list(4)?;
    read.skip(40 + 1 + 0x40 + 12 + 0x1008 + 0x34);
    read.skip(8 + 0x1b58 * 16);
    read.skip(0x408 + 0x1d);
    items.retain(|i| matches!(i & KIND, TALISMAN | GOODS));
    Some(Slot {
        flags: bytes.get(read.at..read.at + FLAGS)?,
        highest,
        armaments,
        items,
    })
}

/// `boss/<name>` for every one that fell with any of the characters.
pub(crate) fn read(bytes: &[u8]) -> Option<Vec<(String, Fact)>> {
    if !bytes.starts_with(MAGIC) || bytes.len() < FIRST_SLOT + SLOTS * (SLOT + CHECKSUM) {
        return None;
    }
    let slots: Vec<Slot<'_>> = (0..SLOTS)
        .filter_map(|n| {
            let from = FIRST_SLOT + n * (SLOT + CHECKSUM) + CHECKSUM;
            slot(&bytes[from..from + SLOT])
        })
        .collect();
    let on = |flags: &[u8], number: u32, block: u32| {
        let bit = number % 1000;
        let at = (block * 125 + bit / 8) as usize;
        flags.get(at).is_some_and(|b| b >> (7 - bit % 8) & 1 == 1)
    };
    let mut out: Vec<(String, Fact)> = EVENTS
        .iter()
        .map(|(name, number, block)| {
            let fell = slots.iter().any(|s| on(s.flags, *number, *block));
            (format!("boss/{name}"), Fact::Yes(fell))
        })
        .collect();
    let burned = slots
        .iter()
        .any(|s| FARUM.into_iter().any(|n| on(s.flags, n, GRACES)));
    out.push(("erdtree-aflame".into(), Fact::Yes(burned)));
    // one character has to have them all: the most any of them has
    let mut most: BTreeMap<&str, usize> = BTreeMap::new();
    for (kind, count) in slots.iter().flat_map(Slot::legendary) {
        let known = most.entry(kind).or_default();
        *known = (*known).max(count);
    }
    out.extend(
        most.into_iter()
            .map(|(kind, count)| (format!("legendary/{kind}"), Fact::Number(count as f64))),
    );
    let highest = slots.iter().map(|s| s.highest).max().unwrap_or(0);
    out.push(("armament".into(), Fact::Number(highest.into())));
    (!slots.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save with one character, who has nothing.
    fn save(fell: &[&str], armament: u32) -> Vec<u8> {
        let mut own = vec![0u8; SLOT];
        own[0] = 250;
        // the first thing held is an armament
        own[0x24..0x28].copy_from_slice(&(1_000_000 + armament).to_le_bytes());
        let flags = 0x20
            + HELD * 8
            + 13
            + 0x1b0
            + 0xd0
            + 88
            + 116
            + 88
            + (4 + 0xa80 * 12 + 4 + 0x180 * 12 + 8)
            + 280
            + 4
            + 156
            + 12
            + 0x12f
            + (4 + 0x780 * 12 + 4 + 0x80 * 12 + 8)
            + 0x100
            + 4
            + 40
            + 1
            + 0x40
            + 12
            + 0x1008
            + 0x34
            + 8
            + 0x1b58 * 16
            + 0x408
            + 0x1d;
        for (name, number, block) in EVENTS {
            if fell.contains(name) {
                let bit = number % 1000;
                own[flags + (block * 125 + bit / 8) as usize] |= 1 << (7 - bit % 8);
            }
        }
        let mut out = vec![0u8; FIRST_SLOT + SLOTS * (SLOT + CHECKSUM)];
        out[..4].copy_from_slice(MAGIC);
        // the third place: the ones before it are empty
        let from = FIRST_SLOT + 2 * (SLOT + CHECKSUM) + CHECKSUM;
        out[from..from + SLOT].copy_from_slice(&own);
        out
    }

    /// Puts `items` into the bag, from its `at`th place on.
    fn give(save: &mut [u8], at: usize, items: &[(u32, u32)]) {
        let own = FIRST_SLOT + 2 * (SLOT + CHECKSUM) + CHECKSUM;
        let bag = own + 0x20 + HELD * 8 + 13 + 0x1b0 + 0xd0 + 88 + 116 + 88 + 4;
        for (n, (item, count)) in items.iter().enumerate() {
            let place = bag + (at + n) * ITEM;
            save[place..place + 4].copy_from_slice(&item.to_le_bytes());
            save[place + 4..place + 8].copy_from_slice(&count.to_le_bytes());
        }
    }

    #[test]
    fn what_is_legendary_is_counted() {
        let mut bytes = save(&["rennala"], 0);
        give(
            &mut bytes,
            3,
            &[
                (GOODS | 4_200, 1),
                (GOODS | 6_720, 1),
                // strengthened to 7; used up; the rune has no power yet
                (GOODS | 256_007, 1),
                (GOODS | 7_090, 0),
                (GOODS | 8_148, 1),
                (TALISMAN | 3_090, 1),
                // the weaker one is not legendary
                (TALISMAN | 1_041, 1),
            ],
        );
        let of = |bytes: &[u8]| -> Vec<(String, f64)> {
            read(bytes)
                .unwrap()
                .into_iter()
                .filter_map(|(n, f)| match f {
                    Fact::Number(x) => Some((n.strip_prefix("legendary/")?.to_string(), x)),
                    _ => None,
                })
                .collect()
        };
        let named = |a: f64, s: f64, r: f64, p: f64, t: f64| {
            [
                ("armaments", a),
                ("ashes", s),
                ("runes", r),
                ("spells", p),
                ("talismans", t),
            ]
            .map(|(n, x)| (n.to_string(), x))
            .to_vec()
        };
        assert_eq!(of(&bytes), named(0., 1., 0., 2., 1.));
        give(&mut bytes, 20, &[(GOODS | 191, 1)]);
        assert_eq!(of(&bytes), named(0., 1., 1., 2., 1.));
    }

    #[test]
    fn a_real_save_can_be_looked_into() {
        let Ok(file) = std::env::var("GAMEHUB_ELDEN_RING") else {
            return;
        };
        let bytes = std::fs::read(file).unwrap();
        for (name, fact) in read(&bytes).unwrap() {
            if fact != Fact::Yes(false) {
                println!("{name} {fact:?}");
            }
        }
        for n in 0..SLOTS {
            let from = FIRST_SLOT + n * (SLOT + CHECKSUM) + CHECKSUM;
            if let Some(s) = slot(&bytes[from..from + SLOT]) {
                println!("{n} {:?} {:x?}", s.armaments, s.items);
            }
        }
    }

    #[test]
    fn unknown_upgrade_is_not_a_maxed_weapon() {
        let facts = read(&save(&[], 99)).unwrap();
        assert!(facts.contains(&("armament".into(), Fact::Number(0.))));
    }

    #[test]
    fn the_bosses_that_fell_are_read() {
        let facts = read(&save(&["rennala", "radahn", "roundtable"], 25)).unwrap();
        let fell: Vec<&str> = facts
            .iter()
            .filter(|(_, f)| *f == Fact::Yes(true))
            .map(|(n, _)| n.as_str())
            .collect();
        assert_eq!(fell, ["boss/rennala", "boss/radahn", "boss/roundtable"]);
        assert!(facts.contains(&("armament".into(), Fact::Number(25.))));
        // cut off, or another game's
        assert!(read(&save(&[], 0)[..5000]).is_none());
        assert!(read(b"BND4").is_none());
    }
}
