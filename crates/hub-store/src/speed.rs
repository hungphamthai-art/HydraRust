//! Why a download is slow: the line, the server or the disk, each measured
//! on its own for a few seconds, beside what the download reaches.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

const SECONDS: u64 = 6;
/// The first moments of a connection say little.
const WARM_UP: Duration = Duration::from_millis(1500);
const MANY: usize = 8;
const DISK_BYTES: usize = 384 * 1024 * 1024;
/// Big files of places that are fast from everywhere.
const LINE: [&str; 3] = [
    "https://speed.cloudflare.com/__down?bytes=50000000",
    "https://proof.ovh.net/files/1Gb.dat",
    "https://ash-speed.hetzner.com/1GB.bin",
];

#[derive(Clone, Copy, Debug, Default)]
pub struct Measured {
    pub speed: f64,
    /// Connections that got something.
    pub open: usize,
    /// The server answers for a part of the file.
    pub ranges: bool,
}

/// Bytes a second with `connections` reading different parts of `address`.
fn fetch(address: &str, connections: usize, size: Option<u64>) -> Measured {
    let client = reqwest::blocking::Client::builder()
        .http1_only()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(SECONDS + 6))
        .build();
    let Ok(client) = client else {
        return Measured::default();
    };
    let began = Instant::now();
    let until = began + Duration::from_secs(SECONDS);
    let bytes = Arc::new(AtomicU64::new(0));
    let (open, ranges) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let workers: Vec<_> = (0..connections)
        .map(|nth| {
            let (client, address) = (client.clone(), address.to_string());
            let (bytes, open, ranges) = (bytes.clone(), open.clone(), ranges.clone());
            std::thread::spawn(move || {
                let mut buffer = vec![0; 256 * 1024];
                let mut counted = false;
                while Instant::now() < until {
                    let mut request = client.get(&address);
                    if let Some(size) = size {
                        let from = size / connections as u64 * nth as u64;
                        request = request.header("range", format!("bytes={from}-"));
                    }
                    let Ok(mut answer) = request.send() else {
                        return;
                    };
                    if !answer.status().is_success() {
                        return;
                    }
                    if answer.status().as_u16() == 206 {
                        ranges.fetch_add(1, Ordering::Relaxed);
                    }
                    if !counted {
                        open.fetch_add(1, Ordering::Relaxed);
                        counted = true;
                    }
                    while Instant::now() < until {
                        match answer.read(&mut buffer) {
                            Ok(0) | Err(_) => break,
                            Ok(read) if began.elapsed() > WARM_UP => {
                                bytes.fetch_add(read as u64, Ordering::Relaxed);
                            }
                            Ok(_) => {}
                        }
                    }
                }
            })
        })
        .collect();
    for worker in workers {
        let _ = worker.join();
    }
    let seconds = began
        .elapsed()
        .min(Duration::from_secs(SECONDS))
        .saturating_sub(WARM_UP)
        .as_secs_f64();
    Measured {
        speed: bytes.load(Ordering::Relaxed) as f64 / seconds.max(0.5),
        open: open.load(Ordering::Relaxed),
        ranges: ranges.load(Ordering::Relaxed) > 0,
    }
}

fn line() -> Measured {
    LINE.iter()
        .map(|address| fetch(address, MANY, None))
        .find(|m| m.speed > 0.0)
        .unwrap_or_default()
}

fn disk(folder: &Path) -> Option<f64> {
    let path = folder.join(".gamehub-speed");
    let block = vec![0xa5u8; 4 * 1024 * 1024];
    let write = || -> std::io::Result<f64> {
        let mut file = std::fs::File::create(&path)?;
        let began = Instant::now();
        for _ in 0..DISK_BYTES / block.len() {
            file.write_all(&block)?;
        }
        file.sync_data()?;
        Ok(DISK_BYTES as f64 / began.elapsed().as_secs_f64())
    };
    let speed = write().ok();
    let _ = std::fs::remove_file(&path);
    speed
}

/// What holds the download back. Speeds in bytes a second; 0: not measured.
fn verdict(line: f64, one: Measured, many: Measured, disk: f64, now: f64) -> &'static str {
    let best = many.speed.max(one.speed);
    if line == 0.0 && best == 0.0 {
        return "offline";
    }
    if best == 0.0 {
        return "no-server";
    }
    if disk > 0.0 && disk < best * 0.8 {
        return "disk";
    }
    // the same download could be faster: it is the app
    if now > 0.0 && best > now * 1.6 {
        return "app";
    }
    if !many.ranges && line > best * 2.0 {
        return "one-connection";
    }
    if line > best * 1.8 {
        return "server";
    }
    "line"
}

/// `address` and `size`: the file that is being downloaded; `now`: how fast.
pub fn test(address: Option<&str>, size: Option<u64>, folder: &Path, now: f64) -> Value {
    let disk = disk(folder).unwrap_or(0.0);
    let line = line();
    let (one, many) = match address {
        Some(address) => (fetch(address, 1, size), fetch(address, MANY, size)),
        None => Default::default(),
    };
    json!({
        "line": line.speed, "disk": disk, "now": now,
        "one": one.speed, "many": many.speed,
        "open": many.open, "ranges": many.ranges,
        "why": if address.is_some() { verdict(line.speed, one, many, disk, now) } else { "no-download" },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slowest_part_is_named() {
        let m = |speed: f64, ranges| Measured {
            speed,
            open: 8,
            ranges,
        };
        let fast = m(50e6, true);
        assert_eq!(verdict(60e6, m(3e6, true), fast, 400e6, 3e6), "app");
        assert_eq!(
            verdict(60e6, m(3e6, true), m(4e6, true), 400e6, 3e6),
            "server"
        );
        assert_eq!(
            verdict(60e6, m(3e6, false), m(3.2e6, false), 400e6, 3e6),
            "one-connection"
        );
        assert_eq!(
            verdict(4e6, m(3e6, true), m(3.5e6, true), 400e6, 3e6),
            "line"
        );
        assert_eq!(verdict(60e6, m(9e6, true), fast, 12e6, 10e6), "disk");
        assert_eq!(
            verdict(60e6, m(0.0, false), m(0.0, false), 400e6, 0.0),
            "no-server"
        );
        assert_eq!(
            verdict(0.0, m(0.0, false), m(0.0, false), 400e6, 0.0),
            "offline"
        );
    }

    #[test]
    fn a_local_server_is_measured() {
        hydra_store::init_tls();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/f", server.local_addr().unwrap());
        std::thread::spawn(move || {
            for stream in server.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut stream = stream;
                    let _ = stream.read(&mut [0; 4096]);
                    let _ = stream.write_all(
                        b"HTTP/1.1 206 Partial Content\r\ncontent-length: 99999999999\r\n\r\n",
                    );
                    let block = vec![1; 65536];
                    while stream.write_all(&block).is_ok() {
                        std::thread::sleep(Duration::from_millis(30));
                    }
                });
            }
        });
        let one = fetch(&address, 1, Some(1_000_000));
        let many = fetch(&address, MANY, Some(1_000_000));
        assert!(one.ranges && many.open == MANY);
        assert!(many.speed > one.speed * 4.0, "{one:?} {many:?}");
    }
}
