//! Where received files are written.
//!
//! Everything happens relative to a `cap-std` handle of the output directory,
//! and symlinks are never followed, so nothing can end up outside it.

use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use cap_fs_ext::{DirExt, FollowSymlinks, OpenOptionsFollowExt};
use cap_std::ambient_authority;
use cap_std::fs::{Dir, OpenOptions};
use srsendd_proto::limits::MAX_COMPONENT;
use srsendd_proto::name::PART_SUFFIX;

/// Longest part of the final component that goes in front of the hash and suffix.
const PART_STEM: usize = 200;

/// The output directory.
pub(crate) struct Output {
    root: Dir,
    path: PathBuf,
    /// Tests only: folder names are folded, as on a disk that ignores case,
    /// which the system of a test may not have.
    #[cfg(test)]
    pub(crate) fold: bool,
}

/// The folder a file goes into, and its name there.
pub(crate) struct Place {
    pub(crate) dir: Dir,
    /// Relative path of the folder, empty or ending in `/`.
    pub(crate) folder: String,
    pub(crate) name: String,
}

impl Place {
    /// Name of the partial file. It carries a hash of the exact name, so that
    /// two names that differ only in case (`Case.txt`, `case.txt`) never share
    /// a partial file on a system that ignores case, and so that a long name
    /// still fits.
    pub(crate) fn part(&self) -> String {
        let mut end = self.name.len().min(PART_STEM);
        while !self.name.is_char_boundary(end) {
            end -= 1;
        }
        let id = srsendd_proto::hash::chunk(self.name.as_bytes());
        format!(
            "{}.{:02x}{:02x}{:02x}{PART_SUFFIX}",
            &self.name[..end],
            id[0],
            id[1],
            id[2]
        )
    }

    /// Size of a regular file, `None` if there is nothing or something else.
    pub(crate) fn file_len(&self, name: &str) -> Option<u64> {
        let meta = self.dir.symlink_metadata(name).ok()?;
        meta.is_file().then(|| meta.len())
    }

    /// Opens a file of this folder without following a symlink.
    pub(crate) fn open(&self, name: &str, create: bool) -> io::Result<File> {
        let mut options = OpenOptions::new();
        options
            .read(true)
            .write(true)
            .create(create)
            .follow(FollowSymlinks::No);
        Ok(self.dir.open_with(name, &options)?.into_std())
    }

    /// Creates an empty file under the first free name: `a.txt`, `a (1).txt`
    /// and so on. An existing file is never touched.
    pub(crate) fn reserve(&self) -> io::Result<String> {
        let (stem, ext) = match self.name.rfind('.') {
            // An ending that leaves no room for a number in front of it is
            // not kept apart: the number goes at the very end.
            Some(dot) if dot > 0 && self.name.len() - dot + " (9999)".len() < MAX_COMPONENT => {
                self.name.split_at(dot)
            }
            _ => (self.name.as_str(), ""),
        };
        for n in 0..10_000 {
            let candidate = if n == 0 {
                self.name.clone()
            } else {
                // A long name gives up the end of its stem, so that the new one still fits.
                let end = format!(" ({n}){ext}");
                let mut keep = stem.len().min(MAX_COMPONENT.saturating_sub(end.len()));
                while !stem.is_char_boundary(keep) {
                    keep -= 1;
                }
                format!("{}{end}", &stem[..keep])
            };
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            match self.dir.open_with(&candidate, &options) {
                Ok(_) => return Ok(candidate),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("too many files with the same name"))
    }

    /// Moves a finished partial file over the name reserved for it.
    pub(crate) fn commit(&self, part: &str, name: &str) -> io::Result<()> {
        self.dir.rename(part, &self.dir, name)
    }

    /// Makes renames in this folder durable. Windows cannot open directories.
    pub(crate) fn sync(&self) -> io::Result<()> {
        #[cfg(unix)]
        self.dir.open(".")?.sync_all()?;
        Ok(())
    }
}

impl Output {
    /// Creates the output directory if needed. Only call after accepting.
    pub(crate) fn create(path: &Path) -> io::Result<Self> {
        std::fs::create_dir_all(path)?;
        let path = path.canonicalize()?;
        Ok(Self {
            root: Dir::open_ambient_dir(&path, ambient_authority())?,
            path,
            #[cfg(test)]
            fold: false,
        })
    }

