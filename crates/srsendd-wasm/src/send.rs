//! The sending half of `srsendd/1` for a browser tab.
//!
//! The page chooses the files; the engine reads them through a [`Source`] one
//! chunk at a time, so a file is never held whole in memory. The tab must stay
//! open: it is the sender.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use iroh::endpoint::{Connection, presets};
use iroh::{Endpoint, RelayMode, RelayUrl};
use js_sys::{Array, Reflect, Uint8Array};
use srsendd_proto::hash::{self, Root, chunk_count, chunk_len};
use srsendd_proto::limits::{ALPN, CHUNK, MAX_TEXT, VERSION};
use srsendd_proto::msg::{self, CLAIM_LEN, Control, DataHeader, Ext, Have, Item};
use srsendd_proto::state::OfferAssembler;
use srsendd_proto::ticket::{Address, encode as write_ticket};
use wasm_bindgen::prelude::*;

use crate::{closed_as_stored, describe, fail, read, tls, write};

/// How long a receiver gets to finish the handshake.
const HANDSHAKE: Duration = Duration::from_secs(15);
/// How long to wait for a relay to take the endpoint in.
const ONLINE: Duration = Duration::from_secs(20);
/// How long the receiver that accepted may be away before another may have the
/// transfer, in milliseconds: the wait of the program.
const KEPT: f64 = 5.0 * 60.0 * 1000.0;
/// Offered items at most per frame, which keeps a frame under the limit.
const PER_FRAME: usize = 64;

#[wasm_bindgen]
extern "C" {
    /// The page's files.
    pub type Source;

    /// `length` bytes of file `index` from `offset`, as a `Uint8Array`.
    #[wasm_bindgen(method, catch)]
    async fn read(this: &Source, index: u32, offset: f64, length: u32) -> Result<JsValue, JsValue>;

    /// What happens, for the screen.
    pub type Events;

    /// `kind` is `connected`, `peer` (`note` is what the receiver calls
    /// itself), `accepted`, `progress` (with the bytes sent so far) or `retry`
    /// (the receiver went away and may come back; `note` says why).
    #[wasm_bindgen(method)]
    fn event(this: &Events, kind: &str, bytes: f64, note: &str);
}

fn get(object: &JsValue, key: &str) -> JsValue {
    Reflect::get(object, &JsValue::from_str(key)).unwrap_or(JsValue::UNDEFINED)
}

/// One transfer, waiting for a receiver.
#[wasm_bindgen]
pub struct Sender {
    endpoint: Endpoint,
    items: Vec<Item>,
    ticket: String,
    /// What this browser calls itself to the receiver.
    name: Option<String>,
    /// The receiver that accepted: only it gets the transfer.
    holder: Cell<Option<Holder>>,
}

/// Receivers are served one after the other, so a holder is away whenever the
/// next connection is looked at.
#[derive(Clone, Copy)]
struct Holder {
    token: [u8; CLAIM_LEN],
    /// When its last session ended.
    left: f64,
}

