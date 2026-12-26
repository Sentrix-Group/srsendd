//! The srsendd engine for browsers.
//!
//! A browser has no UDP socket, no threads and no filesystem, so everything
//! here goes through a relay over WebSocket and the page decides where the
//! bytes go. [`Receiver`] speaks the receiving half of `srsendd/1`: it dials
//! the sender named in a ticket, reads the offer, and after the user accepts
//! hands every verified chunk to a JavaScript sink.

mod send;
mod tls;

use std::time::Duration;

use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, RelayUrl, TransportAddr};
use iroh_tickets::{Ticket, endpoint::EndpointTicket};
use js_sys::{Array, Object, Reflect, Uint8Array};
use srsendd_proto::hash::{self, Root, chunk_count, chunk_len};
use srsendd_proto::limits::{ALPN, VERSION};
use srsendd_proto::msg::{self, Control, DataHeader, Ext, Item};
use srsendd_proto::state::{Offer, OfferAssembler};
use srsendd_proto::ticket::{Parsed, TicketError, parse};
use wasm_bindgen::prelude::*;

/// The close code of a receiver that has verified and stored everything.
pub(crate) const CLOSE_STORED: u32 = 3;

/// Whether the peer closed the connection saying it verified and stored everything.
pub(crate) fn closed_as_stored(conn: &Connection) -> bool {
    matches!(
        conn.close_reason(),
        Some(ConnectionError::ApplicationClosed(f)) if u32::try_from(f.error_code.into_inner()) == Ok(CLOSE_STORED)
    )
}

/// How long the sender gets to answer the dial.
const CONNECT: Duration = Duration::from_secs(30);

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

pub(crate) async fn write(tx: &mut SendStream, message: &Control) -> Result<(), JsError> {
    let frame = msg::encode_frame(message).map_err(|e| fail(format!("cannot encode: {e}")))?;
    tx.write_all(&frame)
        .await
        .map_err(|e| fail(format!("connection lost: {e}")))
}

pub(crate) async fn read(rx: &mut RecvStream) -> Result<(Control, usize), JsError> {
    let lost = |e| fail(format!("connection lost: {e}"));
    let mut header = [0; 4];
    rx.read_exact(&mut header).await.map_err(lost)?;
    let len = msg::frame_len(header).map_err(|e| fail(format!("bad peer: {e:?}")))?;
    let mut payload = vec![0; len];
    rx.read_exact(&mut payload).await.map_err(lost)?;
    let message = msg::decode(&payload).map_err(|e| fail(format!("bad peer: {e:?}")))?;
    Ok((message, len))
}

/// What the sender says on the control stream after the offer was accepted: only
/// a refusal. It never returns for a stream that simply ends.
async fn from_sender(rx: &mut RecvStream) -> Result<f64, JsError> {
    match read(rx).await {
        Ok((Control::Cancel { reason, .. }, _)) if reason == msg::reason::BUSY => {
            Err(fail("the sender is already sending to another device"))
        }
        Ok((Control::Cancel { reason, .. }, _)) if reason == msg::reason::RELEASED => {
            Err(fail("the sender gave this transfer to another device"))
        }
        Ok(_) => Err(fail("the sender sent something unexpected")),
        Err(_) => std::future::pending().await,
    }
}

async fn read_offer(rx: &mut RecvStream) -> Result<Offer, JsError> {
    let refused = |e| fail(format!("bad peer: {e:?}"));
    let Control::Offer {
        count, total_bytes, ..
    } = read(rx).await?.0
    else {
        return Err(fail("the sender made no offer"));
    };
    let mut offer = OfferAssembler::new(count, total_bytes).map_err(refused)?;
    loop {
        let (message, len) = read(rx).await?;
        let Control::Items { items, .. } = message else {
            return Err(fail("the offer was cut short"));
        };
        if offer.push(items, len).map_err(refused)? {
            return offer.finish().map_err(refused);
        }
    }
}