    /// The canonical path of the output directory.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    fn descend(&self, folders: &str) -> io::Result<Dir> {
        let mut dir = self.root.try_clone()?;
        for part in folders.split('/').filter(|p| !p.is_empty()) {
            #[cfg(test)]
            let folded = if self.fold {
                part.to_lowercase()
            } else {
                part.to_string()
            };
            #[cfg(test)]
            let part = folded.as_str();
            match dir.create_dir(part) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e),
            }
            dir = dir.open_dir_nofollow(part).map_err(|e| {
                io::Error::other(format!(
                    "{part} is not a folder (symlinks are refused): {e}"
                ))
            })?;
        }
        Ok(dir)
    }

    /// Fails when one of these folders is there and is no folder. Makes nothing.
    pub(crate) fn can_hold(&self, folders: &str) -> io::Result<()> {
        let mut dir = self.root.try_clone()?;
        for part in folders.split('/').filter(|p| !p.is_empty()) {
            dir = match dir.open_dir_nofollow(part) {
                Ok(next) => next,
                // Not there yet: it is made when its first file comes.
                Err(_) if dir.symlink_metadata(part).is_err() => return Ok(()),
                Err(e) => {
                    return Err(io::Error::other(format!(
                        "{part} is not a folder (symlinks are refused): {e}"
                    )));
                }
            };
        }
        Ok(())
    }

    /// Creates a folder and its parents. `path` is already validated.
    pub(crate) fn folder(&self, path: &str) -> io::Result<()> {
        self.descend(path).map(drop)
    }

    /// The place of a validated relative file path, creating its folders.
    pub(crate) fn place(&self, path: &str) -> io::Result<Place> {
        let (folder, name) = match path.rfind('/') {
            Some(slash) => path.split_at(slash + 1),
            None => ("", path),
        };
        Ok(Place {
            dir: self.descend(folder)?,
            folder: folder.to_string(),
            name: name.to_string(),
        })
    }

    /// Marks a file as coming from the network, so that the system warns before
    /// running it. Failure is reported but does not undo the transfer.
    pub(crate) fn mark_downloaded(&self, relative: &str) -> io::Result<()> {
        let path = self.path.join(relative);
        #[cfg(windows)]
        {
            let mut stream = path.into_os_string();
            stream.push(":Zone.Identifier");
            std::fs::write(stream, "[ZoneTransfer]\r\nZoneId=3\r\n")?;
        }
        #[cfg(target_os = "macos")]
        {
            let now = unix_seconds(SystemTime::now());
            let value = format!("0081;{now:08x};srsendd;");
            xattr::set(path, "com.apple.quarantine", value.as_bytes())?;
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        let _ = path;
        Ok(())
    }
}

/// Seconds since the Unix epoch, 0 before it.
pub(crate) fn unix_seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Gives a received file the date of now, also when most of it came another day.
pub(crate) fn set_received(file: &File) {
    let _ = file.set_modified(SystemTime::now());
}

/// Positioned file I/O on Unix and Windows.
pub(crate) mod at {
    use std::fs::File;
    use std::io;

    #[cfg(unix)]
    pub(crate) fn read_exact(f: &File, buf: &mut [u8], offset: u64) -> io::Result<()> {
        std::os::unix::fs::FileExt::read_exact_at(f, buf, offset)
    }

    #[cfg(unix)]
    pub(crate) fn write_all(f: &File, buf: &[u8], offset: u64) -> io::Result<()> {
        std::os::unix::fs::FileExt::write_all_at(f, buf, offset)
    }