#[wasm_bindgen]
impl Sender {
    /// Opens an endpoint on `relays` (URLs), and prepares the offer from
    /// `items`: objects `{kind: "file", path, size, mtime}` or
    /// `{kind: "text", body}`. A text offer is one text item and nothing else.
    ///
    /// # Errors
    ///
    /// When a relay address or an item is not valid, or no relay takes the
    /// endpoint in.
    ///
    /// `name` is what this browser calls itself to the receiver, like "Chrome
    /// on Windows"; without one no name is sent.
    pub async fn start(
        relays: Array,
        items: Array,
        name: Option<String>,
    ) -> Result<Sender, JsError> {
        let mut urls = Vec::new();
        for relay in relays.iter() {
            let text = relay
                .as_string()
                .ok_or_else(|| fail("a relay is not text"))?;
            let url: RelayUrl = text
                .parse()
                .map_err(|e| fail(format!("bad relay address: {e}")))?;
            urls.push(url);
        }
        if urls.is_empty() {
            return Err(fail("no relay given"));
        }
        let mut offer = Vec::new();
        for item in items.iter() {
            let kind = get(&item, "kind").as_string().unwrap_or_default();
            offer.push(match kind.as_str() {
                "file" => Item::File {
                    path: get(&item, "path")
                        .as_string()
                        .ok_or_else(|| fail("a file has no name"))?,
                    size: get(&item, "size")
                        .as_f64()
                        .filter(|s| s.is_finite() && *s >= 0.0)
                        .ok_or_else(|| fail("a file has no size"))?
                        as u64,
                    mtime: get(&item, "mtime").as_f64().unwrap_or(0.0).max(0.0) as u64 / 1000,
                    ext: Ext::new(),
                },
                "text" => Item::Text {
                    body: get(&item, "body")
                        .as_string()
                        .ok_or_else(|| fail("a text has no body"))?,
                    ext: Ext::new(),
                },
                _ => return Err(fail("an item is neither a file nor a text")),
            });
        }
        if offer.is_empty() {
            return Err(fail("nothing to send"));
        }
        check(&offer)?;
        let endpoint = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Custom(urls.iter().cloned().collect()))
            .alpns(vec![ALPN.to_vec()])
            .crypto_provider(tls::provider())
            .transport_config(tls::transport(1, 0))
            .bind()
            .await
            .map_err(|e| fail(format!("cannot start: {e}")))?;
        n0_future::time::timeout(ONLINE, endpoint.online())
            .await
            .map_err(|_| fail("no relay answered"))?;
        // Like the program: the ticket names all of ours, so the receiver
        // finds the sender on whichever one it listens on.
        let addr = urls.iter().fold(endpoint.addr(), |addr, url| {
            addr.with_relay_url(url.clone())
        });
        let ticket = write_ticket(&Address {
            id: *addr.id.as_bytes(),
            addrs: Vec::new(),
            relays: addr.relay_urls().map(|url| url.to_string()).collect(),
        });
        Ok(Sender {
            endpoint,
            items: offer,
            ticket,
            name: name.as_deref().and_then(srsendd_proto::name::device),
            holder: Cell::new(None),
        })
    }

    /// The ticket to give to the receiver.
    pub fn ticket(&self) -> String {
        self.ticket.clone()
    }

    /// Waits for a receiver and sends the offer to it, then what it accepts.
    /// Returns when the receiver has verified everything, or fails when it
    /// declines or the data does not match.
    ///
    /// # Errors
    ///
    /// When the receiver declines or cannot verify the data, a file cannot be
    /// read, or the endpoint closes.
    pub async fn serve(self, source: Source, events: Events) -> Result<f64, JsError> {
        let result = loop {
            let Some(incoming) = self.endpoint.accept().await else {
                break Err(fail("the network endpoint closed"));
            };
            let attempt = async {
                let conn = n0_future::time::timeout(HANDSHAKE, async { incoming.await })
                    .await
                    .map_err(|_| Stop::Retry(fail("handshake timed out")))?
                    .map_err(|e| Stop::Retry(fail(format!("connection lost: {e}"))))?;
                let done = self.session(&conn, &source, &events).await;
                conn.close(0u32.into(), b"");
                done
            }
            .await;
            match attempt {
                Ok(moved) => break Ok(moved),
                // The receiver said no, or the data did not verify: final.
                Err(Stop::Final(e)) => break Err(e),
                // Not the receiver of this transfer: nothing has changed.
                Err(Stop::Other) => {}
                // The receiver may come back.
                Err(Stop::Retry(e)) => {
                    if let Some(holder) = self.holder.get() {
                        let left = js_sys::Date::now();
                        self.holder.set(Some(Holder { left, ..holder }));
                    }
                    let note = get(&JsValue::from(e), "message").as_string();
                    events.event("retry", 0.0, &note.unwrap_or_default());
                }
            }
        };
        self.endpoint.close().await;
        result
    }

    async fn greet(&self, tx: &mut noq::SendStream) -> Result<(), JsError> {
        let mut ext = Ext::from([(msg::hello::PROGRESS, vec![1])]);
        if let Some(name) = &self.name {
            ext.insert(msg::hello::NAME, name.as_bytes().to_vec());
        }
        write(
            tx,
            &Control::Hello {
                version: VERSION,
                ext,
            },
        )
        .await
    }

    /// Tells a device that another one has the transfer. It learns nothing
    /// about what is offered.
    async fn turn_away(&self, conn: &Connection, tx: &mut noq::SendStream) {
        let busy = Control::Cancel {
            reason: msg::reason::BUSY,
            ext: Ext::new(),
        };
        if self.greet(tx).await.is_ok() && write(tx, &busy).await.is_ok() {
            let _ = tx.finish();
            let _ = n0_future::time::timeout(Duration::from_secs(3), conn.closed()).await;
        }
    }

    async fn session(
        &self,
        conn: &Connection,
        source: &Source,
        events: &Events,
    ) -> Result<f64, Stop> {
        let retry = |e: JsError| Stop::Retry(e);
        let (mut tx, mut rx) = n0_future::time::timeout(HANDSHAKE, conn.accept_bi())
            .await
            .map_err(|_| Stop::Retry(fail("the receiver opened no stream")))?
            .map_err(|e| Stop::Retry(fail(format!("connection lost: {e}"))))?;
        let hello = read(&mut rx).await;
        let token = match &hello {
            Ok((Control::Hello { ext, .. }, ..)) => ext
                .get(&msg::hello::CLAIM)
                .and_then(|t| <[u8; CLAIM_LEN]>::try_from(t.as_slice()).ok()),
            _ => None,
        };
        // Before anything about this connection counts, or is shown.
        if let Some(holder) = self.holder.get()
            && token != Some(holder.token)
        {
            if js_sys::Date::now() - holder.left < KEPT {
                if hello.is_ok() {
                    self.turn_away(conn, &mut tx).await;
                }
                return Err(Stop::Other);
            }
            self.holder.set(None);
        }
        events.event("connected", 0.0, &tls::negotiated(conn));
        let reports = match hello.map_err(retry)?.0 {
            Control::Hello { version, ext } if version == VERSION => {
                // What the receiver calls itself, for the screen.
                if let Some(name) = ext
                    .get(&msg::hello::NAME)
                    .and_then(|n| srsendd_proto::name::device_from(n))
                {
                    events.event("peer", 0.0, &name);
                }
                ext.contains_key(&msg::hello::PROGRESS)
            }
            Control::Hello { version, .. } => {
                return Err(Stop::Final(fail(format!(
                    "the receiver runs another srsendd (protocol {version}, this page {VERSION})"
                ))));
            }
            _ => return Err(Stop::Retry(fail("the receiver did not greet us"))),
        };
        self.greet(&mut tx).await.map_err(retry)?;
        let total: u64 = self.items.iter().map(Item::size).sum();
        write(
            &mut tx,
            &Control::Offer {
                count: self.items.len() as u32,
                total_bytes: total,
                ext: Ext::new(),
            },
        )
        .await
        .map_err(retry)?;
        for items in self.items.chunks(PER_FRAME) {
            write(
                &mut tx,
                &Control::Items {
                    items: items.to_vec(),
                    ext: Ext::new(),
                },
            )
            .await
            .map_err(retry)?;
        }

        let mut have = vec![None::<Have>; self.items.len()];
        loop {
            match read(&mut rx).await.map_err(retry)?.0 {
                Control::Resume { have: list, .. } => {
                    for h in list {
                        let valid = match (
                            self.items.get(h.item as usize),
                            have.get_mut(h.item as usize),
                        ) {
                            (Some(Item::File { size, .. }), Some(slot))
                                if h.next_chunk == Have::ALL
                                    || h.next_chunk <= chunk_count(*size) =>
                            {
                                *slot = Some(h);
                                true
                            }
                            _ => false,
                        };
                        if !valid {
                            return Err(Stop::Final(fail("bad resume request")));
                        }
                    }
                }
                Control::Accept { .. } => break,
                Control::Cancel { reason, .. } if reason == msg::reason::DECLINED => {
                    return Err(Stop::Final(fail("the receiver declined")));
                }
                _ => return Err(Stop::Final(fail("unexpected message"))),
            }
        }
        if let Some(token) = token {
            let left = js_sys::Date::now();
            self.holder.set(Some(Holder { token, left }));
        }
        events.event("accepted", 0.0, "");
        let text = matches!(self.items.first(), Some(Item::Text { .. }));
        let resumed: u64 = self
            .items
            .iter()
            .zip(&have)
            .map(|(item, h)| match h {
                Some(h) if h.next_chunk == Have::ALL => item.size(),
                Some(h) => item.size().min(h.next_chunk.saturating_mul(CHUNK as u64)),
                None => 0,
            })
            .sum();
        let progress = Progress {
            reports,
            resumed,
            sent: Cell::new(resumed),
            acked: Cell::new(resumed),
        };
        // The control stream is read on its own while the data flows.
        let answer = Rc::new(RefCell::new(None));
        let progress = Rc::new(progress);
        wasm_bindgen_futures::spawn_local(listen(rx, progress.clone(), answer.clone()));
        let mut moved = 0u64;
        if !text {
            moved = match self.send_data(conn, source, events, &have, &progress).await {
                // A receiver that says "stored" before the data was sent is wrong.
                Err(Stop::Retry(_)) if closed_as_stored(conn) => {
                    return Err(Stop::Final(fail(
                        "the receiver said it had stored everything before all data was sent",
                    )));
                }
                other => other?,
            };
        }
        let answer = loop {
            if let Some(answer) = answer.borrow_mut().take() {
                break answer;
            }
            if reports && !text {
                events.event("progress", progress.shown(), "");
            }
            n0_future::time::sleep(Duration::from_millis(100)).await;
        };
        // `Complete` was lost on the way, the close frame was not: all data is sent, so
        // "verified and stored" is the end of the transfer.
        if answer.is_err() && closed_as_stored(conn) {
            events.event("progress", total as f64, "");
            return Ok(if text { total } else { moved } as f64);
        }
        match answer.map_err(retry)? {
            Control::Complete { .. } => {
                events.event("progress", total as f64, "");
                Ok(if text { total } else { moved } as f64)
            }
            Control::Cancel { .. } => Err(Stop::Final(fail("the receiver rejected the data"))),
            _ => Err(Stop::Final(fail("unexpected message"))),
        }
    }

    async fn send_data(
        &self,
        conn: &Connection,
        source: &Source,
        events: &Events,
        have: &[Option<Have>],
        progress: &Progress,
    ) -> Result<u64, Stop> {
        let lost = |e: &dyn std::fmt::Display| Stop::Retry(fail(format!("connection lost: {e}")));
        let mut stream = conn.open_uni().await.map_err(|e| lost(&e))?;
        let mut moved = 0u64;
        for (index, item) in self.items.iter().enumerate() {
            let Item::File { size, .. } = item else {
                continue;
            };
            let have = have[index];
            if have.is_some_and(|h| h.next_chunk == Have::ALL) {
                continue;
            }
            let index = index as u32;
            // Resume only if the last chunk the receiver holds is still the same.
            let mut start = 0;
            if let Some(h) = have
                && h.next_chunk > 0
                && hash::chunk(&read_chunk(source, index, h.next_chunk - 1, *size).await?)
                    == h.last_hash
            {
                start = h.next_chunk;
            }
            let header = DataHeader {
                item: index,
                start_chunk: start,
            };
            stream
                .write_all(&header.encode())
                .await
                .map_err(|e| lost(&e))?;
            let mut root = Root::new();
            for chunk in 0..chunk_count(*size) {
                let buf = read_chunk(source, index, chunk, *size).await?;
                let digest = hash::chunk(&buf);
                root.push(&digest);
                if chunk >= start {
                    stream.write_all(&buf).await.map_err(|e| lost(&e))?;
                    stream.write_all(&digest).await.map_err(|e| lost(&e))?;
                    moved += buf.len() as u64;
                    progress.sent.set(progress.resumed + moved);
                    events.event(
                        "progress",
                        if progress.reports {
                            progress.shown()
                        } else {
                            moved as f64
                        },
                        "",
                    );
                }
            }
            stream
                .write_all(&root.finish())
                .await
                .map_err(|e| lost(&e))?;
        }
        let end = DataHeader {
            item: DataHeader::END,
            start_chunk: 0,
        };
        stream
            .write_all(&end.encode())
            .await
            .map_err(|e| lost(&e))?;
        stream.finish().map_err(|e| lost(&e))?;
        Ok(moved)
    }
}

