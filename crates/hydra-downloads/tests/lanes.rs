//! Several downloads at once, from a server on this device: each keeps its
//! own progress, and what one does leaves the others alone.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hydra_core::repacks::Downloader;
use hydra_db::Db;
use hydra_downloads::layout;
use hydra_downloads::manager::{Event, Manager, StartPayload};
use serde_json::json;

/// `/name/bytes/speed`: so many bytes, so many of them a second.
fn server() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let (mut first, mut from, mut to) = (String::new(), 0usize, None);
                let _ = reader.read_line(&mut first);
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) < 3 {
                        break;
                    }
                    if let Some(range) = line.to_lowercase().strip_prefix("range: bytes=") {
                        let (a, b) = range.trim().split_once('-').unwrap();
                        from = a.parse().unwrap_or(0);
                        to = b.parse::<usize>().ok();
                    }
                }
                let Some(path) = first.split(' ').nth(1).map(str::to_string) else {
                    return;
                };
                let parts: Vec<&str> = path.split('/').collect();
                let size: usize = parts[2].parse().unwrap();
                let speed: usize = parts[3].parse().unwrap();
                let end = to.map_or(size, |t| (t + 1).min(size));
                let head = format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Type: application/octet-stream\r\nAccept-Ranges: bytes\r\nETag: \"{size}\"\r\nContent-Disposition: attachment; filename=\"{}.bin\"\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{size}\r\nConnection: close\r\n\r\n",
                    parts[1],
                    end - from,
                    end - 1,
                );
                let _ = stream.write_all(head.as_bytes());
                if first.starts_with("HEAD") {
                    return;
                }
                let letter = parts[1].as_bytes()[0];
                let mut left = end - from;
                while left > 0 {
                    let n = left.min((speed / 20).max(1));
                    if stream.write_all(&vec![letter; n]).is_err() {
                        return;
                    }
                    left -= n;
                    std::thread::sleep(Duration::from_millis(50));
                }
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
                let _ = stream.read(&mut [0; 16]);
            });
        }
    });
    format!("http://{address}")
}

type Live = Arc<Mutex<HashMap<usize, (String, f64)>>>;
type Names = Arc<Mutex<Vec<String>>>;

struct Desk {
    db: Arc<Db>,
    lanes: Vec<Arc<Manager>>,
    home: tempfile::TempDir,
    /// What each lane last said of its own.
    live: Live,
    wrong: Names,
    done: Names,
    url: String,
}

impl Desk {
    fn new(lanes: usize) -> Desk {
        let home = tempfile::tempdir().unwrap();
        let db = Arc::new(Db::open(home.path().join("db")).unwrap());
        Desk::over(home, db, lanes, server())
    }

    fn over(home: tempfile::TempDir, db: Arc<Db>, lanes: usize, url: String) -> Desk {
        let _ = rustls::crypto::ring::default_provider().install_default();
        let (live, wrong, done) = (Live::default(), Names::default(), Names::default());
        let lanes: Vec<Arc<Manager>> = (0..lanes)
            .map(|n| {
                let (live, wrong, done) = (live.clone(), wrong.clone(), done.clone());
                Manager::new(
                    db.clone(),
                    None,
                    home.path(),
                    Box::new(move |event| match event {
                        Event::Progress(Some(p)) => {
                            if layout::id(&p.download) != p.game_id {
                                wrong.lock().unwrap().push(p.game_id.clone());
                            }
                            live.lock().unwrap().insert(n, (p.game_id, p.progress));
                        }
                        Event::Progress(None) => {
                            live.lock().unwrap().remove(&n);
                        }
                        Event::Completed { game_id, .. } => done.lock().unwrap().push(game_id),
                        _ => {}
                    }),
                )
            })
            .collect();
        Manager::join(&lanes);
        for lane in &lanes {
            lane.spawn_watch_loop();
        }
        Desk {
            db,
            lanes,
            home,
            live,
            wrong,
            done,
            url,
        }
    }

