//! Where the versions are kept: a folder in Google Drive, through rclone.
//!
//! Ludusavi works the same way. rclone's own shared Google client is being
//! retired, so the user's own client is asked for (its JSON file from Google's
//! console); the app only gets access to the files it made itself
//! (`drive.file`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::model::Result;

pub const REMOTE: &str = "gamehub";
const FOLDER: &str = "GameHub";

pub trait Store {
    /// Adds the files below `from` that `to` lacks.
    fn pull(&self, from: &str, to: &Path) -> Result<()>;
    /// Fetches `names` below `from` into `to`, with the same names.
    fn fetch(&self, from: &str, names: &[String], to: &Path) -> Result<()>;
    /// Uploads everything in the folder `from` below `to`; what is there
    /// already stays.
    fn push(&self, from: &Path, to: &str) -> Result<()>;
    /// As `push`, for a few files that are new: the folder isn't read.
    fn push_new(&self, from: &Path, to: &str) -> Result<()> {
        self.push(from, to)
    }
    /// As `pull`, for files that change: a different one is replaced. The
    /// folder `except` below `from` is left out.
    fn pull_changed(&self, from: &str, to: &Path, except: &str) -> Result<()>;
    /// As `push`, for files that change.
    fn push_changed(&self, from: &Path, to: &str) -> Result<()>;
    /// Uploads only `names` below `from`, telling the bytes sent so far.
    fn push_files(
        &self,
        from: &Path,
        names: &[String],
        to: &str,
        on: &mut dyn FnMut(u64),
    ) -> Result<()>;
    /// As `fetch`, telling the bytes so far.
    fn fetch_files(
        &self,
        from: &str,
        names: &[String],
        to: &Path,
        on: &mut dyn FnMut(u64),
    ) -> Result<()>;
    /// Deletes a file or a folder for good. What isn't there is fine.
    fn remove(&self, path: &str) -> Result<()>;
    /// Puts `names` below `from` in Drive's bin, which empties itself after a
    /// month. What isn't there is fine.
    fn bin(&self, from: &str, names: &[String]) -> Result<()>;
    /// Bytes left; `None`: nobody knows.
    fn free(&self) -> Result<Option<u64>>;
    /// The same of a folder on this device.
    fn free_here(&self, folder: &Path) -> Result<Option<u64>>;
}

/// A plain folder (a synced folder, or a test).
pub struct Folder(pub PathBuf);

fn copy_new(from: &Path, to: &Path) -> std::io::Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_new(&entry.path(), &target)?;
        } else if !target.exists() && entry.path().extension().is_none_or(|e| e != "part") {
            let mut part = target.clone().into_os_string();
            part.push(".part");
            std::fs::copy(entry.path(), &part)?;
            std::fs::rename(&part, &target)?;
        }
    }
    Ok(())
}

fn copy_changed(from: &Path, to: &Path, except: &str) -> std::io::Result<()> {
    if !from.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_name().to_string_lossy() == except {
            continue;
        }
        if entry.file_type()?.is_dir() {
            copy_changed(&entry.path(), &target, "")?;
        } else if std::fs::read(entry.path())? != std::fs::read(&target).unwrap_or_default() {
            std::fs::copy(entry.path(), &target)?;
        }
    }
    Ok(())
}

impl Store for Folder {
    fn pull(&self, from: &str, to: &Path) -> Result<()> {
        if !self.0.is_dir() {
            return Err(format!("offline: {} is not there", self.0.display()));
        }
        copy_new(&self.0.join(from), to).map_err(|e| e.to_string())
    }

    fn fetch(&self, from: &str, names: &[String], to: &Path) -> Result<()> {
        for name in names {
            let target = to.join(name);
            if let Some(folder) = target.parent() {
                std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
            }
            std::fs::copy(self.0.join(from).join(name), &target)
                .map_err(|e| format!("{name}: {e}"))?;
        }
        Ok(())
    }

    fn push(&self, from: &Path, to: &str) -> Result<()> {
        copy_new(from, &self.0.join(to)).map_err(|e| e.to_string())
    }

    fn pull_changed(&self, from: &str, to: &Path, except: &str) -> Result<()> {
        copy_changed(&self.0.join(from), to, except).map_err(|e| e.to_string())
    }