async fn read_exact(rx: &mut RecvStream, buf: &mut [u8]) -> Result<(), JsError> {
    rx.read_exact(buf)
        .await
        .map_err(|e| fail(format!("connection lost: {e}")))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// One transfer, from the dial to the end.
#[wasm_bindgen]
pub struct Receiver {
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
    /// on Linux"; without one no name is sent.
    pub async fn connect(ticket: String, name: Option<String>) -> Result<Receiver, JsError> {
        let addr = relay_only(&ticket)?;
        let expected = addr.id;
        tls::watch();
        let endpoint = Endpoint::builder(presets::Minimal)
            .relay_mode(RelayMode::Custom(addr.relay_urls().cloned().collect()))
            .crypto_provider(tls::provider())
            .transport_config(tls::transport(0, 1, false))
            .bind()
            .await
            .map_err(|e| fail(format!("cannot start: {e}")))?;
        let conn = n0_future::time::timeout(CONNECT, endpoint.connect(addr, ALPN))
            .await
            .map_err(|_| fail("the sender did not answer"))?
            .map_err(|e| fail(format!("cannot reach the sender: {e}")))?;
        if conn.remote_id() != expected {
            return Err(fail("the peer is not the one in the ticket"));
        }
        let (mut tx, mut rx) = conn
            .open_bi()
            .await
            .map_err(|e| fail(format!("connection lost: {e}")))?;
        // A sender that does not know a key ignores it.
        let mut ext = Ext::from([(msg::hello::PROGRESS, vec![1])]);
        if let Some(name) = name.as_deref().and_then(srsendd_proto::name::device) {
            ext.insert(msg::hello::NAME, name.into_bytes());
        }
        write(
            &mut tx,
            &Control::Hello {
                version: VERSION,
                ext,
            },
        )
        .await?;
        let (reports, peer) = match read(&mut rx).await?.0 {
            Control::Hello { version, ext } if version == VERSION => (
                ext.contains_key(&msg::hello::PROGRESS),
                ext.get(&msg::hello::NAME)
                    .and_then(|n| srsendd_proto::name::device_from(n)),
            ),
            Control::Hello { version, .. } => {
                return Err(fail(format!(
                    "the sender runs another srsendd (protocol {version}, this page {VERSION})"
                )));
            }
            _ => return Err(fail("the sender did not greet us")),
        };
        let offer = read_offer(&mut rx).await?;
        let negotiated = tls::negotiated(&conn);
        Ok(Receiver {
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
    pub async fn receive(mut self, sink: Sink) -> Result<f64, JsError> {
        write(&mut self.tx, &Control::Accept { ext: Ext::new() }).await?;
        // A text message travels in the offer itself: the sender opens no data
        // stream for it, so there is nothing to wait for.
        if matches!(self.offer.items.first(), Some(Item::Text { .. })) {
            let moved = self.offer.total_bytes;
            self.finish().await;
            return Ok(moved as f64);
        }
        let outcome = {
            let Receiver {
                conn,
                tx,
                rx,
                offer,
                reports,
                ..
            } = &mut self;
            // The sender may refuse on the control stream: another device was first.
            n0_future::future::race(
                Self::files(conn, tx, offer, *reports, &sink),
                from_sender(rx),
            )
            .await
        };
        match outcome {
            Ok(moved) => {
                self.finish().await;
                Ok(moved)
            }
            Err(e) => {
                // Tell the sender it was not the connection that failed.
                let cancel = Control::Cancel {
                    reason: msg::reason::FAILED,
                    ext: Ext::new(),
                };
                let _ = write(&mut self.tx, &cancel).await;
                let _ = self.tx.finish();
                let _ = n0_future::time::timeout(Duration::from_secs(3), self.conn.closed()).await;
                self.endpoint.close().await;
                Err(e)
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
        conn: &Connection,
        tx: &mut SendStream,
        offer: &Offer,
        reports: bool,
        sink: &Sink,
    ) -> Result<f64, JsError> {
        let mut stream = conn
            .accept_uni()
            .await
            .map_err(|e| fail(format!("connection lost: {e}")))?;
        let mut seen = std::collections::BTreeSet::new();
        let mut moved: u64 = 0;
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
                return Err(fail("data for something not offered"));
            };
            if header.start_chunk != 0 || !seen.insert(index) {
                return Err(fail("data out of order"));
            }
            sink.begin(header.item, path, *size as f64)
                .await
                .map_err(|e| fail(format!("cannot store the file: {}", describe(&e))))?;
            let mut root = Root::new();
            for n in 0..chunk_count(*size) {
                let mut data = vec![0; chunk_len(*size, n)];
                read_exact(&mut stream, &mut data).await?;
                let mut sent = [0; 32];
                read_exact(&mut stream, &mut sent).await?;
                let actual = hash::chunk(&data);
                if actual != sent {
                    return Err(fail(format!(
                        "{path} arrived damaged (a chunk hash differs)"
                    )));
                }
                root.push(&actual);
                moved += data.len() as u64;
                // Twice a second at most, in whole frames between chunks.
                if reports && js_sys::Date::now() - told >= 500.0 {
                    told = js_sys::Date::now();
                    let bytes = moved;
                    let _ = write(
                        tx,
                        &Control::Progress {
                            bytes,
                            ext: Ext::new(),
                        },
                    )
                    .await;
                }
                sink.chunk(header.item, Uint8Array::from(data.as_slice()))
                    .await
                    .map_err(|e| fail(format!("cannot store the file: {}", describe(&e))))?;
            }
            let mut claimed = [0; 32];
            read_exact(&mut stream, &mut claimed).await?;
            let actual = root.finish();
            if actual != claimed {
                return Err(fail(format!(
                    "{path} arrived damaged (the root hash differs)"
                )));
            }
            sink.end(header.item, &hex(&actual))
                .await
                .map_err(|e| fail(format!("cannot store the file: {}", describe(&e))))?;
        }
        let files = offer
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, Item::File { .. }))
            .all(|(n, _)| seen.contains(&n));
        if !files {
            return Err(fail("the sender left files out"));
        }
        Ok(moved as f64)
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
