//! Game Hub's first run: the library, the download sources and the settings of
//! the Hydra installed beside it.
//!
//! Hydra's folder is only read. What belongs to one running app is left out:
//! the session (two apps renewing one session sign each other out), downloads
//! in progress (two apps would write one file) and the state of Hydra Cloud's
//! syncs, which is about Hydra's own runs.

use std::path::Path;

use serde_json::{Map, Value};

use crate::local_storage::copy_dir_without_lock;
use crate::{Db, Error, Result, keys};

const KEYS_LEFT_OUT: &[&str] = &[keys::AUTH, keys::USER, keys::STEAM_SYNC_RUN];
const SUBLEVELS_LEFT_OUT: &[&str] = &[
    keys::DOWNLOADS,
    keys::DOWNLOAD_LAYOUT_STATE,
    keys::DOWNLOAD_SOURCES_IMPORTED,
    keys::PENDING_ACHIEVEMENT_SOUVENIRS,
    keys::PENDING_GROUPED_ACHIEVEMENT_SOUVENIRS,
    keys::CLOUD_SAVE_LOCAL_HASH_CACHE,
    keys::CLOUD_SAVE_PREFIX_GENERATIONS,
    keys::CLOUD_SAVE_SYNC_ANCHORS,
    keys::CLOUD_SAVE_PENDING_DELETIONS,
    keys::SAVE_STATS_SENT,
    keys::LOCAL_NOTIFICATIONS,
];
/// The running Hydra may be writing while its files are copied.
const ATTEMPTS: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Imported {
    pub games: usize,
    pub sources: usize,
}

/// Copies the installed Hydra's data into `native_dir`. `None`: this app
/// already has data, or there is no Hydra to read.
pub fn import(native_dir: &Path, hydra_dir: &Path, db_name: &str) -> Result<Option<Imported>> {
    let target = native_dir.join(db_name);
    let source = hydra_dir.join(db_name);
    if target.exists() || !source.join("CURRENT").exists() || native_dir == hydra_dir {
        return Ok(None);
    }
    let staging = native_dir.join(format!("{db_name}.from-hydra"));
    let mut last = Error("no attempt".into());
    for _ in 0..ATTEMPTS {
        let _ = std::fs::remove_dir_all(&staging);
        match copy(&source, &staging, hydra_dir) {
            Ok(imported) => {
                // renamed when whole: a crash never leaves half a library
                std::fs::rename(&staging, &target)
                    .map_err(|e| Error(format!("{}: {e}", target.display())))?;
                return Ok(Some(imported));
            }
            Err(error) => last = error,
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
    }
    let _ = std::fs::remove_dir_all(&staging);
    Err(last)
}

fn copy(source: &Path, staging: &Path, hydra_dir: &Path) -> Result<Imported> {
    copy_dir_without_lock(source, staging)?;
    let db = Db::open(staging)?;
    for key in KEYS_LEFT_OUT {
        db.delete(key)?;
    }
    for sublevel in SUBLEVELS_LEFT_OUT {
        for (key, _) in db.entries::<Value>(sublevel)? {
            db.delete_in(sublevel, &key)?;
        }
    }
    let mut imported = Imported::default();
    for (key, mut game) in db.entries::<Map<String, Value>>(keys::GAMES)? {
        imported.games += 1;
        // the default prefix is under each app's own folder, and the game's
        // saves are in Hydra's
        let id = game.get("objectId").and_then(Value::as_str).unwrap_or("");
        let has_own = game
            .get("winePrefixPath")
            .and_then(Value::as_str)
            .is_some_and(|p| !p.is_empty());
        let prefix = hydra_dir.join("wine-prefixes").join(id);
        if !has_own && !id.is_empty() && prefix.is_dir() {
            game.insert(
                "winePrefixPath".into(),
                Value::from(prefix.to_string_lossy().to_string()),
            );
            db.put_in(keys::GAMES, &key, &game)?;
        }
    }
    for (key, mut item) in db.entries::<Map<String, Value>>(keys::DOWNLOAD_SOURCES)? {
        imported.sources += 1;
        // its downloaded copy stays in Hydra's folder: fetch and match again
        for field in ["etag", "inputs", "feed"] {
            item.remove(field);
        }
        item.insert("status".into(), Value::from("PENDING_MATCHING"));
        db.put_in(keys::DOWNLOAD_SOURCES, &key, &item)?;
    }
    drop(db);
    Ok(imported)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn takes_the_library_and_leaves_the_session() {
        let root = std::env::temp_dir().join(format!("gamehub-import-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (hydra, hub) = (root.join("hydra"), root.join("hub"));
        std::fs::create_dir_all(hydra.join("wine-prefixes/10")).unwrap();
        std::fs::create_dir_all(&hub).unwrap();
        // Hydra is running: its database stays open during the import
        let running = Db::open(hydra.join("hydra-db")).unwrap();
        running
            .put(keys::AUTH, &json!({"accessToken": "secret"}))
            .unwrap();
        running.put(keys::USER, &json!({"id": "u"})).unwrap();
        running
            .put(keys::USER_PREFERENCES, &json!({"language": "vi"}))
            .unwrap();
        for id in ["10", "20"] {
            let game =
                json!({"objectId": id, "shop": "steam", "title": id, "executablePath": "C:/g.exe"});
            running
                .put_in(keys::GAMES, &format!("steam:{id}"), &game)
                .unwrap();
        }
        running
            .put_in(keys::DOWNLOADS, "steam:10", &json!({"status": "active"}))
            .unwrap();
        let source =
            json!({"id": "s", "url": "https://a.example/l.json", "status": "MATCHED", "etag": "e"});
        running
            .put_in(keys::DOWNLOAD_SOURCES, "s", &source)
            .unwrap();

        let done = import(&hub, &hydra, "hydra-db").unwrap();
        assert_eq!(
            done,
            Some(Imported {
                games: 2,
                sources: 1
            })
        );
        let db = Db::open(hub.join("hydra-db")).unwrap();
        assert_eq!(db.get::<Value>(keys::AUTH), None);
        assert_eq!(db.get::<Value>(keys::USER), None);
        assert!(db.entries::<Value>(keys::DOWNLOADS).unwrap().is_empty());
        assert_eq!(
            db.get::<Value>(keys::USER_PREFERENCES),
            Some(json!({"language": "vi"}))
        );
        let game: Value = db.get_in(keys::GAMES, "steam:10").unwrap();
        assert_eq!(game["executablePath"], "C:/g.exe");
        assert!(game["winePrefixPath"].as_str().unwrap().ends_with("10"));
        assert_eq!(
            db.get_in::<Value>(keys::GAMES, "steam:20")
                .unwrap()
                .get("winePrefixPath"),
            None
        );
        let source: Value = db.get_in(keys::DOWNLOAD_SOURCES, "s").unwrap();
        assert_eq!(source["status"], "PENDING_MATCHING");
        assert_eq!(source.get("etag"), None);
        drop(db);

        // once only, and Hydra keeps everything
        assert_eq!(import(&hub, &hydra, "hydra-db").unwrap(), None);
        assert!(running.get::<Value>(keys::AUTH).is_some());
        assert_eq!(running.entries::<Value>(keys::DOWNLOADS).unwrap().len(), 1);
        drop(running);
        let _ = std::fs::remove_dir_all(&root);
    }
}
