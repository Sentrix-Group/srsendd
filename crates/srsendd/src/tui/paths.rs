//! Paths as a terminal hands them over after a file is dropped or pasted.
//!
//! Terminals differ: Windows Terminal and PowerShell quote a path that has
//! spaces (PowerShell also puts `& ` in front), macOS Terminal and most Linux
//! terminals escape each space with a backslash, some paste a `file://` address
//! with percent codes, and several files arrive on one line. On Windows a paste
//! can arrive as key presses, which ends up as the same line.

use std::path::PathBuf;

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push(h * 16 + l);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn from_uri(token: &str) -> String {
    match token.strip_prefix("file://") {
        // file:///home/x or file://localhost/home/x; on Windows file:///C:/x
        Some(rest) => {
            let rest = rest.strip_prefix("localhost").unwrap_or(rest);
            let path = percent_decode(rest);
            if cfg!(windows) {
                path.trim_start_matches('/').to_string()
            } else {
                path
            }
        }
        None => token.to_string(),
    }
}

/// The paths on a line, in order. A line that is one existing path, spaces and
/// all, is that path; otherwise it is split into quoted or escaped words.
pub fn parse(line: &str, exists: impl Fn(&std::path::Path) -> bool) -> Vec<PathBuf> {
    let mut line = line.trim();
    if let Some(rest) = line.strip_prefix("& ") {
        line = rest.trim_start();
    }
    if line.is_empty() || line == "&" {
        return Vec::new();
    }
    let whole = from_uri(line.trim_matches(|c| c == '"' || c == '\'').trim());
    if exists(std::path::Path::new(&whole)) {
        return vec![PathBuf::from(whole)];
    }
    let mut paths = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => current.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                started = true;
            }
            // `\ ` is a space of the name, not a gap, off Windows where `\` is a separator.
            (None, '\\')
                if !cfg!(windows)
                    && chars
                        .peek()
                        .is_some_and(|n| *n == ' ' || *n == '\'' || *n == '"' || *n == '\\') =>
            {
                current.push(chars.next().unwrap_or(' '));
                started = true;
            }
            (None, c) if c.is_whitespace() => {
                if started {
                    paths.push(PathBuf::from(from_uri(&std::mem::take(&mut current))));
                    started = false;
                }
            }
            (None, c) => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        paths.push(PathBuf::from(from_uri(&current)));
    }
    paths
}

/// The folder a person meant, from its start: `~` is the home folder, and a
/// path without its start is below the folder the program runs in now. Stored
/// as typed, such a path would be another folder on each start.
pub fn whole(path: PathBuf, home: Option<PathBuf>) -> PathBuf {
    let path = match (path.strip_prefix("~"), home) {
        (Ok(rest), Some(home)) if rest.as_os_str().is_empty() => home,
        (Ok(rest), Some(home)) => home.join(rest),
        _ => path,
    };
    std::path::absolute(&path).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn p(line: &str) -> Vec<String> {
        parse(line, |_| false)
            .iter()
            .map(|p| p.display().to_string())
            .collect()
    }

    #[test]
    fn one_plain_path() {
        assert_eq!(p("/home/me/a.txt"), ["/home/me/a.txt"]);
    }

    #[test]
    fn quotes_and_the_powershell_prefix_are_taken_off() {
        assert_eq!(
            p(r#""C:\Users\Me\My File.zip""#),
            [r"C:\Users\Me\My File.zip"]
        );
        assert_eq!(
            p(r#"& 'C:\Users\Me\My File.zip'"#),
            [r"C:\Users\Me\My File.zip"]
        );
    }

    #[test]
    fn several_files_on_one_line() {
        assert_eq!(
            p(r#""C:\a b.txt" "C:\c.txt" C:\d.txt"#),
            [r"C:\a b.txt", r"C:\c.txt", r"C:\d.txt"]
        );
        assert_eq!(p("'/x/a b' /x/c"), ["/x/a b", "/x/c"]);
    }

    #[cfg(not(windows))]
    #[test]
    fn escaped_spaces_stay_in_the_name() {
        assert_eq!(
            p(r"/home/me/my\ photo\ 1.jpg /home/me/b.txt"),
            ["/home/me/my photo 1.jpg", "/home/me/b.txt"]
        );
        assert_eq!(p(r"/home/me/it\'s.txt"), ["/home/me/it's.txt"]);
    }

    #[cfg(not(windows))]
    #[test]
    fn a_file_address_is_decoded() {
        assert_eq!(p("file:///home/me/my%20file.txt"), ["/home/me/my file.txt"]);
        assert_eq!(p("file://localhost/tmp/a%25b"), ["/tmp/a%b"]);
    }

    #[test]
    fn a_line_that_is_one_existing_path_with_spaces_is_that_path() {
        let found = parse("/home/me/my file.txt", |q| {
            q == Path::new("/home/me/my file.txt")
        });
        assert_eq!(found, [PathBuf::from("/home/me/my file.txt")]);
    }

    #[test]
    fn nothing_is_nothing() {
        assert!(p("   ").is_empty());
        assert!(p("& ").is_empty());
    }
}