    fn push_changed(&self, from: &Path, to: &str) -> Result<()> {
        copy_changed(from, &self.0.join(to), "").map_err(|e| e.to_string())
    }

    fn push_files(
        &self,
        from: &Path,
        names: &[String],
        to: &str,
        on: &mut dyn FnMut(u64),
    ) -> Result<()> {
        copy_named(from, names, &self.0.join(to), on)
    }

    fn fetch_files(
        &self,
        from: &str,
        names: &[String],
        to: &Path,
        on: &mut dyn FnMut(u64),
    ) -> Result<()> {
        copy_named(&self.0.join(from), names, to, on)
    }

    fn remove(&self, path: &str) -> Result<()> {
        let path = self.0.join(path);
        let done = if path.is_dir() {
            std::fs::remove_dir_all(&path)
        } else {
            std::fs::remove_file(&path)
        };
        match done {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    fn bin(&self, from: &str, names: &[String]) -> Result<()> {
        names
            .iter()
            .try_for_each(|name| self.remove(&format!("{from}/{name}")))
    }

    fn free(&self) -> Result<Option<u64>> {
        Ok(None)
    }

    fn free_here(&self, _folder: &Path) -> Result<Option<u64>> {
        Ok(None)
    }
}

fn copy_named(from: &Path, names: &[String], to: &Path, on: &mut dyn FnMut(u64)) -> Result<()> {
    let mut done = 0;
    for name in names {
        let target = to.join(name);
        if let Some(folder) = target.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        done += std::fs::copy(from.join(name), &target).map_err(|e| format!("{name}: {e}"))?;
        on(done);
    }
    Ok(())
}

pub struct Rclone {
    pub program: PathBuf,
    pub config: PathBuf,
    /// `gamehub:GameHub`, or a folder.
    pub root: String,
    /// Gives up fast when the network is down: a game waits for it.
    pub quick: bool,
}

/// rclone beside this program (both packages carry it), else on the PATH.
pub fn rclone_program() -> PathBuf {
    let name = if cfg!(windows) {
        "rclone.exe"
    } else {
        "rclone"
    };
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.join(name)))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(name))
}

/// Windows opens a console for a program started from an app without one.
pub(crate) fn without_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

impl Rclone {
    pub fn drive(config: PathBuf) -> Rclone {
        Rclone {
            program: rclone_program(),
            config,
            root: format!("{REMOTE}:{FOLDER}"),
            quick: false,
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);
        command.arg("--config").arg(&self.config);
        // saves are many small files: rclone's defaults send a few a second,
        // made for a Google client that everyone shared
        for (name, value) in [
            ("RCLONE_TRANSFERS", "6"),
            ("RCLONE_CHECKERS", "8"),
            ("RCLONE_FAST_LIST", "true"),
            ("RCLONE_DRIVE_PACER_MIN_SLEEP", "100ms"),
            ("RCLONE_DRIVE_PACER_BURST", "20"),
        ] {
            command.env(name, value);
        }
        without_window(&mut command);
        command.stdin(Stdio::null());
        command
    }

    fn run(&self, args: &[&str]) -> Result<Vec<u8>> {
        let patience = if self.quick {
            [
                "--retries",
                "1",
                "--low-level-retries",
                "2",
                "--contimeout",
                "5s",
                "--timeout",
                "15s",
            ]
        } else {
            [
                "--retries",
                "3",
                "--low-level-retries",
                "10",
                "--contimeout",
                "15s",
                "--timeout",
                "60s",
            ]
        };
        let output = self
            .command()
            .args(patience)
            .args(args)
            .output()
            .map_err(|e| format!("rclone: {e}"))?;
        if output.status.success() {
            return Ok(output.stdout);
        }
        let error = String::from_utf8_lossy(&output.stderr);
        let last = error
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("failed");
        let diagnostic = error.to_ascii_lowercase();
        for (code, words) in [
            (
                "auth",
                &[
                    "invalid_grant",
                    "invalid_client",
                    "invalid credentials",
                    "token has been expired",
                    "token expired",
                    "unauthorized_client",
                    "error 401",
                ][..],
            ),
            (
                "quota",
                &[
                    "storagequotaexceeded",
                    "storage quota",
                    "insufficient storage",
                ][..],
            ),
            (
                "rate",
                &["ratelimitexceeded", "error 429", "too many requests"][..],
            ),
            (
                "permission",
                &[
                    "insufficientpermissions",
                    "insufficient permission",
                    "error 403",
                ][..],
            ),
            (
                "network",
                &[
                    "no such host",
                    "connection refused",
                    "network is unreachable",
                    "i/o timeout",
                    "context deadline exceeded",
                ][..],
            ),
        ] {
            if words.iter().any(|word| diagnostic.contains(word)) {
                return Err(format!("rclone: drive-{code}"));
            }
        }
        Err(match output.status.code() {
            // rclone's own code for "directory not found"
            Some(3) => format!("not-found: {last}"),
            _ => format!("rclone: {last}"),
        })
    }

