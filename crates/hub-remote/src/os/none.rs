use super::*;
use std::path::{Path, PathBuf};

const NO: &str = "not-windows";
pub fn power(_: Power) -> Result<(), String> { Err(NO.into()) }
pub fn cancel_power() -> Result<(), String> { Err(NO.into()) }
pub fn is_locked() -> bool { false }
pub fn windows() -> Vec<Window> { Vec::new() }
pub fn focus(_: u64) -> Result<(), String> { Err(NO.into()) }
pub fn close(_: u64) -> Result<(), String> { Err(NO.into()) }
pub fn volume() -> Result<(u32, bool), String> { Err(NO.into()) }
pub fn set_volume(_: Option<u32>, _: Option<bool>) -> Result<(), String> { Err(NO.into()) }
pub fn screens() -> Vec<Screen> { Vec::new() }
pub fn modes(_: &str) -> Vec<Mode> { Vec::new() }
pub fn set_mode(_: &str, _: Mode) -> Result<(), String> { Err(NO.into()) }
pub fn stats() -> Stats { Stats::default() }
pub fn cards() -> Vec<Card> { Vec::new() }
pub fn press(_: &str) -> Result<(), String> { Err(NO.into()) }
pub fn write(_: &str) -> Result<(), String> { Err(NO.into()) }
pub fn shot(_: &Path) -> Result<(), String> { Err(NO.into()) }
pub fn open(_: &str) -> Result<(), String> { Err(NO.into()) }
pub fn hide(data: &[u8]) -> Result<Vec<u8>, String> { Ok(data.to_vec()) }
pub fn reveal(data: &[u8]) -> Result<Vec<u8>, String> { Ok(data.to_vec()) }
pub fn steam_folder() -> Option<PathBuf> { dirs::home_dir().map(|h| h.join("steam-for-tests")).filter(|p| p.is_dir()) }
pub fn firewall(_: u16) -> Result<(), String> { Err(NO.into()) }
pub fn is_alive(_: u32) -> bool { true }
pub fn wakes() -> Vec<String> { Vec::new() }