    fn start(&self, name: &str, size: usize, speed: usize) {
        let folder = self.home.path().join("games");
        std::fs::create_dir_all(&folder).unwrap();
        let payload = StartPayload {
            object_id: name.into(),
            title: format!("Game {name}"),
            shop: "steam".into(),
            download_path: folder.to_string_lossy().into(),
            downloader: Downloader::Mediafire,
            uri: format!("{}/{name}/{size}/{speed}", self.url),
            parts: None,
            automatically_extract: false,
            automatically_delete_archive_files: false,
            file_size: None,
            file_indices: None,
            selected_files_size: None,
        };
        match self.lanes.iter().find(|l| l.is_free()) {
            Some(lane) => lane.start_game_download(payload).unwrap(),
            None => self.lanes[0].add_game_to_queue(payload).unwrap(),
        }
    }

    fn status(&self, name: &str) -> String {
        let one = layout::get(&self.db, &format!("steam:{name}")).unwrap();
        if layout::is_queued(&one) {
            "queued".into()
        } else {
            layout::status(&one).into()
        }
    }

    fn owner(&self, name: &str) -> Option<&Arc<Manager>> {
        self.lanes.iter().find(|l| l.has(&format!("steam:{name}")))
    }

    fn until(&self, what: &str, seconds: u64, is: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(seconds);
        while !is() {
            let now: Vec<_> = layout::all(&self.db)
                .iter()
                .map(|d| (layout::id(d), layout::status(d).to_string()))
                .collect();
            assert!(Instant::now() < end, "{what}: {now:?}");
            std::thread::sleep(Duration::from_millis(60));
        }
    }

    fn running(&self, more_than: f64) -> usize {
        let live = self.live.lock().unwrap();
        live.values().filter(|(_, p)| *p > more_than).count()
    }

    fn all_done(&self, names: &[&str]) -> bool {
        names.iter().all(|n| self.status(n) == "complete")
    }

    fn whole(&self, name: &str, size: usize) {
        let path = self.home.path().join("games").join(format!("{name}.bin"));
        let path = if path.is_file() {
            path
        } else {
            let one = layout::get(&self.db, &format!("steam:{name}")).unwrap();
            self.home
                .path()
                .join("games")
                .join(one["folderName"].as_str().unwrap())
        };
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(bytes.len(), size, "{name}");
        assert!(
            bytes.iter().all(|b| *b == name.as_bytes()[0]),
            "{name} has another's bytes"
        );
    }
}

/// T02, T03: three at once, the first begun ends last, and two end together.
#[test]
fn three_run_at_once_and_end_in_another_order() {
    let desk = Desk::new(3);
    desk.start("a", 30_000_000, 400_000);
    desk.start("b", 6_000_000, 400_000);
    desk.start("c", 6_000_000, 400_000);
    desk.start("d", 300_000, 400_000);
    assert_eq!(desk.status("d"), "queued");
    desk.until("all three run", 10, || desk.running(-1.0) == 3);
    desk.until("all are done", 120, || desk.all_done(&["a", "b", "c", "d"]));
    let done = desk.done.lock().unwrap().clone();
    assert_eq!(done.len(), 4, "each is told once: {done:?}");
    assert_eq!(done.last().unwrap(), "steam:a");
    desk.whole("a", 30_000_000);
    desk.whole("b", 6_000_000);
    desk.whole("c", 6_000_000);
    desk.whole("d", 300_000);
    assert!(desk.wrong.lock().unwrap().is_empty());
}

