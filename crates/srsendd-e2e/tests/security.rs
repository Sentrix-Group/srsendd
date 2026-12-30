//! A hostile sender, and junk on the wire. Numbers follow `docs/testing.md`.

mod common;

use common::*;
use srsendd_proto::limits::CHUNK;
use srsendd_proto::msg::{Control, Ext, Item};

/// Runs a receiver against one scripted session and returns its outcome.
/// Nothing may have been written.
async fn refused<F>(tag: &str, script: F) -> String
where
    F: AsyncFnOnce(&mut Session),
{
    let s = Sandbox::new(tag);
    let peer = Peer::new().await;
    let recv = receiver(&s, &peer.ticket, &["-v"]);
    let mut session = peer.accept().await;
    script(&mut session).await;
    let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
        .await
        .unwrap();
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("FAILED"), "{out}");
    assert!(!s.path("out").exists() && !s.path("data").exists(), "{out}");
    out
}

/// Case 2.
#[tokio::test(flavor = "multi_thread")]
async fn unsafe_names_are_refused() {
    let names = [
        "../evil",
        "a/../../evil",
        "/etc/evil",
        "C:/evil",
        "..\\evil",
        "CON",
        "dir/lpt1.txt",
        "photo\u{202e}gpj.exe",
        "a\x1b[2Jb",
        "a\nb",
    ];
    for name in names {
        let out = refused("names", async |session| {
            session.offer(vec![file_item(name, 1)]).await;
        })
        .await;
        assert!(out.contains("offer refused"), "{name:?}: {out}");
        assert!(
            !out.contains('\x1b') && !out.contains('\u{202e}'),
            "{out:?}"
        );
    }
}

/// Case 4.
#[tokio::test(flavor = "multi_thread")]
async fn an_offer_of_4_billion_items_is_refused() {
    let out = refused("count", async |session| {
        let offer = Control::Offer {
            count: 4_000_000_000,
            total_bytes: 1,
            ext: Ext::new(),
        };
        session.send(&offer).await;
    })
    .await;
    assert!(out.contains("item count"), "{out}");
    // The same claim inside an item frame: tag 2, then the list length.
    refused("length", async |session| {
        let offer = Control::Offer {
            count: 1,
            total_bytes: 1,
            ext: Ext::new(),
        };
        session.send(&offer).await;
        let mut payload = 2u32.to_le_bytes().to_vec();
        payload.extend_from_slice(&4_000_000_000u32.to_le_bytes());
        session.send_raw(&payload).await;
    })
    .await;
}

/// Case 5.
#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_message_is_refused() {
    let out = refused("variant", async |session| {
        session.send_raw(&99u32.to_le_bytes()).await;
    })
    .await;
    assert!(out.contains("bad message"), "{out}");
}

/// A sender of another protocol version is named as such.
#[tokio::test(flavor = "multi_thread")]
async fn a_newer_sender_says_to_update() {
    let s = Sandbox::new("newer");
    let peer = Peer::new().await;
    let recv = receiver(&s, &peer.ticket, &[]);
    let _session = peer.accept_as(2).await;
    let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
        .await
        .unwrap();
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("newer srsendd (protocol 2, yours 1): update srsendd"),
        "{out}"
    );
    assert!(!s.path("out").exists(), "{out}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_sender_is_asked_to_update() {
    let s = Sandbox::new("older");
    let peer = Peer::new().await;
    let recv = receiver(&s, &peer.ticket, &[]);
    let _session = peer.accept_as(0).await;
    let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
        .await
        .unwrap();
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("older srsendd (protocol 0, yours 1): ask them to update"),
        "{out}"
    );
}

/// A sender that speaks only a later ALPN refuses the handshake, and the
/// receiver reports why instead of waiting.
#[tokio::test(flavor = "multi_thread")]
async fn a_sender_of_another_alpn_says_to_update() {
    let s = Sandbox::new("alpn");
    let peer = Peer::speaking(b"srsendd/2").await;
    peer.handshakes_only();
    let recv = receiver(&s, &peer.ticket, &[]);
    let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
        .await
        .unwrap();
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("update srsendd"), "{out}");
    drop(peer);
}

