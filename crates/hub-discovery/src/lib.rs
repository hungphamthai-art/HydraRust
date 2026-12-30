//! Smart Save Discovery, shared by the Windows and Bazzite apps.
//!
//! [`manifest`] reads Ludusavi's game list, [`machine`] finds what is on this
//! computer (libraries, installs, Proton and Wine prefixes), [`scan`] matches
//! the two and scores each match, [`mapping`] finds where a save belongs on
//! another device, [`fingerprint`] hashes a save and tells whether it is
//! still being written. For games the manifest doesn't know, [`process`] tells
//! which running program is the game, [`learn`] compares the files before and
//! after it ran, and [`learned`] remembers what the user confirmed.
//!
//! Nothing in this crate writes, moves or deletes a file it finds; the only
//! file it writes is its own list of learned locations.

pub mod classify;
pub mod expand;
pub mod fingerprint;
pub mod learn;
pub mod learned;
pub mod machine;
pub mod manifest;
pub mod mapping;
pub mod process;
pub mod reads;
pub mod scan;
pub mod shortcuts;
