//! The srsendd engine for browsers.
//!
//! A browser has no UDP socket, no threads and no filesystem, so everything
//! here goes through a relay over WebSocket and the page decides where the
//! bytes go. [`Receiver`] speaks the receiving half of `srsendd/1`: it dials
//! the sender named in a ticket, reads the offer, and after the user accepts
//! hands every verified chunk to a JavaScript sink.

mod send;
mod tls;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::time::Duration;

use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, TransportAddr};
use iroh_tickets::{Ticket, endpoint::EndpointTicket};
use js_sys::{Array, Object, Reflect, Uint8Array};
use srsendd_proto::hash::{self, Hash, Root, chunk_count, chunk_len};
use srsendd_proto::limits::{ALPN, VERSION};
use srsendd_proto::msg::{self, CLAIM_LEN, Control, DataHeader, Ext, Have, Item};
use srsendd_proto::state::{Offer, OfferAssembler};
use srsendd_proto::ticket::{Parsed, TicketError, parse};
use wasm_bindgen::prelude::*;

/// The close code of a receiver that has verified and stored everything.
pub(crate) const CLOSE_STORED: u32 = 3;

/// The close code of a sender that was stopped.
const CLOSE_CANCELLED: u32 = 1;
/// The close code of a side that failed.
const CLOSE_FAILED: u32 = 2;

/// Replaces a lost connection with what the sender meant by closing it, if it
/// did: then dialing again is of no use.
fn explain(conn: &Connection, halt: Halt) -> Halt {
    let (Halt::Lost(_), Some(ConnectionError::ApplicationClosed(f))) = (&halt, conn.close_reason())
    else {
        return halt;
    };
    match u32::try_from(f.error_code.into_inner()) {
        Ok(CLOSE_CANCELLED) => stop("the sender cancelled the transfer"),
        Ok(CLOSE_FAILED) => stop("the sender reported a failure"),
        _ => halt,
    }
}

/// Whether the peer closed the connection saying it verified and stored everything.
pub(crate) fn closed_as_stored(conn: &Connection) -> bool {
    matches!(
        conn.close_reason(),
        Some(ConnectionError::ApplicationClosed(f)) if u32::try_from(f.error_code.into_inner()) == Ok(CLOSE_STORED)
    )
}

/// How long the sender gets to answer the dial.
const CONNECT: Duration = Duration::from_secs(30);
/// Entries per resume frame, well under the frame limit.
const HAVE_PER_FRAME: usize = 1000;

/// Where the page puts what arrives. Each method may return a promise; the
/// receiver waits for it, so a slow disk slows the transfer down instead of
/// filling the memory of the tab.
#[wasm_bindgen]
extern "C" {
    /// The page's side of a transfer.
    pub type Sink;

    /// A file starts. Nothing for it has been verified yet.
    #[wasm_bindgen(method, catch)]
    async fn begin(this: &Sink, index: u32, path: &str, size: f64) -> Result<JsValue, JsValue>;

    /// The next bytes of the file. Each chunk was checked against its hash.
    #[wasm_bindgen(method, catch)]
    async fn chunk(this: &Sink, index: u32, data: Uint8Array) -> Result<JsValue, JsValue>;

    /// The file is complete and its root hash matched (hex).
    #[wasm_bindgen(method, catch)]
    async fn end(this: &Sink, index: u32, root: &str) -> Result<JsValue, JsValue>;
}

/// What a JavaScript error says, in words for a person.
pub(crate) fn describe(value: &JsValue) -> String {
    let field = |key: &str| {
        Reflect::get(value, &JsValue::from_str(key))
            .ok()
            .and_then(|v| v.as_string())
            .unwrap_or_default()
    };
    if field("name") == "QuotaExceededError" {
        return "there is no space left for it".to_string();
    }
    let message = field("message");
    if message.is_empty() {
        value.as_string().unwrap_or_else(|| format!("{value:?}"))
    } else {
        message
    }
}

pub(crate) fn fail(message: impl std::fmt::Display) -> JsError {
    JsError::new(&message.to_string())
}

