//! Ludusavi's manifest, reduced to what discovery needs.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Os {
    Windows,
    Linux,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Rule {
    /// The path as the manifest writes it (`<winAppData>/Game/*.sav`).
    pub template: String,
    pub save: bool,
    pub config: bool,
    /// `None`: every OS. macOS-only rules are dropped on load.
    pub os: Option<Vec<Os>>,
}

impl Rule {
    pub fn applies_to(&self, os: Os) -> bool {
        self.os.as_ref().is_none_or(|list| list.contains(&os))
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Game {
    pub name: String,
    pub steam: Option<u64>,
    pub gog: Option<u64>,
    pub install_dirs: Vec<String>,
    /// Launch executables relative to the install folder.
    pub executables: Vec<String>,
    pub rules: Vec<Rule>,
    pub has_registry: bool,
}

/// The form of what [`Manifest::pack`] writes; another number when a field
/// changes, so that an old file is not read for a new one.
const PACKED: u32 = 1;

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Manifest {
    pub games: Vec<Game>,
    steam: HashMap<u64, usize>,
    gog: HashMap<u64, usize>,
    lutris: HashMap<String, usize>,
    dirs: HashMap<String, Vec<usize>>,
    names: HashMap<String, Vec<usize>>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawGame {
    alias: Option<String>,
    files: Option<BTreeMap<String, Option<RawRule>>>,
    registry: Option<BTreeMap<String, serde::de::IgnoredAny>>,
    install_dir: Option<BTreeMap<String, serde::de::IgnoredAny>>,
    launch: Option<BTreeMap<String, serde::de::IgnoredAny>>,
    steam: Option<RawId>,
    gog: Option<RawId>,
    id: Option<RawIds>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawId {
    id: Option<u64>,
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct RawIds {
    steam_extra: Vec<u64>,
    gog_extra: Vec<u64>,
    lutris: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawRule {
    tags: Vec<String>,
    when: Vec<RawWhen>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct RawWhen {
    os: Option<String>,
}

/// Letters and digits only, lowercase: `ELDEN RING™` and `Elden Ring` agree.
pub fn normalize(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The systems a rule is for; `None` when it is for none we support.
fn systems(when: &[RawWhen]) -> Option<Option<Vec<Os>>> {
    if when.is_empty() || when.iter().any(|w| w.os.is_none()) {
        return Some(None);
    }
    let list: Vec<Os> = when
        .iter()
        .filter_map(|w| match w.os.as_deref() {
            Some("windows") => Some(Os::Windows),
            Some("linux") => Some(Os::Linux),
            _ => None,
        })
        .collect();
    (!list.is_empty()).then_some(Some(list))
}

impl Manifest {
    pub fn parse(yaml: &str) -> Result<Manifest, String> {
        let raw: BTreeMap<String, Option<RawGame>> =
            serde_yaml_ng::from_str(yaml).map_err(|e| format!("manifest: {e}"))?;
        let mut out = Manifest::default();
        let mut extra_steam = Vec::new();
        let mut extra_gog = Vec::new();
        let mut aliases = Vec::new();
        for (name, game) in raw {
            let game = game.unwrap_or_default();
            if let Some(target) = game.alias {
                aliases.push((name, target));
                continue;
            }
            let at = out.games.len();
            let rules = game
                .files
                .unwrap_or_default()
                .into_iter()
                .filter_map(|(template, rule)| {
                    let rule = rule.unwrap_or_default();
                    Some(Rule {
                        os: systems(&rule.when)?,
                        save: rule.tags.iter().any(|t| t == "save"),
                        config: rule.tags.iter().any(|t| t == "config"),
                        template,
                    })
                })
                .collect();
            let ids = game.id.unwrap_or_default();
            let steam = game.steam.and_then(|s| s.id);
            let gog = game.gog.and_then(|g| g.id);
            if let Some(id) = steam {
                out.steam.insert(id, at);
            }
            if let Some(id) = gog {
                out.gog.insert(id, at);
            }
            extra_steam.extend(ids.steam_extra.into_iter().map(|id| (id, at)));
            extra_gog.extend(ids.gog_extra.into_iter().map(|id| (id, at)));
            if let Some(slug) = ids.lutris {
                out.lutris.insert(slug, at);
            }
            let install_dirs: Vec<String> =
                game.install_dir.unwrap_or_default().into_keys().collect();
            for dir in &install_dirs {
                out.dirs.entry(dir.to_lowercase()).or_default().push(at);
            }
            out.names.entry(normalize(&name)).or_default().push(at);
            out.games.push(Game {
                name,
                steam,
                gog,
                install_dirs,
                executables: game
                    .launch
                    .unwrap_or_default()
                    .into_keys()
                    .filter_map(|p| p.strip_prefix("<base>/").map(str::to_string))
                    .collect(),
                rules,
                has_registry: game.registry.is_some(),
            });
        }
        // A game's own id wins over another game's extra id.
        for (id, at) in extra_steam {
            out.steam.entry(id).or_insert(at);
        }
        for (id, at) in extra_gog {
            out.gog.entry(id).or_insert(at);
        }
        for (alias, target) in aliases {
            if let Some([at]) = out.names.get(&normalize(&target)).map(Vec::as_slice) {
                let at = *at;
                let entry = out.names.entry(normalize(&alias)).or_default();
                if !entry.contains(&at) {
                    entry.push(at);
                }
            }
        }
        Ok(out)
    }

    /// The list as it was read, in a form that is there at once: the text it
    /// comes from takes many seconds. `of`: which text it was read from.
    pub fn pack(&self, of: &str) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&(PACKED, of, self)).map_err(|e| e.to_string())
    }

    /// What [`Manifest::pack`] wrote; `None` when it is another text's, or
    /// broken.
    pub fn unpack(bytes: &[u8], of: &str) -> Option<Manifest> {
        // looked at first, before the whole is read
        let head = format!("[{PACKED},{},", serde_json::to_string(of).ok()?);
        if !bytes.starts_with(head.as_bytes()) {
            return None;
        }
        let (_, _, own): (u32, String, Manifest) = serde_json::from_slice(bytes).ok()?;
        Some(own)
    }

    /// Adds a game the manifest doesn't know (one of the user's library).
    pub fn add(&mut self, game: Game) -> usize {
        let at = self.games.len();
        if let Some(id) = game.steam {
            self.steam.entry(id).or_insert(at);
        }
        self.names
            .entry(normalize(&game.name))
            .or_default()
            .push(at);
        self.games.push(game);
        at
    }

    pub fn by_steam(&self, id: u64) -> Option<usize> {
        self.steam.get(&id).copied()
    }

    pub fn by_gog(&self, id: u64) -> Option<usize> {
        self.gog.get(&id).copied()
    }

    pub fn by_lutris(&self, slug: &str) -> Option<usize> {
        self.lutris.get(slug).copied()
    }

    /// The one game with this install folder name; `None` when several share it.
    pub fn by_dir(&self, dir: &str) -> Option<usize> {
        match self.dirs.get(&dir.to_lowercase()).map(Vec::as_slice) {
            Some([at]) => Some(*at),
            _ => None,
        }
    }

    /// The one game with this title, ignoring case and punctuation.
    pub fn by_name(&self, name: &str) -> Option<usize> {
        let key = normalize(name);
        if key.is_empty() {
            return None;
        }
        match self.names.get(&key).map(Vec::as_slice) {
            Some([at]) => Some(*at),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packed_list_is_the_same_list() {
        let list = Manifest::parse(
            "Alan Wake:\n  steam: {id: 108710}\n  installDir: {Alan Wake: {}}\n  files:\n    <winDocuments>/Remedy/*.sav:\n      tags: [save]\n      when: [{os: windows}]\nWake:\n  alias: Alan Wake\n",
        )
        .unwrap();
        let bytes = list.pack("a 1 2").unwrap();
        let again = Manifest::unpack(&bytes, "a 1 2").unwrap();
        for own in [&list, &again] {
            let at = own.by_steam(108_710).unwrap();
            assert_eq!(own.by_name("wake"), Some(at));
            assert_eq!(own.by_dir("alan wake"), Some(at));
            assert_eq!(own.games[at].rules[0].os, Some(vec![Os::Windows]));
        }
        // another text, a cut file, no file
        assert!(Manifest::unpack(&bytes, "a 1 3").is_none());
        assert!(Manifest::unpack(&bytes[..bytes.len() - 4], "a 1 2").is_none());
        assert!(Manifest::unpack(b"", "a 1 2").is_none());
    }
}