#[test]
fn a_ticket_of_another_version_says_to_update() {
    for (ticket, said) in [
        (
            "srs3endpointabcdef",
            "newer srsendd (ticket version 3): update srsendd",
        ),
        ("endpointabcdef", "older srsendd: ask the sender to update"),
        ("hello", "not a srsendd ticket"),
    ] {
        let s = Sandbox::new("ticket-version");
        let (code, out) = receiver(&s, ticket, &[]).finish();
        assert_eq!(code, 1, "{out}");
        assert!(out.contains(said), "{ticket}: {out}");
        assert!(!s.path("out").exists() && !s.path("data").exists(), "{out}");
    }
}

/// A sender cannot swap the offer under an acceptance already given.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_offer_after_reconnect_is_refused() {
    let s = Sandbox::new("swap");
    let data = noise(2 * CHUNK);
    let peer = Peer::new().await;
    let recv = receiver(&s, &peer.ticket, &["--verbose"]);
    let mut recv = recv;
    let mut first = peer.accept().await;
    first.offer(vec![file_item("a", data.len() as u64)]).await;
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    first.accepted().await;
    let _stream = first.chunks(&data, 0, 1).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    first.conn.close(0u32.into(), b"");
    let mut second = peer.accept().await;
    second.offer(vec![file_item("b", 1)]).await;
    let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
        .await
        .unwrap();
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("changed the offer"), "{out}");
    assert!(!s.path("out/b").exists() && !s.path("out/a").exists());
}

/// A silent sender is reported, dropped and dialled again, and the transfer
/// resumes where it stopped.
#[tokio::test(flavor = "multi_thread")]
async fn a_stalled_transfer_reconnects_and_resumes() {
    let s = Sandbox::new("stall");
    let data = noise(2 * CHUNK + 100);
    let peer = Peer::new().await;
    let mut recv = receiver(&s, &peer.ticket, &[]);
    let mut first = peer.accept().await;
    let items: Vec<Item> = vec![file_item("a", data.len() as u64)];
    first.offer(items.clone()).await;
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    assert_eq!(first.accepted().await, 0);
    let _silent = first.chunks(&data, 0, 1).await;
    // No more data: the receiver gives up after 30 s and comes back.
    let mut second = peer.accept().await;
    second.offer(items).await;
    assert_eq!(second.accepted().await, 1, "resume after the first chunk");
    let stream = second.chunks(&data, 1, 2).await;
    second.complete(&data, stream).await;
    let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
        .await
        .unwrap();
    assert_eq!(code, 0, "{out}");
    assert!(
        out.matches("stalled").count() == 1 && out.contains("Reconnecting"),
        "{out}"
    );
    assert_eq!(std::fs::read(s.path("out/a")).unwrap(), data);
}

/// How long a test waits for the receiver to give up on a silent sender and dial again.
const COMES_BACK: std::time::Duration = std::time::Duration::from_secs(60);

/// A sender that takes the acceptance and then opens no data stream is dialled
/// again, and the transfer finishes.
#[tokio::test(flavor = "multi_thread")]
async fn a_sender_silent_after_the_accept_is_dialled_again() {
    let s = Sandbox::new("silent-accept");
    let data = noise(CHUNK + 100);
    let peer = Peer::new().await;
    let mut recv = receiver(&s, &peer.ticket, &[]);
    let mut first = peer.accept().await;
    let items: Vec<Item> = vec![file_item("a", data.len() as u64)];
    first.offer(items.clone()).await;
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    assert_eq!(first.accepted().await, 0);
    // No data stream: the receiver gives up after 30 s and comes back.
    let mut second = tokio::time::timeout(COMES_BACK, peer.accept())
        .await
        .expect("the receiver waits for the data stream without a limit");
    second.offer(items).await;
    assert_eq!(second.accepted().await, 0);
    let stream = second.chunks(&data, 0, 2).await;
    second.complete(&data, stream).await;
    let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
        .await
        .unwrap();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Reconnecting"), "{out}");
    assert_eq!(std::fs::read(s.path("out/a")).unwrap(), data);
}

