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
    /// One save, shared into every account-id folder the game keeps (and the
    /// one `user_id` names, if any). What the crack's current id is doesn't
    /// matter then: whichever it reads, the save is there.
    EveryAccount(Vec<PathBuf>),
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
    // true: one save into every account-id folder (the user's "share one save
    // across all IDs"); false: the old one-account way, which asks.
    share: bool,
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
    fill(
        &root,
        relative,
        user_id,
        environment.os == Os::Windows,
        share,
    )
}

/// The straight part of a path, no `<storeUserId>` in it, keeping the spelling
/// that is already on disk.
fn fill_plain(root: &Path, parts: &[&str], ignore_case: bool) -> Option<PathBuf> {
    let folders = Folders::default();
    let mut path = root.to_path_buf();
    for part in parts {
        if *part == ".." || part.contains(['\\', ':']) || part.contains('<') {
            return None;
        }
        path = folders
            .find(&path, part, ignore_case)
            .unwrap_or_else(|| path.join(part));
    }
    Some(path)
}

fn fill(
    root: &Path,
    relative: &str,
    user_id: Option<&str>,
    ignore_case: bool,
    share: bool,
) -> Target {
    let folders = Folders::default();
    let mut path = root.to_path_buf();
    let mut parts = relative.split('/').filter(|p| !p.is_empty());
    while let Some(part) = parts.next() {
        if part == ".." || part.contains(['\\', ':']) {
            return Target::Unknown;
        }
        if part == "<storeUserId>" {
            let here: Vec<String> = folders
                .names(&path)
                .into_iter()
                .filter(|n| is_account_id(n))
                .collect();
            let rest: Vec<&str> = parts.clone().collect();
            if share {
                // one save for every id folder, plus the save's own account
                let mut ids = here.clone();
                if let Some(id) = user_id.filter(|id| is_account_id(id)) {
                    if !ids.iter().any(|n| n == id) {
                        ids.push(id.to_string());
                    }
                }
                if ids.is_empty() {
                    return Target::ChooseAccount(Vec::new());
                }
                let mut out = Vec::new();
                for id in &ids {
                    match fill_plain(&path.join(id), &rest, ignore_case) {
                        Some(one) => out.push(one),
                        None => return Target::Unknown,
                    }
                }
                return if out.len() == 1 {
                    Target::Exact(out.pop().unwrap())
                } else {
                    Target::EveryAccount(out)
                };
            }
            // the old, one-account way: the save's id if its folder is here (or
            // none is), else ask
            match user_id {
                Some(id)
                    if is_account_id(id) && (here.is_empty() || here.iter().any(|n| n == id)) =>
                {
                    return match fill_plain(&path.join(id), &rest, ignore_case) {
                        Some(one) => Target::Exact(one),
                        None => Target::Unknown,
                    };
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expand::Places;
    use std::collections::BTreeMap;
    use tempfile::tempdir;

    fn env(home: &Path) -> Environment {
        let mut folders = BTreeMap::new();
        folders.insert("home", home.to_path_buf());
        Environment {
            label: "test".into(),
            os: Os::Windows,
            places: Places { folders },
            owner: None,
            is_prefix: false,
        }
    }

    // One save is written into every account-id folder the game keeps, so
    // whichever id the (cracked) game reads, the save is there.
    #[test]
    fn a_per_account_save_goes_to_every_id() {
        let home = tempdir().unwrap();
        let base = home.path().join("Saved Games/The Last of Us Part I/users");
        for id in ["1638", "678813054"] {
            std::fs::create_dir_all(base.join(id).join("savedata")).unwrap();
        }
        let portable = "<home>/Saved Games/The Last of Us Part I/users/<storeUserId>/savedata";
        let got = target(
            &Game::default(),
            portable,
            None,
            &env(home.path()),
            None,
            true,
        );
        let Target::EveryAccount(mut paths) = got else {
            panic!("{got:?}");
        };
        paths.sort();
        assert_eq!(
            paths,
            vec![base.join("1638/savedata"), base.join("678813054/savedata"),]
        );
    }

    // The save's own account is added even when its folder isn't there yet.
    #[test]
    fn the_saves_own_account_is_included() {
        let home = tempdir().unwrap();
        let base = home.path().join("Saved Games/Game/users");
        std::fs::create_dir_all(base.join("111").join("save")).unwrap();
        let portable = "<home>/Saved Games/Game/users/<storeUserId>/save";
        let got = target(
            &Game::default(),
            portable,
            Some("222"),
            &env(home.path()),
            None,
            true,
        );
        let Target::EveryAccount(paths) = got else {
            panic!("{got:?}");
        };
        assert!(paths.contains(&base.join("111/save")) && paths.contains(&base.join("222/save")));
    }

    // Just one id folder and no other account: an ordinary exact path.
    #[test]
    fn a_single_id_is_exact() {
        let home = tempdir().unwrap();
        let base = home.path().join("Saved Games/Game/users");
        std::fs::create_dir_all(base.join("111").join("save")).unwrap();
        let portable = "<home>/Saved Games/Game/users/<storeUserId>/save";
        match target(
            &Game::default(),
            portable,
            None,
            &env(home.path()),
            None,
            true,
        ) {
            Target::Exact(path) => assert_eq!(path, base.join("111/save")),
            other => panic!("{other:?}"),
        }
    }

    // Without sharing, a different account is still asked about (old, safe way).
    #[test]
    fn without_sharing_a_foreign_account_asks() {
        let home = tempdir().unwrap();
        let base = home.path().join("Saved Games/Game/users");
        std::fs::create_dir_all(base.join("111").join("save")).unwrap();
        let portable = "<home>/Saved Games/Game/users/<storeUserId>/save";
        assert!(matches!(
            target(
                &Game::default(),
                portable,
                Some("222"),
                &env(home.path()),
                None,
                false
            ),
            Target::ChooseAccount(_)
        ));
    }

    // No id folder and no account to make one: the user must choose.
    #[test]
    fn nothing_to_aim_at_asks() {
        let home = tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("Saved Games/Game/users")).unwrap();
        let portable = "<home>/Saved Games/Game/users/<storeUserId>/save";
        assert!(matches!(
            target(
                &Game::default(),
                portable,
                None,
                &env(home.path()),
                None,
                true
            ),
            Target::ChooseAccount(_)
        ));
    }
}
