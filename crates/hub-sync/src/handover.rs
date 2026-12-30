//! The user's own setup (download sources, library, debrid tokens) goes from
//! one device to another once: sent when the user presses the button, taken by
//! the next device that looks, and then deleted from Drive for good, because
//! a token is as good as a password.

use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::engine::now_ms;
use crate::model::{Result, read_json, write_json};
use crate::play;
use crate::store::Store;

const PLACE: &str = "handover";
const FILE: &str = "setup.json";

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Parcel {
    from: String,
    device: String,
    sent_ms: u64,
    what: Value,
}

pub fn send(folder: &Path, store: &dyn Store, what: Value) -> Result<()> {
    let device = play::device(folder)?;
    let staging = folder.join("handover-out");
    let _ = std::fs::remove_dir_all(&staging);
    let done = write_json(
        &staging.join(FILE),
        &Parcel {
            from: device.id,
            device: device.name,
            sent_ms: now_ms(),
            what,
        },
    )
    .and_then(|()| store.push_changed(&staging, PLACE));
    let _ = std::fs::remove_dir_all(&staging);
    done
}

/// What another device sent, handed to `apply`; deleted when that worked.
/// The sender's name.
pub fn take(
    folder: &Path,
    store: &dyn Store,
    apply: impl FnOnce(&Value) -> Result<()>,
) -> Result<Option<String>> {
    let here = folder.join("handover-in");
    let _ = std::fs::remove_dir_all(&here);
    let read = store
        .pull(PLACE, &here)
        .and_then(|()| read_json::<Parcel>(&here.join(FILE)));
    let _ = std::fs::remove_dir_all(&here);
    let Some(parcel) = read? else {
        return Ok(None);
    };
    if parcel.from == play::device(folder)?.id {
        return Ok(None);
    }
    apply(&parcel.what)?;
    store.remove(&format!("{PLACE}/{FILE}"))?;
    Ok(Some(parcel.device))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::Folder;
    use serde_json::json;

    #[test]
    fn goes_over_once_and_leaves_drive() {
        let root = tempfile::tempdir().unwrap();
        let store = Folder(root.path().join("drive"));
        std::fs::create_dir_all(&store.0).unwrap();
        let (pc, deck) = (root.path().join("pc"), root.path().join("deck"));
        send(
            &pc,
            &store,
            json!({ "sources": ["https://a.example/x.json"] }),
        )
        .unwrap();
        // the sender doesn't take its own
        assert_eq!(take(&pc, &store, |_| panic!()).unwrap(), None);
        // nothing is lost when it couldn't be used
        assert!(take(&deck, &store, |_| Err("full".into())).is_err());
        let mut got = Value::Null;
        let from = take(&deck, &store, |what| {
            got = what.clone();
            Ok(())
        });
        assert!(from.unwrap().is_some());
        assert_eq!(got["sources"][0], "https://a.example/x.json");
        assert!(!store.0.join("handover/setup.json").exists());
        assert!(!pc.join("handover-out").exists() && !deck.join("handover-in").exists());
        assert_eq!(take(&deck, &store, |_| panic!()).unwrap(), None);
    }
}
