//! Putting the link on the clipboard, whole.
//!
//! A terminal cannot select text that wraps over several rows of a full screen
//! program without the line breaks, so the screen copies it for the person: by
//! the terminal's own clipboard sequence (OSC 52, which also works over SSH in
//! most terminals) and by the system's clipboard program where there is one.

use std::io::Write;
use std::process::{Command, Stdio};

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(B64[(n >> 18) as usize & 63] as char);
        out.push(B64[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// The sequence that asks the terminal to copy `text`.
pub fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

pub fn copy(text: &str) {
    let mut out = std::io::stdout();
    let _ = out.write_all(osc52(text).as_bytes());
    let _ = out.flush();
    let text = text.to_string();
    // A program of the system, if there is one. Quietly: this is a convenience.
    std::thread::spawn(move || {
        helpers(
            &[
                ("wl-copy", &[]),
                ("xclip", &["-selection", "clipboard"]),
                ("xsel", &["-ib"]),
                ("pbcopy", &[]),
                ("clip.exe", &[]),
            ],
            &text,
        );
    });
}

/// Gives `text` to the first of these programs that takes it.
fn helpers(candidates: &[(&str, &[&str])], text: &str) {
    for (program, args) in candidates {
        let Ok(mut child) = Command::new(program)
            .args(*args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        // One that is there and cannot copy, as wl-copy without Wayland, is
        // followed by the next.
        if child.wait().is_ok_and(|status| status.success()) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_standard_examples() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn the_sequence_carries_the_whole_link() {
        let link = "https://srsendd.com/r/#srs2endpointabc";
        let seq = osc52(link);
        assert!(seq.starts_with("\x1b]52;c;") && seq.ends_with('\x07'));
        assert!(seq.contains(&base64(link.as_bytes())));
    }

    #[cfg(unix)]
    #[test]
    fn a_helper_that_fails_is_followed_by_the_next() {
        let file = std::env::temp_dir().join(format!("srsendd-clip-{}", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let write = format!("cat > '{}'", file.display());
        helpers(&[("false", &[]), ("sh", &["-c", &write])], "the link");
        let got = std::fs::read_to_string(&file).unwrap_or_default();
        let _ = std::fs::remove_file(&file);
        assert_eq!(got, "the link");
    }
}
