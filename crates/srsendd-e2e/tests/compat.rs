//! An older build against this one, in both directions. Set `SRSENDD_OLD_BIN`
//! to that build's `srsendd`; without it these tests do nothing, apart from
//! the one about a ticket of a version that is not known yet. The oldest build
//! still supported is the released 0.1.0, which reads version 1 and version 2
//! tickets.

mod common;

use std::path::PathBuf;
use std::process::Command;
use std::time::Duration;

use common::{Running, Sandbox};
use iroh::{EndpointAddr, EndpointId, TransportAddr};
use iroh_tickets::{Ticket, endpoint::EndpointTicket};
use srsendd_proto::ticket::{Parsed, parse};

const SIZE: usize = 96 * 1024 * 1024;

fn old() -> Option<PathBuf> {
    std::env::var_os("SRSENDD_OLD_BIN").map(PathBuf::from)
}

/// The ticket of a running sender, from its `--json` output.
fn ticket_of(send: &Running) -> String {
    let out = send.wait_for("\"ticket\":\"");
    out.split("\"ticket\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string()
}

/// What an old receiver can read: the same sender in a version 1 ticket.
fn as_version_1(ticket: &str) -> String {
    let Ok(Parsed::Current(a)) = parse(ticket) else {
        panic!("not version 2");
    };
    let addr = EndpointAddr::from_parts(
        EndpointId::from_bytes(&a.id).unwrap(),
        a.addrs.iter().map(|s| TransportAddr::Ip(*s)),
    );
    format!("srs1{}", Ticket::encode_string(&EndpointTicket::new(addr)))
}

fn sender(binary: &std::path::Path, s: &Sandbox, src: &std::path::Path) -> (Running, String) {
    let mut c = Command::new(binary);
    c.current_dir(&s.0)
        .env("HOME", s.path("home-send"))
        .env("XDG_DATA_HOME", s.path("data-send"))
        .env("XDG_STATE_HOME", s.path("state-send"))
        .args(["--json", "send"])
        .arg(src);
    let send = Running::start(c);
    let ticket = ticket_of(&send);
    (send, ticket)
}

fn receiver(binary: &std::path::Path, s: &Sandbox, ticket: &str, answer: bool) -> Running {
    let mut c = Command::new(binary);
    c.current_dir(&s.0)
        .env("HOME", s.path("home-recv"))
        .env("XDG_DATA_HOME", s.path("data-recv"))
        .env("XDG_STATE_HOME", s.path("state-recv"))
        .arg("recv")
        .arg(ticket)
        .arg("--out")
        .arg(s.path("out"));
    if answer {
        c.arg("--yes");
    }
    Running::start(c)
}

fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
    std::fs::read(a).unwrap() == std::fs::read(b).unwrap()
}

fn each_way(run: impl Fn(&str, &std::path::Path, &std::path::Path, &Sandbox)) {
    let Some(old) = old() else { return };
    let new = common::bin().to_path_buf();
    for (name, sender, receiver) in [("old-to-new", &old, &new), ("new-to-old", &new, &old)] {
        let s = Sandbox::new(&format!("compat-{name}"));
        let _ = s.file("src/a.bin", SIZE);
        run(name, sender, receiver, &s);
    }
}

#[test]
fn a_transfer_works_between_an_old_and_a_new_build() {
    each_way(|name, sender_bin, receiver_bin, s| {
        let src = s.path("src/a.bin");
        let (send, ticket) = sender(sender_bin, s, &src);
        let ticket = if ticket.starts_with("srs2") {
            as_version_1(&ticket)
        } else {
            ticket
        };
        let (code, out) = receiver(receiver_bin, s, &ticket, true).finish();
        assert_eq!(code, 0, "{name}: {out}");
        let (code, out) = send.finish();
        assert_eq!(code, 0, "{name}: {out}");
        assert!(same(&src, &s.path("out/a.bin")), "{name}");
    });
}

