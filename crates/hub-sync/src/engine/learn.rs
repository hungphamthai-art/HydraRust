//! Use the game writer's own slot layout. A preview never uploads a local
//! bootstrap profile, and neither client can supply arbitrary target paths.
use super::{Engine, key, now_ms};
use crate::finder::{self, Step};
use crate::model::{Result, SavedFile, is_safe_id, is_safe_relative};
use crate::place::{self, NewFile};
use crate::trace::{self, What};
use hub_discovery::classify::{Tags, classify, is_settings, looks_like_save};
use hub_discovery::fingerprint::hash_file;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize)]
pub struct Preview {
    pub root: PathBuf,
    pub changes: Vec<String>,
    pub count: usize,
    pub token: String,
    pub device: String,
}
type Files = BTreeMap<String, String>;
const LIMIT: u64 = 512 * 1024 * 1024;
fn payload(name: &str) -> bool {
    !is_settings(name)
        && classify(name, Tags::default()).is_progress()
        && !name.to_lowercase().ends_with("remotecache.vdf")
}
fn read(root: &Path, since: u64) -> Result<Files> {
    let mut files = Files::new();
    let mut size = 0;
    let mut written = false;
    if !root.is_absolute() || root.components().count() < 4 || !root.is_dir() || root.is_symlink() {
        return Err("Thư mục không phù hợp.".into());
    }
    for (i, item) in walkdir::WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .enumerate()
    {
        let entry = item.map_err(|e| e.to_string())?;
        if i > 4096 || entry.path_is_symlink() {
            return Err("Quá nhiều file hoặc có liên kết.".into());
        }
        if entry.file_type().is_dir() {
            continue;
        }
        let name = entry
            .path()
            .strip_prefix(root)
            .ok()
            .and_then(Path::to_str)
            .ok_or("Sai đường dẫn")?
            .replace('\\', "/");
        if !payload(&name) {
            continue;
        }
        if !entry.file_type().is_file() || !is_safe_relative(&name) || crate::inside::may(&name) {
            return Err("File đặc biệt hoặc chứa ID. Cần kiểm tra riêng.".into());
        }
        let m = entry.metadata().map_err(|e| e.to_string())?;
        size += m.len();
        if size > LIMIT || files.len() >= 512 {
            return Err("Bộ save quá lớn để học.".into());
        }
        if m.modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .is_some_and(|d| d.as_millis() >= since as u128)
        {
            written = true;
        }
        files.insert(name, hash_file(entry.path()).map_err(|e| e.to_string())?);
    }
    if !written
        || !files
            .keys()
            .any(|n| looks_like_save(n) || n.to_lowercase().contains("slot"))
    {
        return Err("Chưa thấy lần ghi tiến độ mới. Hãy lưu ở slot trống rồi thoát game.".into());
    }
    Ok(files)
}
fn account(s: &str) -> bool {
    (4..=20).contains(&s.len()) && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit())
}
fn layout(files: &Files) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let mut ids = BTreeSet::new();
    for name in files.keys() {
        let mut parts: Vec<_> = name.split('/').collect();
        let file = parts.pop().ok_or("Thiếu tên file")?;
        for p in &parts {
            if account(p) {
                ids.insert(*p);
            }
        }
        let mut skip = 0;
        for p in &parts {
            if !account(p)
                && !["saves", "save", "savedata", "savegames"]
                    .contains(&p.to_ascii_lowercase().as_str())
            {
                break;
            }
            skip += 1;
        }
        let mut key = parts[skip..].to_vec();
        key.push(file);
        if ids.len() > 1
            || out
                .insert(key.join("/").to_lowercase(), name.clone())
                .is_some()
        {
            return Err("Nhiều ID hoặc tên slot trùng nhau.".into());
        }
    }
    Ok(out)
}
fn source(files: &[SavedFile]) -> Result<Files> {
    let mut from = Files::new();
    let mut places = BTreeSet::new();
    let mut bytes = 0u64;
    for f in files.iter().filter(|f| payload(&f.relative)) {
        places.insert(&f.place);
        bytes = bytes.saturating_add(f.size);
        if f.is_junk()
            || crate::inside::may(&f.relative)
            || f.size == 0
            || bytes > LIMIT
            || places.len() > 1
            || from.insert(f.relative.clone(), f.hash.clone()).is_some()
        {
            return Err(
                "Bản nguồn có nhiều profile, file gắn ID hoặc dữ liệu không phù hợp.".into(),
            );
        }
    }
    if from.is_empty() {
        return Err("Không có tiến độ để khôi phục.".into());
    }
    Ok(from)
}
fn align(from: &Files, to: &Files) -> Result<Files> {
    let a = layout(from)?;
    let b = layout(to)?;
    if a.is_empty() || a.keys().ne(b.keys()) {
        return Err(format!(
            "Cấu trúc slot khác nhau (nguồn {}, đích {}). Giữ nguyên cả hai.",
            a.len(),
            b.len()
        ));
    }
    Ok(a.into_iter()
        .map(|(k, n)| (b[&k].clone(), from[&n].clone()))
        .collect())
}
impl Engine<'_> {
    pub fn learn_save(
        &mut self,
        game: &str,
        system: &str,
        version: &str,
        since: u64,
        confirmed: Option<&str>,
    ) -> Result<Preview> {
        if !is_safe_id(game)
            || !is_safe_id(version)
            || !matches!(system, "windows" | "linux")
            || since == 0
            || self.runs(game)
        {
            return Err("Đóng game và chọn lại bản nguồn.".into());
        }
        let f = finder::finding(&self.folder);
        if f.game != game
            || f.running
            || f.step != Step::Found
            || f.at_ms < since
            || now_ms().saturating_sub(f.at_ms) > 1800000
        {
            return Err("Chưa có kết quả mới sau khi đóng game.".into());
        }
        let choices: Vec<_> = f.places.iter().filter(|p| p.payload && p.likely).collect();
        let [found] = choices.as_slice() else {
            return Err("Chưa nhận diện được duy nhất một nơi ghi save.".into());
        };
        if !found.sure {
            return Err("Chưa đủ bằng chứng game ghi vào thư mục này.".into());
        }
        let root = found.path.clone();
        if root.starts_with(&self.folder)
            || self
                .machine
                .environments
                .iter()
                .flat_map(|e| e.places.folders.values())
                .any(|p| p.starts_with(&root))
        {
            return Err("Từ chối thư mục dùng chung.".into());
        }
        let histories = self.histories();
        let h = histories.get(&key(game, system)).ok_or("Chưa có lịch sử")?;
        let v = h
            .versions
            .get(version)
            .filter(|_| h.kept(&self.pins).contains(version))
            .ok_or("Bản lưu không còn khả dụng")?;
        let old = read(&root, since)?;
        let next = align(&source(&v.files)?, &old)?;
        let changes: Vec<_> = next
            .keys()
            .filter(|k| old.get(*k) != next.get(*k))
            .cloned()
            .collect();
        let canonical = root.canonicalize().map_err(|e| e.to_string())?;
        let bytes = serde_json::to_vec(&(
            game, system, version, since, f.at_ms, &canonical, &old, &next,
        ))
        .map_err(|e| e.to_string())?;
        let token = format!("{:x}", Sha256::digest(bytes));
        let preview = Preview {
            root: root.clone(),
            changes,
            count: next.len(),
            token,
            device: v.device_name.clone(),
        };
        let Some(approved) = confirmed else {
            return Ok(preview);
        };
        if approved != preview.token || preview.changes.is_empty() {
            return Err("Dữ liệu đã đổi hoặc không cần chép. Hãy xem lại.".into());
        }
        let tmp = tempfile::tempdir_in(&self.folder).map_err(|e| e.to_string())?;
        self.fetch(v, tmp.path())?;
        let mut files = Vec::new();
        for name in &preview.changes {
            let target = root.join(name);
            let hash = next[name].clone();
            let source = tmp.path().join(&hash);
            if !trace::fits(&[(target.clone(), source.clone())]) {
                return Err(format!("Định dạng không khớp: {name}"));
            }
            files.push(NewFile {
                target,
                source,
                hash,
                modified_ms: now_ms(),
            });
        }
        std::thread::sleep(std::time::Duration::from_millis(1200));
        if root.canonicalize().ok().as_ref() != Some(&canonical)
            || read(&root, since)? != old
            || finder::finding(&self.folder).at_ms != f.at_ms
        {
            return Err("File hoặc vị trí vừa thay đổi. Đã dừng.".into());
        }
        self.processes = hub_discovery::process::list()?;
        if self.runs(game) {
            return Err("Game đã mở lại.".into());
        }
        let backup = format!("{}-learn", now_ms());
        place::replace(
            &files,
            &[],
            &self.folder.join("backups").join(game).join(&backup),
        )?;
        trace::note(
            &self.folder,
            trace::Entry {
                from: v.device_name.clone(),
                to: root.display().to_string(),
                backup: Some(backup),
                ..trace::entry(game, &v.title, What::Mapped)
            },
        );
        if read(&root, 0)? != next {
            return Err("Kiểm tra lại file. Bản dự phòng ở lịch sử save.".into());
        }
        Ok(preview)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn files(a: &[&str]) -> Files {
        a.iter().map(|n| (n.to_string(), n.to_string())).collect()
    }
    #[test]
    fn ids_and_depth() {
        let f = files(&["1638/savedata/A.sav", "1638/savedata/profile.dat"]);
        let t = files(&["678813054/a.sav", "678813054/profile.dat"]);
        assert_eq!(
            align(&f, &t).unwrap()["678813054/a.sav"],
            "1638/savedata/A.sav"
        );
    }
    #[test]
    fn ambiguous() {
        for a in [&["1638/a.sav", "678813054/b.sav"], &["a.sav", "A.sav"]] {
            assert!(layout(&files(a)).is_err())
        }
    }
    #[test]
    fn missing_slot() {
        assert!(align(&files(&["a.sav", "b.sav"]), &files(&["a.sav"])).is_err())
    }
    #[test]
    fn no_metadata() {
        assert!(!payload("remotecache.vdf"));
        assert!(!payload("graphics.ini"));
        assert!(payload("slot1.sav"))
    }
}
