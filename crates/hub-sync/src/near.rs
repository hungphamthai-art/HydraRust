//! Saves straight to the user's other device, over the network at home: there
//! in a second, and there also when this device is switched off before the
//! cloud has it.
//!
//! The devices know each other by a key that lies in the user's own Drive:
//! who can't read that can't connect, and everything sent is encrypted with
//! it. A device only ever takes in versions of saves and their files; it
//! answers no other question. The cloud stays what counts: what came this way
//! is a version like any other, and the device that got it sees to it that
//! the cloud gets it too.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::rand::{SecureRandom, SystemRandom};
use ring::{hkdf, hmac};
use serde::{Deserialize, Serialize};

use crate::engine::{BLOBS, VERSIONS, now_ms};
use crate::model::{PACKED, Result, Version, is_safe_id, read_json, write_json};
use crate::store::Store;

pub const PORT: u16 = 47_655;
const KEY: &str = "near.key";
const KEYS: &str = "near";
const MAGIC: &[u8; 4] = b"GHN1";
const ASK: &[u8; 4] = b"GHQ1";
const PART: usize = 512 * 1024;
/// One sealed part, with its kind and its tag.
const MOST: usize = PART + 1024 * 1024;
const PATIENCE: Duration = Duration::from_secs(8);
const LOOK_EVERY: Duration = Duration::from_secs(8);
/// The cloud's own device sends it; after this long this one does.
const RELAY_AFTER_MS: u64 = 90_000;
const RELAYS: &str = "near-relay.json";

/// Where files lie that came this way.
pub fn blobs(folder: &Path) -> PathBuf {
    folder.join("near-blobs")
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn failed<T>(_: T) -> std::io::Error {
    std::io::Error::other("near")
}

/// The key of the user's devices, made by the first of them.
pub fn key(folder: &Path, store: &dyn Store) -> Result<[u8; 32]> {
    let own = folder.join(KEY);
    let read = |path: &Path| -> Option<[u8; 32]> { std::fs::read(path).ok()?.try_into().ok() };
    let work = folder.join("near-key");
    let _ = std::fs::remove_dir_all(&work);
    // the cloud's is the one, also when this device had another
    store.pull(KEYS, &work)?;
    let there = read(&work.join(KEY));
    let key = match there {
        Some(key) => key,
        None => {
            let mut key = [0; 32];
            SystemRandom::new()
                .fill(&mut key)
                .map_err(|_| "no random numbers")?;
            std::fs::create_dir_all(&work).map_err(|e| e.to_string())?;
            std::fs::write(work.join(KEY), key).map_err(|e| e.to_string())?;
            store.push_new(&work, KEYS)?;
            key
        }
    };
    let _ = std::fs::remove_dir_all(&work);
    if read(&own) != Some(key) {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options
            .open(&own)
            .and_then(|mut f| f.write_all(&key))
            .map_err(|e| e.to_string())?;
    }
    Ok(key)
}

/// The key this device knows already: a network without the internet does.
pub fn known_key(folder: &Path) -> Option<[u8; 32]> {
    std::fs::read(folder.join(KEY)).ok()?.try_into().ok()
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "is")]
enum Said {
    Hello {
        device: String,
    },
    /// A version is there to be had.
    Offer {
        version: Box<Version>,
    },
    /// These of its files are missing.
    Want {
        id: String,
        names: Vec<String>,
    },
    /// The parts of this file follow.
    File {
        name: String,
        size: u64,
    },
    /// It is all here.
    Have {
        id: String,
    },
    Ping,
}

struct Sealer {
    key: LessSafeKey,
    count: u64,
}

impl Sealer {
    fn new(key: &hkdf::Prk, side: &[u8]) -> std::io::Result<Sealer> {
        let info = [side];
        let okm = key.expand(&info, &AES_256_GCM).map_err(failed)?;
        Ok(Sealer {
            key: LessSafeKey::new(UnboundKey::from(okm)),
            count: 0,
        })
    }

