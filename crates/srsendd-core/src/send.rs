//! Sending side of a transfer.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Duration;

use bytes::Bytes;
use iroh::Endpoint;
use iroh::endpoint::{Connection, Incoming};
use iroh_tickets::{Ticket, endpoint::EndpointTicket};
use srsendd_proto::hash::{self, Root, chunk_count, chunk_len};
use srsendd_proto::limits::{CHUNK, MAX_FRAME, VERSION};
use srsendd_proto::msg::{self, Control, DataHeader, Ext, Have, Item};
use tokio::sync::{mpsc, watch};

use crate::endpoint::{self, Relay};
use crate::error::{Error, failed, lost};
use crate::event::{Done, Event, Sink, Summary};
use crate::inbound::{Gate, plausible};
use crate::sink::at;
use crate::source::{self, Entry, Source};
use crate::wire::{self, close};

/// What to send.
#[derive(Debug, Clone)]
pub enum Content {
    /// Files and folders.
    Paths(Vec<PathBuf>),
    /// A text message.
    Text(String),
}

/// Settings of a sender.
#[derive(Debug, Clone)]
pub struct SendConfig {
    /// What to send.
    pub content: Content,
    /// Relays.
    pub relay: Relay,
}

/// Resolves when the caller asks to stop. Unlike `wait_for` itself it holds no
/// lock guard afterwards, so it can be used in a task.
pub(crate) async fn wait_stop(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|s| *s).await;
}

const HANDSHAKE: Duration = Duration::from_secs(15);

/// Offers the content, waits for a receiver and serves it. Returns after one
/// complete transfer, a refusal, or when `stop` turns true.
pub async fn send(
    config: SendConfig,
    events: Sink,
    mut stop: watch::Receiver<bool>,
) -> Result<Done, Error> {
    let content = config.content;
    let source = tokio::task::spawn_blocking(move || match content {
        Content::Paths(p) => source::paths(&p),
        Content::Text(t) => source::text(t),
    })
    .await
    .map_err(|e| failed("cannot read the files", e))??;
    for skipped in &source.skipped {
        let _ = events.send(Event::Warning(skipped.clone()));
    }
    let summary = Summary::of(source.entries.iter().map(|e| &e.item));
    let Source { entries, .. } = source;
    let entries = Arc::new(entries);

    let ep = endpoint::bind(&config.relay, true).await?;
    endpoint::ready(&ep, &config.relay).await;
    let ticket = Ticket::encode_string(&EndpointTicket::new(ep.addr()));
    let _ = events.send(Event::Ticket { ticket, summary });

    let result = serve_until_done(&ep, &entries, &events, &mut stop).await;
    ep.close().await;
    result
}

async fn serve_until_done(
    ep: &Endpoint,
    entries: &Arc<Vec<Entry>>,
    events: &Sink,
    stop: &mut watch::Receiver<bool>,
) -> Result<Done, Error> {
    let mut gate = Gate::new();
    let flag = stop.clone();
    let (done_tx, mut done_rx) = mpsc::unbounded_channel::<Result<Done, Error>>();
    loop {
        tokio::select! {
            incoming = ep.accept() => {
                let Some(incoming) = incoming else {
                    return Err(Error::Failed("the network endpoint closed".to_string()));
                };
                if !plausible(&incoming) || !gate.admit() {
                    if let Some(line) = gate.dropped() {
                        let _ = events.send(Event::Debug(line));
                    }
                    // No reply at all: nothing to amplify or to probe.
                    incoming.ignore();
                    continue;
                }
                let (entries, events, done) = (entries.clone(), events.clone(), done_tx.clone());
                let stop = flag.clone();
                tokio::spawn(async move {
                    let _ = done.send(session(incoming, entries, events, stop).await);
                });
            }
            Some(result) = done_rx.recv() => {
                gate.release();
                match result {
                    Ok(done) => return Ok(done),
                    Err(e @ (Error::Declined | Error::Cancelled | Error::Verify(_))) => return Err(e),
                    // The receiver may come back.
                    Err(e) => {
                        let _ = events.send(Event::Warning(format!("{e}; still waiting")));
                    }
                }
            }
            () = wait_stop(stop) => {
                // Sessions watch the same flag and close their connections.
                while gate.in_use() {
                    if done_rx.recv().await.is_none() {
                        break;
                    }
                    gate.release();
                }
                return Err(Error::Cancelled);
            }
        }
    }
}

