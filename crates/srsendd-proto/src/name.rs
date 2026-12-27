//! Validation of names and text received from a peer.

use alloc::string::String;
use core::fmt::Write as _;

use unicode_normalization::UnicodeNormalization;

use crate::limits::{MAX_COMPONENT, MAX_DEPTH, MAX_PATH};

/// Why a name is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    /// Nothing, or an empty component such as in `a//b`.
    Empty,
    /// Starts at the filesystem root.
    Absolute,
    /// `.` or `..`.
    Traversal,
    /// A drive letter, a backslash or a character Windows does not allow.
    Character,
    /// A control character or a bidirectional override.
    Control,
    /// A device name reserved by Windows, such as `CON` or `LPT1`.
    Reserved,
    /// A trailing dot or space, which Windows removes silently.
    Trailing,
    /// Longer or deeper than the limits.
    TooLong,
    /// Ends in the suffix srsendd uses for partial files.
    PartSuffix,
}

impl core::fmt::Display for NameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Empty => "empty name",
            Self::Absolute => "absolute path",
            Self::Traversal => "path traversal",
            Self::Character => "drive letter or a character Windows does not allow",
            Self::Control => "control or text direction character",
            Self::Reserved => "name reserved by Windows",
            Self::Trailing => "trailing dot or space",
            Self::TooLong => "name too long",
            Self::PartSuffix => "name ends in .srsendd.part",
        })
    }
}

impl core::error::Error for NameError {}

/// Suffix of a file that is not complete yet.
pub const PART_SUFFIX: &str = ".srsendd.part";

/// Characters that change the direction of the text around them.
fn is_direction(c: char) -> bool {
    matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Characters that take no room on the screen: a name made of them would
/// look like no name at all.
fn is_unseen(c: char) -> bool {
    matches!(
        c,
        '\u{00ad}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}'
    )
}

fn is_reserved(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ');
    let is = |name: &str| stem.eq_ignore_ascii_case(name);
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"]
        .iter()
        .any(|n| is(n))
    {
        return true;
    }
    let mut chars = stem.chars();
    let prefix: String = chars.by_ref().take(3).collect();
    let rest = chars.as_str();
    (prefix.eq_ignore_ascii_case("COM") || prefix.eq_ignore_ascii_case("LPT"))
        && rest.chars().count() == 1
        && rest
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '¹' | '²' | '³'))
}

/// Checks a relative path with `/` separators and returns it in NFC.
///
/// The result is safe to join to an output directory on every platform: no
/// component can leave it or name a device.
pub fn path(raw: &str) -> Result<String, NameError> {
    if raw.len() > MAX_PATH * 3 {
        return Err(NameError::TooLong);
    }
    let name: String = raw.nfc().collect();
    if name.len() > MAX_PATH {
        return Err(NameError::TooLong);
    }
    if name.starts_with('/') {
        return Err(NameError::Absolute);
    }
    let mut depth = 0;
    for part in name.split('/') {
        depth += 1;
        if part.is_empty() {
            return Err(NameError::Empty);
        }
        if part == "." || part == ".." {
            return Err(NameError::Traversal);
        }
        if part.chars().any(|c| c.is_control() || is_direction(c)) {
            return Err(NameError::Control);
        }
        if part.contains(['\\', ':', '<', '>', '"', '|', '?', '*']) {
            return Err(NameError::Character);
        }
        if part.ends_with(['.', ' ']) {
            return Err(NameError::Trailing);
        }
        if is_reserved(part) {
            return Err(NameError::Reserved);
        }
        if part.len() > MAX_COMPONENT {
            return Err(NameError::TooLong);
        }
        if part.to_ascii_lowercase().ends_with(PART_SUFFIX) {
            return Err(NameError::PartSuffix);
        }
    }
    if depth > MAX_DEPTH {
        return Err(NameError::TooLong);
    }
    Ok(name)
}

/// The name of a device as it may be sent and shown: without control and
/// direction characters, on one line, with single spaces, and at most
/// [`MAX_DEVICE_NAME`](crate::limits::MAX_DEVICE_NAME) characters. `None`
/// when nothing is left. Both sides use it: for the name they send and for
/// the name they were sent.
pub fn device(text: &str) -> Option<String> {
    let mut name = String::new();
    let mut count = 0;
    // A space is written only before the next thing that stays.
    let mut space = false;
    for c in text.chars() {
        if c.is_whitespace() {
            space = count > 0;
        } else if !c.is_control() && !is_direction(c) && !is_unseen(c) {
            if space {
                if count + 1 >= crate::limits::MAX_DEVICE_NAME {
                    break;
                }
                name.push(' ');
                count += 1;
                space = false;
            }
            if count >= crate::limits::MAX_DEVICE_NAME {
                break;
            }
            name.push(c);
            count += 1;
        }
    }
    (!name.is_empty()).then_some(name)
}

/// [`device`] for the bytes of a greeting. Bytes that are not UTF-8, or far
/// more of them than a name can have, are no name.
pub fn device_from(bytes: &[u8]) -> Option<String> {
    if bytes.len() > crate::limits::MAX_DEVICE_NAME * 16 {
        return None;
    }
    device(core::str::from_utf8(bytes).ok()?)
}