/// The new build sends the name of its device in its greeting. The old build
/// does not know the key: it must go on as before, and it sends no name back.
#[test]
fn a_device_name_does_not_disturb_an_old_build() {
    let Some(old) = old() else { return };
    let new = common::bin().to_path_buf();
    for (name, sender_bin, receiver_bin) in [("old-to-new", &old, &new), ("new-to-old", &new, &old)]
    {
        let s = Sandbox::new(&format!("compat-name-{name}"));
        let src = s.file("src/a.bin", 1024 * 1024);
        let mut c = Command::new(sender_bin);
        c.current_dir(&s.0)
            .env("HOME", s.path("home-send"))
            .env("XDG_DATA_HOME", s.path("data-send"))
            .env("XDG_STATE_HOME", s.path("state-send"));
        if name == "new-to-old" {
            c.args(["--name", "The new one"]);
        }
        c.args(["--json", "send"]).arg(&src);
        let send = Running::start(c);
        let ticket = ticket_of(&send);
        let ticket = if ticket.starts_with("srs2") {
            as_version_1(&ticket)
        } else {
            ticket
        };
        let mut c = Command::new(receiver_bin);
        c.current_dir(&s.0)
            .env("HOME", s.path("home-recv"))
            .env("XDG_DATA_HOME", s.path("data-recv"))
            .env("XDG_STATE_HOME", s.path("state-recv"));
        if name == "old-to-new" {
            c.args(["--name", "The new one"]);
        }
        c.args(["--json", "recv", &ticket, "--yes", "--out"])
            .arg(s.path("out"));
        let (code, received) = Running::start(c).finish();
        assert_eq!(code, 0, "{name}: {received}");
        let (code, sent) = send.finish();
        assert_eq!(code, 0, "{name}: {sent}");
        assert!(same(&src, &s.path("out/a.bin")), "{name}");
        // The old side told no name, so the new side shows none.
        assert!(
            !received.contains("\"event\":\"peer\""),
            "{name}: {received}"
        );
        assert!(!sent.contains("\"event\":\"peer\""), "{name}: {sent}");
    }
}