    /// Copies `names`, some of them big, reading how far it is.
    fn run_moving(
        &self,
        from: &str,
        names: &[String],
        to: &str,
        on: &mut dyn FnMut(u64),
    ) -> Result<()> {
        use std::io::{BufRead, BufReader};
        if names.is_empty() {
            return Ok(());
        }
        let list = std::env::temp_dir().join(format!("gamehub-{}.txt", uuid::Uuid::new_v4()));
        std::fs::write(&list, names.join("\n")).map_err(|e| e.to_string())?;
        let mut command = self.command();
        // eight big files at once are enough, and less memory
        command
            .env("RCLONE_TRANSFERS", "8")
            .env("RCLONE_DRIVE_CHUNK_SIZE", "32M")
            .args(["copy", "--files-from-raw"])
            .arg(&list)
            .args([from, to])
            .args(["--retries", "5", "--low-level-retries", "20"])
            .args(["--contimeout", "15s", "--timeout", "120s"])
            .args(["--use-json-log", "--stats", "1s"])
            .args(["--stats-log-level", "NOTICE"])
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|e| format!("rclone: {e}"))?;
        let mut last = String::from("failed");
        if let Some(errors) = child.stderr.take() {
            for line in BufReader::new(errors)
                .lines()
                .map_while(std::result::Result::ok)
            {
                let Ok(line) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                if let Some(bytes) = line.pointer("/stats/bytes").and_then(Value::as_u64) {
                    on(bytes);
                } else if line.get("level").and_then(Value::as_str) == Some("error")
                    && let Some(text) = line.get("msg").and_then(Value::as_str)
                {
                    last = text.trim().to_string();
                }
            }
        }
        let done = child.wait();
        let _ = std::fs::remove_file(&list);
        match done {
            Ok(status) if status.success() => Ok(()),
            _ => Err(format!("rclone: {last}")),
        }
    }

    fn about(&self, what: &str) -> Option<u64> {
        let answer = self.run(&["about", "--json", what]).ok()?;
        serde_json::from_slice::<Value>(&answer)
            .ok()?
            .get("free")?
            .as_u64()
    }

    /// Forgets the sign-in on this device. What is in Drive stays.
    pub fn disconnect(&self) -> Result<()> {
        match std::fs::remove_file(&self.config) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
            _ => Ok(()),
        }
    }

    pub fn is_connected(&self) -> bool {
        std::fs::read_to_string(&self.config).is_ok_and(|text| {
            let mut local = false;
            text.lines().any(|line| {
                let line = line.trim().trim_start_matches('\u{feff}');
                if line.starts_with('[') {
                    local = line == format!("[{REMOTE}]");
                    return false;
                }
                local
                    && line.split_once('=').is_some_and(|(k, v)| {
                        k.trim() == "token" && !v.trim().is_empty() && v.trim() != "{}"
                    })
            })
        })
    }

    /// Signs in to Google. rclone listens on this computer and hands the
    /// sign-in page's address to `open`; it returns when the user is done.
    pub fn connect(&self, client: &Client, open: impl FnOnce(&str)) -> Result<()> {
        use std::io::{BufRead, BufReader};
        let mut child = self
            .command()
            .args([
                "authorize",
                "drive",
                &client.id,
                &client.secret,
                "--auth-no-open-browser",
            ])
            .args(["--drive-scope", "drive.file"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("rclone: {e}"))?;
        let mut open = Some(open);
        let errors = child.stderr.take().ok_or("rclone: no output")?;
        for line in BufReader::new(errors)
            .lines()
            .map_while(std::result::Result::ok)
        {
            // an earlier line names the redirect address, without "auth?state="
            let page = line
                .split_whitespace()
                .find(|w| w.starts_with("http://127.0.0.1:") && w.contains("/auth?state="));
            if let Some(page) = page
                && let Some(open) = open.take()
            {
                open(page);
            }
        }
        let output = child.wait_with_output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&output.stdout);
        let token = text
            .lines()
            .map(str::trim)
            .find(|l| l.starts_with('{') && l.contains("access_token"))
            .ok_or("Google sign-in was not finished")?;
        self.write_config(client, token)
    }

    fn write_config(&self, client: &Client, token: &str) -> Result<()> {
        use std::io::Write;
        if [&client.id, &client.secret, &token.to_string()]
            .iter()
            .any(|v| v.contains(['\n', '\r']))
        {
            return Err("invalid client file".into());
        }
        if let Some(folder) = self.config.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        let mut file = tempfile::NamedTempFile::new_in(
            self.config.parent().ok_or("missing config directory")?,
        )
        .map_err(|e| e.to_string())?;
        write!(
            file,
            "[{REMOTE}]\ntype = drive\nscope = drive.file\nclient_id = {}\nclient_secret = {}\ntoken = {token}\n",
            client.id, client.secret
        )
        .map_err(|e| e.to_string())?;
        file.as_file().sync_all().map_err(|e| e.to_string())?;
        file.persist(&self.config)
            .map_err(|e| e.error.to_string())?;
        Ok(())
    }
}