/// After a reconnect nobody is asked, so a sender that greets and then makes
/// no offer is dialled again, and the transfer finishes.
#[tokio::test(flavor = "multi_thread")]
async fn a_sender_silent_after_a_reconnect_is_dialled_again() {
    let s = Sandbox::new("silent-offer");
    let data = noise(2 * CHUNK + 100);
    let peer = Peer::new().await;
    let mut recv = receiver(&s, &peer.ticket, &[]);
    let mut first = peer.accept().await;
    let items: Vec<Item> = vec![file_item("a", data.len() as u64)];
    first.offer(items.clone()).await;
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    assert_eq!(first.accepted().await, 0);
    let _stream = first.chunks(&data, 0, 1).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    first.conn.close(0u32.into(), b"");
    // Greets and says nothing more.
    let _silent = peer.accept().await;
    let mut third = tokio::time::timeout(COMES_BACK, peer.accept())
        .await
        .expect("the receiver waits for the offer without a limit");
    third.offer(items).await;
    let from = third.accepted().await as usize;
    let stream = third.chunks(&data, from, 3 - from).await;
    third.complete(&data, stream).await;
    let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
        .await
        .unwrap();
    assert_eq!(code, 0, "{out}");
    assert_eq!(std::fs::read(s.path("out/a")).unwrap(), data);
}

/// Damaged data is refused before it is written.
#[tokio::test(flavor = "multi_thread")]
async fn a_chunk_that_does_not_match_its_hash_fails_verification() {
    let s = Sandbox::new("hash");
    let data = noise(CHUNK);
    let peer = Peer::new().await;
    let mut recv = receiver(&s, &peer.ticket, &[]);
    let mut session = peer.accept().await;
    session.offer(vec![file_item("a", data.len() as u64)]).await;
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    session.accepted().await;
    let mut stream = session.conn.open_uni().await.unwrap();
    let header = srsendd_proto::msg::DataHeader {
        item: 0,
        start_chunk: 0,
    };
    stream.write_all(&header.encode()).await.unwrap();
    stream.write_all(&data).await.unwrap();
    stream.write_all(&[0; 32]).await.unwrap();
    let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
        .await
        .unwrap();
    assert_eq!(code, 4, "{out}");
    assert!(!s.path("out/a").exists());
}

/// Case 6. The relay's address discovery packets arrive like this.
#[test]
fn junk_packets_are_ignored_without_log_spam() {
    use srsendd_proto::ticket::{Parsed, parse};

    let s = Sandbox::new("junk");
    let src = s.file("src/a.bin", 1000);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let Ok(Parsed::Current(address)) = parse(&ticket) else {
        panic!("a new sender writes a version 2 ticket");
    };
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    // A QUIC v1 Initial header in front of noise: it cannot decrypt.
    let mut packet = noise(1200);
    packet[..15].copy_from_slice(&[0xc0, 0, 0, 0, 1, 8, 1, 2, 3, 4, 5, 6, 7, 8, 0]);
    packet[15..18].copy_from_slice(&[0, 0x44, 0x9c]);
    let targets: Vec<_> = address.addrs.iter().filter(|a| a.is_ipv4()).collect();
    assert!(!targets.is_empty());
    for i in 0..200u8 {
        packet[6] = i;
        for target in &targets {
            let _ = socket.send_to(&packet, target);
            let _ = socket.send_to(&noise(100), target);
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let mut recv = receiver(&s, &ticket, &[]);
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    let (code, out) = recv.finish();
    assert_eq!(code, 0, "{out}");
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
    assert!(out.matches("ignored").count() <= 1, "{out}");
    assert!(!out.contains("Warning"), "{out}");
}

/// Case 7.
#[test]
fn child_processes_die_with_the_test() {
    let s = Sandbox::new("reap");
    let src = s.file("src/a.bin", 10);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    drop(send);
    // Nobody answers the ticket any more.
    let mut recv = receiver(&s, &ticket, &[]);
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(!recv.output().contains("Accept?"));
    let _ = recv.child.kill();
}

/// Source check: early data can be replayed, so it is never used.
#[test]
fn zero_rtt_is_never_used() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../srsendd-core/src");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let code = std::fs::read_to_string(&path).unwrap().to_lowercase();
        for banned in ["into_0rtt", "into_zerortt", "handshake_confirmed"] {
            assert!(!code.contains(banned), "{}: {banned}", path.display());
        }
    }
}