    /// Never the same twice for one key.
    fn nonce(&mut self) -> Nonce {
        let mut bytes = [0; 12];
        bytes[4..].copy_from_slice(&self.count.to_be_bytes());
        self.count += 1;
        Nonce::assume_unique_for_key(bytes)
    }

    fn write(&mut self, to: &mut TcpStream, kind: u8, bytes: &[u8]) -> std::io::Result<()> {
        let mut out = Vec::with_capacity(bytes.len() + 32);
        out.push(kind);
        out.extend_from_slice(bytes);
        let nonce = self.nonce();
        self.key
            .seal_in_place_append_tag(nonce, Aad::empty(), &mut out)
            .map_err(failed)?;
        to.write_all(&(out.len() as u32).to_be_bytes())?;
        to.write_all(&out)
    }

    fn read(&mut self, from: &mut TcpStream) -> std::io::Result<(u8, Vec<u8>)> {
        let mut length = [0; 4];
        from.read_exact(&mut length)?;
        let length = u32::from_be_bytes(length) as usize;
        if length > MOST {
            return Err(failed(()));
        }
        let mut bytes = vec![0; length];
        from.read_exact(&mut bytes)?;
        let nonce = self.nonce();
        let open = self
            .key
            .open_in_place(nonce, Aad::empty(), &mut bytes)
            .map_err(failed)?;
        let (kind, rest) = open.split_first().ok_or_else(|| failed(()))?;
        Ok((*kind, rest.to_vec()))
    }
}

struct Peer {
    device: String,
    out: Mutex<(Sealer, TcpStream)>,
    /// Who waits for an answer about a version.
    waiting: Mutex<HashMap<String, Sender<Said>>>,
    gone: AtomicBool,
}

impl Peer {
    fn say(&self, said: &Said) -> std::io::Result<()> {
        let bytes = serde_json::to_vec(said).map_err(failed)?;
        let mut out = lock(&self.out);
        let (sealer, stream) = &mut *out;
        let done = sealer.write(stream, 0, &bytes);
        self.check(done)
    }

    /// One file at a time, and nothing between its parts.
    fn send(&self, name: &str, path: &Path) -> std::io::Result<()> {
        let mut file = std::fs::File::open(path)?;
        let size = file.metadata()?.len();
        let head = serde_json::to_vec(&Said::File {
            name: name.into(),
            size,
        })
        .map_err(failed)?;
        let mut out = lock(&self.out);
        let (sealer, stream) = &mut *out;
        let mut send = || {
            sealer.write(stream, 0, &head)?;
            let mut part = vec![0; PART];
            let mut left = size;
            while left > 0 {
                let most = left.min(PART as u64) as usize;
                file.read_exact(&mut part[..most])?;
                sealer.write(stream, 1, &part[..most])?;
                left -= most as u64;
            }
            Ok(())
        };
        let done = send();
        self.check(done)
    }

    /// After half a message nothing more can be said.
    fn check(&self, done: std::io::Result<()>) -> std::io::Result<()> {
        if done.is_err() {
            self.gone.store(true, Ordering::Relaxed);
        }
        done
    }
}

/// What this device has from another and the cloud may not have yet.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Relay {
    /// `<game>/<system>/<id>.json`
    name: String,
    at_ms: u64,
}

pub struct Near {
    folder: PathBuf,
    device: String,
    key: Mutex<[u8; 32]>,
    peers: Mutex<Vec<Arc<Peer>>>,
    arrived: Mutex<Vec<String>>,
    listens: AtomicBool,
    stopped: AtomicBool,
}

impl Near {
    /// `device`: this one's id. `listen`: others may connect to it; Windows
    /// would ask the user about that, so there it only connects.
    pub fn start(folder: &Path, device: &str, key: [u8; 32], listen: bool, port: u16) -> Arc<Near> {
        let near = Arc::new(Near {
            folder: folder.into(),
            device: device.into(),
            key: Mutex::new(key),
            peers: Mutex::default(),
            arrived: Mutex::default(),
            listens: AtomicBool::new(false),
            stopped: AtomicBool::new(false),
        });
        if listen {
            near.listen(port);
        }
        let this = near.clone();
        let _ = std::thread::Builder::new()
            .name("near-look".into())
            .spawn(move || {
                while !this.stopped.load(Ordering::Relaxed) {
                    if !this.is_connected() {
                        this.look(port);
                    } else {
                        this.each(|peer| peer.say(&Said::Ping));
                    }
                    std::thread::sleep(LOOK_EVERY);
                }
            });
        near
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        for peer in lock(&self.peers).drain(..) {
            let _ = lock(&peer.out).1.shutdown(Shutdown::Both);
        }
    }

