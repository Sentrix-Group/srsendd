//! Units, truncation, speed and the progress line.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How far back the speed is averaged.
const RATE_WINDOW: Duration = Duration::from_secs(5);
/// Silence after which the progress line says so.
const STALL: Duration = Duration::from_secs(10);

/// Speed and silence, worked out from the bytes done at each tick.
#[derive(Debug, Default)]
pub struct Meter {
    samples: VecDeque<(Instant, u64)>,
    /// When the byte count last grew.
    moved: Option<Instant>,
}

impl Meter {
    /// Returns bytes per second and, once it is long enough to say, for how
    /// long nothing has arrived.
    pub fn update(&mut self, now: Instant, done: u64) -> (f64, Option<Duration>) {
        if self.samples.back().is_none_or(|(_, last)| done > *last) {
            self.moved = Some(now);
        }
        self.samples.push_back((now, done));
        while self.samples.len() > 2 && now.duration_since(self.samples[1].0) >= RATE_WINDOW {
            self.samples.pop_front();
        }
        let (since, from) = self.samples[0];
        let seconds = now.duration_since(since).as_secs_f64();
        let rate = if seconds > 0.0 {
            done.saturating_sub(from) as f64 / seconds
        } else {
            0.0
        };
        let quiet = now.duration_since(self.moved.unwrap_or(now));
        (rate, (quiet >= STALL).then_some(quiet))
    }
}

/// Decimal units, as file managers and network speeds use them.
pub fn size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "B";
    for next in ["kB", "MB", "GB", "TB"] {
        if value < 999.5 {
            break;
        }
        value /= 1000.0;
        unit = next;
    }
    if unit == "B" || value >= 99.95 {
        format!("{value:.0} {unit}")
    } else {
        format!("{value:.1} {unit}")
    }
}

pub fn count(n: u64, noun: &str) -> String {
    format!("{n} {noun}{}", if n == 1 { "" } else { "s" })
}

pub fn clock(seconds: u64) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// Shortens in the middle, keeping the start and the end of a name.
pub fn shorten(text: &str, width: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= width {
        return text.to_string();
    }
    let keep = width.saturating_sub(1);
    let head: String = chars[..keep - keep / 2].iter().collect();
    let tail: String = chars[chars.len() - keep / 2..].iter().collect();
    format!("{head}…{tail}")
}

/// Terminals narrower than this get a short bar and no ETA.
const NARROW: usize = 60;

/// The bar and the percentage, short on narrow terminals.
fn bar(done: u64, total: u64, width: usize) -> String {
    let part = if total == 0 {
        1.0
    } else {
        done as f64 / total as f64
    };
    let cells = if width < NARROW { 10 } else { 24 };
    let full = (part * cells as f64) as usize;
    let bar: String = (0..cells)
        .map(|i| if i < full { '█' } else { '░' })
        .collect();
    format!("{bar} {:>3}%", (part * 100.0) as u64)
}

fn finish(mut line: String, path: &str, width: usize) -> String {
    if !path.is_empty() {
        line.push_str("  ");
        line.push_str(path);
    }
    line.chars().take(width).collect()
}

/// One progress line that never exceeds `width` columns.
pub fn progress(done: u64, total: u64, rate: f64, path: &str, width: usize) -> String {
    let mut line = format!("{}  {}/s", bar(done, total, width), size(rate as u64));
    if width >= NARROW && rate >= 1.0 && done < total {
        let left = (total - done) as f64 / rate;
        line.push_str(&format!("  ETA {}", clock(left.ceil() as u64)));
    }
    finish(line, path, width)
}

/// The same line with a state in place of the speed, such as a stall.
pub fn status(done: u64, total: u64, state: &str, path: &str, width: usize) -> String {
    let line = format!("{}  {state}", bar(done, total, width));
    finish(line, path, width)
}

/// The average speed of one session: only the bytes it moved, not the ones a
/// resume found already there.
pub fn session_rate(done: u64, resumed: u64, elapsed: Duration) -> f64 {
    done.saturating_sub(resumed) as f64 / elapsed.as_secs_f64().max(0.001)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_counts() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(999), "999 B");
        assert_eq!(size(1000), "1.0 kB");
        assert_eq!(size(412_000_000), "412 MB");
        assert_eq!(size(2_100_000), "2.1 MB");
        assert_eq!(count(1, "file"), "1 file");
        assert_eq!(count(2, "file"), "2 files");
        assert_eq!(clock(3723), "1:02:03");
    }

    #[test]
    fn progress_fits_40_columns_and_drops_the_eta_first() {
        let narrow = progress(1, 1 << 40, 999_000_000.0, "direct", 40);
        assert!(narrow.chars().count() <= 40, "{narrow}");
        assert!(narrow.ends_with("direct") && !narrow.contains("ETA"));
        assert!(progress(1, 100, 1.0, "relay", 80).contains("ETA 1:39"));
    }

    #[test]
    fn a_stall_replaces_the_speed_on_the_same_line() {
        let line = status(38, 100, "stalled 10 s", "relay", 40);
        assert!(line.ends_with("38%  stalled 10 s  relay"), "{line}");
        assert!(line.chars().count() <= 40);
    }

    #[test]
    fn speed_is_averaged_over_a_window_and_silence_is_noticed() {
        let start = Instant::now();
        let at = |s| start + Duration::from_secs(s);
        let mut meter = Meter::default();
        meter.update(at(0), 0);
        // Bytes in bursts: the speed stays steady instead of dropping to zero.
        for s in 1..=20 {
            let (rate, stalled) = meter.update(at(s), (s / 2) * 2000);
            assert!(s < 6 || (800.0..=1200.0).contains(&rate), "{s}: {rate}");
            assert_eq!(stalled, None);
        }
        assert_eq!(meter.update(at(29), 20_000).1, None);
        let (rate, stalled) = meter.update(at(30), 20_000);
        assert_eq!((rate, stalled), (0.0, Some(Duration::from_secs(10))));
        assert_eq!(meter.update(at(31), 21_000).1, None);
    }

    #[test]
    fn long_names_are_shortened_in_the_middle() {
        assert_eq!(shorten("abcdefghij", 7), "abc…hij");
        assert_eq!(shorten("short", 7), "short");
    }

    #[test]
    fn a_resumed_session_is_timed_by_the_bytes_it_moved() {
        let ten = Duration::from_secs(10);
        // 210 MB in all, 130 MB already there: 80 MB in 10 s, not 210 MB.
        assert_eq!(session_rate(210_000_000, 130_000_000, ten), 8_000_000.0);
        assert_eq!(session_rate(100_000_000, 0, ten), 10_000_000.0);
        // Nothing moved, nothing divided by zero.
        assert_eq!(session_rate(5, 9, ten), 0.0);
    }
}
