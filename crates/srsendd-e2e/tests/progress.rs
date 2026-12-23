//! The receiver's progress messages: used when both sides announce them, and
//! never trusted.

mod common;

use std::time::Duration;

use common::{Peer, Sandbox, dial, file_item};
use srsendd_proto::msg::{Control, Ext};

const SIZE: usize = 48 * 1_000_000;

/// The `done_bytes` of every progress line of a sender's `--json` output.
fn reported(output: &str) -> Vec<u64> {
    output
        .lines()
        .filter(|l| l.contains("\"event\":\"progress\""))
        .filter_map(|l| {
            l.split("\"done_bytes\":")
                .nth(1)?
                .split(|c: char| !c.is_ascii_digit())
                .next()?
                .parse()
                .ok()
        })
        .collect()
}

fn json_sender(s: &Sandbox) -> (common::Running, String) {
    let src = s.file("src/a.bin", SIZE);
    let mut c = s.command();
    c.args(["--json", "send"]).arg(&src);
    let send = common::Running::start(c);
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

/// A receiver that lies about what it holds: far more than was sent, then
/// less than before, then a flood. The number the sender shows stays between
/// what it has handed to the network and what it showed before.
#[tokio::test(flavor = "multi_thread")]
async fn a_receiver_cannot_push_the_senders_progress_ahead_or_back() {
    let s = Sandbox::new("progress-lies");
    let (send, ticket) = json_sender(&s);
    let (_endpoint, mut session) = dial(&ticket, true).await;
    let (sender_announced, mut stream) = session.accept_all().await;
    assert!(sender_announced, "the sender announces progress messages");

    // Read a little, stop reading, and claim everything.
    let mut got = 0u64;
    while got < 4_000_000 {
        let chunk = stream.read_chunk(1 << 20).await.unwrap().unwrap();
        got += chunk.len() as u64;
    }
    session
        .send(&Control::Progress {
            bytes: u64::MAX,
            ext: Ext::new(),
        })
        .await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    session
        .send(&Control::Progress {
            bytes: 0,
            ext: Ext::new(),
        })
        .await;
    for _ in 0..2000 {
        session
            .send(&Control::Progress {
                bytes: 1,
                ext: Ext::new(),
            })
            .await;
    }
    tokio::time::sleep(Duration::from_millis(1000)).await;
    let before = reported(&send.output());
    // Flow control lets the sender queue about 8 MB past what was read; nothing
    // more can have been "sent".
    let ceiling = got + 8_000_000 + 1_000_000;
    assert!(!before.is_empty());
    assert!(
        before.iter().all(|&b| b <= ceiling),
        "{before:?} over {ceiling}"
    );
    assert!(before.windows(2).all(|w| w[0] <= w[1]), "{before:?}");

    // Read the rest and finish.
    while let Ok(Some(_)) = stream.read_chunk(1 << 20).await {}
    session.send(&Control::Complete { ext: Ext::new() }).await;
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
    let all = reported(&out);
    assert!(all.windows(2).all(|w| w[0] <= w[1]), "{all:?}");
    assert_eq!(*all.last().unwrap(), SIZE as u64);
}

/// A receiver that did not announce progress messages gets today's behaviour:
/// one that sends them anyway is ignored, and what the sender shows is what it
/// handed to the network.
#[tokio::test(flavor = "multi_thread")]
async fn progress_nobody_agreed_to_is_ignored() {
    let s = Sandbox::new("progress-unasked");
    let (send, ticket) = json_sender(&s);
    let (_endpoint, mut session) = dial(&ticket, false).await;
    let (_, mut stream) = session.accept_all().await;
    session
        .send(&Control::Progress {
            bytes: 1,
            ext: Ext::new(),
        })
        .await;
    while let Ok(Some(_)) = stream.read_chunk(1 << 20).await {}
    session.send(&Control::Complete { ext: Ext::new() }).await;
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
    // Handed over, not confirmed: the number the receiver sent changed nothing.
    let all = reported(&out);
    assert!(all.iter().any(|&b| b > 1_000_000), "{all:?}");
}

/// A sender that announces them gets them, never above what it sent; one that
/// does not announce gets none.
#[tokio::test(flavor = "multi_thread")]
async fn the_receiver_reports_only_when_the_sender_announced() {
    for announce in [true, false] {
        let s = Sandbox::new("progress-recv");
        let peer = Peer::new().await;
        let ticket = peer.ticket.clone();
        let recv = {
            let mut c = s.command();
            c.arg("recv")
                .arg(&ticket)
                .arg("--yes")
                .arg("--out")
                .arg(s.path("out"));
            common::Running::start(c)
        };
        let (mut session, receiver_announced) = if announce {
            peer.accept_announcing().await
        } else {
            (peer.accept().await, true)
        };
        let data = common::noise(SIZE / 3);
        session
            .offer(vec![file_item("a.bin", data.len() as u64)])
            .await;
        let next = session.accepted().await;
        assert_eq!(next, 0);
        assert!(
            !announce || receiver_announced,
            "a current receiver announces"
        );
        let stream = session.chunks(&data, 0, usize::MAX).await;
        // The receiver is told at least every half second: collect them while it works.
        let mut seen = Vec::new();
        let waiter = tokio::time::timeout(Duration::from_secs(1), async {
            while let Some(m) = session.read().await {
                seen.push(m);
            }
        });
        let _ = waiter.await;
        session.complete(&data, stream).await;
        let (code, out) = tokio::task::spawn_blocking(move || recv.finish())
            .await
            .unwrap();
        assert_eq!(code, 0, "{out}");
        let progress: Vec<u64> = seen
            .iter()
            .filter_map(|m| match m {
                Control::Progress { bytes, .. } => Some(*bytes),
                _ => None,
            })
            .collect();
        assert!(
            progress.iter().all(|&b| b <= data.len() as u64),
            "{progress:?}"
        );
        if !announce {
            assert!(progress.is_empty(), "{progress:?}");
        }
    }
}

/// A sender that announces progress messages and then never reads the control
/// stream, with room for a few bytes only, fills it with the first message.
/// The receiver must still stop when asked, and soon.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_sender_that_never_reads_cannot_hold_the_receiver_from_stopping() {
    let s = Sandbox::new("progress-stingy");
    let peer = Peer::stingy(16).await;
    let mut c = s.command();
    c.arg("recv")
        .arg(&peer.ticket)
        .arg("--yes")
        .arg("--out")
        .arg(s.path("out"));
    let recv = common::Running::start(c);
    let (mut session, _) = peer.accept_announcing().await;
    let data = common::noise(40 * 1_000_000);
    session
        .offer(vec![file_item("a.bin", data.len() as u64)])
        .await;
    session.accepted().await;
    // From here the control stream is never read. Data keeps coming, slowly, so that
    // every progress tick has a new number to report.
    let conn = session.conn.clone();
    let feeder = tokio::spawn(async move {
        let mut stream = conn.open_uni().await.unwrap();
        let header = srsendd_proto::msg::DataHeader {
            item: 0,
            start_chunk: 0,
        };
        stream.write_all(&header.encode()).await.unwrap();
        for chunk in common::noise(40 * 1_000_000).chunks(srsendd_proto::limits::CHUNK) {
            if stream.write_all(chunk).await.is_err()
                || stream
                    .write_all(&srsendd_proto::hash::chunk(chunk))
                    .await
                    .is_err()
            {
                return;
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
        }
    });
    tokio::time::sleep(Duration::from_secs(4)).await;
    let pid = recv.child.id().to_string();
    assert!(
        std::process::Command::new("kill")
            .args(["-INT", &pid])
            .status()
            .unwrap()
            .success()
    );
    let start = std::time::Instant::now();
    let (code, out) =
        tokio::task::spawn_blocking(move || recv.finish_within(Duration::from_secs(15)))
            .await
            .unwrap();
    assert_eq!(code, 3, "{out}");
    assert!(
        start.elapsed() < Duration::from_secs(10),
        "{:?}",
        start.elapsed()
    );
    feeder.abort();
}
