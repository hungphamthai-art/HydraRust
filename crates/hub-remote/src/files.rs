//! Files to and from a device, only in the folders the user gave away.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};

use ring::digest::{Context, SHA256};
use serde_json::{Value, json};

use crate::desk::Folder;
use crate::pair::hex;

pub const PART: u64 = 4 << 20;

/// What `below` means in that folder. Nothing leads out of it, a link neither.
pub fn place(folder: &Folder, below: &str) -> Result<PathBuf, String> {
    let below = below.replace('\\', "/");
    let path = Path::new(&below);
    let plain = path.components().all(|c| match c {
        Component::Normal(name) => {
            let name = name.to_string_lossy();
            // "a:b" is a hidden stream of a, and "con" no file at all
            let stem = name.split('.').next().unwrap_or_default().to_lowercase();
            let device = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul") || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.ends_with(|c: char| c.is_ascii_digit()));
            !name.contains(|c: char| c.is_control() || ":*?\"<>|".contains(c)) && !name.ends_with(['.', ' ']) && !device
        }
        _ => false,
    });
    if !plain {
        return Err("outside".into());
    }
    let root = folder.path.canonicalize().map_err(|_| "folder-gone")?;
    let whole = root.join(path);
    // as far as it is there it has to lie inside
    let mut there = whole.as_path();
    while !there.exists() {
        there = there.parent().ok_or("outside")?;
    }
    if !there.canonicalize().map_err(|_| "outside")?.starts_with(&root) {
        return Err("outside".into());
    }
    Ok(whole)
}

pub fn list(folder: &Folder, below: &str) -> Result<Value, String> {
    of(place(folder, below)?)
}
pub fn list_root(folder: &Folder) -> Result<Value, String> {
    of(folder.path.clone())
}
fn of(at: PathBuf) -> Result<Value, String> {
    let mut rows: Vec<(bool, String, u64, u64)> = std::fs::read_dir(at)
        .map_err(|_| "folder-gone")?
        .flatten()
        .filter_map(|one| {
            let about = one.metadata().ok()?;
            let changed = about.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64);
            let name = one.file_name().into_string().ok()?;
            (about.is_dir() || about.is_file()).then_some((about.is_dir(), name, about.len(), changed))
        })
        .filter(|(_, name, ..)| !name.ends_with(".gamehub-part"))
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.to_lowercase().cmp(&b.1.to_lowercase())));
    let more = rows.len() > 1000;
    rows.truncate(1000);
    Ok(json!({ "more": more, "files": rows.into_iter().map(|(dir, name, size, at)| json!({ "name": name, "dir": dir, "size": if dir { 0 } else { size }, "atMs": at })).collect::<Vec<_>>() }))
}

pub fn hash(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let mut all = Context::new(&SHA256);
    let mut room = vec![0; 1 << 20];
    loop {
        match file.read(&mut room).map_err(|e| e.to_string())? {
            0 => return Ok(hex(all.finish().as_ref())),
            n => all.update(&room[..n]),
        }
    }
}
pub fn about(folder: &Folder, below: &str) -> Result<Value, String> {
    let at = place(folder, below)?;
    let size = at.metadata().ok().filter(|m| m.is_file()).ok_or("file-gone")?.len();
    Ok(json!({ "size": size, "sha256": hash(&at)? }))
}
pub fn read(folder: &Folder, below: &str, from: u64) -> Result<Vec<u8>, String> {
    let mut file = File::open(place(folder, below)?).map_err(|_| "file-gone")?;
    file.seek(SeekFrom::Start(from)).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    file.take(PART).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

fn beside(at: &Path) -> PathBuf {
    let mut name = at.file_name().unwrap_or_default().to_os_string();
    name.push(".gamehub-part");
    at.with_file_name(name)
}
fn may_write(folder: &Folder, below: &str) -> Result<PathBuf, String> {
    if !folder.write {
        return Err("read-only".into());
    }
    let at = place(folder, below)?;
    if at.exists() {
        // never silently over another one
        return Err("file-there".into());
    }
    Ok(at)
}
/// Where it goes on: how much of it is here.
pub fn begin(folder: &Folder, below: &str) -> Result<u64, String> {
    let at = may_write(folder, below)?;
    Ok(beside(&at).metadata().map_or(0, |m| m.len()))
}
pub fn write(folder: &Folder, below: &str, from: u64, bytes: &[u8]) -> Result<u64, String> {
    let part = beside(&may_write(folder, below)?);
    if let Some(up) = part.parent() {
        std::fs::create_dir_all(up).map_err(|e| e.to_string())?;
    }
    let mut file = File::options().create(true).append(true).open(part).map_err(|e| e.to_string())?;
    let here = file.metadata().map_err(|e| e.to_string())?.len();
    if from != here {
        // the device asks where it goes on, and sends from there
        return Ok(here);
    }
    file.write_all(bytes).map_err(|e| if e.kind() == std::io::ErrorKind::StorageFull { "disk-full".to_string() } else { e.to_string() })?;
    file.sync_data().map_err(|e| e.to_string())?;
    Ok(here + bytes.len() as u64)
}
/// It gets its name only when it is the same as at the other end.
pub fn finish(folder: &Folder, below: &str, sha: &str) -> Result<(), String> {
    let at = may_write(folder, below)?;
    let part = beside(&at);
    if hash(&part)? != sha.to_lowercase() {
        let _ = std::fs::remove_file(&part);
        return Err("damaged".into());
    }
    std::fs::rename(part, at).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_leads_out_of_the_folder() {
        let root = tempfile::tempdir().unwrap();
        let own = root.path().join("own");
        std::fs::create_dir(&own).unwrap();
        std::fs::write(root.path().join("secret"), "x").unwrap();
        let folder = Folder { id: "a".into(), path: own.clone(), write: true };
        for bad in ["../secret", "a/../../secret", "/etc/passwd", "C:/x", "C:x", "a:b", "..\\secret", "nul", "com1.txt", "a. ", "x\u{0}"] {
            assert!(place(&folder, bad).is_err(), "{bad}");
        }
        assert!(place(&folder, "Lưu/đĩa 1.sav").is_ok());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.path(), own.join("out")).unwrap();
            assert!(place(&folder, "out/secret").is_err());
            assert!(begin(&folder, "out/new").is_err());
        }
    }
    #[test]
    fn a_file_comes_whole_or_not_at_all() {
        let root = tempfile::tempdir().unwrap();
        let folder = Folder { id: "a".into(), path: root.path().into(), write: true };
        assert_eq!(write(&folder, "x/a.bin", 0, b"abc"), Ok(3));
        // the line broke, and it begins again in the wrong place
        assert_eq!(write(&folder, "x/a.bin", 0, b"abc"), Ok(3));
        assert_eq!(begin(&folder, "x/a.bin"), Ok(3));
        assert_eq!(write(&folder, "x/a.bin", 3, b"def"), Ok(6));
        assert!(!root.path().join("x/a.bin").exists());
        let right = hex(ring::digest::digest(&SHA256, b"abcdef").as_ref());
        assert_eq!(finish(&folder, "x/a.bin", &right), Ok(()));
        assert_eq!(begin(&folder, "x/a.bin"), Err("file-there".into()));
        write(&folder, "b.bin", 0, b"xyz").unwrap();
        assert_eq!(finish(&folder, "b.bin", &right), Err("damaged".into()));
        assert!(!root.path().join("b.bin").exists());
        assert_eq!(begin(&Folder { write: false, ..folder }, "c"), Err("read-only".into()));
    }
}