/// The same rules the receiver applies, so that a bad name or a long text fails
/// here and not on the other side.
fn check(items: &[Item]) -> Result<(), JsError> {
    if let [Item::Text { body, .. }] = items
        && body.len() > MAX_TEXT
    {
        return Err(fail(format!(
            "text over {MAX_TEXT} bytes: send it as a file instead"
        )));
    }
    let refused = |e: &dyn std::fmt::Display| fail(format!("cannot send: {e}"));
    let total = items
        .iter()
        .fold(0u64, |sum, i| sum.saturating_add(i.size()));
    let mut offer = OfferAssembler::new(items.len() as u32, total).map_err(|e| refused(&e))?;
    for part in items.chunks(PER_FRAME) {
        let frame = msg::encode_frame(&Control::Items {
            items: part.to_vec(),
            ext: Ext::new(),
        })
        .map_err(|e| refused(&e))?;
        offer
            .push(part.to_vec(), frame.len())
            .map_err(|e| refused(&e))?;
    }
    Ok(())
}

/// What the receiver says it holds, next to what was sent.
struct Progress {
    /// Both sides announced progress messages.
    reports: bool,
    /// Bytes the receiver had before this connection.
    resumed: u64,
    /// Bytes of the offer handed to the network, counting `resumed`.
    sent: Cell<u64>,
    /// The receiver's number, kept honest: never down, never over `sent`.
    acked: Cell<u64>,
}