impl Store for Rclone {
    fn pull(&self, from: &str, to: &Path) -> Result<()> {
        let source = format!("{}/{from}", self.root);
        match self.run(&["copy", "--ignore-existing", &source, &to.to_string_lossy()]) {
            // nothing was ever uploaded
            Err(error) if error.starts_with("not-found") => Ok(()),
            other => other.map(|_| ()),
        }
    }

    fn fetch(&self, from: &str, names: &[String], to: &Path) -> Result<()> {
        if names.is_empty() {
            return Ok(());
        }
        std::fs::create_dir_all(to).map_err(|e| e.to_string())?;
        let list = to.join("wanted.txt");
        std::fs::write(&list, names.join("\n")).map_err(|e| e.to_string())?;
        let source = format!("{}/{from}", self.root);
        let done = self.run(&[
            "copy",
            "--files-from-raw",
            &list.to_string_lossy(),
            &source,
            &to.to_string_lossy(),
        ]);
        let _ = std::fs::remove_file(&list);
        done.map(|_| ())
    }

    fn push(&self, from: &Path, to: &str) -> Result<()> {
        let target = format!("{}/{to}", self.root);
        self.run(&["copy", "--checksum", &from.to_string_lossy(), &target])
            .map(|_| ())
    }

    fn push_new(&self, from: &Path, to: &str) -> Result<()> {
        let target = format!("{}/{to}", self.root);
        self.run(&[
            "copy",
            "--no-traverse",
            "--ignore-existing",
            &from.to_string_lossy(),
            &target,
        ])?;
        if std::fs::read_dir(from)
            .map_err(|e| e.to_string())?
            .next()
            .is_some()
        {
            // A successful copy may have skipped a pre-existing damaged file.
            self.run(&[
                "check",
                "--one-way",
                "--no-traverse",
                &from.to_string_lossy(),
                &target,
            ])?;
        }
        Ok(())
    }

    fn pull_changed(&self, from: &str, to: &Path, except: &str) -> Result<()> {
        let source = format!("{}/{from}", self.root);
        let skip = format!("/{except}/**");
        match self.run(&[
            "copy",
            "--checksum",
            "--exclude",
            &skip,
            &source,
            &to.to_string_lossy(),
        ]) {
            Err(error) if error.starts_with("not-found") => Ok(()),
            other => other.map(|_| ()),
        }
    }

    fn push_changed(&self, from: &Path, to: &str) -> Result<()> {
        // compares contents: a file that changed is replaced
        self.push(from, to)
    }

    fn push_files(
        &self,
        from: &Path,
        names: &[String],
        to: &str,
        on: &mut dyn FnMut(u64),
    ) -> Result<()> {
        let target = format!("{}/{to}", self.root);
        self.run_moving(&from.to_string_lossy(), names, &target, on)
    }

    fn fetch_files(
        &self,
        from: &str,
        names: &[String],
        to: &Path,
        on: &mut dyn FnMut(u64),
    ) -> Result<()> {
        let source = format!("{}/{from}", self.root);
        self.run_moving(&source, names, &to.to_string_lossy(), on)
    }

