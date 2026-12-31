//! Whose Steam achievements count. Steam keeps those of every account that
//! was ever signed in on a device, and an account that several people play
//! with has all of theirs: only what the user's own account has is the
//! user's, and of another one what was unlocked while the user played.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use hub_discovery::machine::vdf_tokens;
use hub_discovery::manifest::normalize;
use serde::{Deserialize, Serialize};

use crate::engine::now_ms;
use crate::model::{Result, read_json, write_json};
use crate::play::{self, Kind};

/// What the long numbers of accounts begin at.
const BASE: u64 = 76_561_197_960_265_728;
pub(crate) const FILE: &str = "steam-accounts.json";
/// Steam and the device's history don't agree to the second.
const SLACK_MS: u64 = 2 * 60 * 1000;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// As in Steam's own file names.
    pub id: u64,
    pub name: String,
    /// The one that is signed in.
    pub current: bool,
    pub mine: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    /// The one that was signed in at the first look.
    first: Option<u64>,
    /// What the user said, and when.
    chosen: Option<Vec<u64>>,
    chosen_ms: u64,
    /// The choice (maybe of another device) this device last went by.
    applied_ms: u64,
}

fn users(text: &str) -> Vec<Account> {
    let mut out: Vec<Account> = Vec::new();
    let tokens = vdf_tokens(text);
    let mut at = 0;
    while at < tokens.len() {
        let token = &tokens[at];
        let id = token.parse::<u64>().ok().and_then(|n| n.checked_sub(BASE));
        if let Some(id) = id.filter(|_| token.len() == 17) {
            out.push(Account {
                id,
                ..Account::default()
            });
            at += 1;
            continue;
        }
        if let (Some(one), Some(value)) = (out.last_mut(), tokens.get(at + 1)) {
            match token.to_ascii_lowercase().as_str() {
                "personaname" => one.name.clone_from(value),
                "mostrecent" => one.current = value == "1",
                _ => {}
            }
            at += 1;
        }
        at += 1;
    }
    out
}

/// The accounts Steam knows on this device.
fn known(roots: &[PathBuf]) -> Vec<Account> {
    let mut out: Vec<Account> = Vec::new();
    for root in roots {
        let text = std::fs::read(root.join("config/loginusers.vdf")).unwrap_or_default();
        for one in users(&String::from_utf8_lossy(&text)) {
            if !out.iter().any(|o| o.id == one.id) {
                out.push(one);
            }
        }
    }
    if out.is_empty() {
        let mut ids: Vec<u64> = roots
            .iter()
            .filter_map(|r| std::fs::read_dir(r.join("userdata")).ok())
            .flatten()
            .flatten()
            .filter_map(|e| e.file_name().to_string_lossy().parse().ok())
            .filter(|id| *id > 0)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        out.extend(ids.into_iter().map(|id| Account {
            id,
            ..Account::default()
        }));
    }
    // the only one is signed in
    if let [one] = out.as_mut_slice() {
        one.current = true;
    }
    out
}

fn path(folder: &Path) -> Result<PathBuf> {
    let own = play::device(folder)?.id;
    Ok(folder.join(play::FOLDER).join(own).join(FILE))
}

fn keep(folder: &Path, kept: &Kept) -> Result<()> {
    let path = path(folder)?;
    play::writing(folder, |_| write_json(&path, kept))
}

/// The user's last choice on any device.
fn choice(folder: &Path) -> Option<(u64, Vec<u64>)> {
    play::device_folders(folder)
        .iter()
        .filter_map(|d| read_json::<Kept>(&d.join(FILE)).ok().flatten())
        .filter_map(|k| Some((k.chosen_ms, k.chosen?)))
        .max_by_key(|(at, _)| *at)
}

/// The user's own accounts, and whether that was changed since the last look.
pub(crate) fn mine(folder: &Path, roots: &[PathBuf]) -> Result<(Vec<u64>, bool)> {
    let mut kept: Kept = read_json(&path(folder)?)?.unwrap_or_default();
    if let Some((at, ids)) = choice(folder) {
        let new = kept.applied_ms != at;
        if new {
            kept.applied_ms = at;
            keep(folder, &kept)?;
        }
        return Ok((ids, new));
    }
    if kept.first.is_none() {
        kept.first = known(roots).iter().find(|a| a.current).map(|a| a.id);
        if kept.first.is_some() {
            keep(folder, &kept)?;
        }
    }
    Ok((kept.first.into_iter().collect(), false))
}

