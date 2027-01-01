//! The device at the other end of Remote PC: what it may ask of this app, and
//! the state the page shows of it. The line itself is in `hub_remote`.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use hub_remote::library::Game;
use hub_remote::{App as Remote, Hooks};
use hydra_db::{Db, keys};
use serde_json::Value;

use crate::ui_thread;

static REMOTE: OnceLock<Arc<Remote>> = OnceLock::new();

pub fn get() -> Option<&'static Arc<Remote>> {
    REMOTE.get()
}

/// The library's games that have a program here.
fn games(db: &Db) -> Vec<Game> {
    db.entries::<Value>(keys::GAMES)
        .unwrap_or_default()
        .iter()
        .filter_map(|(_, game)| {
            let text = |key: &str| {
                game.get(key)
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
            };
            if game.get("isDeleted").and_then(Value::as_bool) == Some(true) {
                return None;
            }
            let (shop, object_id) = (text("shop")?, text("objectId")?);
            let program = PathBuf::from(text("executablePath")?);
            Some(Game {
                id: format!("app:{shop}:{object_id}"),
                title: text("title")?.to_string(),
                steam: (shop == "steam").then(|| object_id.parse().ok()).flatten(),
                kind: "app",
                last_ms: text("lastTimePlayed")
                    .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                    .map_or(0, |t| t.timestamp_millis().max(0) as u64),
                running: false,
                lost: !program.is_file(),
                folder: program
                    .parent()
                    .map(PathBuf::from)
                    .unwrap_or_default(),
                program: Some(program),
                open: String::new(),
            })
        })
        .collect()
}

pub fn start(db: Arc<Db>) {
    let Some(folder) = super::hub_sync::folder() else {
        return;
    };
    // beside the saves' own folder, not in it
    let folder = folder.parent().unwrap_or(&folder).join("remote");
    std::thread::spawn(move || {
        let remote = hub_remote::start(
            folder,
            hydra_core::config::hub_version().to_string(),
            Hooks {
                games: Box::new(move || games(&db)),
                // as from its page: the newest save comes down first
                launch: Box::new(|id| {
                    let (shop, object_id) = id.strip_prefix("app:")?.split_once(':')?;
                    let (shop, object_id) = (shop.to_string(), object_id.to_string());
                    ui_thread::invoke(move |cx| super::games::play(&shop, &object_id, cx));
                    Some(Ok(()))
                }),
                saving: Box::new(|| {
                    super::hub_sync::view().work == Some(super::hub_sync::Work::Syncing)
                }),
                changed: Box::new(|| ui_thread::invoke(crate::pages::remote::changed)),
            },
        );
        let _ = REMOTE.set(remote);
        ui_thread::invoke(crate::pages::remote::changed);
    });
}