async fn session(
    incoming: Incoming,
    entries: Arc<Vec<Entry>>,
    events: Sink,
    mut stop: watch::Receiver<bool>,
) -> Result<Done, Error> {
    let conn = tokio::time::timeout(HANDSHAKE, async { incoming.await })
        .await
        .map_err(|_| Error::Lost("handshake timed out".to_string()))?
        .map_err(lost)?;
    let _ = events.send(Event::Connected);
    let watcher = endpoint::watch_path(&conn, events.clone());
    let result = tokio::select! {
        r = serve(&conn, entries, &events) => r.map_err(|e| wire::explain(&conn, e)),
        () = wait_stop(&mut stop) => Err(Error::Cancelled),
    };
    watcher.abort();
    let code = match &result {
        Ok(_) | Err(Error::Declined) => close::DONE,
        Err(Error::Cancelled) => close::CANCELLED,
        Err(Error::Lost(_)) => close::DONE,
        Err(_) => close::FAILED,
    };
    conn.close(code.into(), b"");
    result
}

async fn serve(conn: &Connection, entries: Arc<Vec<Entry>>, events: &Sink) -> Result<Done, Error> {
    let (mut tx, mut rx) = tokio::time::timeout(HANDSHAKE, conn.accept_bi())
        .await
        .map_err(|_| Error::Lost("the receiver opened no stream".to_string()))?
        .map_err(lost)?;
    match wire::read(&mut rx).await?.0 {
        Control::Hello { version, .. } if version == VERSION => {}
        _ => {
            return Err(Error::Failed(
                "the receiver speaks another version".to_string(),
            ));
        }
    }
    wire::write(
        &mut tx,
        &Control::Hello {
            version: VERSION,
            ext: Ext::new(),
        },
    )
    .await?;
    let total_bytes: u64 = entries.iter().map(|e| e.item.size()).sum();
    wire::write(
        &mut tx,
        &Control::Offer {
            count: entries.len() as u32,
            total_bytes,
            ext: Ext::new(),
        },
    )
    .await?;
    for items in frames(&entries) {
        wire::write(
            &mut tx,
            &Control::Items {
                items,
                ext: Ext::new(),
            },
        )
        .await?;
    }

    let mut have = vec![None::<Have>; entries.len()];
    loop {
        match wire::read(&mut rx).await?.0 {
            Control::Resume { have: list, .. } => {
                for h in list {
                    let slot = have.get_mut(h.item as usize);
                    let valid = match (entries.get(h.item as usize).map(|e| &e.item), slot) {
                        (Some(Item::File { size, .. }), Some(slot))
                            if h.next_chunk == Have::ALL || h.next_chunk <= chunk_count(*size) =>
                        {
                            *slot = Some(h);
                            true
                        }
                        _ => false,
                    };
                    if !valid {
                        return Err(Error::Failed("bad resume request".to_string()));
                    }
                }
            }
            Control::Accept { .. } => break,
            Control::Cancel { reason, .. } if reason == msg::reason::DECLINED => {
                return Err(Error::Declined);
            }
            _ => return Err(Error::Failed("unexpected message".to_string())),
        }
    }

    let text = matches!(entries.first().map(|e| &e.item), Some(Item::Text { .. }));
    let resumed: u64 = entries
        .iter()
        .zip(&have)
        .map(|(e, h)| match h {
            Some(h) if h.next_chunk == Have::ALL => e.item.size(),
            Some(h) => e.item.size().min(h.next_chunk.saturating_mul(CHUNK as u64)),
            None => 0,
        })
        .sum();
    let _ = events.send(Event::Accepted { resumed });
    let files = entries
        .iter()
        .filter(|e| matches!(e.item, Item::File { .. }))
        .count() as u64;

    let mut moved = 0;
    if !text {
        let done = Arc::new(AtomicU64::new(resumed));
        let ticker = progress(done.clone(), total_bytes, events.clone());
        let sent = send_data(conn, entries.clone(), have, events, &done).await;
        ticker.abort();
        moved = sent?;
        let _ = events.send(Event::Progress {
            done: total_bytes,
            total: total_bytes,
        });
    }

    match wire::read(&mut rx).await?.0 {
        // The transfer ends when the receiver has verified it.
        Control::Complete { .. } => {
            let _ = events.send(Event::Progress {
                done: total_bytes,
                total: total_bytes,
            });
        }
        Control::Cancel { .. } => {
            return Err(Error::Verify("the receiver rejected the data".to_string()));
        }
        _ => return Err(Error::Failed("unexpected message".to_string())),
    }
    Ok(Done {
        files,
        bytes: total_bytes,
        moved: if text { total_bytes } else { moved },
    })
}

