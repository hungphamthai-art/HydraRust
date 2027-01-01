//! Steam's `shortcuts.vdf`: the games the user added by hand.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shortcut {
    /// Also the name of its Proton folder in `compatdata`.
    pub id: u32,
    pub title: String,
    /// Executable, start folder and launch options, as one text.
    pub command: String,
}

/// `None` when the file isn't what is expected: "no shortcuts" would be a
/// claim the caller can't check.
pub fn parse(bytes: &[u8]) -> Option<Vec<Shortcut>> {
    fn word(bytes: &[u8], at: &mut usize) -> Option<String> {
        let end = *at + bytes.get(*at..)?.iter().position(|b| *b == 0)?;
        let text = String::from_utf8_lossy(&bytes[*at..end]).to_string();
        *at = end + 1;
        Some(text)
    }
    let mut out: Vec<Shortcut> = Vec::new();
    let (mut at, mut depth) = (0, 0);
    loop {
        let kind = *bytes.get(at)?;
        at += 1;
        if kind == 8 {
            // the outermost map is closed by one more
            if depth == 0 {
                return Some(out);
            }
            depth -= 1;
            continue;
        }
        let key = word(bytes, &mut at)?.to_lowercase();
        match kind {
            0 => {
                depth += 1;
                // shortcuts > "0" > …
                if depth == 2 {
                    out.push(Shortcut::default());
                }
            }
            1 => {
                let value = word(bytes, &mut at)?;
                if let (2, Some(last)) = (depth, out.last_mut()) {
                    match key.as_str() {
                        "appname" => last.title = value,
                        "exe" | "startdir" | "launchoptions" => {
                            last.command.push_str(&value);
                            last.command.push('\n');
                        }
                        _ => {}
                    }
                }
            }
            2 => {
                let value = u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?);
                at += 4;
                if let (2, "appid", Some(last)) = (depth, key.as_str(), out.last_mut()) {
                    last.id = value;
                }
            }
            7 => at += 8,
            _ => return None,
        }
    }
}

/// What Game Hub itself puts into Steam: the app, and the place any program
/// from the file page runs in, and the one that streams from a PC: what is
/// played there is counted there. Not games.
pub const NOT_GAMES: [&str; 4] = [
    "Game Hub",
    "Game Hub: chạy file",
    "Game Hub: Remote PC",
    "Moonlight",
];

/// Every Steam user's shortcuts. `None` when one file can't be read.
pub fn all(steam_roots: &[PathBuf]) -> Option<Vec<Shortcut>> {
    let mut out = Vec::new();
    for root in steam_roots {
        for user in std::fs::read_dir(root.join("userdata"))
            .into_iter()
            .flatten()
            .flatten()
        {
            out.extend(read(&user.path().join("config/shortcuts.vdf"))?);
        }
    }
    Some(out)
}

fn read(file: &Path) -> Option<Vec<Shortcut>> {
    match std::fs::read(file) {
        Ok(bytes) => parse(&bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Vec::new()),
        Err(_) => None,
    }
}
