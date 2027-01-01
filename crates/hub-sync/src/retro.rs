//! What an older save proves. A game may forget in its save what was reached
//! before (a second way through, another character), while a version on the
//! user's own Drive still has it. Every version is read once, by itself: two
//! saves together prove nothing.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::model::{Result, Version, read_json, write_json};
use crate::packs::{self, Counted, Saves};
use crate::session::Session;
use crate::trophies::{self, News};

const READ: &str = "retro.json";
/// The rest waits for the next time.
const MOST: usize = 24;
/// A version larger than this isn't fetched for it.
const MOST_BYTES: u64 = 200 << 20;

/// The versions that were read, with what the reader was then.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Done(BTreeMap<String, String>);

/// Reads the versions nobody has read. What they prove has no time: only
/// that it was before.
pub fn scan(session: &mut Session, tell: &dyn Fn(&str)) -> Result<Vec<News>> {
    let folder = session.folder.clone();
    let mut done: Done = read_json(&folder.join(READ))
        .ok()
        .flatten()
        .unwrap_or_default();
    let packs = packs::all(&folder);
    if packs.is_empty() {
        return Ok(Vec::new());
    }
    let versions: Vec<(String, Option<u64>, Version)> =
        session.with_engine(|engine| Ok(engine.kept_versions()))?;
    let mut out: BTreeMap<String, News> = BTreeMap::new();
    let mut looked = 0;
    for (title, steam, version) in versions {
        let Some(pack) = packs.iter().find(|p| p.is_for(&title, steam)) else {
            continue;
        };
        let reader = format!("{}/{}", env!("CARGO_PKG_VERSION"), pack.version);
        let bytes: u64 = version.files.iter().map(|f| f.size).sum();
        if done.0.get(&version.id) == Some(&reader) || bytes > MOST_BYTES || looked >= MOST {
            continue;
        }
        looked += 1;
        tell(&title);
        let room = tempfile::tempdir().map_err(|e| e.to_string())?;
        if let Err(error) = session.with_engine(|e| e.lay_out(&version, room.path())) {
            // the network, most often: tried again the next time
            eprintln!("an older save of {title}: {error}");
            continue;
        }
        let mut saves = Saves::default();
        saves.look(pack, &[room.path().to_path_buf()]);
        // hours and days are counted elsewhere: only what the save itself says
        let far = packs::far(pack, &saves, Counted::default(), &|_| false);
        let proved: Vec<(String, String)> = far
            .into_iter()
            .filter(|(_, (one, _))| one.done && !one.proof.is_empty())
            .map(|(name, (one, _))| (name, one.proof))
            .collect();
        let news = trophies::take_past(&folder, &title, steam, pack, &proved, version.created_ms)?;
        if let Some(news) = news {
            match out.get_mut(&title) {
                Some(all) => all.trophies.extend(news.trophies),
                None => {
                    out.insert(title.clone(), news);
                }
            }
        }
        done.0.insert(version.id.clone(), reader);
    }
    if looked > 0 {
        write_json(&folder.join(READ), &done)?;
    }
    Ok(out.into_values().collect())
}
