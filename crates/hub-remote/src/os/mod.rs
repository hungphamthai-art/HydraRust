//! What Windows itself is asked. Elsewhere all of it answers "not-windows", so
//! that the rest can be tried on any computer.

use serde::{Deserialize, Serialize};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use self::windows::*;
#[cfg(not(windows))]
mod none;
#[cfg(not(windows))]
pub use none::*;

#[derive(Clone, Debug, Serialize)]
pub struct Window {
    pub id: u64,
    pub title: String,
    pub program: String,
    pub front: bool,
    #[serde(skip)]
    pub pid: u32,
}

/// What the PC's main screen shows, and how often.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub hz: u32,
}

#[derive(Clone, Debug, Serialize)]
pub struct Screen {
    pub name: String,
    pub main: bool,
    pub mode: Mode,
}

/// None: nobody measures it here.
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub cpu: Option<u32>,
    pub ram_used: u64,
    pub ram_total: u64,
    pub gpu_name: Option<String>,
    pub gpu: Option<u32>,
    pub gpu_c: Option<u32>,
    pub gpu_watts: Option<u32>,
    pub vram_used: Option<u64>,
    pub vram_total: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub name: String,
    pub mac: String,
    pub wired: bool,
    pub addresses: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Power {
    Lock,
    Sleep,
    Restart,
    Off,
}

/// Only these; nothing else can be pressed from afar.
pub const COMBOS: &[&str] = &["alt-tab", "windows", "tasks", "copy", "paste", "desktop", "escape", "enter", "fullscreen"];

