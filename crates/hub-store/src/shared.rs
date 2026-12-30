//! The download sources and the library, the same on every device of the
//! user's: each device writes down what it has and what it took away, in a
//! file of its own, and the newest word about each thing holds. Accounts and
//! tokens are never in it, nor anything about a device's own files.

use std::collections::BTreeMap;
use std::path::Path;

use hub_sync::engine::now_ms;
use hub_sync::play;
use hub_sync::store::Store;
use hydra_core::download_sources;
use hydra_db::{Db, keys};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::setup::{add_source, game_to_send, is, keep_game};

type Result<T> = std::result::Result<T, String>;

const PLACE: &str = "shared";
const FOLDER: &str = "shared-lists";
const FILE: &str = "lists.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Word {
    on: bool,
    at: u64,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    what: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Lists {
    sources: BTreeMap<String, Word>,
    games: BTreeMap<String, Word>,
}

/// What changed on this device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub sources: usize,
    pub games: usize,
}

impl Changed {
    pub fn any(&self) -> bool {
        self.sources + self.games > 0
    }
}

/// Writes down what the user added and took away since the last look.
fn note(words: &mut BTreeMap<String, Word>, here: &BTreeMap<String, Value>, now: u64) {
    for (key, what) in here {
        match words.get_mut(key) {
            Some(word) if word.on => {}
            Some(word) => {
                *word = Word {
                    on: true,
                    at: now,
                    what: what.clone(),
                }
            }
            None => {
                let what = what.clone();
                words.insert(
                    key.clone(),
                    Word {
                        on: true,
                        at: now,
                        what,
                    },
                );
            }
        }
    }
    // an empty list is a list that couldn't be read rather than a user who
    // took everything away
    if here.is_empty() {
        return;
    }
    for (key, word) in words.iter_mut() {
        if word.on && !here.contains_key(key) {
            *word = Word {
                on: false,
                at: now,
                what: Value::Null,
            };
        }
    }
}

fn merge(words: &mut BTreeMap<String, Word>, theirs: BTreeMap<String, Word>) {
    for (key, word) in theirs {
        if words.get(&key).is_none_or(|own| own.at < word.at) {
            words.insert(key, word);
        }
    }
}

fn read(path: &Path) -> Option<Lists> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn sources_here(db: &Db) -> BTreeMap<String, Value> {
    download_sources::stored(db)
        .iter()
        .filter_map(|s| Some((s.get("url")?.as_str()?.to_string(), Value::Null)))
        .collect()
}

fn games_here(db: &Db) -> Result<BTreeMap<String, Value>> {
    let all = db
        .entries::<Value>(keys::GAMES)
        .map_err(|e| e.to_string())?;
    Ok(all
        .into_iter()
        .filter_map(|(key, game)| Some((key.clone(), game_to_send(db, &key, game)?)))
        .collect())
}

/// Sends this device's part, takes the others', and brings the lists here up
/// to date. A game that is installed here stays, whatever another device says.
/// Blocking.
pub fn sync(db: &Db, folder: &Path, store: &dyn Store) -> Result<Changed> {
    let device = play::device(folder)?.id;
    let base = folder.join(FOLDER);
    let own = base.join(&device).join(FILE);
    let before = read(&own).unwrap_or_default();
    let mut lists = before.clone();
    let now = now_ms();
    let (sources, games) = (sources_here(db), games_here(db)?);
    note(&mut lists.sources, &sources, now);
    note(&mut lists.games, &games, now);

    store.pull_changed(PLACE, &base, &device)?;
    for entry in std::fs::read_dir(&base).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy() == device {
            continue;
        }
        if let Some(theirs) = read(&entry.path().join(FILE)) {
            merge(&mut lists.sources, theirs.sources);
            merge(&mut lists.games, theirs.games);
        }
    }

    let mut changed = Changed::default();
    for (url, word) in &lists.sources {
        if word.on && !sources.contains_key(url) {
            changed.sources += usize::from(add_source(db, url)?);
        } else if !word.on && sources.contains_key(url) {
            let there = download_sources::stored(db);
            if let Some(source) = there.iter().find(|s| s["url"].as_str() == Some(url)) {
                let id = download_sources::id_of(source);
                download_sources::remove(db, Some(&id)).map_err(|e| e.to_string())?;
                changed.sources += 1;
            }
        }
    }
    for (key, word) in &mut lists.games {
        if word.on && !games.contains_key(key) {
            changed.games += usize::from(keep_game(db, key, &word.what)?);
        } else if !word.on && games.contains_key(key) {
            if is_installed(db, key) {
                // and the others hear so
                *word = Word {
                    on: true,
                    at: now,
                    what: games[key].clone(),
                };
                continue;
            }
            hide(db, key)?;
            changed.games += 1;
        }
    }

    if lists != before || !own.is_file() {
        let text = serde_json::to_vec(&lists).map_err(|e| e.to_string())?;
        let dir = own.parent().ok_or("no folder")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let part = own.with_extension("new");
        std::fs::write(&part, text).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &own).map_err(|e| e.to_string())?;
    }
    // also when nothing changed: the last time may have been offline
    store.push_changed(&base.join(&device), &format!("{PLACE}/{device}"))?;
    Ok(changed)
}

