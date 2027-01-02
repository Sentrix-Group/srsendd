//! Names that look different on different systems still arrive as they were,
//! or under a new name, and never overwrite anything.

mod common;

use common::*;
use std::collections::BTreeSet;
use std::path::Path;

trait Yes {
    fn tap_yes(self) -> Self;
}

impl Yes for Running {
    fn tap_yes(mut self) -> Self {
        self.wait_for("Accept? [y/N]");
        self.answer("y");
        self
    }
}

fn names(dir: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(next) = stack.pop() {
        for entry in std::fs::read_dir(&next).unwrap() {
            let entry = entry.unwrap();
            let relative = entry.path().strip_prefix(dir).unwrap().to_path_buf();
            if entry.file_type().unwrap().is_dir() {
                stack.push(entry.path());
            } else {
                found.insert(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found
}

#[test]
fn unicode_long_and_dotted_names_arrive_as_they_were() {
    let s = Sandbox::new("names");
    // Decomposed, as a Mac or a keyboard may make it: it arrives composed.
    let decomposed = "re\u{301}sume\u{301}.txt";
    let composed = "r\u{e9}sum\u{e9}.txt";
    let long = format!("{}.txt", "n".repeat(100));
    let list = [
        "top/\u{65e5}\u{672c}\u{8a9e}.txt".to_string(),
        "top/emoji \u{1f600}.txt".to_string(),
        "top/two  spaces  here.txt".to_string(),
        "top/.hidden".to_string(),
        "top/-dash first".to_string(),
        "top/UPPER.TXT".to_string(),
        format!("top/{decomposed}"),
        format!("top/{long}"),
        "top/a/b/c/d/e/f/deep.txt".to_string(),
    ];
    for (i, name) in list.iter().enumerate() {
        s.file(&format!("src/{name}"), 100 + i);
    }
    let top = s.path("src/top");
    let (send, ticket) = sender(&s, &[top.as_os_str()]);
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("VERIFIED"), "{out}");
    assert_eq!(send.finish().0, 0);

    let found = names(&s.path("out"));
    let expected: BTreeSet<String> = list
        .iter()
        .map(|n| n.replace(decomposed, composed))
        .collect();
    assert_eq!(found, expected);
    for (i, name) in list.iter().enumerate() {
        let name = name.replace(decomposed, composed);
        let got = std::fs::read(s.path(&format!("out/{name}"))).unwrap();
        assert_eq!(got, noise(100 + i), "{name}");
    }
}

/// Two names that differ only in case: one system keeps both, another makes the
/// second `case (1).txt`. Nothing is lost on either.
#[test]
fn names_that_differ_only_in_case_do_not_overwrite_each_other() {
    let s = Sandbox::new("case");
    let upper = s.file("src/one/Case.txt", 10);
    let lower = s.file("src/two/case.txt", 20);
    let (send, ticket) = sender(&s, &[upper.as_os_str(), lower.as_os_str()]);
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(send.finish().0, 0);
    let found = names(&s.path("out"));
    assert_eq!(found.len(), 2, "{found:?}");
    let sizes: BTreeSet<usize> = found
        .iter()
        .map(|n| std::fs::read(s.path(&format!("out/{n}"))).unwrap().len())
        .collect();
    assert_eq!(sizes, BTreeSet::from([10, 20]));
}

/// Two folders that differ only in case, each with a file of the same name: one
/// system keeps two folders, another makes one folder of them and the second
/// file `a (1).txt`. Both files arrive whole on either.
#[test]
fn folders_that_differ_only_in_case_keep_both_files() {
    let s = Sandbox::new("case-folders");
    s.file("src/one/Dir/a.txt", 10);
    s.file("src/two/dir/a.txt", 20);
    let (upper, lower) = (s.path("src/one/Dir"), s.path("src/two/dir"));
    let (send, ticket) = sender(&s, &[upper.as_os_str(), lower.as_os_str()]);
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(send.finish().0, 0);
    let found = names(&s.path("out"));
    assert_eq!(found.len(), 2, "{found:?}");
    let sizes: BTreeSet<usize> = found
        .iter()
        .map(|n| std::fs::read(s.path(&format!("out/{n}"))).unwrap().len())
        .collect();
    assert_eq!(sizes, BTreeSet::from([10, 20]));
}