pub fn list(folder: &Path, roots: &[PathBuf]) -> Result<Vec<Account>> {
    let (mine, _) = mine(folder, roots)?;
    let mut out = known(roots);
    for one in &mut out {
        one.mine = mine.contains(&one.id);
    }
    Ok(out)
}

/// The account that is signed in now.
pub(crate) fn current(roots: &[PathBuf]) -> Option<u64> {
    known(roots).iter().find(|a| a.current).map(|a| a.id)
}

/// The user says which are theirs; none is an answer too.
pub fn choose(folder: &Path, ids: Vec<u64>) -> Result<()> {
    let mut kept: Kept = read_json(&path(folder)?)?.unwrap_or_default();
    kept.chosen = Some(ids);
    kept.chosen_ms = now_ms();
    keep(folder, &kept)
}

/// When the user played what.
pub(crate) struct Sessions {
    by: BTreeMap<String, Vec<(u64, u64)>>,
}

impl Sessions {
    pub(crate) fn of(folder: &Path) -> Sessions {
        let mut by: BTreeMap<String, Vec<(u64, u64)>> = BTreeMap::new();
        for entry in play::history(folder) {
            let event = entry.event;
            if event.kind != Kind::Played {
                continue;
            }
            let time = (event.started_ms, event.ended_ms);
            if let Some(steam) = event.steam {
                by.entry(steam.to_string()).or_default().push(time);
            }
            by.entry(normalize(&event.title)).or_default().push(time);
        }
        Sessions { by }
    }

    pub(crate) fn had(&self, title: &str, steam: Option<u64>, at_ms: u64) -> bool {
        [steam.map(|s| s.to_string()), Some(normalize(title))]
            .iter()
            .flatten()
            .filter_map(|k| self.by.get(k))
            .flatten()
            .any(|(from, to)| at_ms + SLACK_MS >= *from && at_ms <= to + SLACK_MS)
    }
}

/// The games Steam keeps the saves of itself on this device: it did so at
/// least once.
pub(crate) fn in_steam_cloud(roots: &[PathBuf]) -> Vec<u64> {
    let mut out: Vec<u64> = roots
        .iter()
        .filter_map(|r| std::fs::read_dir(r.join("userdata")).ok())
        .flatten()
        .flatten()
        .filter_map(|user| std::fs::read_dir(user.path()).ok())
        .flatten()
        .flatten()
        .filter(|app| app.path().join("remotecache.vdf").is_file())
        .filter_map(|app| app.file_name().to_string_lossy().parse().ok())
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const USERS: &str = "\"users\"\n{\n\t\"76561197960265738\"\n\t{\n\t\t\"AccountName\"\t\t\"shop\"\n\t\t\"PersonaName\"\t\t\"Shop\"\n\t\t\"MostRecent\"\t\t\"0\"\n\t}\n\t\"76561197960265739\"\n\t{\n\t\t\"AccountName\"\t\t\"me\"\n\t\t\"PersonaName\"\t\t\"Me\"\n\t\t\"MostRecent\"\t\t\"1\"\n\t}\n}\n";

    #[test]
    fn the_signed_in_one_is_the_users_until_told_otherwise() {
        let dir = tempfile::tempdir().unwrap();
        let (folder, root) = (dir.path().join("sync"), dir.path().join("steam"));
        std::fs::create_dir_all(root.join("config")).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let file = root.join("config/loginusers.vdf");
        std::fs::write(&file, USERS).unwrap();
        let roots = [root];
        assert_eq!(current(&roots), Some(11));
        assert_eq!(mine(&folder, &roots), Ok((vec![11], false)));
        // signed in as the other for one game
        let other = USERS
            .replace("\"MostRecent\"\t\t\"1\"", "\"MostRecent\"\t\t\"2\"")
            .replace("\"MostRecent\"\t\t\"0\"", "\"MostRecent\"\t\t\"1\"");
        std::fs::write(&file, other).unwrap();
        assert_eq!(current(&roots), Some(10));
        assert_eq!(mine(&folder, &roots), Ok((vec![11], false)));
        choose(&folder, vec![10]).unwrap();
        assert_eq!(mine(&folder, &roots), Ok((vec![10], true)));
        assert_eq!(mine(&folder, &roots), Ok((vec![10], false)));
        let names: Vec<_> = list(&folder, &roots)
            .unwrap()
            .into_iter()
            .map(|a| (a.name, a.mine))
            .collect();
        assert_eq!(names, [("Shop".into(), true), ("Me".into(), false)]);
    }
}