    fn remove(&self, path: &str) -> Result<()> {
        let target = format!("{}/{path}", self.root);
        // Drive's bin would count against the user's space for a month
        let kind = if Path::new(path).extension().is_some_and(|e| e == "json") {
            "deletefile"
        } else {
            "purge"
        };
        match self.run(&[kind, "--drive-use-trash=false", &target]) {
            Err(error)
                if ["not-found", "not found", "no such file", "cannot find"]
                    .iter()
                    .any(|gone| error.contains(gone)) =>
            {
                Ok(())
            }
            other => other.map(|_| ()),
        }
    }

    fn bin(&self, from: &str, names: &[String]) -> Result<()> {
        if names.is_empty() {
            return Ok(());
        }
        let list = std::env::temp_dir().join(format!("gamehub-{}.txt", uuid::Uuid::new_v4()));
        std::fs::write(&list, names.join("\n")).map_err(|e| e.to_string())?;
        let target = format!("{}/{from}", self.root);
        let done = self.run(&[
            "delete",
            "--files-from-raw",
            &list.to_string_lossy(),
            &target,
        ]);
        let _ = std::fs::remove_file(&list);
        match done {
            Err(error) if error.starts_with("not-found") => Ok(()),
            other => other.map(|_| ()),
        }
    }

    fn free(&self) -> Result<Option<u64>> {
        // a plan without a limit has no number
        Ok(self.about(&self.root))
    }

    fn free_here(&self, folder: &Path) -> Result<Option<u64>> {
        Ok(self.about(&folder.to_string_lossy()))
    }
}

/// The user's own Google client.
pub struct Client {
    pub id: String,
    pub secret: String,
}

impl Client {
    /// Google's `client_secret_….json`, as downloaded.
    pub fn read(path: &Path) -> Result<Client> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let json: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        let part = json
            .get("installed")
            .ok_or("this client is not of the type \"Desktop app\"")?;
        let field = |name: &str| {
            part.get(name)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .ok_or(format!("the client file has no {name}"))
        };
        Ok(Client {
            id: field("client_id")?,
            secret: field("client_secret")?,
        })
    }

    /// The newest client file in the Downloads folder.
    pub fn find(downloads: &Path) -> Option<PathBuf> {
        let mut found: Vec<_> = std::fs::read_dir(downloads)
            .ok()?
            .flatten()
            .filter(|e| {
                let name = e.file_name().to_string_lossy().to_lowercase();
                name.starts_with("client_secret") && name.ends_with(".json")
            })
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        found.sort();
        found
            .iter()
            .rev()
            .find(|(_, path)| Self::read(path).is_ok())
            .map(|(_, path)| path.clone())
            .or_else(|| found.pop().map(|(_, path)| path))
    }
}

#[cfg(test)]
mod drive_tests {
    use super::*;
    #[test]
    fn config_and_reconnect() {
        let dir = tempfile::tempdir().unwrap();
        let drive = Rclone::drive(dir.path().join("rclone.conf"));
        std::fs::write(
            &drive.config,
            "[other]\ntoken = test\n[gamehub]\n# token = test\n",
        )
        .unwrap();
        assert!(!drive.is_connected());
        let mut client = Client {
            id: "desktop".into(),
            secret: "example".into(),
        };
        drive.write_config(&client, "test").unwrap();
        assert!(drive.is_connected());
        client.secret.push('\n');
        assert!(drive.write_config(&client, "other").is_err());
        assert!(drive.is_connected());
    }
    #[test]
    fn verifies_existing_upload() {
        let Some(program) = std::env::var_os("GAMEHUB_RCLONE") else {
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let drive = Rclone {
            program: program.into(),
            root: dir.path().join("remote").display().to_string(),
            quick: true,
            config: dir.path().join("rclone.conf"),
        };
        let from = dir.path().join("local");
        std::fs::create_dir_all(from.join("a")).unwrap();
        std::fs::write(from.join("a/1.json"), "first").unwrap();
        drive.push_new(&from, "versions").unwrap();
        drive.push_new(&from, "versions").unwrap();
        std::fs::write(dir.path().join("remote/versions/a/1.json"), "other").unwrap();
        assert!(drive.push_new(&from, "versions").is_err());
    }
}
