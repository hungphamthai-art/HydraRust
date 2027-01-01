//! What a Windows program says it is: the product, who made it, and the name
//! it was built under. A file's name can be anything ("game.exe"), and the
//! biggest one may be another game's.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use hub_discovery::manifest::normalize;

/// Resources bigger than this hold films, not words; what is told is near
/// the start or the end of them.
const MOST: u64 = 48 << 20;
const LONGEST: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Told {
    pub product: String,
    pub description: String,
    pub company: String,
    pub original: String,
}

/// What engines and installers write there for every game made with them.
const NOBODYS: &[&str] = &[
    "bootstrappackagedgame",
    "unrealengine",
    "unrealengine4",
    "unrealengine5",
    "unity",
    "unityplayer",
    "ue4game",
    "ue5game",
    "game",
    "application",
    "launcher",
    "windowsgame",
];

fn word(bytes: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?).into())
}

fn long(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?).into())
}

/// The place of the resources in the file, from its headers.
fn resources(file: &mut File) -> Option<(u64, u64)> {
    let mut head = Vec::new();
    file.take(64 << 10).read_to_end(&mut head).ok()?;
    if !head.starts_with(b"MZ") {
        return None;
    }
    let pe = usize::try_from(long(&head, 0x3c)?).ok()?;
    if head.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let sections = word(&head, pe + 6)?;
    let first = pe + 24 + word(&head, pe + 20)?;
    (0..sections).find_map(|n| {
        let own = first + n * 40;
        (head.get(own..own + 8)? == b".rsrc\0\0\0")
            .then(|| Some((long(&head, own + 20)?, long(&head, own + 16)?)))?
    })
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn find(bytes: &[u8], what: &[u8]) -> Option<usize> {
    // they lie at even places, as everything there does
    bytes
        .windows(what.len())
        .step_by(2)
        .position(|w| w == what)
        .map(|n| n * 2)
}

/// The words of one version block, after its name.
fn value(block: &[u8], key: &str) -> String {
    let mut name = wide(key);
    name.extend([0, 0]);
    let Some(at) = find(block, &name) else {
        return String::new();
    };
    let rest = block[at + name.len()..].as_chunks::<2>().0;
    let text: Vec<u16> = rest
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        // what fills up to the next four bytes
        .skip_while(|c| *c == 0)
        .take_while(|c| *c != 0)
        .take(LONGEST)
        .collect();
    let gap = rest.iter().take_while(|c| **c == [0, 0]).count();
    // more than that: it has no value, and this is the next one's
    if gap > 2 {
        return String::new();
    }
    String::from_utf16_lossy(&text).trim().to_string()
}

pub fn told(path: &Path) -> Option<Told> {
    let mut file = File::open(path).ok()?;
    let (at, size) = resources(&mut file)?;
    // a size nobody can have is a broken file
    if size > file.metadata().ok()?.len() {
        return None;
    }
    let from = at + size.saturating_sub(MOST);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.take(size.min(MOST)).read_to_end(&mut bytes).ok()?;
    let start = find(&bytes, &wide("VS_VERSION_INFO"))?;
    let block = &bytes[start..bytes.len().min(start + (16 << 10))];
    let told = Told {
        product: value(block, "ProductName"),
        description: value(block, "FileDescription"),
        company: value(block, "CompanyName"),
        original: value(block, "OriginalFilename"),
    };
    (told != Told::default()).then_some(told)
}

/// Whether two names are the same game's: one within the other, but not "God
/// of War" for "God of War III".
pub fn same(a: &str, b: &str) -> bool {
    let (a, b) = (normalize(a), normalize(b));
    if a.len() < 3 || b.len() < 3 {
        return !a.is_empty() && a == b;
    }
    if a == b {
        return true;
    }
    let (short, whole) = if a.len() < b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    let Some(at) = whole.find(short.as_str()) else {
        return false;
    };
    if at > 0 && short.len() < 5 {
        return false;
    }
    let rest = &whole[at + short.len()..];
    let part = |c: char| c.is_ascii_digit();
    let numeral = ["ii", "iii", "iv", "vi", "vii", "viii", "ix"];
    !(rest.starts_with(part) || numeral.contains(&rest))
}

impl Told {
    /// The game's name as the program has it; none when it is an engine's.
    pub fn name(&self) -> Option<&str> {
        [&self.product, &self.description]
            .into_iter()
            .map(String::as_str)
            .find(|n| {
                let key = normalize(n);
                key.len() > 2 && !NOBODYS.contains(&key.as_str())
            })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The least of a Windows program that has these words in it.
    pub(crate) fn program(words: &[(&str, &str)]) -> Vec<u8> {
        let mut info = vec![0u8; 6];
        info.extend(wide("VS_VERSION_INFO"));
        info.extend([0; 60]);
        for (name, text) in words {
            while !info.len().is_multiple_of(4) {
                info.push(0);
            }
            info.extend([0x40, 0, 8, 0, 1, 0]);
            info.extend(wide(name));
            info.extend([0, 0]);
            while !info.len().is_multiple_of(4) {
                info.push(0);
            }
            info.extend(wide(text));
            info.extend([0, 0]);
        }
        let mut out = vec![0u8; 0x200];
        out[..2].copy_from_slice(b"MZ");
        out[0x3c] = 0x80;
        out[0x80..0x84].copy_from_slice(b"PE\0\0");
        out[0x86] = 1;
        out[0x94] = 0xf0;
        let own = 0x80 + 24 + 0xf0;
        out[own..own + 5].copy_from_slice(b".rsrc");
        out[own + 16..own + 20].copy_from_slice(&(info.len() as u32).to_le_bytes());
        out[own + 20..own + 24].copy_from_slice(&0x200u32.to_le_bytes());
        out.extend(info);
        out
    }

    #[test]
    fn a_program_says_what_it_is() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a.exe");
        let read = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            told(&path)
        };
        let one = read(&program(&[
            ("CompanyName", "AdHoc Studio"),
            ("FileDescription", ""),
            ("ProductName", "Dispatch"),
            ("OriginalFilename", "Dispatch.exe"),
        ]))
        .unwrap();
        assert_eq!(one.product, "Dispatch");
        assert_eq!(one.company, "AdHoc Studio");
        assert_eq!(one.name(), Some("Dispatch"));
        // an engine's name is nobody's
        let engine = read(&program(&[
            ("FileDescription", "BootstrapPackagedGame"),
            ("ProductName", "Unreal Engine"),
        ]))
        .unwrap();
        assert_eq!(engine.name(), None);
        // no program, a broken one, one without words
        assert_eq!(read(b"MZ"), None);
        assert_eq!(read(&[0; 900]), None);
        assert_eq!(read(&program(&[])), None);
        let mut broken = program(&[("ProductName", "X")]);
        broken[0x80 + 24 + 0xf0 + 19] = 0xff;
        assert_eq!(read(&broken), None);
    }

    #[test]
    fn the_third_part_is_another_game() {
        assert!(same("ELDEN RING", "Elden Ring™"));
        assert!(same("Marvel's Spider-Man 2", "Spider-Man 2"));
        assert!(same("Dispatch", "Dispatch-Win64"));
        assert!(!same("God of War", "God of War III"));
        assert!(!same("Dispatch", "Play God of War III"));
        assert!(!same("Hades", "Hades II"));
        assert!(!same("Play God of War III", "God of War"));
        assert!(!same("Resident Evil 2", "Resident Evil 3"));
    }
}