/// Splits the offer into frames that each stay under the frame limit.
fn frames(entries: &[Entry]) -> impl Iterator<Item = Vec<Item>> + '_ {
    let mut rest = entries;
    std::iter::from_fn(move || {
        let mut size = 64;
        let take = rest
            .iter()
            .take_while(|e| {
                size += match &e.item {
                    Item::File { path, .. } | Item::Folder { path, .. } => path.len() + 32,
                    Item::Text { body, .. } => body.len() + 16,
                };
                size < MAX_FRAME
            })
            .count();
        let (now, later) = rest.split_at(take);
        rest = later;
        (!now.is_empty()).then(|| now.iter().map(|e| e.item.clone()).collect())
    })
}

/// Reports progress five times a second.
pub(crate) fn progress(
    done: Arc<AtomicU64>,
    total: u64,
    events: Sink,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        loop {
            tick.tick().await;
            let _ = events.send(Event::Progress {
                done: done.load(Relaxed),
                total,
            });
        }
    })
}

enum Piece {
    Frame(Vec<u8>),
    Data(Vec<u8>),
    FileEnd(u32, [u8; 32]),
}

async fn send_data(
    conn: &Connection,
    entries: Arc<Vec<Entry>>,
    have: Vec<Option<Have>>,
    events: &Sink,
    done: &AtomicU64,
) -> Result<u64, Error> {
    let mut stream = conn.open_uni().await.map_err(lost)?;
    let (tx, mut rx) = mpsc::channel::<Piece>(4);
    // Reading and hashing run on their own thread, beside the network.
    let list = entries.clone();
    let reader = tokio::task::spawn_blocking(move || read_files(&list, &have, &tx));
    let mut moved = 0;
    while let Some(piece) = rx.recv().await {
        match piece {
            Piece::Frame(bytes) => stream.write_all(&bytes).await.map_err(lost)?,
            Piece::Data(bytes) => {
                let len = bytes.len() as u64;
                // Hands the buffer to QUIC without copying it.
                stream.write_chunk(Bytes::from(bytes)).await.map_err(lost)?;
                done.fetch_add(len, Relaxed);
                moved += len;
            }
            Piece::FileEnd(item, root) => {
                stream.write_all(&root).await.map_err(lost)?;
                if let Some(Item::File { path, size, .. }) =
                    entries.get(item as usize).map(|e| &e.item)
                {
                    let _ = events.send(Event::FileDone {
                        path: path.clone(),
                        size: *size,
                    });
                }
            }
        }
    }
    reader.await.map_err(|e| failed("reading stopped", e))??;
    let end = DataHeader {
        item: DataHeader::END,
        start_chunk: 0,
    };
    stream.write_all(&end.encode()).await.map_err(lost)?;
    stream.finish().map_err(lost)?;
    Ok(moved)
}

fn read_files(
    entries: &[Entry],
    have: &[Option<Have>],
    out: &mpsc::Sender<Piece>,
) -> Result<(), Error> {
    // A closed channel means the connection failed and was already reported.
    macro_rules! put {
        ($piece:expr) => {
            if out.blocking_send($piece).is_err() {
                return Ok(());
            }
        };
    }
    for (index, entry) in entries.iter().enumerate() {
        let Item::File { path, size, .. } = &entry.item else {
            continue;
        };
        let have = have[index];
        if have.is_some_and(|h| h.next_chunk == Have::ALL) {
            continue;
        }
        let changed = |e: std::io::Error| failed(&format!("{path} changed or cannot be read"), e);
        let meta = std::fs::symlink_metadata(&entry.local).map_err(changed)?;
        if !meta.is_file() || meta.len() != *size {
            return Err(Error::Failed(format!("{path} changed while sending")));
        }
        let file = File::open(&entry.local).map_err(changed)?;
        let read = |index: u64| -> Result<Vec<u8>, Error> {
            let mut buf = vec![0; chunk_len(*size, index)];
            at::read_exact(&file, &mut buf, index * CHUNK as u64).map_err(changed)?;
            Ok(buf)
        };
        // Resume only if the last chunk the receiver holds is still the same.
        let mut start = 0;
        if let Some(h) = have
            && h.next_chunk > 0
            && hash::chunk(&read(h.next_chunk - 1)?) == h.last_hash
        {
            start = h.next_chunk;
        }
        let header = DataHeader {
            item: index as u32,
            start_chunk: start,
        };
        put!(Piece::Frame(header.encode().to_vec()));
        let mut root = Root::new();
        for chunk in 0..chunk_count(*size) {
            let buf = read(chunk)?;
            let hash = hash::chunk(&buf);
            root.push(&hash);
            if chunk >= start {
                put!(Piece::Data(buf));
                put!(Piece::Frame(hash.to_vec()));
            }
        }
        put!(Piece::FileEnd(index as u32, root.finish()));
    }
    Ok(())
}
