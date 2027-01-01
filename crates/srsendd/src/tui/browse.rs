//! The folder list of the Send screen: move through folders and choose what
//! to send, without typing a path.

use std::path::{Path, PathBuf};

/// More entries than this in one folder are not listed. A path can still be typed.
const MOST: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The name to show.
    pub name: String,
    /// The name as the disk has it, which need not be text.
    file: std::ffi::OsString,
    pub dir: bool,
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct Browse {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub sel: usize,
    /// What Space chose, in the order it was chosen. They may be in several folders.
    pub chosen: Vec<PathBuf>,
}

/// What is in `dir`: folders first, then files, each by name. Hidden names
/// (a dot first) and what cannot be read are left out.
fn read(dir: &Path) -> Vec<Entry> {
    let Ok(list) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = list
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            // Follows a link, so that a link to a folder opens.
            let meta = std::fs::metadata(e.path()).ok()?;
            (!name.starts_with('.')).then(|| Entry {
                name,
                file: e.file_name(),
                dir: meta.is_dir(),
                bytes: if meta.is_dir() { 0 } else { meta.len() },
            })
        })
        .take(MOST)
        .collect();
    entries.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries
}

impl Browse {
    pub fn at(dir: PathBuf) -> Self {
        let entries = read(&dir);
        Self {
            dir,
            entries,
            sel: 0,
            chosen: Vec::new(),
        }
    }

    /// Moves the mark by `by` rows and stops at the ends.
    pub fn step(&mut self, by: i32) {
        let last = self.entries.len().saturating_sub(1) as i64;
        self.sel = (self.sel as i64 + i64::from(by)).clamp(0, last) as usize;
    }

    pub fn marked(&self) -> Option<&Entry> {
        self.entries.get(self.sel)
    }

    pub fn path_of(&self, entry: &Entry) -> PathBuf {
        self.dir.join(&entry.file)
    }

    /// Goes into the marked folder. False when the mark is not on a folder.
    pub fn open(&mut self) -> bool {
        let Some(entry) = self.marked().filter(|e| e.dir) else {
            return false;
        };
        self.dir = self.path_of(entry);
        self.entries = read(&self.dir);
        self.sel = 0;
        true
    }

    /// Goes to the folder above, with the mark on the folder it came from.
    pub fn parent(&mut self) {
        let Some(above) = self.dir.parent().map(Path::to_path_buf) else {
            return;
        };
        let from = self
            .dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        self.dir = above;
        self.entries = read(&self.dir);
        self.sel = from
            .and_then(|f| self.entries.iter().position(|e| e.name == f))
            .unwrap_or(0);
    }

    pub fn is_chosen(&self, entry: &Entry) -> bool {
        self.chosen.contains(&self.path_of(entry))
    }

    /// Chooses the marked entry, or lets it go again.
    pub fn toggle(&mut self) {
        let Some(path) = self.marked().map(|e| self.path_of(e)) else {
            return;
        };
        match self.chosen.iter().position(|p| *p == path) {
            Some(i) => {
                self.chosen.remove(i);
            }
            None => self.chosen.push(path),
        }
    }

    /// The first row to draw, so that the mark is among `rows` rows.
    pub fn top(&self, rows: usize) -> usize {
        self.sel / rows.max(1) * rows.max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_open_close_and_entries_are_chosen() {
        let root = std::env::temp_dir().join(format!("srsendd-browse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("b-folder/inner")).unwrap();
        std::fs::write(root.join("a.txt"), b"12345").unwrap();
        std::fs::write(root.join("Z.txt"), b"1").unwrap();
        std::fs::write(root.join(".hidden"), b"1").unwrap();
        std::fs::write(root.join("b-folder/in.bin"), b"123").unwrap();
        let mut b = Browse::at(root.clone());
        let names: Vec<&str> = b.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["b-folder", "a.txt", "Z.txt"]);
        assert_eq!(b.entries[1].bytes, 5);
        // A file does not open; the mark stops at both ends.
        b.step(1);
        assert!(!b.open());
        b.step(10);
        assert_eq!(b.sel, 2);
        b.toggle();
        b.step(-10);
        assert_eq!(b.sel, 0);
        assert!(b.open());
        assert_eq!(b.dir, root.join("b-folder"));
        b.step(1);
        b.toggle();
        assert_eq!(b.chosen, [root.join("Z.txt"), root.join("b-folder/in.bin")]);
        b.toggle();
        assert_eq!(b.chosen, [root.join("Z.txt")]);
        // Back up: the mark is on the folder it came from, and what was chosen stays.
        b.parent();
        assert_eq!((b.dir.clone(), b.sel), (root.clone(), 0));
        assert!(b.is_chosen(&b.entries[2]));
        // A folder that cannot be read is empty, and nothing panics in it.
        let mut gone = Browse::at(root.join("not-there"));
        gone.step(1);
        gone.toggle();
        assert!(!gone.open() && gone.chosen.is_empty());
        assert_eq!(b.top(2), 0);
        b.step(2);
        assert_eq!(b.top(2), 2);
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// Linux keeps any bytes as a name. macOS refuses to make such a file.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_name_that_is_not_unicode_keeps_its_path() {
        use std::os::unix::ffi::OsStrExt;
        let root =
            std::env::temp_dir().join(format!("srsendd-browse-bytes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let name = std::ffi::OsStr::from_bytes(b"caf\xe9.txt");
        std::fs::write(root.join(name), b"1").unwrap();
        let b = Browse::at(root.clone());
        let path = b.path_of(b.marked().unwrap());
        let there = path.exists();
        std::fs::remove_dir_all(&root).unwrap();
        assert!(there, "{path:?} is not there");
    }
}
