//! The devices the person chose to trust, in a file that only its owner can
//! read. A name proves nothing: only the secret does. Nothing here prints one.

use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::Duration;

use srsendd_core::nearby::PairSecret;
use srsendd_proto::name;

/// The engine takes no more.
pub const LIMIT: usize = 32;

const FILE: &str = "trusted";
const HEAD: &str = "srsendd trusted devices 1";
/// More than 32 entries of any length need.
const LARGEST: u64 = 64 * 1024;
/// How often a lock that another srsendd holds is tried, 20 ms apart.
const TRIES: u32 = 100;

#[derive(Debug, Clone)]
pub struct Trusted {
    /// What it called itself, cleaned; empty when it gave no name.
    pub name: String,
    /// Seconds since 1970.
    pub added: u64,
    pub auto_accept: bool,
    pub secret: PairSecret,
}

impl Trusted {
    /// The name to show.
    pub fn shown(&self) -> &str {
        shown(&self.name)
    }

    fn is(&self, secret: &PairSecret) -> bool {
        self.secret.to_bytes() == secret.to_bytes()
    }
}

/// A name to show, also when there is none.
pub fn shown(name: &str) -> &str {
    if name.is_empty() {
        "Device without a name"
    } else {
        name
    }
}

/// The secrets, in the order of the list.
pub fn secrets(list: &[Trusted]) -> Vec<PairSecret> {
    list.iter().map(|d| d.secret.clone()).collect()
}

/// The oldest device with this name. For a note or a question only, never to
/// trust one.
pub fn named<'a>(list: &'a [Trusted], name: &str) -> Option<&'a Trusted> {
    let name = name.to_lowercase();
    list.iter()
        .find(|d| !name.is_empty() && d.name.to_lowercase() == name)
}

/// The entry as the file has it now. None when it was removed.
pub fn again(dir: Option<&Path>, device: &Trusted) -> Option<Trusted> {
    load(dir?).into_iter().find(|d| d.is(&device.secret))
}

/// Why a device was not stored.
#[derive(Debug, PartialEq, Eq)]
pub enum No {
    Full,
    Failed,
}

/// Stores a device, in place of `replace` if that is set.
pub fn add(
    dir: &Path,
    name: &str,
    secret: PairSecret,
    replace: Option<&Trusted>,
) -> Result<(), No> {
    let mut full = false;
    let done = change(dir, |list| {
        // The same secret twice would be one device twice.
        list.retain(|d| !d.is(&secret) && !replace.is_some_and(|r| d.is(&r.secret)));
        full = list.len() >= LIMIT;
        if !full {
            list.push(Trusted {
                name: name::device(name).unwrap_or_default(),
                added: super::history::now(),
                auto_accept: false,
                secret,
            });
        }
        !full
    });
    match done {
        Ok(()) => Ok(()),
        Err(_) if full => Err(No::Full),
        Err(_) => Err(No::Failed),
    }
}

/// Removes a device. When the new list cannot be written, the file goes: a
/// removed device must not come back.
pub fn remove(dir: &Path, device: &Trusted) -> io::Result<()> {
    let done = change(dir, |list| {
        list.retain(|d| !d.is(&device.secret));
        true
    });
    or_no_list(dir, done)
}

/// Rather no list than the old one. Not when another srsendd holds it.
fn or_no_list(dir: &Path, done: io::Result<()>) -> io::Result<()> {
    match done {
        Err(e) if e.kind() != io::ErrorKind::WouldBlock => std::fs::remove_file(dir.join(FILE)),
        done => done,
    }
}

/// Turns "Accept automatically" on or off. Off must last, as in [`remove`].
pub fn auto_accept(dir: &Path, device: &Trusted, on: bool) -> io::Result<()> {
    let done = edit(dir, device, |d| d.auto_accept = on);
    if on { done } else { or_no_list(dir, done) }
}

pub fn rename(dir: &Path, device: &Trusted, to: &str) -> io::Result<()> {
    edit(dir, device, |d| {
        d.name = name::device(to).unwrap_or_default()
    })
}

fn edit(dir: &Path, device: &Trusted, to: impl FnOnce(&mut Trusted)) -> io::Result<()> {
    change(dir, |list| {
        if let Some(d) = list.iter_mut().find(|d| d.is(&device.secret)) {
            to(d);
        }
        true
    })
}