/// A ticket's sender address with only its relays kept: a browser cannot send
/// UDP, so the direct addresses would only slow the dial down.
fn relay_only(ticket: &str) -> Result<EndpointAddr, JsError> {
    let not_ours = || fail("that is not a srsendd ticket");
    let parsed = parse(ticket).map_err(|e| {
        fail(match e {
            TicketError::NotATicket => "that is not a srsendd ticket".to_string(),
            TicketError::Older => {
                "that ticket is from an older srsendd: ask the sender to update srsendd".to_string()
            }
            TicketError::Newer(v) => {
                format!("that ticket is from a newer srsendd (ticket version {v}): update srsendd")
            }
        })
    })?;
    let (id, relays): (EndpointId, Vec<TransportAddr>) = match parsed {
        Parsed::Legacy(body) => {
            let ticket: EndpointTicket = Ticket::decode_string(body).map_err(|_| not_ours())?;
            let addr = ticket.endpoint_addr().clone();
            let relays = addr
                .addrs
                .iter()
                .filter(|a| a.is_relay())
                .cloned()
                .collect();
            (addr.id, relays)
        }
        Parsed::Current(address) => {
            let id = EndpointId::from_bytes(&address.id).map_err(|_| not_ours())?;
            let relays = address
                .relays
                .iter()
                .map(|url| {
                    url.parse::<RelayUrl>()
                        .map(TransportAddr::Relay)
                        .map_err(|_| not_ours())
                })
                .collect::<Result<_, _>>()?;
            (id, relays)
        }
    };
    if relays.is_empty() {
        return Err(fail(
            "that ticket names no relay, and a browser can only use a relay",
        ));
    }
    Ok(EndpointAddr::from_parts(id, relays))
}

/// Why the receiving side stopped.
enum Halt {
    /// The connection: what is stored stays, and dialing again may go on.
    Lost(JsError),
    /// Anything else: the transfer is over.
    Final(JsError),
}

fn lost(e: impl std::fmt::Display) -> Halt {
    Halt::Lost(fail(format!("connection lost: {e}")))
}

fn stop(message: impl std::fmt::Display) -> Halt {
    Halt::Final(fail(message))
}

impl From<Halt> for JsError {
    fn from(halt: Halt) -> Self {
        match halt {
            Halt::Lost(e) | Halt::Final(e) => e,
        }
    }
}

async fn write_frame(tx: &mut SendStream, message: &Control) -> Result<(), Halt> {
    let frame = msg::encode_frame(message).map_err(|e| stop(format!("cannot encode: {e}")))?;
    tx.write_all(&frame).await.map_err(lost)
}

async fn read_frame(rx: &mut RecvStream) -> Result<(Control, usize), Halt> {
    let mut header = [0; 4];
    rx.read_exact(&mut header).await.map_err(lost)?;
    let len = msg::frame_len(header).map_err(|e| stop(format!("bad peer: {e:?}")))?;
    let mut payload = vec![0; len];
    rx.read_exact(&mut payload).await.map_err(lost)?;
    let message = msg::decode(&payload).map_err(|e| stop(format!("bad peer: {e:?}")))?;
    Ok((message, len))
}

pub(crate) async fn write(tx: &mut SendStream, message: &Control) -> Result<(), JsError> {
    Ok(write_frame(tx, message).await?)
}

pub(crate) async fn read(rx: &mut RecvStream) -> Result<(Control, usize), JsError> {
    Ok(read_frame(rx).await?)
}

/// Why the sender turned this receiver away, in words.
fn refusal(reason: u32) -> Option<Halt> {
    match reason {
        msg::reason::BUSY => Some(stop("the sender is already sending to another device")),
        msg::reason::RELEASED => Some(stop("the sender gave this transfer to another device")),
        _ => None,
    }
}

/// What the sender says on the control stream after the offer was accepted: only
/// a refusal. It never returns for a stream that simply ends.
async fn from_sender(rx: &mut RecvStream) -> Result<f64, Halt> {
    match read_frame(rx).await {
        Ok((Control::Cancel { reason, .. }, _)) => {
            Err(refusal(reason).unwrap_or_else(|| stop("the sender sent something unexpected")))
        }
        Ok(_) => Err(stop("the sender sent something unexpected")),
        Err(_) => std::future::pending().await,
    }
}

