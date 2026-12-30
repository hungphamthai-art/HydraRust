//! The torrent engine for a program without a window, as the app starts it.

use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use hydra_downloads::manager::TorrentBridge;
use serde_json::Value;

const DEFAULT_TORRENT_PORT: u16 = 5881;
/// The shortest timeout a request gets.
const MIN_REQUEST_TIMEOUT: Duration = Duration::from_millis(1000);

/// The engine, started on the first request.
#[derive(Default)]
pub struct Engine {
    torrent: Mutex<Option<Arc<hydra_torrent::Torrent>>>,
}

impl Engine {
    fn engine(&self) -> Result<Arc<hydra_torrent::Torrent>, String> {
        let mut slot = self.torrent.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(engine) = slot.as_ref() {
            return Ok(engine.clone());
        }
        let engine = Arc::new(hydra_torrent::Torrent::start(hydra_torrent::Options {
            port: DEFAULT_TORRENT_PORT,
            state_dir: hydra_db::paths::native_user_data().map(|dir| dir.join("torrents")),
            ..Default::default()
        })?);
        log::info!("[TorrentService] started, preferred port {DEFAULT_TORRENT_PORT}");
        *slot = Some(engine.clone());
        Ok(engine)
    }
}

impl TorrentBridge for Engine {
    fn request(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, String> {
        let engine = self.engine()?;
        let (sender, receiver) = mpsc::channel();
        let method = method.to_string();
        std::thread::Builder::new()
            .name("torrent-request".into())
            .spawn(move || {
                let _ = sender.send(engine.request(&method, params));
            })
            .map_err(|e| e.to_string())?;
        receiver
            .recv_timeout(timeout.max(MIN_REQUEST_TIMEOUT))
            .map_err(|error| match error {
                mpsc::RecvTimeoutError::Timeout => "torrent_timeout".to_string(),
                mpsc::RecvTimeoutError::Disconnected => "torrent_shutdown".to_string(),
            })?
    }

    fn shutdown(&self) {
        let engine = self
            .torrent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        // the last handle stops the session (pending requests hold clones)
        if let Some(engine) = engine.and_then(|e| Arc::try_unwrap(e).ok()) {
            engine.shutdown();
        }
    }
}
