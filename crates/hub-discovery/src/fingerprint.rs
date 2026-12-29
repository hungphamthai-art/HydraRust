//! A save's content hash, and whether the game is still writing it.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

/// SHA-256 of every file and one hash over all of them. The same files give
/// the same hash on both systems; modified times don't count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub files: BTreeMap<String, String>,
    pub combined: String,
}

pub fn hash_file(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 128 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            return Ok(format!("{:x}", hasher.finalize()));
        }
        hasher.update(&buffer[..read]);
    }
}

/// `files`: portable name -> path. Fails when any file can't be read: half a
/// save must never look like a whole one.
pub fn fingerprint(files: &BTreeMap<String, PathBuf>) -> std::io::Result<Fingerprint> {
    let mut hashes = BTreeMap::new();
    let mut all = Sha256::new();
    for (name, path) in files {
        let hash = hash_file(path)?;
        all.update((name.len() as u64).to_le_bytes());
        all.update(name.as_bytes());
        all.update(hash.as_bytes());
        hashes.insert(name.clone(), hash);
    }
    Ok(Fingerprint {
        files: hashes,
        combined: format!("{:x}", all.finalize()),
    })
}

/// Size and modified time of each file; a file that is gone is `None`.
pub type Sample = Vec<(PathBuf, Option<(u64, SystemTime)>)>;

pub fn sample(files: &[PathBuf]) -> Sample {
    files
        .iter()
        .map(|p| {
            let state = std::fs::metadata(p)
                .ok()
                .and_then(|m| Some((m.len(), m.modified().ok()?)));
            (p.clone(), state)
        })
        .collect()
}

/// Whether two looks `quiet` apart saw the same files.
pub fn is_settled(files: &[PathBuf], quiet: Duration) -> bool {
    let before = sample(files);
    std::thread::sleep(quiet);
    before.iter().all(|(_, s)| s.is_some()) && before == sample(files)
}