    // Windows may transfer less than asked, so loop.
    #[cfg(windows)]
    pub(crate) fn read_exact(f: &File, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
        use std::os::windows::fs::FileExt;
        while !buf.is_empty() {
            let n = f.seek_read(buf, offset)?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            buf = &mut buf[n..];
            offset += n as u64;
        }
        Ok(())
    }

    #[cfg(windows)]
    pub(crate) fn write_all(f: &File, mut buf: &[u8], mut offset: u64) -> io::Result<()> {
        use std::os::windows::fs::FileExt;
        while !buf.is_empty() {
            let n = f.seek_write(buf, offset)?;
            if n == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            buf = &buf[n..];
            offset += n as u64;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("srsendd-sink-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn existing_files_are_never_overwritten() {
        let d = temp("names");
        let out = Output::create(&d).unwrap();
        let place = out.place("x/a.tar.gz").unwrap();
        std::fs::write(d.join("x/a.tar.gz"), "mine").unwrap();
        assert_eq!(place.reserve().unwrap(), "a.tar (1).gz");
        assert_eq!(place.reserve().unwrap(), "a.tar (2).gz");
        assert_eq!(std::fs::read(d.join("x/a.tar.gz")).unwrap(), b"mine");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_second_file_with_a_long_name_gets_a_name_that_fits() {
        let d = temp("long-twice");
        let out = Output::create(&d).unwrap();
        // 255 bytes, and the cut falls inside a character.
        let name = format!("{}.txt", "é".repeat(125) + "a");
        assert_eq!(name.len(), 255);
        let place = out.place(&name).unwrap();
        assert_eq!(place.reserve().unwrap(), name);
        let second = place.reserve().unwrap();
        assert!(
            second.len() <= 255 && second.ends_with(" (1).txt"),
            "{second}"
        );
        assert!(d.join(&second).is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A name whose ending after the dot fills nearly all of it, and that is
    /// taken: the next one still gets a number and fits.
    #[test]
    fn a_second_file_with_a_very_long_ending_gets_a_name_that_fits() {
        let d = temp("long-ending");
        let out = Output::create(&d).unwrap();
        let name = format!("a.{}", "e".repeat(253));
        assert_eq!(name.len(), 255);
        let place = out.place(&name).unwrap();
        assert_eq!(place.reserve().unwrap(), name);
        let second = place.reserve().expect("no free name for the second file");
        assert!(second.len() <= 255 && second.ends_with(" (1)"), "{second}");
        assert!(d.join(&second).is_file());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn partial_names_differ_when_only_the_case_does() {
        let d = temp("case");
        let out = Output::create(&d).unwrap();
        let upper = out.place("Case.txt").unwrap().part();
        let lower = out.place("case.txt").unwrap().part();
        assert_ne!(upper.to_lowercase(), lower.to_lowercase());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn long_names_still_get_a_partial_name_that_fits() {
        let d = temp("long");
        let out = Output::create(&d).unwrap();
        let place = out.place(&"é".repeat(127)).unwrap();
        assert!(place.part().len() <= 255);
        assert!(place.open(&place.part(), true).is_ok());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_in_the_output_directory_are_not_followed() {
        let d = temp("links");
        let outside = temp("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("victim"), "safe").unwrap();
        let out = Output::create(&d).unwrap();
        std::os::unix::fs::symlink(&outside, d.join("dir")).unwrap();
        assert!(out.place("dir/file").is_err());
        assert!(out.folder("dir/sub").is_err());
        let place = out.place("f").unwrap();
        std::os::unix::fs::symlink(outside.join("victim"), d.join(place.part())).unwrap();
        assert!(place.open(&place.part(), true).is_err());
        assert_eq!(std::fs::read(outside.join("victim")).unwrap(), b"safe");
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