async fn read_offer(rx: &mut RecvStream) -> Result<Offer, Halt> {
    let refused = |e| stop(format!("bad peer: {e:?}"));
    let (count, total_bytes) = match read_frame(rx).await?.0 {
        Control::Offer {
            count, total_bytes, ..
        } => (count, total_bytes),
        // Turned away before the offer: another device has the transfer.
        Control::Cancel { reason, .. } => {
            return Err(refusal(reason).unwrap_or_else(|| stop("the sender made no offer")));
        }
        _ => return Err(stop("the sender made no offer")),
    };
    let mut offer = OfferAssembler::new(count, total_bytes).map_err(refused)?;
    loop {
        let (message, len) = read_frame(rx).await?;
        let Control::Items { items, .. } = message else {
            return Err(stop("the offer was cut short"));
        };
        if offer.push(items, len).map_err(refused)? {
            return offer.finish().map_err(refused);
        }
    }
}

async fn read_exact(rx: &mut RecvStream, buf: &mut [u8]) -> Result<(), Halt> {
    rx.read_exact(buf).await.map_err(lost)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// How far one file got.
struct Partial {
    /// The root over the chunks that are stored.
    root: Root,
    /// The first chunk that is not stored.
    next: u64,
    /// The hash of the chunk before it.
    last: Hash,
    /// Complete, and its root matched.
    done: bool,
}

struct State {
    token: [u8; CLAIM_LEN],
    /// The offer the person accepted.
    offer: Option<Offer>,
    /// The files that were begun, by their place in the offer.
    files: BTreeMap<usize, Partial>,
    /// Bytes that are verified and stored.
    moved: u64,
    /// The last attempt ended because the connection was lost.
    lost: bool,
}

/// What a tab keeps of one transfer while it dials again: who it is to the
/// sender and what is already stored. The page holds one for a transfer and
/// gives a share of it to every [`Receiver::connect`].
#[wasm_bindgen]
pub struct Kept(Rc<RefCell<State>>);

impl Default for Kept {
    fn default() -> Self {
        Self::new()
    }
}

#[wasm_bindgen]
impl Kept {
    /// A new transfer, with a random token that names this tab to the sender.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Kept {
        let mut token = [0; CLAIM_LEN];
        token.copy_from_slice(&iroh::SecretKey::generate().to_bytes()[..CLAIM_LEN]);
        Kept(Rc::new(RefCell::new(State {
            token,
            offer: None,
            files: BTreeMap::new(),
            moved: 0,
            lost: false,
        })))
    }

    /// The same transfer again, to hand to [`Receiver::connect`].
    pub fn share(&self) -> Kept {
        Kept(self.0.clone())
    }

    /// Whether the last attempt ended because the connection was lost. What is
    /// stored is still good then, and dialing again goes on from there.
    pub fn lost(&self) -> bool {
        self.0.borrow().lost
    }

    /// Bytes that are verified and stored.
    pub fn moved(&self) -> f64 {
        self.0.borrow().moved as f64
    }

    fn halted(&self, halt: Halt) -> JsError {
        self.0.borrow_mut().lost = matches!(halt, Halt::Lost(_));
        halt.into()
    }
}

/// One connection of a transfer, from the dial to its end.
#[wasm_bindgen]
pub struct Receiver {
    kept: Kept,
    endpoint: Endpoint,
    conn: Connection,
    tx: SendStream,
    /// The sender's side of the control stream, kept open: a refusal arrives there.
    rx: RecvStream,
    offer: Offer,
    negotiated: String,
    /// Both sides announced progress messages.
    reports: bool,
    /// What the sender calls itself, if it said so.
    peer: Option<String>,
}

#[wasm_bindgen]
impl Receiver {
    /// Dials the sender in `ticket` through its relay, greets it and reads the
    /// offer. Nothing is accepted yet.
    ///
    /// # Errors
    ///
    /// When the ticket is not one, the sender does not answer, or it does not
    /// speak this version of the protocol.
    ///
    /// `name` is what this browser calls itself to the sender, like "Firefox
    /// on Linux"; without one no name is sent. `kept` is the transfer this
    /// connection belongs to; without one a new transfer starts.
    pub async fn connect(
        ticket: String,
        name: Option<String>,
        kept: Option<Kept>,
    ) -> Result<Receiver, JsError> {
        let kept = kept.unwrap_or_default();
        kept.0.borrow_mut().lost = false;
        match Self::dial(ticket, name, kept.share()).await {
            Ok(receiver) => Ok(receiver),
            Err(halt) => Err(kept.halted(halt)),
        }
    }