impl Progress {
    fn shown(&self) -> f64 {
        self.acked.get().min(self.sent.get()) as f64
    }
}

/// Reads the control stream up to the receiver's answer. A receiver can send
/// progress as often as it likes; more than a few a second are dropped unread.
async fn listen(
    mut rx: noq::RecvStream,
    progress: Rc<Progress>,
    answer: Rc<RefCell<Option<Result<Control, JsError>>>>,
) {
    let mut gate = msg::RateGate::new(msg::PROGRESS_PER_SECOND, js_sys::Date::now() as u64);
    loop {
        match read(&mut rx).await.map(|m| m.0) {
            Ok(Control::Progress { bytes, .. }) => {
                // Not agreed: a receiver that sends it anyway is ignored.
                if progress.reports && gate.take(js_sys::Date::now() as u64) {
                    let honest = bytes.min(progress.sent.get());
                    progress.acked.set(progress.acked.get().max(honest));
                }
            }
            other => {
                *answer.borrow_mut() = Some(other);
                return;
            }
        }
    }
}

/// One chunk of file `index`, read by the page and checked for length.
async fn read_chunk(source: &Source, index: u32, chunk: u64, size: u64) -> Result<Vec<u8>, Stop> {
    let offset = chunk as f64 * CHUNK as f64;
    let length = chunk_len(size, chunk) as u32;
    let value = source
        .read(index, offset, length)
        .await
        .map_err(|e| Stop::Final(fail(format!("cannot read the file: {}", describe(&e)))))?;
    let bytes = Uint8Array::new(&value).to_vec();
    if bytes.len() != length as usize {
        return Err(Stop::Final(fail("a file changed while sending")));
    }
    Ok(bytes)
}

/// Why one receiver's session ended.
enum Stop {
    /// Nobody else would do better: declined, damaged, a file that cannot be read.
    Final(JsError),
    /// The connection broke: the receiver may come back.
    Retry(JsError),
    /// Another device has the transfer.
    Other,
}
