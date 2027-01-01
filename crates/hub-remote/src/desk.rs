//! What the user set on this PC: the devices that may reach it, and what each
//! of them may do.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const PORT: u16 = 48123;

/// One by one, so that the user gives no more than is wanted.
pub const RIGHTS: &[(&str, bool)] = &[
    ("play", true),
    ("screen", true),
    ("sound", true),
    ("apps", true),
    ("keys", true),
    ("power", true),
    ("files", false),
    ("shot", false),
];

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Device {
    /// The print of its certificate.
    pub id: String,
    pub name: String,
    pub added_ms: u64,
    pub last_ms: u64,
    pub rights: BTreeMap<String, bool>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Folder {
    pub id: String,
    pub path: PathBuf,
    pub write: bool,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Program {
    pub id: String,
    pub title: String,
    pub path: PathBuf,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Desk {
    pub port: u16,
    /// Nobody from afar gets in for now.
    pub paused: bool,
    /// Saves go to Drive by themselves.
    pub auto: bool,
    pub devices: Vec<Device>,
    pub folders: Vec<Folder>,
    pub programs: Vec<Program>,
    /// Games no device may see or start.
    pub hidden: Vec<String>,
}
impl Default for Desk {
    fn default() -> Self {
        Desk { port: PORT, paused: false, auto: true, devices: Vec::new(), folders: Vec::new(), programs: Vec::new(), hidden: Vec::new() }
    }
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// All of it or nothing: the power may go at any moment.
pub fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let fresh = path.with_extension("new");
    let mut file = std::fs::File::create(&fresh)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&fresh, path)
}
impl Desk {
    pub fn read(folder: &Path) -> Desk {
        let path = folder.join("settings.json");
        match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| {
                // kept for a look; nobody gets in by a file that is broken
                let _ = std::fs::rename(&path, folder.join("settings.broken.json"));
                Desk::default()
            }),
            Err(_) => Desk::default(),
        }
    }
    pub fn write(&self, folder: &Path) -> Result<(), String> {
        let text = serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?;
        put(&folder.join("settings.json"), &text).map_err(|e| format!("settings: {e}"))
    }
    pub fn device(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }
}

/// What was done from afar, one line each. No path, no text, no address.
pub fn note(folder: &Path, device: &str, what: &str, how: &str) {
    let path = folder.join("remote-log.jsonl");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 400_000) {
        let _ = std::fs::rename(&path, folder.join("remote-log.old.jsonl"));
    }
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{}", serde_json::json!({ "atMs": now_ms(), "device": device, "what": what, "how": how }));
    }
}
pub fn notes(folder: &Path) -> Vec<serde_json::Value> {
    let text = std::fs::read_to_string(folder.join("remote-log.jsonl")).unwrap_or_default();
    text.lines().rev().take(80).filter_map(|l| serde_json::from_str(l).ok()).collect()
}
