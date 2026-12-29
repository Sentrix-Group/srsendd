//! One transfer, one receiver: real processes, one sender and several receivers.

mod common;

use std::process::Command;
use std::time::{Duration, Instant};

use common::{Running, Sandbox, sender};

const SIZE: usize = 256 * 1024 * 1024;

/// A receiver of its own: its own data folder and its own output folder.
fn receiver_of(s: &Sandbox, who: &str, ticket: &str, extra: &[&str]) -> Running {
    let mut c = Command::new(common::bin());
    c.args(["--relay", "off"])
        .env("SRSENDD_DATA_DIR", s.path(&format!("data-{who}")))
        .env("SRSENDD_CHECKPOINT_BYTES", (8 * 1024 * 1024).to_string())
        .arg("recv")
        .arg(ticket)
        .args(extra)
        .arg("--out")
        .arg(s.path(&format!("out-{who}")));
    Running::start(c)
}

/// Waits until `who` holds at least `bytes` of the file in its output folder.
/// The token in the claims folder, once it has been moved into place. The receiver writes it
/// under another name and then renames it, so a folder listing may show the temporary file
/// for a moment, and that file is gone when it is read: only a finished file counts.
fn claim_token(claims: &std::path::Path) -> Option<Vec<u8>> {
    std::fs::read_dir(claims)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_none_or(|x| x != "tmp"))
        .find_map(|p| std::fs::read(p).ok())
}