fn is_installed(db: &Db, key: &str) -> bool {
    let game: Value = db.get_in(keys::GAMES, key).unwrap_or_default();
    let program = game["executablePath"].as_str().unwrap_or_default();
    (!program.is_empty() && Path::new(program).is_file()) || is(&game, "hasActiveSteamImport")
}

fn hide(db: &Db, key: &str) -> Result<()> {
    hydra_core::library_actions::update_game_record(db, key, |game| {
        game.insert("isDeleted".into(), json!(true));
    })
    .map(|_| ())
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use hub_sync::store::Folder;

    struct Device {
        db: Db,
        folder: std::path::PathBuf,
    }

    impl Device {
        fn new(root: &Path, name: &str) -> Device {
            let folder = root.join(name).join("sync");
            std::fs::create_dir_all(&folder).unwrap();
            Device {
                db: Db::open(root.join(name).join("db")).unwrap(),
                folder,
            }
        }

        fn game(&self, id: &str, program: Option<&Path>) {
            let game = json!({
                "shop": "steam", "objectId": id, "title": id, "isDeleted": false,
                "executablePath": program,
            });
            self.db
                .put_in(keys::GAMES, &format!("steam:{id}"), &game)
                .unwrap();
        }

        fn has(&self, id: &str) -> bool {
            self.db
                .get_in::<Value>(keys::GAMES, &format!("steam:{id}"))
                .is_some_and(|g| !is(&g, "isDeleted"))
        }

        fn sync(&self, store: &Folder) -> Changed {
            // two words within a millisecond are no order
            std::thread::sleep(std::time::Duration::from_millis(3));
            sync(&self.db, &self.folder, store).unwrap()
        }
    }

    #[test]
    fn both_devices_have_what_either_added_and_lose_what_either_removed() {
        let root = tempfile::tempdir().unwrap();
        let store = Folder(root.path().join("drive"));
        std::fs::create_dir_all(&store.0).unwrap();
        let program = root.path().join("game.exe");
        std::fs::write(&program, "x").unwrap();
        let (pc, deck) = (
            Device::new(root.path(), "pc"),
            Device::new(root.path(), "deck"),
        );
        pc.game("1", Some(&program));
        pc.game("2", None);
        deck.game("3", None);
        add_source(&pc.db, "https://a.example/pc.json").unwrap();
        add_source(&deck.db, "https://a.example/deck.json").unwrap();
        pc.sync(&store);
        assert_eq!(
            deck.sync(&store),
            Changed {
                sources: 1,
                games: 2
            }
        );
        assert_eq!(
            pc.sync(&store),
            Changed {
                sources: 1,
                games: 1
            }
        );
        assert!(!pc.sync(&store).any() && !deck.sync(&store).any());
        // where it is installed is the PC's own business
        let game: Value = deck.db.get_in(keys::GAMES, "steam:1").unwrap();
        assert!(game.get("executablePath").is_none());

        // taken away on one, gone on the other
        hide(&deck.db, "steam:2").unwrap();
        hide(&deck.db, "steam:1").unwrap();
        let source = &download_sources::stored(&deck.db);
        let gone = source
            .iter()
            .find(|s| s["url"] == "https://a.example/pc.json");
        download_sources::remove(&deck.db, Some(&download_sources::id_of(gone.unwrap()))).unwrap();
        deck.sync(&store);
        pc.sync(&store);
        assert!(!pc.has("2") && pc.has("1") && pc.has("3"));
        assert_eq!(download_sources::stored(&pc.db).len(), 1);
        // what the PC has installed comes back on the other
        deck.sync(&store);
        assert!(deck.has("1") && !deck.has("2"));

        // and added again
        pc.game("2", None);
        pc.sync(&store);
        deck.sync(&store);
        assert!(deck.has("2"));
    }

    #[test]
    fn a_list_that_cannot_be_read_takes_nothing_away() {
        let mut words = BTreeMap::new();
        note(&mut words, &BTreeMap::from([("a".into(), Value::Null)]), 1);
        note(&mut words, &BTreeMap::new(), 2);
        assert!(words["a"].on);
    }
}
