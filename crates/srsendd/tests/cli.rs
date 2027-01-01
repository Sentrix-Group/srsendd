//! `srsendd send` as a program.
#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};

/// A folder with a file and a link in it. The link is left out with a warning.
fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("srsendd-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("send")).unwrap();
    std::fs::write(dir.join("send/a.txt"), b"hello").unwrap();
    std::os::unix::fs::symlink("a.txt", dir.join("send/link")).unwrap();
    dir
}

fn send(dir: &std::path::Path) -> Child {
    Command::new(env!("CARGO_BIN_EXE_srsendd"))
        .args(["--json", "--relay", "off", "--no-port-mapping", "send"])
        .arg(dir.join("send"))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Reads until the ticket is out. The lines are never shown: a ticket is a secret.
fn waits(out: &mut impl BufRead) -> bool {
    out.lines()
        .map_while(Result::ok)
        .any(|line| line.contains("\"event\":\"offer\""))
}

#[test]
fn a_warning_with_the_error_output_closed_does_not_end_the_send() {
    let dir = folder("closed");
    let mut child = send(&dir);
    // Nobody reads the warnings any more, as after `2>&1 | head -1`.
    drop(child.stderr.take());
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let waiting = waits(&mut out);
    let ended = if waiting {
        let _ = child.kill();
        None
    } else {
        child.wait().ok().and_then(|status| status.code())
    };
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(waiting, "ended before the ticket, exit code {ended:?}");
}