fn until_stored(s: &Sandbox, who: &str, bytes: u64, run: &Running) {
    let start = Instant::now();
    let dir = format!("out-{who}");
    while !s
        .part(&dir, "a.bin")
        .metadata()
        .is_ok_and(|m| m.len() >= bytes)
    {
        assert!(
            start.elapsed() < Duration::from_secs(120),
            "{who} stores nothing:\n{}",
            run.output()
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn same(s: &Sandbox, who: &str) -> bool {
    std::fs::read(s.path("src/a.bin")).unwrap()
        == std::fs::read(s.path(&format!("out-{who}/a.bin"))).unwrap()
}

const BUSY: &str = "already sending to another device";

#[test]
fn a_second_receiver_is_turned_away_before_it_sees_the_offer() {
    let s = Sandbox::new("one-busy");
    let src = s.file("src/a.bin", SIZE);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let first = receiver_of(&s, "a", &ticket, &["--yes"]);
    until_stored(&s, "a", 16 * 1024 * 1024, &first);

    let second = receiver_of(&s, "b", &ticket, &[]);
    let (code, out) = second.finish();
    assert_eq!(code, 5, "{out}");
    assert!(out.contains(BUSY), "{out}");
    // Before the offer: no name, no size, no question.
    assert!(
        !out.contains("a.bin") && !out.contains("Accept?") && !out.contains("256"),
        "{out}"
    );
    assert!(!s.path("out-b/a.bin").exists());

    let (code, out) = first.finish();
    assert_eq!(code, 0, "{out}");
    assert!(same(&s, "a"));
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("turned away"),
        "the sender says that someone tried:\n{out}"
    );
}

#[test]
fn the_first_receiver_killed_comes_back_while_the_second_is_trying() {
    let s = Sandbox::new("one-killed");
    let src = s.file("src/a.bin", SIZE);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let first = receiver_of(&s, "a", &ticket, &["--yes"]);
    until_stored(&s, "a", 24 * 1024 * 1024, &first);
    // Killed, not stopped: nothing is said to the sender.
    drop(first);

    // The second tries while the first is away: it is not given the transfer.
    let (code, out) = receiver_of(&s, "b", &ticket, &["--yes"]).finish();
    assert_eq!(code, 5, "{out}");
    assert!(out.contains(BUSY), "{out}");
    assert!(!s.path("out-b/a.bin").exists());

    // The first comes back, with a new identity, and finishes.
    let (code, out) = receiver_of(&s, "a", &ticket, &["--yes"]).finish();
    assert_eq!(code, 0, "{out}");
    assert!(same(&s, "a"));
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
}

#[test]
fn a_receiver_killed_before_its_first_byte_is_not_locked_out() {
    let s = Sandbox::new("one-early");
    let src = s.file("src/a.bin", SIZE);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let first = receiver_of(&s, "a", &ticket, &["--yes"]);
    // The claim is on disk as soon as the receiver runs, before any byte.
    let claims = s.path("data-a/claims");
    let start = Instant::now();
    let token = loop {
        if let Some(token) = claim_token(&claims) {
            break token;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "{}",
            first.output()
        );
        std::thread::sleep(Duration::from_millis(1));
    };
    drop(first);
    // The second device, meanwhile, may get it: the first never accepted.
    // So the first must not depend on being asked: it comes back as the same
    // receiver, and finishes.
    let again = receiver_of(&s, "a", &ticket, &["--yes"]);
    let kept = claim_token(&claims);
    let (code, out) = again.finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(kept, Some(token), "the same token after a restart");
    assert!(same(&s, "a"));
    // Finished: the claim is gone.
    assert!(std::fs::read_dir(&claims).map_or(true, |mut d| d.next().is_none()));
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
}

#[test]
fn freeing_it_gives_it_to_another_device_and_the_old_one_is_told() {
    let s = Sandbox::new("one-free");
    let src = s.file("src/a.bin", SIZE);
    let (mut send, ticket) = sender(&s, &[src.as_os_str()]);
    let first = receiver_of(&s, "a", &ticket, &["--yes"]);
    until_stored(&s, "a", 16 * 1024 * 1024, &first);
    send.answer("f");
    send.wait_for("Freed");
    // The first learns that it no longer has it, whatever it tries.
    let (code, out) = first.finish();
    assert_eq!(code, 5, "{out}");
    assert!(
        out.contains("gave this transfer to another device"),
        "{out}"
    );
    // Another device has it now.
    let (code, out) = receiver_of(&s, "b", &ticket, &["--yes"]).finish();
    assert_eq!(code, 0, "{out}");
    assert!(same(&s, "b"));
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
}

/// A receiver that sends no token, as a web page of 0.1.1 does.
#[tokio::test(flavor = "multi_thread")]
async fn freeing_it_also_ends_a_receiver_that_sent_no_token() {
    let s = Sandbox::new("one-free-no-token");
    let src = s.file("src/a.bin", SIZE);
    let (mut send, ticket) = sender(&s, &[src.as_os_str()]);
    let (_endpoint, mut old) = common::dial(&ticket, false).await;
    let (_, mut stream) = old.accept_all().await;
    let mut some = vec![0; 1024 * 1024];
    stream.read_exact(&mut some).await.unwrap();
    send.answer("f");
    let send = tokio::task::spawn_blocking(move || {
        send.wait_for("Freed");
        send
    })
    .await
    .unwrap();
    tokio::time::timeout(Duration::from_secs(10), old.conn.closed())
        .await
        .expect("the session without a token was not ended");
    // Another device has it now.
    let other = receiver_of(&s, "b", &ticket, &["--yes"]);
    let (code, out) = tokio::task::spawn_blocking(move || other.finish())
        .await
        .unwrap();
    assert_eq!(code, 0, "{out}");
    assert!(same(&s, "b"));
    let (code, out) = tokio::task::spawn_blocking(move || send.finish())
        .await
        .unwrap();
    assert_eq!(code, 0, "{out}");
}

/// A device that had the offer on two connections and accepted on one still
/// holds the transfer when the other connection ends.
#[tokio::test(flavor = "multi_thread")]
async fn the_holder_keeps_it_when_another_of_its_connections_ends() {
    use srsendd_proto::msg::{CLAIM_LEN, Control, Ext, hello};
    let s = Sandbox::new("one-two-connections");
    let src = s.file("src/a.bin", SIZE);
    let mut c = s.command();
    c.env("SRSENDD_RESUME_WAIT_SECS", "1")
        .arg("-v")
        .arg("send")
        .arg(&src);
    let send = Running::start(c);
    let out = send.wait_for("Waiting for a receiver.");
    let ticket = out
        .lines()
        .find(|l| l.starts_with("srs2endpoint"))
        .unwrap()
        .to_string();
    let token = || Ext::from([(hello::CLAIM, vec![7; CLAIM_LEN])]);
    // The first connection reads the offer and does not answer.
    let (_first, mut idle) = common::dial_with(&ticket, token()).await;
    assert!(matches!(idle.read().await, Some(Control::Hello { .. })));
    assert!(matches!(idle.read().await, Some(Control::Offer { .. })));
    // The second accepts and the data flows.
    let (_second, mut held) = common::dial_with(&ticket, token()).await;
    let (_, mut stream) = held.accept_all().await;
    let mut some = vec![0; 1024 * 1024];
    stream.read_exact(&mut some).await.unwrap();
    idle.conn.close(0u32.into(), b"");
    // Longer than the sender waits for a holder that is away.
    tokio::time::sleep(Duration::from_secs(4)).await;
    let other = receiver_of(&s, "b", &ticket, &["--yes"]);
    let (code, out) = tokio::task::spawn_blocking(move || other.finish())
        .await
        .unwrap();
    assert_eq!(code, 5, "{out}");
    assert!(out.contains(BUSY), "{out}");
    drop(send);
}

#[test]
fn two_receivers_that_both_see_the_offer_do_not_both_get_it() {
    let s = Sandbox::new("one-both");
    let src = s.file("src/a.bin", SIZE);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let mut a = receiver_of(&s, "a", &ticket, &[]);
    let mut b = receiver_of(&s, "b", &ticket, &[]);
    a.wait_for("Accept? [y/N]");
    b.wait_for("Accept? [y/N]");
    a.answer("y");
    until_stored(&s, "a", 8 * 1024 * 1024, &a);
    b.answer("y");
    let (code, out) = b.finish();
    assert_eq!(code, 5, "{out}");
    assert!(out.contains(BUSY), "{out}");
    let (code, out) = a.finish();
    assert_eq!(code, 0, "{out}");
    assert!(same(&s, "a"));
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
}

#[test]
fn a_holder_that_never_comes_back_loses_it_after_the_wait() {
    let s = Sandbox::new("one-timeout");
    let src = s.file("src/a.bin", SIZE);
    let mut c = s.command();
    c.env("SRSENDD_RESUME_WAIT_SECS", "3")
        .arg("-v")
        .arg("send")
        .arg(&src);
    let send = Running::start(c);
    let out = send.wait_for("Waiting for a receiver.");
    let ticket = out
        .lines()
        .find(|l| l.starts_with("srs2endpoint"))
        .unwrap()
        .to_string();
    let first = receiver_of(&s, "a", &ticket, &["--yes"]);
    until_stored(&s, "a", 16 * 1024 * 1024, &first);
    drop(first);
    // Within the wait: turned away.
    let (code, out) = receiver_of(&s, "b", &ticket, &["--yes"]).finish();
    assert_eq!(code, 5, "{out}");
    // The sender gives up on the holder after its wait and ends.
    let (code, out) = send.finish_within(Duration::from_secs(150));
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("did not come back"), "{out}");
}
