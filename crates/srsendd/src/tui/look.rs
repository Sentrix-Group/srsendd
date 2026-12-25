//! What the Send screen says about the paths in the field: which of them exist,
//! how many files they hold and how large these are.
//!
//! The disk is read when the line changes, never while drawing, and what is in
//! a folder is counted on a thread of its own.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use srsendd_proto::limits::MAX_DEPTH;

/// Files and their bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub files: u64,
    pub bytes: u64,
}

/// One look at one line of the field.
pub struct Look {
    line: String,
    /// The paths on the line that exist.
    pub found: Vec<PathBuf>,
    /// The files among them, known at once.
    pub top: Tally,
    /// The folders among them.
    pub folders: u64,
    counted: Arc<Mutex<Option<Tally>>>,
    stop: Arc<AtomicBool>,
}

impl Look {
    pub fn at(line: &str) -> Look {
        let mut found = super::paths::parse(line, |p| p.exists());
        found.retain(|p| p.exists());
        let (mut top, mut folders) = (Tally::default(), 0);
        for path in &found {
            match std::fs::symlink_metadata(path) {
                Ok(m) if m.is_file() => {
                    top.files += 1;
                    top.bytes += m.len();
                }
                Ok(m) if m.is_dir() => folders += 1,
                _ => {}
            }
        }
        let counted = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        if folders > 0 {
            let (paths, counted, stop) = (found.clone(), counted.clone(), stop.clone());
            std::thread::spawn(move || {
                let all = tally(&paths, &stop);
                if let Ok(mut slot) = counted.lock() {
                    *slot = all;
                }
            });
        }
        Look {
            line: line.to_string(),
            found,
            top,
            folders,
            counted,
            stop,
        }
    }

    /// Whether this look is at that line.
    pub fn is_at(&self, line: &str) -> bool {
        self.line == line
    }

    /// Everything in the folders too, once it is counted.
    pub fn counted(&self) -> Option<Tally> {
        self.counted.lock().ok().and_then(|slot| *slot)
    }
}

impl Drop for Look {
    /// A new line drops the old count.
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// The files below these paths, by the rules of a real send: links are not
/// followed, hidden files count, and what is neither a file nor a folder does
/// not. A folder that cannot be read counts as nothing. None when stopped.
pub fn tally(paths: &[PathBuf], stop: &AtomicBool) -> Option<Tally> {
    let mut all = Tally::default();
    let mut todo: Vec<(PathBuf, usize)> = paths.iter().map(|p| (p.clone(), 0)).collect();
    while let Some((path, depth)) = todo.pop() {
        if stop.load(Relaxed) {
            return None;
        }
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_file() {
            all.files += 1;
            all.bytes += meta.len();
        } else if meta.is_dir() && depth < MAX_DEPTH {
            let Ok(children) = std::fs::read_dir(&path) else {
                continue;
            };
            todo.extend(children.flatten().map(|c| (c.path(), depth + 1)));
        }
    }
    Some(all)
}