    pub fn set_key(&self, key: [u8; 32]) {
        *lock(&self.key) = key;
    }

    pub fn is_connected(&self) -> bool {
        lock(&self.peers)
            .iter()
            .any(|p| !p.gone.load(Ordering::Relaxed))
    }

    /// The games something came of since the last time.
    pub fn arrived(&self) -> Vec<String> {
        std::mem::take(&mut lock(&self.arrived))
    }

    fn each(&self, work: impl Fn(&Peer) -> std::io::Result<()>) {
        let peers = lock(&self.peers).clone();
        for peer in peers {
            let _ = work(&peer);
        }
    }

    fn tag(&self, what: &[u8], number: &[u8]) -> hmac::Tag {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &*lock(&self.key));
        hmac::sign(&key, &[what, number].concat())
    }

    fn is_tag(&self, what: &[u8], number: &[u8], tag: &[u8]) -> bool {
        let key = hmac::Key::new(hmac::HMAC_SHA256, &*lock(&self.key));
        hmac::verify(&key, &[what, number].concat(), tag).is_ok()
    }

    // ---- finding each other

    fn listen(self: &Arc<Self>, port: u16) {
        let all = (Ipv4Addr::UNSPECIFIED, port);
        let (Ok(tcp), Ok(udp)) = (TcpListener::bind(all), UdpSocket::bind(all)) else {
            // the app and the plugin run at once: one of them is enough
            return;
        };
        self.listens.store(true, Ordering::Relaxed);
        let this = self.clone();
        let _ = std::thread::Builder::new()
            .name("near-answer".into())
            .spawn(move || {
                let mut bytes = [0; 128];
                while !this.stopped.load(Ordering::Relaxed) {
                    let Ok((size, from)) = udp.recv_from(&mut bytes) else {
                        std::thread::sleep(Duration::from_secs(1));
                        continue;
                    };
                    let asked = &bytes[..size];
                    if size != 68 || &asked[..4] != ASK || !is_home(from.ip()) {
                        continue;
                    }
                    let (number, tag) = asked[4..].split_at(32);
                    if this.is_tag(b"ask", number, tag) {
                        let _ = udp.send_to(this.tag(b"here", number).as_ref(), from);
                    }
                }
            });
        let this = self.clone();
        let _ = std::thread::Builder::new()
            .name("near-listen".into())
            .spawn(move || {
                for stream in tcp.incoming().flatten() {
                    if this.stopped.load(Ordering::Relaxed) {
                        return;
                    }
                    let home = stream.peer_addr().is_ok_and(|a| is_home(a.ip()));
                    // the user has a few devices, not many
                    if !home || lock(&this.peers).len() > 8 {
                        continue;
                    }
                    let this = this.clone();
                    let _ = std::thread::Builder::new()
                        .name("near-peer".into())
                        .spawn(move || {
                            let _ = this.meet(stream, false);
                        });
                }
            });
    }

    /// Asks the network at home, and connects to who answers rightly.
    fn look(self: &Arc<Self>, port: u16) {
        let Ok(udp) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) else {
            return;
        };
        let mut number = [0; 32];
        if udp.set_broadcast(true).is_err()
            || udp
                .set_read_timeout(Some(Duration::from_millis(700)))
                .is_err()
            || SystemRandom::new().fill(&mut number).is_err()
        {
            return;
        }
        let tag = self.tag(b"ask", &number);
        let asked = [&ASK[..], &number, tag.as_ref()].concat();
        let mut to: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
            .into_iter()
            .flatten()
            .filter_map(|i| match i.addr {
                if_addrs::IfAddr::V4(v4) if is_home(v4.ip.into()) => v4.broadcast,
                _ => None,
            })
            .collect();
        to.push(Ipv4Addr::BROADCAST);
        // where it was the last time: some networks keep broadcasts back
        to.extend(self.last_seen());
        if cfg!(test) {
            to.push(Ipv4Addr::LOCALHOST);
        }
        to.sort_unstable();
        to.dedup();
        for address in to {
            let _ = udp.send_to(&asked, (address, port));
        }
        let mut bytes = [0; 64];
        let until = Instant::now() + Duration::from_secs(2);
        while Instant::now() < until {
            let Ok((size, from)) = udp.recv_from(&mut bytes) else {
                return;
            };
            if !is_home(from.ip()) || !self.is_tag(b"here", &number, &bytes[..size]) {
                continue;
            }
            let address = SocketAddr::new(from.ip(), port);
            let Ok(stream) = TcpStream::connect_timeout(&address, Duration::from_secs(3)) else {
                continue;
            };
            let this = self.clone();
            let _ = std::thread::Builder::new()
                .name("near-peer".into())
                .spawn(move || {
                    let _ = this.meet(stream, true);
                });
        }
    }

    fn last_seen(&self) -> Vec<Ipv4Addr> {
        read_json(&self.folder.join("near-seen.json"))
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    // ---- one device

    /// Says who it is, and then hears the other until it is gone.
    fn meet(self: &Arc<Self>, mut stream: TcpStream, called: bool) -> std::io::Result<()> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let address = stream.peer_addr()?.ip();
        let mut ours = [0; 32];
        SystemRandom::new().fill(&mut ours).map_err(failed)?;
        stream.write_all(&[&MAGIC[..], &ours].concat())?;
        let mut theirs = [0; 36];
        stream.read_exact(&mut theirs)?;
        if &theirs[..4] != MAGIC {
            return Err(failed(()));
        }
        // both sides have a number of this meeting in the keys
        let salt = if called {
            [&ours[..], &theirs[4..]].concat()
        } else {
            [&theirs[4..], &ours[..]].concat()
        };
        let keys = hkdf::Salt::new(hkdf::HKDF_SHA256, &salt).extract(&*lock(&self.key));
        let (mine, other): (&[u8], &[u8]) = if called {
            (b"caller", b"called")
        } else {
            (b"called", b"caller")
        };
        let (mut out, mut hear) = (Sealer::new(&keys, mine)?, Sealer::new(&keys, other)?);
        let hello = serde_json::to_vec(&Said::Hello {
            device: self.device.clone(),
        })
        .map_err(failed)?;
        out.write(&mut stream, 0, &hello)?;
        let (_, first) = hear.read(&mut stream)?;
        let Said::Hello { device } = serde_json::from_slice(&first).map_err(failed)? else {
            return Err(failed(()));
        };
        let peer = Arc::new(Peer {
            device,
            out: Mutex::new((out, stream.try_clone()?)),
            waiting: Mutex::default(),
            gone: AtomicBool::new(false),
        });
        {
            let mut peers = lock(&self.peers);
            peers.retain(|p| !p.gone.load(Ordering::Relaxed));
            // itself, or one that is here already
            if peer.device == self.device || peers.iter().any(|p| p.device == peer.device) {
                return Ok(());
            }
            peers.push(peer.clone());
        }
        if let IpAddr::V4(address) = address {
            let _ = write_json(&self.folder.join("near-seen.json"), &[address]);
        }
        // three pings without a word: it was switched off
        stream.set_read_timeout(Some(LOOK_EVERY * 3 + Duration::from_secs(4)))?;
        let done = self.hear(&peer, &mut hear, &mut stream);
        peer.gone.store(true, Ordering::Relaxed);
        lock(&self.peers).retain(|p| !Arc::ptr_eq(p, &peer));
        lock(&peer.waiting).clear();
        done
    }

    fn hear(
        self: &Arc<Self>,
        peer: &Arc<Peer>,
        hear: &mut Sealer,
        stream: &mut TcpStream,
    ) -> std::io::Result<()> {
        // the versions being received, and what is missing of them
        let mut coming: BTreeMap<String, (Version, Vec<String>)> = BTreeMap::new();
        loop {
            let (kind, bytes) = hear.read(stream)?;
            if kind != 0 || peer.gone.load(Ordering::Relaxed) {
                return Err(failed(()));
            }
            match serde_json::from_slice(&bytes).map_err(failed)? {
                Said::Hello { .. } | Said::Ping => {}
                Said::Offer { version } => {
                    if !version.is_valid() || !version.packed || coming.len() > 16 {
                        return Err(failed(()));
                    }
                    let there = blobs(&self.folder);
                    let mut names = version.stored();
                    names.retain(|n| !there.join(n).is_file());
                    let id = version.id.clone();
                    if self.knows(&version) {
                        peer.say(&Said::Have { id })?;
                        continue;
                    }
                    if names.is_empty() {
                        self.keep(&version).map_err(failed)?;
                        peer.say(&Said::Have { id })?;
                        continue;
                    }
                    peer.say(&Said::Want {
                        id: id.clone(),
                        names: names.clone(),
                    })?;
                    coming.insert(id, (*version, names));
                }
                Said::File { name, size } => {
                    let wanted = coming.values().any(|(_, names)| names.contains(&name));
                    if !wanted || size > 4 << 30 {
                        return Err(failed(()));
                    }
                    self.receive(&name, size, hear, stream)?;
                    let mut whole = Vec::new();
                    for (id, (version, names)) in &mut coming {
                        names.retain(|n| *n != name);
                        if names.is_empty() {
                            self.keep(version).map_err(failed)?;
                            whole.push(id.clone());
                        }
                    }
                    for id in whole {
                        coming.remove(&id);
                        peer.say(&Said::Have { id })?;
                    }
                }
                said @ (Said::Want { .. } | Said::Have { .. }) => {
                    let id = match &said {
                        Said::Want { id, .. } | Said::Have { id } => id.clone(),
                        _ => continue,
                    };
                    if let Some(waits) = lock(&peer.waiting).get(&id) {
                        let _ = waits.send(said);
                    }
                }
            }
        }
    }

    /// A file's parts; its name says what has to be in it.
    fn receive(
        &self,
        name: &str,
        size: u64,
        hear: &mut Sealer,
        stream: &mut TcpStream,
    ) -> std::io::Result<()> {
        let folder = blobs(&self.folder);
        std::fs::create_dir_all(&folder)?;
        let part = folder.join(format!("{name}.part"));
        let mut file = std::fs::File::create(&part)?;
        let mut left = size;
        while left > 0 {
            let (kind, bytes) = hear.read(stream)?;
            if kind != 1 || bytes.is_empty() || bytes.len() as u64 > left {
                return Err(failed(()));
            }
            file.write_all(&bytes)?;
            left -= bytes.len() as u64;
        }
        file.sync_all()?;
        drop(file);
        std::fs::rename(&part, folder.join(name))
    }

    fn knows(&self, version: &Version) -> bool {
        self.version_file(version).is_file()
    }

    fn name_of(version: &Version) -> String {
        format!("{}/{}/{}.json", version.game, version.system, version.id)
    }

    fn version_file(&self, version: &Version) -> PathBuf {
        self.folder
            .join("cloud")
            .join(VERSIONS)
            .join(Self::name_of(version))
    }

    /// It is a version like the cloud's from now on.
    fn keep(&self, version: &Version) -> Result<()> {
        // so that a crash here can't leave a version the cloud never gets
        let path = self.folder.join(RELAYS);
        let mut relays: Vec<Relay> = read_json(&path).ok().flatten().unwrap_or_default();
        relays.push(Relay {
            name: Self::name_of(version),
            at_ms: now_ms(),
        });
        write_json(&path, &relays)?;
        write_json(&self.version_file(version), version)?;
        lock(&self.arrived).push(version.game.clone());
        Ok(())
    }

    /// Sends a version whose files lie in `from` to every device at home.
    /// True when one of them has all of it.
    pub fn offer(&self, version: &Version, from: &Path) -> bool {
        let peers = lock(&self.peers).clone();
        let mut had = false;
        for peer in peers {
            if peer.gone.load(Ordering::Relaxed) {
                continue;
            }
            let (tell, answers) = channel();
            lock(&peer.waiting).insert(version.id.clone(), tell);
            had |= Self::give(&peer, version, from, &answers).is_some();
            lock(&peer.waiting).remove(&version.id);
        }
        had
    }

    fn give(peer: &Peer, version: &Version, from: &Path, answers: &Receiver<Said>) -> Option<()> {
        peer.say(&Said::Offer {
            version: Box::new(version.clone()),
        })
        .ok()?;
        loop {
            match answers.recv_timeout(Duration::from_secs(30)).ok()? {
                Said::Have { .. } => return Some(()),
                Said::Want { names, .. } => {
                    let own = version.stored();
                    for name in names.iter().filter(|n| own.contains(n)) {
                        peer.send(name, &from.join(name)).ok()?;
                    }
                }
                _ => return None,
            }
        }
    }
}

