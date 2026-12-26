//! Each side tells the other what it calls itself. The name is a claim: it is
//! cleaned and cut on the side that reads it, and it never holds the host name.

mod common;

use std::time::Duration;

use common::*;

/// The value of `name` in the `peer` event of a `--json` output.
fn peer_of(output: &str) -> Option<String> {
    let line = output.lines().find(|l| l.contains("\"event\":\"peer\""))?;
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    Some(v["name"].as_str()?.to_string())
}

fn json_sender(s: &Sandbox, name: Option<&str>) -> (Running, String) {
    let _ = s.file("src/a.bin", 4096);
    let mut c = s.command();
    if let Some(name) = name {
        c.args(["--name", name]);
    }
    c.args(["--json", "send"]).arg(s.path("src/a.bin"));
    let send = Running::start(c);
    let out = send.wait_for("\"ticket\":\"");
    let ticket = out
        .split("\"ticket\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap()
        .to_string();
    (send, ticket)
}

fn json_receiver(s: &Sandbox, ticket: &str, name: Option<&str>) -> Running {
    let mut extra = vec!["--json"];
    if let Some(name) = name {
        extra.extend(["--name", name]);
    }
    let mut c = s.command();
    c.args(&extra)
        .args(["recv", ticket, "--yes", "--out"])
        .arg(s.path("out"));
    Running::start(c)
}

#[test]
fn each_side_sees_the_name_the_other_chose() {
    let s = Sandbox::new("names-chosen");
    let (send, ticket) = json_sender(&s, Some("The desk"));
    let (code, out) = json_receiver(&s, &ticket, Some("The laptop")).finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(peer_of(&out).as_deref(), Some("The desk"), "{out}");
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(peer_of(&out).as_deref(), Some("The laptop"), "{out}");
}

/// Without a name the program says what kind of computer it is, and never the
/// host name or the user name, which often hold the name of the owner.
#[test]
fn the_default_name_is_the_kind_of_computer() {
    let kind = if cfg!(target_os = "windows") {
        "Windows computer"
    } else if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(target_os = "linux") {
        "Linux computer"
    } else {
        "Computer"
    };
    let s = Sandbox::new("names-default");
    let (send, ticket) = json_sender(&s, None);
    let (code, out) = json_receiver(&s, &ticket, None).finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(peer_of(&out).as_deref(), Some(kind), "{out}");
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(peer_of(&out).as_deref(), Some(kind), "{out}");
}

/// A name of white space only is no name: the default is sent.
#[test]
fn an_empty_name_is_the_default() {
    let s = Sandbox::new("names-empty");
    let (send, ticket) = json_sender(&s, Some(" \t "));
    let (code, out) = json_receiver(&s, &ticket, None).finish();
    assert_eq!(code, 0, "{out}");
    let name = peer_of(&out).unwrap_or_else(|| panic!("no name: {out}"));
    assert!(name == "Mac" || name.ends_with("omputer"), "{name}");
    drop(send);
}

/// The receiver shows the name before the question, in plain text.
#[test]
fn the_question_names_the_sender() {
    let s = Sandbox::new("names-question");
    let (send, ticket) = json_sender(&s, Some("The desk"));
    let mut recv = receiver(&s, &ticket, &[]);
    let out = recv.wait_for("Accept? [y/N]");
    assert!(out.contains("The desk"), "{out}");
    recv.answer("n");
    let _ = recv.finish();
    drop(send);
}

/// What a sender claims is cleaned by the receiver: one line, no control or
/// direction characters, and no more than 32 characters.
#[tokio::test(flavor = "multi_thread")]
async fn a_hostile_name_is_cleaned_and_cut_by_the_receiver() {
    let s = Sandbox::new("names-hostile");
    let peer = Peer::new().await;
    let recv = json_receiver(&s, &peer.ticket, Some("Mine\u{202e}\n\u{1b}[31m"));
    let hostile = format!("Your\u{202e} bank\n\u{1b}[2J\u{7}{}", "x".repeat(100));
    let (mut session, theirs) = peer.accept_named(hostile.as_bytes()).await;
    // What this program sends is clean already.
    assert_eq!(theirs.as_deref(), Some("Mine [31m".as_bytes()));
    session.offer(vec![file_item("a", 0)]).await;
    let out = tokio::task::spawn_blocking(move || {
        let out = recv.wait_for("\"event\":\"offer\"");
        drop(recv);
        out
    })
    .await
    .unwrap();
    let name = peer_of(&out).unwrap_or_else(|| panic!("no name: {out}"));
    assert_eq!(name, format!("Your bank [2J{}", "x".repeat(19)));
    assert_eq!(name.chars().count(), 32);
    drop(session);
}

/// Bytes that are not text, and far too many bytes, are no name at all, and
/// the transfer goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_name_that_is_not_text_or_far_too_long_is_no_name() {
    for (tag, bytes) in [
        ("names-not-text", vec![0xff, 0xfe, 0x80]),
        ("names-too-long", vec![b'a'; 2000]),
        ("names-nothing", Vec::new()),
        (
            "names-no-width",
            "\u{200b}\u{200c}\u{200d}\u{2060}\u{feff}\u{ad}"
                .as_bytes()
                .to_vec(),
        ),
    ] {
        let s = Sandbox::new(tag);
        let peer = Peer::new().await;
        let recv = json_receiver(&s, &peer.ticket, None);
        let (mut session, _) = peer.accept_named(&bytes).await;
        session.offer(vec![file_item("a", 0)]).await;
        let out = tokio::task::spawn_blocking(move || {
            let out = recv.wait_for("\"event\":\"offer\"");
            drop(recv);
            out
        })
        .await
        .unwrap();
        assert_eq!(peer_of(&out), None, "{tag}: {out}");
        tokio::time::sleep(Duration::from_millis(10)).await;
        drop(session);
    }
}
