//! Past transfers of the full screen: which way, what, how large, when and how
//! it ended. Never a ticket and never the content of a text. Only the full
//! screen writes it, into a file that only its owner can read.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use super::trusted;

/// Older entries than these are dropped.
pub const MOST: usize = 100;

const FILE: &str = "history";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Past {
    /// Seconds since 1970.
    pub when: u64,
    pub sent: bool,
    /// "done", "declined", "stopped" or "failed".
    pub result: String,
    pub bytes: u64,
    /// The first name, and how many more there were.
    pub name: String,
    pub more: u64,
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The day of `when` in UTC, as 2026-12-28.
pub fn day(when: u64) -> String {
    // Days to a date, after Howard Hinnant's civil_from_days.
    let z = (when / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn line(p: &Past) -> String {
    // The name is last and has no tab or line break, so a line stays a line.
    let name: String = p
        .name
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    format!(
        "{}\t{}\t{}\t{}\t{}\t{}\n",
        p.when,
        if p.sent { "sent" } else { "received" },
        p.result,
        p.bytes,
        p.more,
        name
    )
}

fn parse(line: &str) -> Option<Past> {
    let mut f = line.splitn(6, '\t');
    Some(Past {
        when: f.next()?.parse().ok()?,
        sent: match f.next()? {
            "sent" => true,
            "received" => false,
            _ => return None,
        },
        result: f.next()?.to_string(),
        bytes: f.next()?.parse().ok()?,
        more: f.next()?.parse().ok()?,
        name: f.next()?.to_string(),
    })
}

/// The entries, oldest first. Lines that are not entries are left out.
pub fn load(dir: &Path) -> Vec<Past> {
    std::fs::read_to_string(dir.join(FILE))
        .map(|text| text.lines().filter_map(parse).collect())
        .unwrap_or_default()
}

/// Adds an entry and keeps the newest [`MOST`]. Best effort, like the settings.
pub fn add(dir: &Path, past: Past) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    // One srsendd at a time, as for the trusted devices: two that read and
    // write at once would lose an entry, or each other's file.
    let Ok(lock) = trusted::private()
        .create(true)
        .truncate(false)
        .open(dir.join(format!("{FILE}.lock")))
    else {
        return;
    };
    let part = match trusted::locked(&lock) {
        Ok(true) => dir.join(format!("{FILE}.part")),
        Ok(false) => dir.join(format!("{FILE}.{}.part", std::process::id())),
        Err(_) => return,
    };
    let mut all = load(dir);
    all.push(past);
    let from = all.len().saturating_sub(MOST);
    let text: String = all[from..].iter().map(line).collect();
    let _ = std::fs::remove_file(&part);
    let written = trusted::private()
        .create_new(true)
        .open(&part)
        .and_then(|mut file| std::io::Write::write_all(&mut file, text.as_bytes()));
    if written.is_ok() {
        let _ = std::fs::rename(&part, dir.join(FILE));
    }
}

pub fn clear(dir: &Path) {
    let _ = std::fs::remove_file(dir.join(FILE));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn past(n: u64) -> Past {
        Past {
            when: 1_798_416_000 + n,
            sent: n.is_multiple_of(2),
            result: "done".into(),
            bytes: n,
            name: format!("file\t{n}\n.bin"),
            more: 2,
        }
    }

    #[test]
    fn entries_are_kept_private_and_at_most_a_hundred() {
        let dir = std::env::temp_dir().join(format!("srsendd-history-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for n in 0..103 {
            add(&dir, past(n));
        }
        let all = load(&dir);
        assert_eq!(all.len(), MOST);
        assert_eq!((all[0].bytes, all[99].bytes), (3, 102));
        // A tab or a line break in a name does not make a second entry.
        assert_eq!(all[0].name, "file 3 .bin");
        assert!(!all[0].sent && all[1].sent);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Lines that are not entries are skipped.
        std::fs::write(dir.join(FILE), "nonsense\n1\tsent\tdone\t5\t0\ta.txt\n").unwrap();
        assert_eq!(load(&dir).len(), 1);
        clear(&dir);
        assert!(load(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Two threads stand for two programs: each `add` opens the files itself.
    #[test]
    fn two_programs_that_write_at_once_lose_nothing() {
        let dir = std::env::temp_dir().join(format!("srsendd-history-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let both: Vec<_> = (0..2)
            .map(|t| {
                let dir = dir.clone();
                std::thread::spawn(move || {
                    for n in 0..40 {
                        add(&dir, past(t * 100 + n));
                    }
                })
            })
            .collect();
        for one in both {
            one.join().unwrap();
        }
        assert_eq!(load(&dir).len(), 80);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_day_is_written_as_a_date() {
        assert_eq!(day(0), "1970-01-01");
        assert_eq!(day(951_782_400), "2000-02-29");
        assert_eq!(day(1_798_416_000), "2026-12-28");
    }
}
