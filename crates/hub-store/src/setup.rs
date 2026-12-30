//! The user's own setup, from the app on one device to the other: the
//! download sources, the library and the debrid accounts.

use std::path::Path;

use hub_sync::handover;
use hub_sync::store::Store;
use hydra_db::{Db, keys};
use serde_json::{Value, json};

const TOKENS: &[&str] = &[
    "realDebridApiToken",
    "torBoxApiToken",
    "allDebridApiToken",
    "premiumizeApiToken",
];
/// What of a library game is about this computer and not about the game.
const OF_THIS_DEVICE: &[&str] = &[
    "executablePath",
    "winePrefixPath",
    "protonPath",
    "launchOptions",
    "installedSizeInBytes",
    "installerSizeInBytes",
    "discs",
    "selectedDiscPath",
    "playTimeInMilliseconds",
    "lastTimePlayed",
    "automaticCloudSync",
    "hasActiveSteamImport",
    "remoteId",
];

type Result<T> = std::result::Result<T, String>;

pub struct Taken {
    pub device: String,
    pub sources: usize,
    pub games: usize,
}

fn urls(db: &Db) -> Vec<String> {
    hydra_core::download_sources::stored(db)
        .iter()
        .filter_map(|s| s.get("url")?.as_str().map(str::to_string))
        .collect()
}

pub(crate) fn is(game: &Value, name: &str) -> bool {
    game.get(name).and_then(Value::as_bool) == Some(true)
}

/// How many sources and games went. Blocking.
pub fn send(db: &Db, folder: &Path, store: &dyn Store) -> Result<(usize, usize)> {
    let sources = urls(db);
    let games = collect_games(db)?;
    let prefs: Value = db.get(keys::USER_PREFERENCES).unwrap_or_default();
    let tokens: serde_json::Map<String, Value> = TOKENS
        .iter()
        .filter_map(|name| {
            let token = prefs.get(*name)?.as_str().filter(|t| !t.is_empty())?;
            Some((name.to_string(), json!(token)))
        })
        .collect();
    let counts = (sources.len(), games.len());
    let what = json!({ "sources": sources, "games": games, "tokens": tokens });
    handover::send(folder, store, what)?;
    Ok(counts)
}

fn collect_games(db: &Db) -> Result<Vec<Value>> {
    let all = db
        .entries::<Value>(keys::GAMES)
        .map_err(|e| e.to_string())?;
    Ok(all
        .into_iter()
        .filter_map(|(key, game)| {
            let mut one = game_to_send(db, &key, game)?;
            one["key"] = json!(key);
            Some(one)
        })
        .collect())
}

/// A game of the library without what is about this device; `None` when it is
/// of no use elsewhere.
pub(crate) fn game_to_send(db: &Db, key: &str, mut game: Value) -> Option<Value> {
    // a custom game is a file of this computer
    if is(&game, "isDeleted") || game.get("shop")?.as_str()? == "custom" {
        return None;
    }
    for name in OF_THIS_DEVICE {
        game.as_object_mut()?.remove(*name);
    }
    let assets: Option<Value> = db.get_in(keys::GAME_SHOP_ASSETS, key);
    Some(json!({ "game": game, "assets": assets }))
}

/// Whether it is new here.
pub(crate) fn add_source(db: &Db, url: &str) -> Result<bool> {
    if !url.starts_with("http") || urls(db).iter().any(|k| k == url) {
        return Ok(false);
    }
    let id = uuid::Uuid::new_v4().simple().to_string();
    let source = json!({
        "id": id,
        "name": url,
        "url": url,
        "status": "PENDING_MATCHING",
        "downloadCount": 0,
        "createdAt": chrono::Utc::now().to_rfc3339(),
    });
    db.put_in(keys::DOWNLOAD_SOURCES, &id, &source)
        .map_err(|e| e.to_string())?;
    Ok(true)
}

/// Puts a game from another device into the library, unless it is there.
pub(crate) fn keep_game(db: &Db, key: &str, one: &Value) -> Result<bool> {
    let Some(game) = one.get("game").filter(|g| g.is_object()) else {
        return Ok(false);
    };
    let here: Option<Value> = db.get_in(keys::GAMES, key);
    if here.is_some_and(|g| !is(&g, "isDeleted")) {
        return Ok(false);
    }
    db.put_in(keys::GAMES, key, game)
        .map_err(|e| e.to_string())?;
    if let Some(assets) = one.get("assets").filter(|a| !a.is_null()) {
        let _ = db.put_in(keys::GAME_SHOP_ASSETS, key, assets);
    }
    Ok(true)
}

/// Adds what another device sent, if anything. Nothing that is here is
/// replaced. Blocking.
pub fn take(db: &Db, folder: &Path, store: &dyn Store) -> Result<Option<Taken>> {
    let mut counts = (0, 0);
    let device = handover::take(folder, store, |what| {
        counts = add(db, what)?;
        Ok(())
    })?;
    let Some(device) = device else {
        return Ok(None);
    };
    log::info!(
        "[Setup] {} sources and {} games taken over",
        counts.0,
        counts.1
    );
    Ok(Some(Taken {
        device,
        sources: counts.0,
        games: counts.1,
    }))
}

fn add(db: &Db, what: &Value) -> Result<(usize, usize)> {
    let list = |name: &str| {
        what.get(name)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
    };
    let failed = |e: hydra_db::Error| e.to_string();
    let (mut sources, mut games) = (0, 0);
    for url in list("sources").filter_map(Value::as_str) {
        sources += usize::from(add_source(db, url)?);
    }
    for one in list("games") {
        if let Some(key) = one.get("key").and_then(Value::as_str) {
            games += usize::from(keep_game(db, key, one)?);
        }
    }
    let mut prefs: Value = db
        .get(keys::USER_PREFERENCES)
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    for name in TOKENS {
        let empty = prefs[*name].as_str().unwrap_or_default().is_empty();
        if let Some(token) = what["tokens"][*name].as_str().filter(|_| empty) {
            prefs[*name] = json!(token);
        }
    }
    db.put(keys::USER_PREFERENCES, &prefs).map_err(failed)?;
    Ok((sources, games))
}
