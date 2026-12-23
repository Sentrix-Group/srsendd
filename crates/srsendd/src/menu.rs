//! The small menu shown when the program starts with no arguments in a
//! terminal, which is what a double click on Windows gives.
//!
//! Scripts and `--json` never reach it: it needs a terminal on both stdin and
//! stdout.

use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// What the person chose.
#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    Send(Vec<PathBuf>),
    Receive { ticket: String, out: PathBuf },
    Quit,
}

/// One choice from the menu line: "1", "s", "send" and so on.
#[derive(Debug, PartialEq, Eq)]
enum Pick {
    Send,
    Receive,
    Quit,
}

fn pick(line: &str) -> Option<Pick> {
    match line.trim().to_ascii_lowercase().as_str() {
        "1" | "s" | "send" => Some(Pick::Send),
        "2" | "r" | "receive" | "recv" => Some(Pick::Receive),
        "3" | "q" | "quit" | "exit" => Some(Pick::Quit),
        _ => None,
    }
}

/// A path as a terminal gives it after a file is dragged in: surrounded by
/// quotes when it has spaces, and in PowerShell prefixed with `& `.
pub fn clean_path(line: &str) -> Option<PathBuf> {
    let mut s = line.trim();
    if let Some(rest) = s.strip_prefix("& ") {
        s = rest.trim_start();
    }
    let s = s.trim_matches(|c| c == '"' || c == '\'').trim();
    (!s.is_empty()).then(|| PathBuf::from(s))
}

/// Several dragged files arrive on one line, each quoted when it needs it.
pub fn split_paths(line: &str) -> Vec<PathBuf> {
    let mut line = line.trim();
    if let Some(rest) = line.strip_prefix("& ") {
        line = rest.trim_start();
    }
    let mut paths = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => current.push(c),
            (None, '"' | '\'') => quote = Some(c),
            (None, c) if c.is_whitespace() => {
                if !current.is_empty() {
                    paths.push(PathBuf::from(std::mem::take(&mut current)));
                }
            }
            (None, c) => current.push(c),
        }
    }
    if !current.is_empty() {
        paths.push(PathBuf::from(current));
    }
    paths
}

/// Where a received file goes when the person was not asked: Downloads when it
/// exists, else the folder the program was started in.
pub fn default_out(home: Option<&Path>) -> PathBuf {
    match home.map(|h| h.join("Downloads")) {
        Some(d) if d.is_dir() => d,
        _ => PathBuf::from("."),
    }
}

fn ask(input: &mut impl BufRead, out: &mut impl Write, prompt: &str) -> Option<String> {
    let _ = write!(out, "{prompt}");
    let _ = out.flush();
    let mut line = String::new();
    match input.read_line(&mut line) {
        Ok(0) | Err(_) => None,
        Ok(_) => Some(line),
    }
}