// ---- the file

/// The devices, oldest first. Anything that does not fit, or a newer version,
/// gives an empty list: then the codes are compared again.
pub fn load(dir: &Path) -> Vec<Trusted> {
    read(dir).unwrap_or_default()
}

/// As [`load`]. An error is a file that is there and cannot be read now: it
/// must not be taken for an empty one and written over.
fn read(dir: &Path) -> io::Result<Vec<Trusted>> {
    let mut bytes = Vec::new();
    match File::open(dir.join(FILE)) {
        Ok(file) => file.take(LARGEST).read_to_end(&mut bytes)?,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let text = std::str::from_utf8(&bytes).ok();
    Ok(text.and_then(parse).unwrap_or_default())
}

fn parse(text: &str) -> Option<Vec<Trusted>> {
    // The first line has the number of entries, so a file cut short is seen.
    let mut lines = text.strip_suffix('\n')?.split('\n');
    let count: usize = lines
        .next()?
        .strip_prefix(HEAD)?
        .strip_prefix('\t')?
        .parse()
        .ok()?;
    let mut list: Vec<Trusted> = Vec::new();
    for line in lines {
        let d = entry(line)?;
        if list.len() >= LIMIT || list.iter().any(|o| o.is(&d.secret)) {
            return None;
        }
        list.push(d);
    }
    (list.len() == count).then_some(list)
}

fn entry(line: &str) -> Option<Trusted> {
    let mut f = line.splitn(4, '\t');
    Some(Trusted {
        secret: PairSecret::from_bytes(from_hex(f.next()?)?),
        added: f.next()?.parse().ok()?,
        auto_accept: match f.next()? {
            "auto" => true,
            "ask" => false,
            _ => return None,
        },
        name: name::device(f.next()?).unwrap_or_default(),
    })
}

fn hex(bytes: &[u8]) -> String {
    let digit = |n: u8| char::from(b"0123456789abcdef"[usize::from(n)]);
    bytes
        .iter()
        .flat_map(|b| [digit(b >> 4), digit(b & 15)])
        .collect()
}

fn from_hex(text: &str) -> Option<[u8; 32]> {
    let text = text.as_bytes();
    if text.len() != 64 {
        return None;
    }
    let digit = |b: u8| char::from(b).to_digit(16);
    let mut out = [0; 32];
    for (to, two) in out.iter_mut().zip(text.chunks(2)) {
        *to = (digit(two[0])? * 16 + digit(two[1])?) as u8;
    }
    Some(out)
}

pub(super) fn private() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Only the owner reads it. On Windows the folder is the user's own already.
        options.mode(0o600);
    }
    options
}

/// Reads the list, changes it and writes it, while no other srsendd does.
/// Nothing is written when `to` says false.
fn change(dir: &Path, to: impl FnOnce(&mut Vec<Trusted>) -> bool) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let lock = private()
        .create(true)
        .truncate(false)
        .open(dir.join(format!("{FILE}.lock")))?;
    // Held until `lock` is dropped. A system without locks (Termux) gets a
    // file of its own for each program instead.
    let part = if locked(&lock)? {
        dir.join(format!("{FILE}.part"))
    } else {
        dir.join(format!("{FILE}.{}.part", std::process::id()))
    };
    let mut list = read(dir)?;
    if !to(&mut list) {
        return Err(io::Error::other("not changed"));
    }
    let done = write(&part, &list).and_then(|()| std::fs::rename(&part, dir.join(FILE)));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    // The new name lasts through a power cut too.
    #[cfg(unix)]
    let _ = File::open(dir).and_then(|d| d.sync_all());
    done
}

pub(super) fn locked(lock: &File) -> io::Result<bool> {
    for _ in 0..TRIES {
        match lock.try_lock() {
            Ok(()) => return Ok(true),
            Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(20)),
            Err(TryLockError::Error(e)) if e.kind() == io::ErrorKind::Unsupported => {
                return Ok(false);
            }
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
    Err(io::ErrorKind::WouldBlock.into())
}

fn write(part: &Path, list: &[Trusted]) -> io::Result<()> {
    // One that was left behind may have other permissions.
    let _ = std::fs::remove_file(part);
    let mut text = format!("{HEAD}\t{}\n", list.len());
    for d in list {
        // The name is last, and cleaned: it has no tab or line break.
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            hex(&d.secret.to_bytes()),
            d.added,
            if d.auto_accept { "auto" } else { "ask" },
            d.name
        ));
    }
    let mut file = private().create_new(true).open(part)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