#[test]
fn a_receiver_that_stops_resumes_between_an_old_and_a_new_build() {
    each_way(|name, sender_bin, receiver_bin, s| {
        let src = s.path("src/a.bin");
        let (send, ticket) = sender(sender_bin, s, &src);
        let ticket = if ticket.starts_with("srs2") {
            as_version_1(&ticket)
        } else {
            ticket
        };
        let mut c = Command::new(receiver_bin);
        c.current_dir(&s.0)
            .env("HOME", s.path("home-recv"))
            .env("XDG_DATA_HOME", s.path("data-recv"))
            .env("XDG_STATE_HOME", s.path("state-recv"))
            .env("SRSENDD_CHECKPOINT_BYTES", (8 * 1024 * 1024).to_string())
            .args(["recv", &ticket, "--yes", "--out"])
            .arg(s.path("out"));
        let first = Running::start(c);
        // Let part of it through, then kill the receiver.
        let start = std::time::Instant::now();
        while !s
            .part("out", "a.bin")
            .metadata()
            .is_ok_and(|m| m.len() >= 24 * 1024 * 1024)
        {
            assert!(
                start.elapsed() < Duration::from_secs(120),
                "{name}: {}",
                first.output()
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        drop(first);
        let (code, out) = receiver(receiver_bin, s, &ticket, true).finish();
        assert_eq!(code, 0, "{name}: {out}");
        let (code, out) = send.finish();
        assert_eq!(code, 0, "{name}: {out}");
        assert!(same(&src, &s.path("out/a.bin")), "{name}");
    });
}

#[test]
fn declining_ends_both_between_an_old_and_a_new_build() {
    each_way(|name, sender_bin, receiver_bin, s| {
        let src = s.path("src/a.bin");
        let (send, ticket) = sender(sender_bin, s, &src);
        let ticket = if ticket.starts_with("srs2") {
            as_version_1(&ticket)
        } else {
            ticket
        };
        let mut recv = receiver(receiver_bin, s, &ticket, false);
        recv.wait_for("Accept? [y/N]");
        recv.answer("n");
        let (code, out) = recv.finish();
        assert_ne!(code, 0, "{name}: {out}");
        let (code, out) = send.finish();
        assert_ne!(code, 0, "{name}: {out}");
        assert!(!s.path("out/a.bin").exists(), "{name}");
    });
}

/// A sender shows a connection once its receiver has greeted, and no earlier
/// (issue #108). An old receiver greets as a new one does: it is still shown,
/// once, and a new receiver is shown by an old sender.
#[test]
fn a_receiver_is_shown_once_it_greeted_between_an_old_and_a_new_build() {
    each_way(|name, sender_bin, receiver_bin, s| {
        let src = s.path("src/a.bin");
        let mut c = Command::new(sender_bin);
        c.current_dir(&s.0)
            .env("HOME", s.path("home-send"))
            .env("XDG_DATA_HOME", s.path("data-send"))
            .env("XDG_STATE_HOME", s.path("state-send"))
            .args(["-v", "send"])
            .arg(&src);
        let send = Running::start(c);
        let out = send.wait_for("endpoint");
        let ticket: String = out
            .split_whitespace()
            .find(|w| w.starts_with("srs") && w.contains("endpoint"))
            .unwrap()
            .to_string();
        let ticket = if ticket.starts_with("srs2") {
            as_version_1(&ticket)
        } else {
            ticket
        };
        let (code, out) = receiver(receiver_bin, s, &ticket, true).finish();
        assert_eq!(code, 0, "{name}: {out}");
        let (code, out) = send.finish();
        assert_eq!(code, 0, "{name}: {out}");
        assert_eq!(out.matches("Connected.").count(), 1, "{name}: {out}");
        assert!(!out.contains("Warning:"), "{name}: {out}");
        assert!(same(&src, &s.path("out/a.bin")), "{name}");
    });
}

/// 0.1.0, the oldest build still supported, reads version 2 tickets: given
/// this sender's own ticket it receives the file.
#[test]
fn an_old_receiver_given_a_version_2_ticket_receives_the_file() {
    let Some(old) = old() else { return };
    let s = Sandbox::new("compat-ticket");
    let src = s.file("src/a.bin", 1000);
    let (send, ticket) = sender(common::bin(), &s, &src);
    assert!(ticket.starts_with("srs2endpoint"));
    let (code, out) = receiver(&old, &s, &ticket, true).finish();
    assert_eq!(code, 0, "{out}");
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
    assert!(same(&src, &s.path("out/a.bin")));
}

/// A ticket of a version that a build does not know yet, here a made-up
/// version 3: the build says to update, it does not fail some other way. This
/// build is asked, and the old one too when it is given.
#[test]
fn a_receiver_given_a_ticket_of_a_version_it_does_not_know_says_to_update() {
    let s = Sandbox::new("compat-ticket-3");
    let (send, ticket) = sender(common::bin(), &s, &s.file("src/a.bin", 1000));
    let made_up = format!("srs3{}", ticket.strip_prefix("srs2").unwrap());
    for binary in [Some(common::bin().to_path_buf()), old()]
        .into_iter()
        .flatten()
    {
        let (code, out) = receiver(&binary, &s, &made_up, true).finish();
        assert_eq!(code, 1, "{}: {out}", binary.display());
        assert!(
            out.contains("newer srsendd") && out.contains("update srsendd"),
            "{}: {out}",
            binary.display()
        );
        assert!(!s.path("out/a.bin").exists(), "{}", binary.display());
    }
    drop(send);
}

/// An older receiver announces no claim. While another device holds the
/// transfer it is turned away like the rest, and it does not hang.
#[test]
fn an_old_receiver_is_turned_away_while_a_new_one_holds_the_transfer() {
    let Some(old) = old() else { return };
    let s = Sandbox::new("compat-held");
    let src = s.file("src/a.bin", 256 * 1024 * 1024);
    let (send, ticket) = sender(common::bin(), &s, &src);
    let mut holder = Command::new(common::bin());
    holder
        .current_dir(&s.0)
        .env("HOME", s.path("home-recv"))
        .env("XDG_DATA_HOME", s.path("data-recv"))
        .env("XDG_STATE_HOME", s.path("state-recv"))
        .env("SRSENDD_CHECKPOINT_BYTES", (8 * 1024 * 1024).to_string())
        .args(["recv", &ticket, "--yes", "--out"])
        .arg(s.path("out"));
    let holder = Running::start(holder);
    let start = std::time::Instant::now();
    while !s
        .part("out", "a.bin")
        .metadata()
        .is_ok_and(|m| m.len() >= 16 * 1024 * 1024)
    {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "{}",
            holder.output()
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    let mut c = Command::new(&old);
    c.current_dir(&s.0)
        .env("HOME", s.path("home-old"))
        .env("XDG_DATA_HOME", s.path("data-old"))
        .env("XDG_STATE_HOME", s.path("state-old"))
        .args(["recv", &as_version_1(&ticket), "--yes", "--out"])
        .arg(s.path("out-old"));
    let (code, out) = Running::start(c).finish();
    assert_ne!(code, 0, "{out}");
    assert!(!s.path("out-old/a.bin").exists(), "{out}");
    let (code, out) = holder.finish();
    assert_eq!(code, 0, "{out}");
    assert!(same(&src, &s.path("out/a.bin")));
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
}