/// Makes peer text safe to print: control and direction characters become
/// visible escapes. With `multiline`, newlines and tabs are kept.
pub fn escape(text: &str, multiline: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if multiline && (c == '\n' || c == '\t') {
            out.push(c);
        } else if c.is_control() || is_direction(c) || matches!(c, '\u{2028}' | '\u{2029}') {
            let _ = write!(out, "\\u{{{:x}}}", u32::from(c));
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_name_is_cleaned_and_cut() {
        use alloc::{format, vec};
        assert_eq!(device("Pixel 8").as_deref(), Some("Pixel 8"));
        assert_eq!(
            device("  Linux\tcomputer \n").as_deref(),
            Some("Linux computer")
        );
        // Control and direction characters go, also the ones that would turn
        // the text after the name around.
        assert_eq!(
            device("a\u{1b}[31mb\u{202e}c\u{2066}d\u{0}").as_deref(),
            Some("a[31mbcd")
        );
        assert_eq!(
            device("line one\u{2028}line two").as_deref(),
            Some("line one line two")
        );
        // Characters are counted, not bytes.
        let long = "\u{e9}".repeat(40);
        assert_eq!(device(&long).unwrap().chars().count(), 32);
        assert_eq!(
            device(&format!("{}  b", "a".repeat(31))).as_deref(),
            Some("a".repeat(31).as_str())
        );
        // Characters without a width go too: a name of only those is no name.
        assert_eq!(
            device("a\u{200b}b\u{200c}c\u{200d}d\u{2060}e\u{feff}f\u{ad}g").as_deref(),
            Some("abcdefg")
        );
        for nothing in [
            "",
            "   ",
            "\u{202e}\u{200f}",
            "\n",
            "\u{200b}",
            "\u{200b}\u{200c}\u{200d}\u{2060}\u{feff}\u{ad}",
            " \u{feff} \u{200d} ",
        ] {
            assert_eq!(device(nothing), None);
        }
        assert_eq!(device_from(b"Mac").as_deref(), Some("Mac"));
        assert_eq!(device_from(&[0xff, 0xfe]), None);
        assert_eq!(device_from(&vec![b'a'; 4096]), None);
    }

    #[test]
    fn accepts_ordinary_names() {
        for ok in [
            "a",
            "photos/2026/IMG_0001.jpg",
            "laporan akhir.pdf",
            ".env",
            "com",
            "COM10",
            "conf.ini",
        ] {
            assert_eq!(path(ok).as_deref(), Ok(ok));
        }
    }

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        assert_eq!(path("../x"), Err(NameError::Traversal));
        assert_eq!(path("a/../../x"), Err(NameError::Traversal));
        assert_eq!(path("a/./x"), Err(NameError::Traversal));
        assert_eq!(path("/etc/passwd"), Err(NameError::Absolute));
        assert_eq!(path("a//b"), Err(NameError::Empty));
        assert_eq!(path(""), Err(NameError::Empty));
    }

    #[test]
    fn rejects_drive_letters_and_backslashes() {
        for bad in [
            "C:/x",
            "c:x",
            "..\\x",
            "\\\\server\\share",
            "a:stream",
            "a|b",
        ] {
            assert_eq!(path(bad), Err(NameError::Character), "{bad}");
        }
    }

    #[test]
    fn rejects_windows_reserved_names() {
        for bad in [
            "CON", "con.txt", "a/NUL", "Com1", "lpt9.log", "AUX .c", "COM¹",
        ] {
            assert_eq!(path(bad), Err(NameError::Reserved), "{bad}");
        }
        assert_eq!(path("a."), Err(NameError::Trailing));
        assert_eq!(path("a "), Err(NameError::Trailing));
    }

    #[test]
    fn rejects_control_characters_and_rtlo() {
        for bad in [
            "a\0b",
            "a\nb",
            "a\x1b[2J",
            "photo\u{202e}gpj.exe",
            "a\u{2066}b",
        ] {
            assert_eq!(path(bad), Err(NameError::Control), "{bad:?}");
        }
    }

    #[test]
    fn normalizes_to_nfc() {
        assert_eq!(path("cafe\u{301}").as_deref(), Ok("café"));
    }

    #[test]
    fn rejects_long_names_and_part_files() {
        assert_eq!(
            path(&"a".repeat(MAX_COMPONENT + 1)),
            Err(NameError::TooLong)
        );
        assert_eq!(
            path(&"a/".repeat(MAX_DEPTH).repeat(2)),
            Err(NameError::Empty)
        );
        assert_eq!(
            path(&["a"; MAX_DEPTH + 1].join("/")),
            Err(NameError::TooLong)
        );
        assert_eq!(path("x.SRSENDD.PART"), Err(NameError::PartSuffix));
    }

    #[test]
    fn escape_removes_terminal_control() {
        assert_eq!(escape("\x1b[31mred\x07", false), "\\u{1b}[31mred\\u{7}");
        assert_eq!(escape("a\u{202e}b\u{9b}", false), "a\\u{202e}b\\u{9b}");
        assert_eq!(escape("a\nb", false), "a\\u{a}b");
        assert_eq!(escape("a\nb\r", true), "a\nb\\u{d}");
    }
}