/// T04: one is held, one goes, one goes on, and the order changes under them.
#[test]
fn what_is_done_to_one_leaves_the_others() {
    let desk = Desk::new(2);
    desk.start("a", 90_000_000, 300_000);
    desk.start("b", 30_000_000, 300_000);
    desk.start("c", 600_000, 300_000);
    desk.start("d", 600_000, 300_000);
    desk.until("two run", 12, || desk.running(0.0) == 2);
    assert!(desk.lanes[0].move_in_queue("steam", "d", true));
    let b = desk.owner("b").unwrap();
    assert!(b.pause_by_id_confirmed("steam", "b", true));
    assert_eq!(desk.status("b"), "paused");
    assert!(desk.status("d") != "queued", "the next takes its place");
    assert!(desk.owner("a").is_some(), "the other goes on");
    desk.owner("a").unwrap().cancel_by_id("steam", "a");
    desk.until("those two end", 40, || desk.all_done(&["c", "d"]));
    assert_eq!(desk.status("b"), "paused", "held until the user says so");
    desk.until("one is free", 5, || desk.lanes.iter().any(|l| l.is_free()));
    let free = desk.lanes.iter().find(|l| l.is_free()).unwrap();
    assert!(free.resume("steam", "b", "interruptActive", None));
    desk.until("b ends", 120, || desk.all_done(&["b"]));
    desk.whole("b", 30_000_000);
}

/// What came down and is unpacked was written down as "paused" when another
/// one was resumed: it never became a game.
#[test]
fn one_that_is_unpacked_is_not_paused_by_another() {
    for lanes in [1, 2] {
        let desk = Desk::new(lanes);
        desk.start("b", 30_000_000, 300_000);
        desk.until("it runs", 10, || desk.running(0.0) == 1);
        desk.owner("b")
            .unwrap()
            .pause_by_id_confirmed("steam", "b", true);
        let a = json!({
            "shop": "steam", "objectId": "a", "status": "complete", "progress": 1,
            "extracting": true, "timestamp": 5, "downloader": 5,
        });
        layout::put(&desk.db, a.as_object().unwrap());
        assert!(desk.lanes[0].resume("steam", "b", "interruptActive", None));
        let a = layout::get(&desk.db, "steam:a").unwrap();
        assert_eq!(
            (layout::status(&a), a["extracting"].as_bool()),
            ("complete", Some(true))
        );
        assert!(!desk.lanes[0].pause_by_id_confirmed("steam", "a", true));
        let a = layout::get(&desk.db, "steam:a").unwrap();
        assert_eq!(layout::status(&a), "complete");
    }
}

/// T06: the program went away in the middle; the same two go on, once each.
#[test]
fn both_go_on_after_a_restart() {
    let desk = Desk::new(2);
    desk.start("a", 24_000_000, 300_000);
    desk.start("b", 24_000_000, 300_000);
    desk.start("c", 300_000, 300_000);
    desk.until("they run", 20, || desk.running(0.1) == 2);
    for lane in &desk.lanes {
        lane.set_open(false);
        lane.pause_active_for_quit();
    }
    let Desk { db, home, url, .. } = desk;
    let desk = Desk::over(home, db, 2, url);
    desk.lanes[0].bootstrap();
    desk.lanes[1].take_next();
    let on = ["a", "b", "c"].map(|n| desk.owner(n).is_some());
    assert_eq!(on, [true, true, false], "the two that ran, not the third");
    desk.until("all end", 90, || desk.all_done(&["a", "b", "c"]));
    desk.whole("a", 24_000_000);
    desk.whole("b", 24_000_000);
}

/// Asked for while all are busy: the one it takes the place of waits again.
#[test]
fn one_first_puts_another_back_in_the_queue() {
    let desk = Desk::new(2);
    desk.start("a", 20_000_000, 300_000);
    desk.start("b", 20_000_000, 300_000);
    desk.start("c", 300_000, 300_000);
    desk.until("they run", 10, || desk.running(-1.0) == 2);
    let of_b = desk.owner("b").unwrap();
    assert!(of_b.resume("steam", "c", "interruptActive", None));
    assert_eq!(desk.status("a"), "active");
    assert_eq!(desk.status("b"), "queued");
    desk.until("all end", 90, || desk.all_done(&["a", "b", "c"]));
    desk.whole("b", 20_000_000);
}
