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
        pub fn watch(&mut self, root: &Path, skip: &dyn Fn(usize, &str) -> bool) {
            let walk = WalkDir::new(root)
                .max_depth(10)
                .into_iter()
                .filter_entry(|e| {
                    e.file_type().is_dir()
                        && (e.depth() == 0
                            || !skip(e.depth(), &e.file_name().to_string_lossy().to_lowercase()))
                });
            for folder in walk.flatten() {
                if self.folders.len() >= MAX_FOLDERS {
                    return;
                }
                let mask = WatchMask::OPEN
                    | WatchMask::CLOSE_WRITE
                    | WatchMask::MOVED_TO
                    | WatchMask::CREATE;
                if let Ok(id) = self.inotify.watches().add(folder.path(), mask) {
                    self.folders.insert(id, folder.into_path());
                }
            }
        }

        pub fn take_in(&mut self) {
            let mut made: Vec<PathBuf> = Vec::new();
            self.read_all(&mut made);
            // a folder the game just made: often for its first save, which may
            // be in it already
            for folder in made {
                let files = WalkDir::new(&folder).max_depth(4).into_iter().flatten();
                let files = files.filter(|e| e.file_type().is_file());
                self.seen.written.extend(files.map(|e| e.into_path()));
                self.watch(&folder, &|_, _| false);
            }
        }

        fn read_all(&mut self, made: &mut Vec<PathBuf>) {
            // more than one buffer full: the rest comes with the next look
            for _ in 0..64 {
                let Ok(events) = self.inotify.read_events(&mut self.buffer) else {
                    return;
                };
                for event in events {
                    let (Some(name), Some(folder)) = (event.name, self.folders.get(&event.wd))
                    else {
                        continue;
                    };
                    let path = folder.join(name);
                    if event.mask.contains(EventMask::ISDIR) {
                        if event
                            .mask
                            .intersects(EventMask::CREATE | EventMask::MOVED_TO)
                        {
                            made.push(path);
                        }
                        continue;
                    }
                    if event.mask.contains(EventMask::CREATE) {
                        continue;
                    }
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

        pub fn watch(&mut self, _root: &Path, _skip: &dyn Fn(usize, &str) -> bool) {}

        pub fn take_in(&mut self) {}
    }
}

pub use platform::Reads;