// ---- the offer

/// "Trust this device", offered with the transfer that followed a compared
/// code. Closing it stores nothing.
#[derive(Debug)]
pub struct Offer {
    pub secret: Option<PairSecret>,
    /// The sender's side: the name that was picked. The receiver takes what
    /// the sender of the transfer calls itself.
    pub picked: Option<String>,
    /// The receiver's side: the code it showed. The engine only has the
    /// sender's word that the codes were the same, so the person is asked.
    pub code: Option<String>,
    pub step: Step,
}

impl Offer {
    /// For the sender, about the device that got the ticket.
    pub fn to_receiver(secret: PairSecret, name: &str) -> Self {
        Self {
            secret: Some(secret),
            picked: Some(name.to_string()),
            code: None,
            step: Step::Offer,
        }
    }
}

#[derive(Debug)]
pub enum Step {
    Offer,
    Compare,
    /// A device with this name is stored already. `full`: there is no place for both.
    SameName {
        old: Trusted,
        full: bool,
    },
    Full,
    Differed,
    Stored,
    NotStored,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("srsendd-trusted-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn secret(n: u8) -> PairSecret {
        PairSecret::from_bytes([n; 32])
    }

    fn names(dir: &Path) -> Vec<String> {
        load(dir).into_iter().map(|d| d.name).collect()
    }