/// Shows the menu until something usable is chosen. `exists` tells whether a
/// path is there, so that a typo is caught before anything starts.
pub fn run(
    input: &mut impl BufRead,
    out: &mut impl Write,
    home: Option<&Path>,
    exists: impl Fn(&Path) -> bool,
) -> Choice {
    let _ = writeln!(out, "srsendd: send files straight to another device\n");
    loop {
        let _ = writeln!(out, "  1  Send   (type a file or folder, or drag it in)");
        let _ = writeln!(out, "  2  Receive (paste a ticket)");
        let _ = writeln!(out, "  3  Quit\n");
        let Some(line) = ask(input, out, "Choose 1, 2 or 3: ") else {
            return Choice::Quit;
        };
        match pick(&line) {
            Some(Pick::Quit) => return Choice::Quit,
            Some(Pick::Send) => loop {
                let Some(line) = ask(input, out, "File or folder (empty to go back): ") else {
                    return Choice::Quit;
                };
                if line.trim().is_empty() {
                    break;
                }
                let paths = split_paths(&line);
                // A path with spaces typed without quotes is one path.
                let paths = if paths.iter().all(|p| exists(p)) {
                    paths
                } else {
                    clean_path(&line).into_iter().collect()
                };
                match paths.iter().find(|p| !exists(p)) {
                    None if !paths.is_empty() => return Choice::Send(paths),
                    Some(missing) => {
                        let _ = writeln!(out, "Cannot find {}\n", missing.display());
                    }
                    None => {}
                }
            },
            Some(Pick::Receive) => {
                let Some(line) = ask(input, out, "Ticket (empty to go back): ") else {
                    return Choice::Quit;
                };
                let ticket = line.trim().trim_matches(|c| c == '"' || c == '\'').trim();
                if ticket.is_empty() {
                    continue;
                }
                return Choice::Receive {
                    ticket: ticket.to_string(),
                    out: default_out(home),
                };
            }
            None => {
                let _ = writeln!(out, "Type 1, 2 or 3.\n");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn go(input: &str, exists: impl Fn(&Path) -> bool) -> (Choice, String) {
        let mut shown = Vec::new();
        let choice = run(
            &mut Cursor::new(input.to_string()),
            &mut shown,
            None,
            exists,
        );
        (choice, String::from_utf8(shown).unwrap())
    }

    #[test]
    fn a_dragged_in_path_loses_its_quotes_and_the_powershell_prefix() {
        assert_eq!(
            clean_path("  \"C:\\Users\\me\\My Files\\a.zip\"  "),
            Some(PathBuf::from("C:\\Users\\me\\My Files\\a.zip"))
        );
        assert_eq!(
            clean_path("& 'C:\\a b\\c.txt'"),
            Some(PathBuf::from("C:\\a b\\c.txt"))
        );
        assert_eq!(clean_path("   "), None);
    }

    #[test]
    fn several_dragged_files_are_split_where_quotes_allow() {
        assert_eq!(
            split_paths("\"C:\\a b\\1.txt\" C:\\2.txt 'C:\\c d\\3.txt'"),
            vec![
                PathBuf::from("C:\\a b\\1.txt"),
                PathBuf::from("C:\\2.txt"),
                PathBuf::from("C:\\c d\\3.txt")
            ]
        );
    }

    #[test]
    fn send_returns_the_files_and_asks_again_for_one_that_is_not_there() {
        let (choice, shown) = go("1\nnope.txt\n\"a b.txt\"\n", |p| p == Path::new("a b.txt"));
        assert_eq!(choice, Choice::Send(vec![PathBuf::from("a b.txt")]));
        assert!(shown.contains("Cannot find nope.txt"));
    }

    #[test]
    fn an_unquoted_path_with_spaces_is_one_path() {
        let (choice, _) = go("send\nmy photos/a b.txt\n", |p| {
            p == Path::new("my photos/a b.txt")
        });
        assert_eq!(
            choice,
            Choice::Send(vec![PathBuf::from("my photos/a b.txt")])
        );
    }

    #[test]
    fn receive_takes_the_pasted_ticket() {
        let (choice, _) = go("2\n  srs2endpointABC \n", |_| true);
        assert_eq!(
            choice,
            Choice::Receive {
                ticket: "srs2endpointABC".into(),
                out: PathBuf::from(".")
            }
        );
    }

    #[test]
    fn quit_a_closed_input_and_a_wrong_key() {
        assert_eq!(go("3\n", |_| true).0, Choice::Quit);
        assert_eq!(go("", |_| true).0, Choice::Quit);
        let (choice, shown) = go("x\nq\n", |_| true);
        assert_eq!(choice, Choice::Quit);
        assert!(shown.contains("Type 1, 2 or 3."));
    }

    #[test]
    fn going_back_from_an_empty_answer_shows_the_menu_again() {
        let (choice, shown) = go("1\n\n2\n\nq\n", |_| true);
        assert_eq!(choice, Choice::Quit);
        assert_eq!(shown.matches("Choose 1, 2 or 3").count(), 3);
    }
}