/// The cloud gets what came from another device, if that one didn't manage:
/// it was switched off. Old files that came this way go.
pub fn relay(folder: &Path, store: &dyn Store) -> Result<()> {
    let path = folder.join(RELAYS);
    let relays: Vec<Relay> = read_json(&path)?.unwrap_or_default();
    let (due, mut left): (Vec<Relay>, Vec<Relay>) = relays
        .into_iter()
        .partition(|r| r.at_ms + RELAY_AFTER_MS < now_ms());
    if due.is_empty() {
        return Ok(());
    }
    let mut problem = Ok(());
    for one in due {
        let done = relay_one(folder, store, &one.name);
        if done.is_err() {
            problem = done;
            left.push(one);
        }
    }
    write_json(&path, &left)?;
    if left.is_empty() {
        let _ = std::fs::remove_dir_all(blobs(folder));
    }
    problem
}

fn relay_one(folder: &Path, store: &dyn Store, name: &str) -> Result<()> {
    let here = folder.join("cloud").join(VERSIONS).join(name);
    let Some(version): Option<Version> = read_json(&here)? else {
        return Ok(());
    };
    if !version.is_valid() || !name.split('/').take(2).all(is_safe_id) {
        return Ok(());
    }
    let work = folder.join("near-work");
    let _ = std::fs::remove_dir_all(&work);
    // is it there? the whole folder of the game is small
    let game = format!("{VERSIONS}/{}", version.game);
    store.pull(&game, &work.join("there"))?;
    let below = name.split_once('/').map_or(name, |(_, rest)| rest);
    let done = if work.join("there").join(below).is_file() {
        Ok(())
    } else {
        let files = work.join(BLOBS);
        std::fs::create_dir_all(&files).map_err(|e| e.to_string())?;
        for stored in version.stored().iter().filter(|n| n.ends_with(PACKED)) {
            // one that isn't here any more is in an older version
            let _ = std::fs::copy(blobs(folder).join(stored), files.join(stored));
        }
        store.push_new(&files, BLOBS).and_then(|()| {
            write_json(&work.join(VERSIONS).join(name), &version)?;
            store.push_new(&work.join(VERSIONS), VERSIONS)
        })
    };
    let _ = std::fs::remove_dir_all(&work);
    done
}

