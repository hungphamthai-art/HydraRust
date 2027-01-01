//! Where games and Steam emulators keep their achievement files, and how each
//! format reads. No account and no network: the app's watcher and Game Hub's
//! sync both read with it.

pub mod achievement_epic;
pub mod achievement_files;
pub mod achievement_formats;
pub mod achievement_game_files;
pub mod achievement_games;
pub mod uplay;

use serde_json::{Value, json};

/// An unlock, `{ name, unlockTime, hardcoreUnlockTime }` in JSON.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredUnlock {
    pub name: String,
    /// Milliseconds since the epoch.
    pub unlock_time: i64,
    pub hardcore_unlock_time: Option<i64>,
}

impl StoredUnlock {
    pub fn new(name: impl Into<String>, unlock_time: i64) -> Self {
        Self {
            name: name.into(),
            unlock_time,
            hardcore_unlock_time: None,
        }
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let name = value.get("name")?.as_str()?.to_string();
        Some(Self {
            name,
            unlock_time: value
                .get("unlockTime")
                .and_then(Value::as_f64)
                .unwrap_or(0.0) as i64,
            hardcore_unlock_time: value
                .get("hardcoreUnlockTime")
                .and_then(Value::as_f64)
                .map(|t| t as i64),
        })
    }

    pub fn to_json(&self) -> Value {
        let mut value = json!({ "name": self.name, "unlockTime": self.unlock_time });
        if let Some(hardcore) = self.hardcore_unlock_time {
            value["hardcoreUnlockTime"] = json!(hardcore);
        }
        value
    }
}
