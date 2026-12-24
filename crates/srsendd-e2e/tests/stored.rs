//! How a sender takes the way a receiver closes the connection: "verified and
//! stored" ends the transfer even when `Complete` never arrived, a receiver that
//! is only stopped does not, and a claim before the data was sent is refused.

mod common;

use std::time::Duration;

use common::{Sandbox, dial, sender};

/// Close code of a receiver that has verified and stored everything.
const STORED: u32 = 3;
/// Close code of a receiver that is stopped on purpose.
const STOPPED: u32 = 0;

const SIZE: usize = 3_000_000;

/// Starts a sender of one file and a scripted receiver that has read all of
/// it, without having said `Complete`.
async fn receiver_that_read_everything(
    tag: &str,
) -> (
    Sandbox,
    common::Running,
    common::Session,
    iroh::endpoint::Endpoint,
) {
    let s = Sandbox::new(tag);
    let src = s.file("src/a.bin", SIZE);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let (endpoint, mut session) = dial(&ticket, false).await;
    let (_, mut stream) = session.accept_all().await;
    let data = stream.read_to_end(usize::MAX).await.unwrap();
    assert!(data.len() > SIZE, "the whole data stream arrived");
    (s, send, session, endpoint)
}

/// The receiver verified and stored the file, and the close frame arrived but
/// `Complete` did not: that is a finished transfer, not five minutes of waiting.
#[tokio::test(flavor = "multi_thread")]
async fn a_receiver_that_closes_as_stored_ends_the_transfer_without_complete() {
    let (_s, send, session, _endpoint) = receiver_that_read_everything("stored").await;
    session.conn.close(STORED.into(), b"");
    let (code, out) =
        tokio::task::spawn_blocking(move || send.finish_within(Duration::from_secs(30)))
            .await
            .unwrap();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("SENT"), "{out}");
}

/// A receiver that only stops (code 0) is not a receiver that finished: the sender
/// keeps the transfer for it, as it always did.
#[tokio::test(flavor = "multi_thread")]
async fn a_receiver_that_is_only_stopped_still_gets_the_wait() {
    let (_s, mut send, session, _endpoint) = receiver_that_read_everything("stopped").await;
    session.conn.close(STOPPED.into(), b"");
    send.wait_for("The receiver stopped. Waiting up to 5 minutes");
    tokio::time::sleep(Duration::from_secs(3)).await;
    assert!(
        send.child.try_wait().unwrap().is_none(),
        "the sender must still be waiting:\n{}",
        send.output()
    );
}

/// "Stored" before everything was sent is a lie or a bug, never a success: the sender
/// says why, and goes on waiting for a receiver that really has the data.
#[tokio::test(flavor = "multi_thread")]
async fn a_claim_of_completion_before_all_data_was_sent_is_refused() {
    let s = Sandbox::new("early");
    // Big enough that the sender is still sending when the claim arrives.
    let src = s.file("src/a.bin", 200_000_000);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let (_endpoint, mut session) = dial(&ticket, false).await;
    let (_, mut stream) = session.accept_all().await;
    let _ = stream.read_chunk(1 << 20).await.unwrap();
    session.conn.close(STORED.into(), b"");
    send.wait_for("the receiver said it had stored everything before all data was sent");
    tokio::time::sleep(Duration::from_secs(2)).await;
    let mut send = send;
    assert!(
        send.child.try_wait().unwrap().is_none() && !send.output().contains("SENT"),
        "not a success, and not over:\n{}",
        send.output()
    );
}

/// The real receiver closes as stored when it is done.
#[tokio::test(flavor = "multi_thread")]
async fn the_command_line_receiver_closes_as_stored() {
    let s = Sandbox::new("real");
    let src = s.file("src/a.bin", SIZE);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let mut c = s.command();
    c.arg("recv")
        .arg(&ticket)
        .arg("--out")
        .arg(s.path("out"))
        .arg("--yes");
    let recv = common::Running::start(c);
    let (code, out) =
        tokio::task::spawn_blocking(move || recv.finish_within(Duration::from_secs(60)))
            .await
            .unwrap();
    assert_eq!(code, 0, "{out}");
    let (code, out) =
        tokio::task::spawn_blocking(move || send.finish_within(Duration::from_secs(30)))
            .await
            .unwrap();
    assert_eq!(code, 0, "{out}");
}
