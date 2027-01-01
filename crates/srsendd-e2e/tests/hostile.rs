//! A sender that sends too much, too little, or nonsense, after the offer was accepted.
//! Whatever it does, the receiver ends with a failure, keeps no finished file, and does not hang.

mod common;

use std::time::Duration;

use common::*;
use srsendd_proto::hash;
use srsendd_proto::limits::CHUNK;
use srsendd_proto::msg::DataHeader;

/// Runs a receiver against one accepted session and lets `script` send the data.
async fn after_accept<F>(tag: &str, script: F) -> (i32, String, Sandbox)
where
    F: AsyncFnOnce(&mut Session, &[u8]),
{
    let s = Sandbox::new(tag);
    let data = noise(CHUNK);
    let peer = Peer::new().await;
    let mut recv = receiver(&s, &peer.ticket, &[]);
    let mut session = peer.accept().await;
    session.offer(vec![file_item("a", data.len() as u64)]).await;
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    session.accepted().await;
    script(&mut session, &data).await;
    let (code, out) =
        tokio::task::spawn_blocking(move || recv.finish_within(Duration::from_secs(60)))
            .await
            .unwrap();
    (code, out, s)
}

fn header(item: u32) -> Vec<u8> {
    DataHeader {
        item,
        start_chunk: 0,
    }
    .encode()
    .to_vec()
}

/// More bytes than the offer said: the extra bytes cannot pass for the file's hash.
#[tokio::test(flavor = "multi_thread")]
async fn a_sender_that_sends_more_than_it_offered_is_refused() {
    let (code, out, s) = after_accept("more", async |session, data| {
        let mut stream = session.conn.open_uni().await.unwrap();
        stream.write_all(&header(0)).await.unwrap();
        stream.write_all(data).await.unwrap();
        stream.write_all(&hash::chunk(data)).await.unwrap();
        // Where the file's root hash belongs: one more chunk's worth of noise.
        // The receiver may refuse the stream before all of it is written.
        let _ = stream.write_all(&noise(CHUNK)).await;
        let _ = stream.finish();
    })
    .await;
    assert_ne!(code, 0, "{out}");
    assert!(!s.path("out/a").exists(), "{out}");
    // Refused for good: no partial file stays either.
    assert!(!s.part("out", "a").exists(), "{out}");
}

/// A stream that ends before the file is complete is a lost connection, not a short
/// file: the receiver keeps what it has as a partial file, tries again a bounded number
/// of times, and never shows a finished file or success.
#[tokio::test(flavor = "multi_thread")]
async fn a_sender_that_sends_less_than_it_offered_gives_no_finished_file() {
    let s = Sandbox::new("less");
    let data = noise(CHUNK);
    let peer = Peer::new().await;
    let mut recv = receiver(&s, &peer.ticket, &[]);
    let mut session = peer.accept().await;
    session.offer(vec![file_item("a", data.len() as u64)]).await;
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    session.accepted().await;
    let mut stream = session.conn.open_uni().await.unwrap();
    stream.write_all(&header(0)).await.unwrap();
    stream.write_all(&data[..CHUNK / 2]).await.unwrap();
    let _ = stream.finish();
    let out = recv.wait_for("Reconnecting");
    assert!(
        !out.contains("VERIFIED") && !out.contains("RECEIVED"),
        "{out}"
    );
    assert!(!s.path("out/a").exists(), "{out}");
}

/// With `--json` a program is told about a lost connection as well.
#[tokio::test(flavor = "multi_thread")]
async fn json_says_that_the_receiver_connects_again() {
    let s = Sandbox::new("json-again");
    let data = noise(CHUNK);
    let peer = Peer::new().await;
    let mut recv = receiver(&s, &peer.ticket, &["--json"]);
    let mut session = peer.accept().await;
    session.offer(vec![file_item("a", data.len() as u64)]).await;
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    session.accepted().await;
    let mut stream = session.conn.open_uni().await.unwrap();
    stream.write_all(&header(0)).await.unwrap();
    let _ = stream.finish();
    recv.wait_for("{\"schema_version\":1,\"event\":\"reconnecting\",\"attempt\":1}");
}

/// A data header naming an item the offer does not have.
#[tokio::test(flavor = "multi_thread")]
async fn data_for_an_item_that_was_not_offered_is_refused() {
    let (code, out, s) = after_accept("item", async |session, data| {
        let mut stream = session.conn.open_uni().await.unwrap();
        stream.write_all(&header(7)).await.unwrap();
        stream.write_all(data).await.unwrap();
        let _ = stream.finish();
    })
    .await;
    assert_ne!(code, 0, "{out}");
    assert!(!s.path("out/a").exists(), "{out}");
}

/// Noise instead of a data header.
#[tokio::test(flavor = "multi_thread")]
async fn nonsense_instead_of_data_is_refused() {
    let (code, out, s) = after_accept("junk", async |session, _| {
        let mut stream = session.conn.open_uni().await.unwrap();
        stream.write_all(&noise(4096)).await.unwrap();
        let _ = stream.finish();
    })
    .await;
    assert_ne!(code, 0, "{out}");
    assert!(!s.path("out/a").exists(), "{out}");
}

/// The end marker before anything: the receiver must not call that a complete transfer.
#[tokio::test(flavor = "multi_thread")]
async fn an_end_marker_before_the_data_is_not_a_complete_transfer() {
    let (code, out, s) = after_accept("early-end", async |session, _| {
        let mut stream = session.conn.open_uni().await.unwrap();
        let end = DataHeader {
            item: DataHeader::END,
            start_chunk: 0,
        };
        stream.write_all(&end.encode()).await.unwrap();
        let _ = stream.finish();
    })
    .await;
    assert_ne!(code, 0, "{out}");
    assert!(!out.contains("VERIFIED"), "{out}");
    assert!(!s.path("out/a").exists(), "{out}");
}
