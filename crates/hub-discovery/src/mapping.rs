//! Where a save found on one device belongs on another.
//!
//! A Windows path is never used on Linux as it is: the portable path goes
//! through the target's own folders (its Proton prefix, its install folder).

use std::path::{Path, PathBuf};

use crate::expand::{Folders, is_account_id, split_template};
use crate::machine::Environment;
use crate::manifest::{Game, Os};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// The same place for the same build of the game.
    Exact(PathBuf),
    /// A different build (Windows and native Linux): the only save place the
    /// manifest names there. The formats may differ, so the user decides.
    Confirm(PathBuf),
    /// The target has other accounts and not this one.
    ChooseAccount(Vec<String>),
    /// No place is known.
    Unknown,
}

/// `portable` and `user_id` come from the found location; `base` is the
/// target's install folder.
pub fn target(
    game: &Game,
    portable: &str,
    user_id: Option<&str>,
    environment: &Environment,
    base: Option<&Path>,
) -> Target {
    let Some((placeholder, relative)) = split_template(portable) else {
        return Target::Unknown;
    };
    // "<winSavedGames>" only exists on the real Windows; prefixes have the
    // default folder.
    let own;
    let (placeholder, relative) =
        if placeholder == "winSavedGames" && environment.places.get(placeholder).is_none() {
            own = format!("Saved Games/{relative}");
            ("home", own.as_str())
        } else {
            (placeholder, relative)
        };
    let windows_path = placeholder.starts_with("win")
        || placeholder == "home"
            && ["appdata", "saved games", "documents"]
                .iter()
                .any(|p| relative.to_lowercase().starts_with(p));
    let linux_path = placeholder.starts_with("xdg") || placeholder == "home" && !windows_path;
    let crosses = match environment.os {
        Os::Windows => linux_path,
        Os::Linux => windows_path,
    };
    if crosses {
        return other_build(game, environment);
    }
    let root = if placeholder == "base" {
        base.map(Path::to_path_buf)
    } else {
        environment.places.get(placeholder).cloned()
    };
    let Some(root) = root else {
        return Target::Unknown;
    };
    fill(&root, relative, user_id, environment.os == Os::Windows)
}

fn fill(root: &Path, relative: &str, user_id: Option<&str>, ignore_case: bool) -> Target {
    let folders = Folders::default();
    let mut path = root.to_path_buf();
    for part in relative.split('/').filter(|p| !p.is_empty()) {
        if part == ".." || part.contains(['\\', ':']) {
            return Target::Unknown;
        }
        if part == "<storeUserId>" {
            let here: Vec<String> = folders
                .names(&path)
                .into_iter()
                .filter(|n| is_account_id(n))
                .collect();
            match user_id {
                Some(id)
                    if is_account_id(id) && (here.is_empty() || here.iter().any(|n| n == id)) =>
                {
                    path = path.join(id);
                }
                _ => return Target::ChooseAccount(here),
            }
        } else if part.contains('<') {
            return Target::Unknown;
        } else {
            // keep the spelling on disk: two folders that differ only in case
            // would split the save in a Wine prefix
            path = folders
                .find(&path, part, ignore_case)
                .unwrap_or_else(|| path.join(part));
        }
    }
    Target::Exact(path)
}

fn other_build(game: &Game, environment: &Environment) -> Target {
    let mut found = game
        .rules
        .iter()
        .filter(|r| r.save && r.os.is_some() && r.applies_to(environment.os))
        .filter(|r| !r.template.contains("/Packages/"))
        .filter_map(|r| {
            let (placeholder, relative) = split_template(&r.template)?;
            if relative.contains(['*', '<', '?', '[']) {
                return None;
            }
            Some(environment.places.get(placeholder)?.join(relative))
        });
    match (found.next(), found.next()) {
        (Some(path), None) => Target::Confirm(path),
        _ => Target::Unknown,
    }
}
