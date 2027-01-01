//! What the app and the Decky plugin share about finding and downloading
//! games. The plugin has no window of ours to open: [`service`] answers it.

pub mod files;
pub mod identity;
pub mod programs;
pub mod service;
pub mod setup;
pub mod shared;
pub mod speed;
pub mod sweep;
pub mod torrent;
