//! Whose a save says it is, inside: Elden Ring writes the account's number into
//! its file and doesn't open one of another account, wherever it lies.
//!
//! Only what is known of the format is touched, and only when all of it is as
//! expected: ten slots and the common part, each behind its MD5, and the
//! number at its place. A file that differs in anything is refused whole.

use md5::{Digest, Md5};

use crate::model::Result;

const MAGIC: &[u8] = b"BND4";
const SUM: usize = 0x10;
const SLOTS: usize = 10;
const FIRST: usize = 0x300;
const SLOT: usize = 0x28_0000;
const COMMON: usize = FIRST + SLOTS * (SUM + SLOT);
const COMMON_SIZE: usize = 0x6_0000;
/// The number, behind the version of the common part.
const OWNER: usize = COMMON + SUM + 4;

/// Where each checked part begins, with its size: its sum stands before it.
fn parts() -> impl Iterator<Item = (usize, usize)> {
    (0..SLOTS)
        .map(|n| (FIRST + n * (SUM + SLOT) + SUM, SLOT))
        .chain([(COMMON + SUM, COMMON_SIZE)])
}

/// The account in the file; `None`: it is no file of this kind.
pub fn owner(bytes: &[u8]) -> Option<u64> {
    if !bytes.starts_with(MAGIC) || bytes.len() < COMMON + SUM + COMMON_SIZE {
        return None;
    }
    let id = u64::from_le_bytes(bytes.get(OWNER..OWNER + 8)?.try_into().ok()?);
    // 7656119…, as every account of a person
    (76_561_190_000_000_000..76_561_200_000_000_000)
        .contains(&id)
        .then_some(id)
}

/// Whether a file of this name may be one that names its owner.
pub fn may(name: &str) -> bool {
    let name = name.to_lowercase();
    let name = name.strip_suffix(".bak").unwrap_or(&name);
    name.ends_with(".sl2") || name.ends_with(".co2")
}

/// The same save as `to`'s. How many places were changed.
pub fn give(bytes: &mut [u8], to: u64) -> Result<usize> {
    let from = owner(bytes).ok_or("id-inside: not a file this can change")?;
    for (at, size) in parts() {
        if Md5::digest(&bytes[at..at + size])[..] != bytes[at - SUM..at] {
            return Err("id-inside: the file is damaged or of another version".into());
        }
    }
    if from == to {
        return Ok(0);
    }
    let (old, new) = (from.to_le_bytes(), to.to_le_bytes());
    let mut count = 0;
    for (at, size) in parts() {
        let part = &mut bytes[at..at + size];
        let mut from = 0;
        while let Some(found) = part[from..].windows(8).position(|w| w == old) {
            part[from + found..from + found + 8].copy_from_slice(&new);
            from += found + 8;
            count += 1;
        }
        let sum = Md5::digest(&bytes[at..at + size]);
        bytes[at - SUM..at].copy_from_slice(&sum);
    }
    if owner(bytes) != Some(to) {
        return Err("id-inside: it could not be changed".into());
    }
    Ok(count)
}

/// A file as the game lays it out, for tests: the number in the common part
/// and in the first slot.
#[doc(hidden)]
pub fn sample(id: u64) -> Vec<u8> {
    let mut bytes = vec![0u8; COMMON + SUM + COMMON_SIZE + 64];
    bytes[..4].copy_from_slice(MAGIC);
    bytes[OWNER..OWNER + 8].copy_from_slice(&id.to_le_bytes());
    let slot = FIRST + SUM + 0x1234;
    bytes[slot..slot + 8].copy_from_slice(&id.to_le_bytes());
    bytes[FIRST + SUM + 99] = 7;
    for (at, size) in parts() {
        let sum = Md5::digest(&bytes[at..at + size]);
        bytes[at - SUM..at].copy_from_slice(&sum);
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: u64 = 76_561_198_000_004_111;
    const B: u64 = 76_561_198_000_004_222;

    #[test]
    fn a_save_is_given_to_another_account_and_back() {
        assert_eq!((COMMON, OWNER), (0x0190_03A0, 0x0190_03B4));
        let was = sample(A);
        let mut now = was.clone();
        assert_eq!(give(&mut now, B).unwrap(), 2);
        assert_eq!(owner(&now), Some(B));
        // only the numbers and two sums are others
        let other = was.iter().zip(&now).filter(|(a, b)| a != b).count();
        assert!(other <= 2 * 8 + 2 * 16, "{other}");
        assert_eq!(give(&mut now, A).unwrap(), 2);
        assert_eq!(now, was);
        assert_eq!(give(&mut now, A).unwrap(), 0);
    }

    #[test]
    fn what_is_not_known_is_left_alone() {
        let mut broken = sample(A);
        broken[FIRST + SUM + 5] ^= 1;
        let was = broken.clone();
        assert!(give(&mut broken, B).unwrap_err().starts_with("id-inside"));
        assert_eq!(broken, was);
        assert!(give(&mut b"BND4 short".to_vec(), B).is_err());
        assert_eq!(owner(&vec![0; 30_000_000]), None);
        assert!(may("ER0000.sl2") && may("ER0000.sl2.bak") && may("a.co2") && !may("slot.sav"));
    }
}
