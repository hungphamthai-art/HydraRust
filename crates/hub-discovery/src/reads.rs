//! Which files are opened in a few folders while a game runs. A game reads its
//! save when it starts, long before it writes one: that is seen here, and
//! costs nothing while nothing happens (the kernel tells).

use std::collections::HashSet;
use std::path::PathBuf;

/// What was opened, and what was written and closed.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub read: HashSet<PathBuf>,
    pub written: HashSet<PathBuf>,
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};

    use inotify::{EventMask, Inotify, WatchDescriptor, WatchMask};
    use walkdir::WalkDir;

    use super::Seen;

    /// The system's limit is shared with every other program.
    const MAX_FOLDERS: usize = 6_000;

    pub struct Reads {
        inotify: Inotify,
        folders: HashMap<WatchDescriptor, PathBuf>,
        buffer: Vec<u8>,
        pub seen: Seen,
    }

    impl Reads {
        pub fn new() -> Option<Reads> {
            Some(Reads {
                inotify: Inotify::init().ok()?,
                folders: HashMap::new(),
                buffer: vec![0; 64 * 1024],
                seen: Seen::default(),
            })
        }

        /// Also everything below `root`, except what `skip` says.
        pub fn watch(&mut self, root: &Path, skip: &dyn Fn(&str) -> bool) {
            let walk = WalkDir::new(root)
                .max_depth(10)
                .into_iter()
                .filter_entry(|e| {
                    e.file_type().is_dir()
                        && (e.depth() == 0
                            || !skip(&e.file_name().to_string_lossy().to_lowercase()))
                });
            for folder in walk.flatten() {
                if self.folders.len() >= MAX_FOLDERS {
                    return;
                }
                let mask = WatchMask::OPEN | WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO;
                if let Ok(id) = self.inotify.watches().add(folder.path(), mask) {
                    self.folders.insert(id, folder.into_path());
                }
            }
        }

        pub fn take_in(&mut self) {
            // more than one buffer full: the rest comes with the next look
            for _ in 0..64 {
                let Ok(events) = self.inotify.read_events(&mut self.buffer) else {
                    return;
                };
                for event in events {
                    if event.mask.contains(EventMask::ISDIR) {
                        continue;
                    }
                    let (Some(name), Some(folder)) = (event.name, self.folders.get(&event.wd))
                    else {
                        continue;
                    };
                    let path = folder.join(name);
                    if event.mask.contains(EventMask::OPEN) {
                        self.seen.read.insert(path);
                    } else {
                        self.seen.written.insert(path);
                    }
                }
            }
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod platform {
    use std::path::Path;

    use super::Seen;

    /// Windows only tells of changes.
    pub struct Reads {
        pub seen: Seen,
    }

    impl Reads {
        pub fn new() -> Option<Reads> {
            None
        }

        pub fn watch(&mut self, _root: &Path, _skip: &dyn Fn(&str) -> bool) {}

        pub fn take_in(&mut self) {}
    }
}

pub use platform::Reads;
