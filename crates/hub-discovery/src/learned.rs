//! The save locations learned on this device for games no manifest has. Kept
//! in one JSON file; nothing is sent anywhere.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::expand::is_account_id;
use crate::manifest::normalize;
use crate::process::fold;
use crate::scan::Confidence;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Decision {
    /// Found, waiting for the user.
    Suggested,
    Confirmed,
    Ignored,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnedLocation {
    /// `windows` or `linux`: the system the game's files are for (a Proton
    /// save is `windows`).
    pub os: String,
    pub portable: String,
    pub patterns: BTreeSet<String>,
    pub confidence: Confidence,
    pub decision: Decision,
    pub first_seen_ms: u64,
    pub last_seen_ms: u64,
    pub times_seen: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LearnedGame {
    pub uuid: String,
    pub title: String,
    /// Full paths, on this device only.
    pub executables: BTreeSet<String>,
    pub locations: Vec<LearnedLocation>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Learned {
    pub games: Vec<LearnedGame>,
}

/// A game with no store id: the same title gives the same id on every device.
pub fn title_uuid(title: &str) -> String {
    let space = uuid::Uuid::new_v5(&uuid::Uuid::NAMESPACE_URL, b"universal-game-hub/game");
    uuid::Uuid::new_v5(&space, format!("title:{}", normalize(title)).as_bytes()).to_string()
}

impl Learned {
    /// A missing file is an empty list; a damaged one is an error, so that it
    /// is never overwritten.
    pub fn load(path: &Path) -> Result<Learned, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Learned::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    /// Written beside the file and moved over it: a crash leaves the old one.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        use std::io::Write;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        let new = path.with_extension("json.new");
        let written = std::fs::File::create(&new).and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        });
        written
            .and_then(|()| std::fs::rename(&new, path))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn by_executable(&self, executable: &Path) -> Option<&LearnedGame> {
        let wanted = fold(executable);
        self.games
            .iter()
            .find(|g| g.executables.iter().any(|e| fold(Path::new(e)) == wanted))
    }

    /// Adds what a session found. A location the user already decided on keeps
    /// the decision.
    pub fn record(
        &mut self,
        uuid: &str,
        title: &str,
        executable: Option<&Path>,
        found: LearnedLocation,
    ) {
        let at = match self.games.iter().position(|g| g.uuid == uuid) {
            Some(at) => at,
            None => {
                self.games.push(LearnedGame {
                    uuid: uuid.to_string(),
                    title: title.to_string(),
                    executables: BTreeSet::new(),
                    locations: Vec::new(),
                });
                self.games.len() - 1
            }
        };
        let game = &mut self.games[at];
        if let Some(executable) = executable {
            game.executables
                .insert(executable.to_string_lossy().to_string());
        }
        match game
            .locations
            .iter_mut()
            .find(|l| l.os == found.os && l.portable == found.portable)
        {
            Some(known) => {
                known.patterns.extend(found.patterns);
                known.confidence = known.confidence.max(found.confidence);
                known.last_seen_ms = found.last_seen_ms;
                known.times_seen += 1;
            }
            None => game.locations.push(found),
        }
    }

    pub fn decide(&mut self, uuid: &str, portable: &str, decision: Decision) -> bool {
        let location = self
            .games
            .iter_mut()
            .filter(|g| g.uuid == uuid)
            .flat_map(|g| &mut g.locations)
            .find(|l| l.portable == portable);
        match location {
            Some(location) => {
                location.decision = decision;
                true
            }
            None => false,
        }
    }

    /// What the user could share: confirmed locations, without executables,
    /// times, account ids, or any path that names this user. The caller asks
    /// first.
    pub fn shareable(&self, user_name: &str) -> Learned {
        let private = |text: &str| {
            !user_name.is_empty() && text.to_lowercase().contains(&user_name.to_lowercase())
        };
        let games = self
            .games
            .iter()
            .filter_map(|game| {
                let locations: Vec<LearnedLocation> = game
                    .locations
                    .iter()
                    .filter(|l| l.decision == Decision::Confirmed && !private(&l.portable))
                    .map(|l| LearnedLocation {
                        portable: hide_accounts(&l.portable),
                        patterns: l.patterns.iter().filter(|p| !private(p)).cloned().collect(),
                        first_seen_ms: 0,
                        last_seen_ms: 0,
                        ..l.clone()
                    })
                    .collect();
                (!locations.is_empty()).then(|| LearnedGame {
                    uuid: game.uuid.clone(),
                    title: game.title.clone(),
                    executables: BTreeSet::new(),
                    locations,
                })
            })
            .collect();
        Learned { games }
    }
}

/// Long id-like folder names become `<storeUserId>`.
pub fn hide_accounts(portable: &str) -> String {
    portable
        .split('/')
        .map(|p| {
            if p.len() >= 8 && is_account_id(p) {
                "<storeUserId>"
            } else {
                p
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}