    #[test]
    fn devices_are_stored_changed_replaced_and_removed() {
        let dir = scratch("list");
        assert!(load(&dir).is_empty());
        add(&dir, "Desk\t\u{202e}\n one", secret(1), None).unwrap();
        add(&dir, "", secret(2), None).unwrap();
        let list = load(&dir);
        assert_eq!(names(&dir), ["Desk one", ""]);
        assert_eq!(list[1].shown(), "Device without a name");
        assert!(
            list[0].is(&secret(1)) && list[1].is(&secret(2)),
            "a secret changed"
        );
        // Automatic accept is off at first.
        assert!(!list[0].auto_accept && !list[1].auto_accept);
        assert!(list[0].added > 1_700_000_000);

        auto_accept(&dir, &list[0], true).unwrap();
        assert!(again(Some(&dir), &list[0]).unwrap().auto_accept);
        rename(&dir, &list[0], "Desk two").unwrap();
        let list = load(&dir);
        assert!(list[0].auto_accept && list[0].name == "Desk two");

        // The new entry has a new secret, so its switch is off again.
        add(&dir, "Desk two", secret(3), Some(&list[0])).unwrap();
        assert!(again(Some(&dir), &list[0]).is_none());
        let list = load(&dir);
        assert_eq!(names(&dir), ["", "Desk two"]);
        assert!(!list[1].auto_accept);

        remove(&dir, &list[1]).unwrap();
        assert_eq!(names(&dir), [""]);
        // A change to a device that is gone brings nothing back.
        auto_accept(&dir, &list[1], true).unwrap();
        assert_eq!(names(&dir), [""]);
        // Both ends in one folder give one entry.
        add(&dir, "Mac", secret(2), None).unwrap();
        assert_eq!(names(&dir), ["Mac"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_name_finds_a_device_whatever_its_capitals_and_an_empty_one_none() {
        let list: Vec<Trusted> = [("Phone", 1), ("", 2), ("PHONE", 3)]
            .into_iter()
            .map(|(name, n)| Trusted {
                name: name.into(),
                added: n,
                auto_accept: false,
                secret: secret(n as u8),
            })
            .collect();
        assert_eq!(named(&list, "phonE").unwrap().added, 1);
        assert!(named(&list, "").is_none() && named(&list, "Phon").is_none());
    }

    #[test]
    fn there_is_room_for_32() {
        let dir = scratch("limit");
        for n in 0..32 {
            add(&dir, &format!("Phone {n}"), secret(n), None).unwrap();
        }
        assert_eq!(add(&dir, "One more", secret(99), None), Err(No::Full));
        let list = load(&dir);
        assert_eq!(list.len(), LIMIT);
        // In place of another one there is room.
        add(&dir, "One more", secret(99), Some(&list[5])).unwrap();
        let list = load(&dir);
        assert!(list.len() == LIMIT && list[31].name == "One more");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_and_newer_files_are_an_empty_list() {
        let dir = scratch("damaged");
        add(&dir, "Desk", secret(1), None).unwrap();
        add(&dir, "Mac", secret(2), None).unwrap();
        let file = dir.join(FILE);
        let good = std::fs::read_to_string(&file).unwrap();
        // Cut at every place: never a crash, never a part of the list.
        for end in 0..good.len() {
            std::fs::write(&file, &good.as_bytes()[..end]).unwrap();
            assert!(load(&dir).is_empty(), "cut at {end}");
        }
        let one = good.lines().nth(1).unwrap();
        let bad: Vec<Vec<u8>> = vec![
            b"\xff\xfe\x00".to_vec(),
            good.replace("devices 1", "devices 2").into_bytes(),
            good.replace("devices 1", "devices 11").into_bytes(),
            good.replace("\task\t", "\tmaybe\t").into_bytes(),
            good.replacen('0', "g", 1).into_bytes(),
            format!("{HEAD}\t2\n{one}\n{one}\n").into_bytes(),
            format!("{good}nonsense\n").into_bytes(),
            vec![b'a'; 200_000],
        ];
        for (n, text) in bad.iter().enumerate() {
            std::fs::write(&file, text).unwrap();
            assert!(load(&dir).is_empty(), "case {n}");
        }
        // A new device can be stored after that.
        add(&dir, "Desk", secret(3), None).unwrap();
        assert_eq!(names(&dir), ["Desk"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_can_read_it() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("mode");
        std::fs::create_dir_all(&dir).unwrap();
        // One that was left behind, open to everybody.
        let part = dir.join(format!("{FILE}.part"));
        std::fs::write(&part, "x").unwrap();
        std::fs::set_permissions(&part, std::fs::Permissions::from_mode(0o666)).unwrap();
        add(&dir, "Desk", secret(1), None).unwrap();
        for entry in std::fs::read_dir(&dir).unwrap() {
            let mode = entry.unwrap().metadata().unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(!part.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn programs_that_write_at_the_same_time_lose_nothing() {
        let dir = scratch("two");
        std::thread::scope(|s| {
            for t in 0..3 {
                let dir = &dir;
                s.spawn(move || {
                    for n in 0..3 {
                        add(dir, &format!("{t}-{n}"), secret(t * 10 + n), None).unwrap();
                        // Windows may refuse to open a file that is just replaced.
                        assert!(cfg!(windows) || !load(dir).is_empty());
                    }
                });
            }
        });
        assert_eq!(load(&dir).len(), 9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_removed_device_does_not_come_back_when_the_list_cannot_be_written() {
        let dir = scratch("stuck");
        add(&dir, "Desk", secret(1), None).unwrap();
        // A folder with something in it stands where the new list is written.
        std::fs::create_dir_all(dir.join(format!("{FILE}.part/x"))).unwrap();
        let list = load(&dir);
        assert_eq!(add(&dir, "Mac", secret(2), None), Err(No::Failed));
        assert!(auto_accept(&dir, &list[0], true).is_err());
        assert_eq!(names(&dir), ["Desk"]);
        remove(&dir, &list[0]).unwrap();
        assert!(load(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_list_that_cannot_be_read_is_not_written_over() {
        let dir = scratch("unread");
        // A folder in its place: it opens or not, and never reads.
        std::fs::create_dir_all(dir.join(FILE)).unwrap();
        assert!(load(&dir).is_empty());
        assert_eq!(add(&dir, "Mac", secret(2), None), Err(No::Failed));
        assert!(dir.join(FILE).is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn debug_does_not_show_a_secret() {
        let device = Trusted {
            name: "Desk".into(),
            added: 1,
            auto_accept: false,
            secret: secret(0xAB),
        };
        let offer = Offer {
            secret: Some(secret(0xAB)),
            picked: None,
            code: None,
            step: Step::SameName {
                old: device.clone(),
                full: false,
            },
        };
        for text in [format!("{device:?}"), format!("{offer:?}")] {
            let text = text.to_lowercase();
            assert!(
                !text.contains("abab") && !text.contains("171, 171"),
                "a secret was printed"
            );
        }
    }
}