    async fn dial(ticket: String, name: Option<String>, kept: Kept) -> Result<Receiver, Halt> {
        let addr = relay_only(&ticket).map_err(Halt::Final)?;
        let expected = addr.id;
        tls::watch();
        let endpoint = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Custom(addr.relay_urls().cloned().collect()))
            .crypto_provider(tls::provider())
            .transport_config(tls::transport(0, 1))
            .bind()
            .await
            .map_err(|e| stop(format!("cannot start: {e}")))?;
        let conn = n0_future::time::timeout(CONNECT, endpoint.connect(addr, ALPN))
            .await
            .map_err(|_| Halt::Lost(fail("the sender did not answer")))?
            .map_err(|e| Halt::Lost(fail(format!("cannot reach the sender: {e}"))))?;
        if conn.remote_id() != expected {
            return Err(stop("the peer is not the one in the ticket"));
        }
        match Self::greet(endpoint.clone(), conn.clone(), name, kept).await {
            Err(halt) => Err(explain(&conn, halt)),
            receiver => receiver,
        }
    }

    async fn greet(
        endpoint: Endpoint,
        conn: Connection,
        name: Option<String>,
        kept: Kept,
    ) -> Result<Receiver, Halt> {
        let (mut tx, mut rx) = conn.open_bi().await.map_err(lost)?;
        // A sender that does not know a key ignores it. The token says that a
        // later connection of this tab is the same receiver.
        let token = kept.0.borrow().token.to_vec();
        let mut ext = Ext::from([(msg::hello::PROGRESS, vec![1]), (msg::hello::CLAIM, token)]);
        if let Some(name) = name.as_deref().and_then(srsendd_proto::name::device) {
            ext.insert(msg::hello::NAME, name.into_bytes());
        }
        write_frame(
            &mut tx,
            &Control::Hello {
                version: VERSION,
                ext,
            },
        )
        .await?;
        let (reports, peer) = match read_frame(&mut rx).await?.0 {
            Control::Hello { version, ext } if version == VERSION => (
                ext.contains_key(&msg::hello::PROGRESS),
                ext.get(&msg::hello::NAME)
                    .and_then(|n| srsendd_proto::name::device_from(n)),
            ),
            Control::Hello { version, .. } => {
                return Err(stop(format!(
                    "the sender runs another srsendd (protocol {version}, this page {VERSION})"
                )));
            }
            _ => return Err(stop("the sender did not greet us")),
        };
        let offer = read_offer(&mut rx).await?;
        // A later connection must offer what the person accepted.
        if kept.0.borrow().offer.as_ref().is_some_and(|o| *o != offer) {
            return Err(stop("the sender now offers something else"));
        }
        let negotiated = tls::negotiated(&conn);
        Ok(Receiver {
            kept,
            endpoint,
            conn,
            tx,
            rx,
            offer,
            negotiated,
            reports,
            peer,
        })
    }

    /// What the sender calls itself, cleaned and at most 32 characters, or
    /// nothing when it sent no name. Anybody can claim any name.
    pub fn peer(&self) -> Option<String> {
        self.peer.clone()
    }

    /// What the two ends agreed for encryption, in words: the key exchange
    /// group and the cipher suite.
    pub fn negotiated(&self) -> String {
        self.negotiated.clone()
    }

    /// What is offered: an array of `{kind, path, size}` for files,
    /// `{kind: "folder", path}` and `{kind: "text", body}`.
    pub fn offer(&self) -> Array {
        let list = Array::new();
        for item in &self.offer.items {
            let o = Object::new();
            let set = |k: &str, v: JsValue| {
                let _ = Reflect::set(&o, &JsValue::from_str(k), &v);
            };
            match item {
                Item::File { path, size, .. } => {
                    set("kind", "file".into());
                    set("path", path.as_str().into());
                    set("size", (*size as f64).into());
                }
                Item::Folder { path, .. } => {
                    set("kind", "folder".into());
                    set("path", path.as_str().into());
                }
                Item::Text { body, .. } => {
                    set("kind", "text".into());
                    set("body", body.as_str().into());
                }
            }
            list.push(&o);
        }
        list
    }

    /// The sum of the file sizes.
    pub fn total_bytes(&self) -> f64 {
        self.offer.total_bytes as f64
    }

    /// Tells the sender no and closes.
    pub async fn decline(mut self) -> Result<(), JsError> {
        write(
            &mut self.tx,
            &Control::Cancel {
                reason: msg::reason::DECLINED,
                ext: Ext::new(),
            },
        )
        .await?;
        let _ = self.tx.finish();
        let _ = n0_future::time::timeout(Duration::from_secs(3), self.conn.closed()).await;
        self.endpoint.close().await;
        Ok(())
    }

    /// Accepts the offer and hands every file to `sink`, chunk by chunk, after
    /// checking each chunk and, at the end of a file, its root hash. Returns
    /// the number of bytes received.
    ///
    /// # Errors
    ///
    /// When the connection breaks, the sender breaks the protocol, or any hash
    /// does not match. A file whose `end` was not called is not verified.
    pub async fn receive(self, sink: Sink) -> Result<f64, JsError> {
        self.kept.0.borrow_mut().lost = false;
        let kept = self.kept.share();
        match self.run(sink).await {
            Ok(moved) => Ok(moved),
            Err(halt) => Err(kept.halted(halt)),
        }
    }

    async fn run(mut self, sink: Sink) -> Result<f64, Halt> {
        // What an earlier connection of this transfer stored.
        let have: Vec<Have> = {
            let mut state = self.kept.0.borrow_mut();
            state.offer.get_or_insert_with(|| self.offer.clone());
            state
                .files
                .iter()
                .filter(|(_, p)| p.done || p.next > 0)
                .map(|(index, p)| Have {
                    item: *index as u32,
                    next_chunk: if p.done { Have::ALL } else { p.next },
                    last_hash: p.last,
                })
                .collect()
        };
        // In parts, so that many files still fit the frame limit.
        for part in have.chunks(HAVE_PER_FRAME) {
            let resume = Control::Resume {
                have: part.to_vec(),
                ext: Ext::new(),
            };
            write_frame(&mut self.tx, &resume)
                .await
                .map_err(|halt| explain(&self.conn, halt))?;
        }
        write_frame(&mut self.tx, &Control::Accept { ext: Ext::new() })
            .await
            .map_err(|halt| explain(&self.conn, halt))?;
        // A text message travels in the offer itself: the sender opens no data
        // stream for it, so there is nothing to wait for.
        if matches!(self.offer.items.first(), Some(Item::Text { .. })) {
            let moved = self.offer.total_bytes;
            self.finish().await;
            return Ok(moved as f64);
        }
        let outcome = {
            let Receiver {
                kept,
                conn,
                tx,
                rx,
                offer,
                reports,
                ..
            } = &mut self;
            // The sender may refuse on the control stream: another device was first.
            n0_future::future::race(
                Self::files(kept, conn, tx, offer, *reports, &sink),
                from_sender(rx),
            )
            .await
        };
        // Asked before this side closes, which replaces the reason.
        match outcome.map_err(|halt| explain(&self.conn, halt)) {
            Ok(moved) => {
                self.finish().await;
                Ok(moved)
            }
            // The sender keeps the transfer for this tab, which dials again.
            Err(halt @ Halt::Lost(_)) => {
                self.conn.close(0u32.into(), b"");
                let _ =
                    n0_future::time::timeout(Duration::from_secs(3), self.endpoint.close()).await;
                Err(halt)
            }
            Err(halt) => {
                // Tell the sender it was not the connection that failed.
                let cancel = Control::Cancel {
                    reason: msg::reason::FAILED,
                    ext: Ext::new(),
                };
                let _ = write(&mut self.tx, &cancel).await;
                let _ = self.tx.finish();
                let _ = n0_future::time::timeout(Duration::from_secs(3), self.conn.closed()).await;
                self.endpoint.close().await;
                Err(halt)
            }
        }
    }

    /// Says it is done and closes. The data is safe; telling is best effort.
    async fn finish(&mut self) {
        let _ = write(&mut self.tx, &Control::Complete { ext: Ext::new() }).await;
        let _ = self.tx.finish();
        let _ = n0_future::time::timeout(Duration::from_secs(3), self.conn.closed()).await;
        // Verified and stored: the sender counts this as the end even if `Complete` is lost.
        self.conn.close(CLOSE_STORED.into(), b"");
        self.endpoint.close().await;
    }

    async fn files(
        kept: &Kept,
        conn: &Connection,
        tx: &mut SendStream,
        offer: &Offer,
        reports: bool,
        sink: &Sink,
    ) -> Result<f64, Halt> {
        let stored = |e: JsValue| stop(format!("cannot store the file: {}", describe(&e)));
        let mut stream = conn.accept_uni().await.map_err(lost)?;
        let mut told = js_sys::Date::now();
        loop {
            let mut header = [0; DataHeader::LEN];
            read_exact(&mut stream, &mut header).await?;
            let header = DataHeader::decode(header);
            if header.item == DataHeader::END {
                break;
            }
            let index = header.item as usize;
            let Some(Item::File { path, size, .. }) = offer.items.get(index) else {
                return Err(stop("data for something not offered"));
            };
            // Where an earlier connection left this file, if it began it.
            let before = kept.0.borrow().files.get(&index).map(|p| (p.next, p.done));
            match before {
                Some((_, true)) => return Err(stop("data out of order")),
                Some((next, false)) if header.start_chunk == next => {}
                // The sender sends a file from the start when it is no longer
                // the one this tab has a part of.
                Some(_) => return Err(stop(format!("{path} changed on the sender"))),
                None if header.start_chunk != 0 => return Err(stop("data out of order")),
                None => {
                    sink.begin(header.item, path, *size as f64)
                        .await
                        .map_err(stored)?;
                    kept.0.borrow_mut().files.insert(
                        index,
                        Partial {
                            root: Root::new(),
                            next: 0,
                            last: [0; 32],
                            done: false,
                        },
                    );
                }
            }
            for n in header.start_chunk..chunk_count(*size) {
                let mut data = vec![0; chunk_len(*size, n)];
                read_exact(&mut stream, &mut data).await?;
                let mut sent = [0; 32];
                read_exact(&mut stream, &mut sent).await?;
                let actual = hash::chunk(&data);
                if actual != sent {
                    return Err(stop(format!(
                        "{path} arrived damaged (a chunk hash differs)"
                    )));
                }
                // Twice a second at most, in whole frames between chunks.
                if reports && js_sys::Date::now() - told >= 500.0 {
                    told = js_sys::Date::now();
                    let bytes = kept.0.borrow().moved + data.len() as u64;
                    let _ = write(
                        tx,
                        &Control::Progress {
                            bytes,
                            ext: Ext::new(),
                        },
                    )
                    .await;
                }
                let len = data.len() as u64;
                sink.chunk(header.item, Uint8Array::from(data.as_slice()))
                    .await
                    .map_err(stored)?;
                // Only what the page has stored counts when dialing again.
                let mut state = kept.0.borrow_mut();
                state.moved += len;
                if let Some(p) = state.files.get_mut(&index) {
                    p.root.push(&actual);
                    p.next = n + 1;
                    p.last = actual;
                }
            }
            let mut claimed = [0; 32];
            read_exact(&mut stream, &mut claimed).await?;
            let actual = kept.0.borrow().files.get(&index).map(|p| p.root.finish());
            if actual != Some(claimed) {
                return Err(stop(format!(
                    "{path} arrived damaged (the root hash differs)"
                )));
            }
            sink.end(header.item, &hex(&claimed))
                .await
                .map_err(stored)?;
            if let Some(p) = kept.0.borrow_mut().files.get_mut(&index) {
                p.done = true;
            }
        }
        let state = kept.0.borrow();
        let files = offer
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, Item::File { .. }))
            .all(|(n, _)| state.files.get(&n).is_some_and(|p| p.done));
        if !files {
            return Err(stop("the sender left files out"));
        }
        Ok(state.moved as f64)
    }
}

/// A QR code for `text` as an SVG picture of square modules, in `dark` on
/// `light` (CSS colours), with a quiet border of four modules.
///
/// # Errors
///
/// When the text is too long for a QR code.
#[wasm_bindgen]
pub fn qr_svg(text: &str, dark: &str, light: &str) -> Result<String, JsError> {
    use qrcode::{Color, QrCode};
    let code =
        QrCode::new(text.as_bytes()).map_err(|e| fail(format!("cannot make a QR code: {e}")))?;
    let side = code.width();
    let border = 4;
    let full = side + 2 * border;
    let mut path = String::new();
    for (i, color) in code.to_colors().into_iter().enumerate() {
        if color == Color::Dark {
            let (x, y) = (i % side + border, i / side + border);
            path.push_str(&format!("M{x} {y}h1v1h-1z"));
        }
    }
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {full} {full}\" shape-rendering=\"crispEdges\">\
         <rect width=\"{full}\" height=\"{full}\" fill=\"{light}\"/><path fill=\"{dark}\" d=\"{path}\"/></svg>"
    ))
}