/// The user's own network, never the internet.
fn is_home(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => v4.is_private() || v4.is_link_local() || cfg!(test) && v4.is_loopback(),
        IpAddr::V6(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{FORMAT, Place, SavedFile};
    use crate::pack;
    use crate::store::Folder;

    fn until(what: impl Fn() -> bool) -> bool {
        let begun = Instant::now();
        while begun.elapsed() < Duration::from_secs(20) {
            if what() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        false
    }

    /// A save of `bytes`, packed in `to`.
    fn save(id: &str, bytes: &[u8], to: &Path) -> Version {
        let raw = to.join("raw");
        std::fs::write(&raw, bytes).unwrap();
        let packed = to.join("packed");
        let hash = pack::pack(&raw, &packed).unwrap();
        std::fs::rename(&packed, to.join(format!("{hash}{PACKED}"))).unwrap();
        Version {
            format: FORMAT,
            id: id.into(),
            game: "some-game".into(),
            title: "Some Game".into(),
            system: "windows".into(),
            parents: Vec::new(),
            device_id: "pc".into(),
            device_name: "PC".into(),
            created_ms: now_ms(),
            playing: None,
            chosen: false,
            only_files: Default::default(),
            packed: true,
            files: vec![SavedFile {
                place: Place {
                    portable: "<home>/x".into(),
                    user_id: None,
                },
                relative: "game.sav".into(),
                hash,
                size: bytes.len() as u64,
                modified_ms: 1,
            }],
        }
    }

    #[test]
    fn a_save_goes_over_at_once_and_reaches_the_cloud_from_there() {
        let root = tempfile::tempdir().unwrap();
        let (deck, pc) = (root.path().join("deck"), root.path().join("pc"));
        let (files, cloud) = (root.path().join("files"), root.path().join("cloud"));
        for folder in [&deck, &pc, &files, &cloud] {
            std::fs::create_dir_all(folder).unwrap();
        }
        let store = Folder(cloud.clone());
        // both have the key that the first one made
        let shared = key(&deck, &store).unwrap();
        assert_eq!(key(&pc, &store).unwrap(), shared);
        assert_eq!(known_key(&pc), Some(shared));

        let port = 47_901;
        let there = Near::start(&deck, "deck", shared, true, port);
        let here = Near::start(&pc, "pc", shared, false, port);
        assert!(until(|| here.is_connected() && there.is_connected()));

        // bigger than one part, and not to be compressed
        let mut bytes = vec![0; 3 * 1024 * 1024 + 7];
        SystemRandom::new().fill(&mut bytes).unwrap();
        let version = save("v1", &bytes, &files);
        // the two may just be changing over to another line between them
        assert!(until(|| here.offer(&version, &files)));
        assert_eq!(there.arrived(), ["some-game"]);
        let name = &version.stored()[0];
        let back = root.path().join("back");
        pack::unpack(&blobs(&deck).join(name), &back, bytes.len() as u64).unwrap();
        assert_eq!(std::fs::read(&back).unwrap(), bytes);
        assert!(there.version_file(&version).is_file());
        // the same again costs nothing, and says nothing new
        assert!(here.offer(&version, &files));
        assert!(there.arrived().is_empty());

        // this device went off before the cloud had it: the other sends it
        relay(&deck, &store).unwrap();
        assert!(
            !cloud.join(VERSIONS).exists(),
            "it has time to do it itself"
        );
        let mut relays: Vec<Relay> = read_json(&deck.join(RELAYS)).unwrap().unwrap();
        relays[0].at_ms = 0;
        write_json(&deck.join(RELAYS), &relays).unwrap();
        relay(&deck, &store).unwrap();
        assert!(cloud.join(BLOBS).join(name).is_file());
        assert!(cloud.join(VERSIONS).join(Near::name_of(&version)).is_file());
        assert!(!blobs(&deck).exists());

        // what would lead out of its folder is no version
        let mut bad = save("v2", b"x", &files);
        bad.game = "../../x".into();
        assert!(!here.offer(&bad, &files));
        assert!(!root.path().join("x").exists());
        there.stop();
        here.stop();
    }

    #[test]
    fn who_does_not_have_the_key_stays_out() {
        let root = tempfile::tempdir().unwrap();
        let port = 47_902;
        let there = Near::start(root.path(), "deck", [1; 32], true, port);
        let other = Near::start(&root.path().join("x"), "other", [2; 32], false, port);
        // also when it doesn't ask first
        let stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        assert!(other.meet(stream, true).is_err());
        let mut raw = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        raw.write_all(&[7; 400]).unwrap();
        std::thread::sleep(Duration::from_secs(3));
        assert!(!there.is_connected() && !other.is_connected());
        there.stop();
        other.stop();
    }
}
