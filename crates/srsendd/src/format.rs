//! Units, truncation and the progress line.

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

/// One progress line that never exceeds `width` columns.
pub fn progress(done: u64, total: u64, rate: f64, path: &str, width: usize) -> String {
    let part = if total == 0 {
        1.0
    } else {
        done as f64 / total as f64
    };
    let narrow = width < NARROW;
    let cells = if narrow { 10 } else { 24 };
    let full = (part * cells as f64) as usize;
    let bar: String = (0..cells)
        .map(|i| if i < full { '█' } else { '░' })
        .collect();
    let mut line = format!(
        "{bar} {:>3}%  {}/s",
        (part * 100.0) as u64,
        size(rate as u64)
    );
    if !narrow && rate >= 1.0 && done < total {
        let left = (total - done) as f64 / rate;
        line.push_str(&format!("  ETA {}", clock(left.ceil() as u64)));
    }
    if !path.is_empty() {
        line.push_str("  ");
        line.push_str(path);
    }
    line.chars().take(width).collect()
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
    fn long_names_are_shortened_in_the_middle() {
        assert_eq!(shorten("abcdefghij", 7), "abc…hij");
        assert_eq!(shorten("short", 7), "short");
    }
}
