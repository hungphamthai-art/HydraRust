//! Keeps saves the same on every device.
//!
//! The cloud holds two kinds of files and neither ever changes once written:
//! `blobs/<hash>` (a save file's bytes) and `versions/<game>/<system>/<id>.json`
//! (which files a save had, on which device, and which versions it came
//! from). Two devices can write at once without a lock: a game whose newest
//! versions are two is a conflict, and both are still there.
//!
//! [`engine`] decides and acts, [`store`] talks to Google Drive through
//! rclone, [`session`] puts them together for the app and the Decky plugin,
//! [`finder`] finds the save of a game no rule knows while it is played,
//! [`trophies`] reads the achievements Steam doesn't keep,
//! [`play`] remembers when what was played, on which device,
//! [`companion`] tells the user how it stands while a game runs,
//! [`handover`] takes the user's setup over once,
//! [`patches`] takes a translation from one device to another,
//! [`clean`] frees the space old Proton folders take, and
//! [`repair`] takes back what an earlier version took for a save, and
//! [`place`] puts files on disk so that a crash can be undone.

pub mod accounts;
pub mod check;
pub mod clean;
pub mod companion;
mod database;
mod elden_ring;
pub mod elsewhere;
pub mod engine;
pub mod epic;
pub mod facts;
pub mod finder;
pub mod guard;
pub mod handover;
pub mod import;
pub mod inside;
pub mod milestones;
pub mod model;
pub mod near;
pub mod outside;
pub mod pack;
pub mod packs;
pub mod patches;
pub mod pins;
pub mod place;
pub mod play;
pub mod repair;
pub mod report;
pub mod retro;
pub mod session;
pub mod shift;
pub mod store;
pub mod support;
pub mod told;
pub mod trace;
pub mod trophies;
pub mod why;
