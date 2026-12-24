//! The sender can refuse after the receiver said yes: another device was first, or this one was
//! released. It says so on the control stream, and the receiver has to be listening there, with
//! the data stream not yet open and while data is flowing. Each case needs no luck: the scripted
//! sender sends the refusal and keeps the connection open, so a receiver that does not read the
//! control stream waits for ever.

mod common;

use std::time::Duration;

use common::*;
use srsendd_proto::limits::CHUNK;
use srsendd_proto::msg::{self, Control, Ext};

fn cancel(reason: u32) -> Control {
    Control::Cancel {
        reason,
        ext: Ext::new(),
    }
}

/// Runs a receiver that accepted, lets `then` act as the sender, and returns the exit code
/// and the output. The sender's connection stays open until the receiver is done.
async fn refused<F>(tag: &str, then: F) -> (i32, String, Sandbox)
where
    F: AsyncFnOnce(&mut Session, &[u8]),
{
    let s = Sandbox::new(tag);
    let data = noise(2 * CHUNK);
    let peer = Peer::new().await;
    let mut recv = receiver(&s, &peer.ticket, &[]);
    let mut session = peer.accept().await;
    session.offer(vec![file_item("a", data.len() as u64)]).await;
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    session.accepted().await;
    then(&mut session, &data).await;
    let (code, out) =
        tokio::task::spawn_blocking(move || recv.finish_within(Duration::from_secs(20)))
            .await
            .unwrap();
    drop(session);
    (code, out, s)
}

#[tokio::test(flavor = "multi_thread")]
async fn busy_before_the_data_starts_ends_the_receiver_with_busy() {
    let (code, out, s) = refused("busy-before", async |session, _| {
        session.send(&cancel(msg::reason::BUSY)).await;
    })
    .await;
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("already sending to another device"), "{out}");
    assert!(!s.path("out/a").exists(), "{out}");
}

#[tokio::test(flavor = "multi_thread")]
async fn busy_while_data_flows_ends_the_receiver_with_busy() {
    let (code, out, s) = refused("busy-during", async |session, data| {
        // One chunk is on its way, then the refusal; the data stream stays open.
        let _stream = session.chunks(data, 0, 1).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        session.send(&cancel(msg::reason::BUSY)).await;
    })
    .await;
    assert_eq!(code, 5, "{out}");
    assert!(out.contains("already sending to another device"), "{out}");
    assert!(!s.path("out/a").exists(), "{out}");
}

#[tokio::test(flavor = "multi_thread")]
async fn released_before_the_data_starts_ends_the_receiver_as_released() {
    let (code, out, _s) = refused("released", async |session, _| {
        session.send(&cancel(msg::reason::RELEASED)).await;
    })
    .await;
    assert_eq!(code, 5, "{out}");
    assert!(!out.contains("VERIFIED"), "{out}");
}

#[tokio::test(flavor = "multi_thread")]
async fn anything_else_on_the_control_stream_fails_the_receiver() {
    let (code, out, s) = refused("unexpected", async |session, _| {
        session.send(&Control::Complete { ext: Ext::new() }).await;
    })
    .await;
    assert_eq!(code, 1, "{out}");
    assert!(!s.path("out/a").exists(), "{out}");
}
