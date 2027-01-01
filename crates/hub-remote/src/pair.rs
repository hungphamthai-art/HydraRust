//! Two devices meet for the first time. The line between them is encrypted,
//! and yet nobody knows who is at its other end. The device promises a number
//! without saying it, the PC says one, then the device says its own: six
//! digits come out of both and of both certificates. The device shows them and
//! the user types them in at the PC. Somebody in between has other
//! certificates, so other digits, and because of the promise can't look for
//! ones that fit: one try in a million.

use std::time::{Duration, Instant};

use ring::digest::{SHA256, digest};
use ring::rand::{SecureRandom, SystemRandom};

const LASTS: Duration = Duration::from_secs(120);
const TRIES: u32 = 3;
/// After all tries were wrong.
const REST: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Promised,
    /// The digits are on the device; the PC's user is to type them.
    Shown,
    Accepted,
    Refused,
}
pub struct Meeting {
    pub device: String,
    pub name: String,
    promise: Vec<u8>,
    ours: [u8; 32],
    code: String,
    began: Instant,
    tries: u32,
    pub stage: Stage,
}
#[derive(Default)]
pub struct Pairing {
    pub now: Option<Meeting>,
    /// The user has the page open: else nobody can begin.
    pub open: bool,
    rest: Option<Instant>,
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
pub fn unhex(text: &str) -> Option<Vec<u8>> {
    (text.len().is_multiple_of(2) && text.is_ascii()).then(|| (0..text.len()).step_by(2).map(|n| u8::from_str_radix(&text[n..n + 2], 16).ok()).collect())?
}
/// Also worked out by the device, which gets the same only on a line of its own.
pub fn digits(theirs: &[u8], ours: &[u8], device: &str, pc: &str) -> String {
    let all = [b"gamehub pair 1".as_slice(), theirs, ours, device.as_bytes(), pc.as_bytes()].concat();
    let hash = digest(&SHA256, &all);
    let number = u64::from_be_bytes(hash.as_ref()[..8].try_into().unwrap_or_default());
    format!("{:06}", number % 1_000_000)
}

impl Pairing {
    pub fn begin(&mut self, device: &str, name: &str, promise: &str) -> Result<String, &'static str> {
        if !self.open {
            return Err("pair-closed");
        }
        if self.rest.is_some_and(|t| t.elapsed() < REST) {
            return Err("pair-later");
        }
        if self.now.as_ref().is_some_and(|m| m.device != device && m.began.elapsed() < LASTS && matches!(m.stage, Stage::Promised | Stage::Shown)) {
            return Err("pair-busy");
        }
        let promise = unhex(promise).filter(|p| p.len() == 32).ok_or("bad")?;
        let mut ours = [0; 32];
        SystemRandom::new().fill(&mut ours).map_err(|_| "no-chance")?;
        let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
        self.now = Some(Meeting { device: device.into(), name, promise, ours, code: String::new(), began: Instant::now(), tries: 0, stage: Stage::Promised });
        Ok(hex(&ours))
    }
    pub fn reveal(&mut self, device: &str, theirs: &str, pc: &str) -> Result<(), &'static str> {
        let now = self.now.as_mut().filter(|m| m.device == device && m.stage == Stage::Promised && m.began.elapsed() < LASTS).ok_or("pair-over")?;
        let theirs = unhex(theirs).filter(|t| t.len() == 32).ok_or("bad")?;
        if digest(&SHA256, &theirs).as_ref() != now.promise {
            self.now = None;
            return Err("pair-promise");
        }
        now.code = digits(&theirs, &now.ours, device, pc);
        now.stage = Stage::Shown;
        Ok(())
    }
    /// The user typed it at the PC. `true`: it is that very device.
    pub fn typed(&mut self, code: &str) -> Result<Option<(String, String)>, &'static str> {
        let now = self.now.as_mut().filter(|m| m.stage == Stage::Shown && m.began.elapsed() < LASTS).ok_or("pair-over")?;
        now.tries += 1;
        if code.trim() == now.code {
            now.stage = Stage::Accepted;
            return Ok(Some((now.device.clone(), now.name.clone())));
        }
        if now.tries >= TRIES {
            now.stage = Stage::Refused;
            self.rest = Some(Instant::now());
        }
        Ok(None)
    }
    pub fn refuse(&mut self) {
        if let Some(now) = &mut self.now {
            now.stage = Stage::Refused;
        }
    }
    pub fn stage(&self, device: &str) -> Option<Stage> {
        self.now.as_ref().filter(|m| m.device == device && (m.began.elapsed() < LASTS || m.stage == Stage::Accepted)).map(|m| m.stage)
    }
    /// For the page: who asks, and how many seconds are left.
    pub fn waiting(&self) -> Option<(&str, u64, u32)> {
        self.now.as_ref().filter(|m| m.stage == Stage::Shown && m.began.elapsed() < LASTS).map(|m| (m.name.as_str(), (LASTS - m.began.elapsed()).as_secs(), TRIES - m.tries))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn met(open: bool) -> (Pairing, String) {
        let mut one = Pairing { open, ..Default::default() };
        let theirs = [7u8; 32];
        let ours = one.begin("dev", "GPD", &hex(digest(&SHA256, &theirs).as_ref())).unwrap();
        one.reveal("dev", &hex(&theirs), "pc").unwrap();
        (one, digits(&theirs, &unhex(&ours).unwrap(), "dev", "pc"))
    }
    #[test]
    fn the_right_digits_are_taken_once() {
        let (mut one, code) = met(true);
        assert_eq!(one.stage("dev"), Some(Stage::Shown));
        assert_eq!(one.stage("other"), None);
        assert!(one.typed(&code).unwrap().is_some());
        assert_eq!(one.typed(&code), Err("pair-over"));
    }
    #[test]
    fn three_wrong_ones_end_it() {
        let (mut one, code) = met(true);
        let wrong = if code == "000000" { "000001" } else { "000000" };
        for _ in 0..3 {
            assert_eq!(one.typed(wrong), Ok(None));
        }
        assert_eq!(one.typed(&code), Err("pair-over"));
        assert_eq!(one.begin("dev", "GPD", &"00".repeat(32)), Err("pair-later"));
    }
    #[test]
    fn somebody_in_between_shows_other_digits() {
        let (_, _) = met(true);
        assert_ne!(digits(&[1; 32], &[2; 32], "dev", "pc"), digits(&[1; 32], &[2; 32], "dev", "between"));
        // a number that wasn't promised
        let mut one = Pairing { open: true, ..Default::default() };
        one.begin("dev", "GPD", &"00".repeat(32)).unwrap();
        assert_eq!(one.reveal("dev", &"11".repeat(32), "pc"), Err("pair-promise"));
    }
    #[test]
    fn nobody_begins_while_the_page_is_closed() {
        let mut one = Pairing::default();
        assert_eq!(one.begin("dev", "GPD", &"00".repeat(32)), Err("pair-closed"));
    }
}
