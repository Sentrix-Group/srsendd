//! The part of the bridge that knows nothing about Java: it starts transfers on
//! a runtime, turns their events into flat values and hands them to a
//! [`Callback`]. The JNI layer in `lib.rs` is a thin skin over this, so the
//! logic can be tested on any machine.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use srsendd_core::{
    Content, ContentItem, Done, Error, Event, Network, NetworkChanges, Opener, ReceiveConfig,
    Relay, SendConfig, Summary,
};
use tokio::sync::{mpsc, oneshot, watch};

/// What kind of thing happened. The numbers are the contract with the Kotlin
/// side (`Native.kt`); never reuse one.
pub mod kind {
    /// The sender waits. `text` is the ticket, `extra` the summary as JSON.
    pub const TICKET: i32 = 1;
    /// A connection to the peer is up.
    pub const CONNECTED: i32 = 2;
    /// The receiver must answer. `extra` is the summary as JSON.
    pub const OFFER: i32 = 3;
    /// Data is about to flow. `a` is the bytes an earlier attempt stored.
    pub const ACCEPTED: i32 = 4;
    /// The route. `a` is 0 for direct, 1 for relay.
    pub const PATH: i32 = 5;
    /// For a direct route: `a` is 1 when the peer is on a local network.
    pub const PEER_NETWORK: i32 = 6;
    /// `a` bytes done of `b`.
    pub const PROGRESS: i32 = 7;
    /// The sender has not answered yet. `a` is the attempt.
    pub const WAITING: i32 = 8;
    /// The relay alone is tried now.
    pub const VIA_RELAY: i32 = 9;
    /// The connection dropped, another attempt follows. `a` is the attempt.
    pub const RECONNECTING: i32 = 10;
    /// A file is complete. `text` is its path, `a` its size.
    pub const FILE_DONE: i32 = 11;
    /// A received text.
    pub const TEXT: i32 = 12;
    /// Something to tell the user.
    pub const WARNING: i32 = 13;
    /// Sender: another device found the transfer and was turned away.
    pub const OTHER_DEVICE_TRIED: i32 = 14;
    /// Sender: the transfer was taken back from the device that held it.
    pub const RELEASED: i32 = 15;
    /// What the other device calls itself, in `text`. Anybody can claim any name.
    pub const PEER: i32 = 16;
    /// Sender: the device that was connected is gone.
    pub const LEFT: i32 = 17;
    /// The transfer ended well. `a` files, `b` bytes, `extra` the bytes moved.
    pub const DONE: i32 = 20;
    /// The transfer ended otherwise. `a` is a [`failure`], `text` the message.
    pub const FAILED: i32 = 21;
}

/// Why a transfer failed, in `a` of [`kind::FAILED`].
pub mod failure {
    /// The receiver said no.
    pub const DECLINED: i64 = 1;
    /// The sender cancelled.
    pub const CANCELLED: i64 = 2;
    /// This side was stopped; what it has is kept for a resume.
    pub const STOPPED: i64 = 3;
    /// Data did not match its hash.
    pub const VERIFY: i64 = 4;
    /// Anything else that will not get better by trying again.
    pub const FAILED: i64 = 5;
    /// A lost connection.
    pub const LOST: i64 = 6;
    /// The sender is sending to another device.
    pub const BUSY: i64 = 7;
    /// The sender gave the transfer to another device.
    pub const RELEASED: i64 = 8;
}

/// One event, flat.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Flat {
    /// One of [`kind`].
    pub kind: i32,
    /// Main text, if any.
    pub text: Option<String>,
    /// More text, if any.
    pub extra: Option<String>,
    /// First number.
    pub a: i64,
    /// Second number.
    pub b: i64,
}

/// Where events go. Called on one thread per transfer, in order.
pub trait Callback: Send + Sync + 'static {
    /// One event of the transfer `handle`.
    fn event(&self, handle: i64, event: Flat);
}

/// A running transfer, as far as the app can reach it.
struct Transfer {
    stop: watch::Sender<bool>,
    reply: Option<oneshot::Sender<bool>>,
    /// A sender's way to take the transfer back from the device that holds it.
    release: Option<srsendd_core::Release>,
    hold: Option<srsendd_core::Hold>,
}

/// What a front end can ask of running transfers.
pub struct Engine {
    runtime: tokio::runtime::Runtime,
    transfers: Mutex<HashMap<i64, Transfer>>,
    next: AtomicI64,
    changes: NetworkChanges,
    /// What this device calls itself in the transfers that start from now on.
    name: Mutex<Option<String>>,
}

impl Engine {
    /// A runtime of its own.
    ///
    /// # Panics
    ///
    /// When the operating system cannot start threads.
    #[must_use]
    pub fn new() -> Self {
        Self {
            runtime: tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .thread_name("srsendd")
                .build()
                .expect("a runtime"),
            transfers: Mutex::new(HashMap::new()),
            next: AtomicI64::new(1),
            changes: NetworkChanges::new(),
            name: Mutex::new(None),
        }
    }

    /// The shared engine of the process.
    pub fn global() -> &'static Arc<Engine> {
        static ENGINE: OnceLock<Arc<Engine>> = OnceLock::new();
        ENGINE.get_or_init(|| Arc::new(Engine::new()))
    }

    /// Sets what this device calls itself to the other side. `None`, or a
    /// name with nothing left once it is cleaned, sends no name.
    pub fn set_name(&self, name: Option<String>) {
        *self.name.lock().expect("name") = name;
    }

    fn name(&self) -> Option<String> {
        self.name.lock().expect("name").clone()
    }

    /// Offers `content` and waits for a receiver. Returns the handle.
    pub fn start_send(
        self: &Arc<Self>,
        content: Content,
        relay: Relay,
        network: Network,
        callback: Arc<dyn Callback>,
    ) -> i64 {
        let changes = Some(self.changes.clone());
        let name = self.name();
        let release = srsendd_core::Release::new();
        let kept = release.clone();
        let hold = srsendd_core::Hold::new();
        let held = hold.clone();
        let handle = self.launch(callback, move |events, stop| async move {
            let config = SendConfig {
                release,
                hold,
                content,
                relay,
                port: None,
                network,
                changes,
                name,
            };
            srsendd_core::send(config, events, stop).await
        });
        if let Some(t) = self.transfers.lock().expect("transfers").get_mut(&handle) {
            t.release = Some(kept);
            t.hold = Some(held);
        }
        handle
    }

    /// Holds a sender, or lets it go on: while it is held it sends nothing and
    /// takes nobody in, and the transfer is not over. Does nothing for a
    /// receiver or an unknown handle.
    pub fn hold(&self, handle: i64, held: bool) {
        let hold = self
            .transfers
            .lock()
            .expect("transfers")
            .get(&handle)
            .and_then(|t| t.hold.clone());
        if let Some(hold) = hold {
            hold.set(held);
        }
    }

    /// Takes the transfer back from the device that holds it, so that another
    /// device can have it. Does nothing for a receiver or an unknown handle.
    pub fn release(&self, handle: i64) {
        let release = self
            .transfers
            .lock()
            .expect("transfers")
            .get(&handle)
            .and_then(|t| t.release.clone());
        if let Some(release) = release {
            release.now();
        }
    }

    /// Dials the sender in `ticket`; the offer then comes as [`kind::OFFER`].
    pub fn start_receive(
        self: &Arc<Self>,
        ticket: String,
        out: PathBuf,
        data: PathBuf,
        relay: Relay,
        network: Network,
        callback: Arc<dyn Callback>,
    ) -> i64 {
        let changes = Some(self.changes.clone());
        let name = self.name();
        self.launch(callback, move |events, stop| async move {
            let config = ReceiveConfig {
                ticket,
                out,
                data,
                relay,
                network,
                changes,
                name,
            };
            srsendd_core::receive(config, events, stop).await
        })
    }

    fn launch<F, Fut>(self: &Arc<Self>, callback: Arc<dyn Callback>, run: F) -> i64
    where
        F: FnOnce(mpsc::UnboundedSender<Event>, watch::Receiver<bool>) -> Fut,
        Fut: std::future::Future<Output = Result<Done, Error>> + Send + 'static,
    {
        let handle = self.next.fetch_add(1, Ordering::Relaxed);
        let (events, inbox) = mpsc::unbounded_channel();
        let (stop, stopped) = watch::channel(false);
        self.transfers.lock().expect("transfers").insert(
            handle,
            Transfer {
                stop,
                reply: None,
                release: None,
                hold: None,
            },
        );
        let (result_tx, result_rx) = oneshot::channel();
        // `events` moves into the transfer, so the inbox closes when it ends.
        let task = run(events, stopped);
        self.runtime.spawn(async move {
            let _ = result_tx.send(task.await);
        });
        let engine = Arc::clone(self);
        // A thread of its own: the callback may call into Java and block.
        std::thread::Builder::new()
            .name("srsendd-events".into())
            .spawn(move || engine.forward(handle, inbox, result_rx, &*callback))
            .expect("a thread");
        handle
    }

    fn forward(
        &self,
        handle: i64,
        mut inbox: mpsc::UnboundedReceiver<Event>,
        result: oneshot::Receiver<Result<Done, Error>>,
        callback: &dyn Callback,
    ) {
        while let Some(event) = inbox.blocking_recv() {
            let flat = match event {
                Event::Offer { summary, reply } => {
                    if let Some(t) = self.transfers.lock().expect("transfers").get_mut(&handle) {
                        t.reply = Some(reply);
                    }
                    Flat {
                        kind: kind::OFFER,
                        extra: Some(summary_json(&summary)),
                        ..Flat::default()
                    }
                }
                other => match flatten(other) {
                    Some(flat) => flat,
                    None => continue,
                },
            };
            callback.event(handle, flat);
        }
        let last = match result.blocking_recv() {
            Ok(Ok(done)) => Flat {
                kind: kind::DONE,
                extra: Some(done.moved.to_string()),
                a: to_i64(done.files),
                b: to_i64(done.bytes),
                ..Flat::default()
            },
            Ok(Err(error)) => failed(&error),
            Err(_) => Flat {
                kind: kind::FAILED,
                a: failure::FAILED,
                text: Some("the transfer was interrupted".to_string()),
                ..Flat::default()
            },
        };
        self.transfers.lock().expect("transfers").remove(&handle);
        callback.event(handle, last);
    }

    /// Answers the offer of a receiver. Does nothing when there is none.
    pub fn answer(&self, handle: i64, accept: bool) {
        let reply = self
            .transfers
            .lock()
            .expect("transfers")
            .get_mut(&handle)
            .and_then(|t| t.reply.take());
        if let Some(reply) = reply {
            let _ = reply.send(accept);
        }
    }

    /// Stops a transfer. A receiver keeps what it has for a resume and ends as
    /// stopped; a sender stops waiting and ends as cancelled.
    pub fn stop(&self, handle: i64) {
        if let Some(t) = self.transfers.lock().expect("transfers").get(&handle) {
            let _ = t.stop.send(true);
        }
    }

    /// The network changed: every transfer looks for new paths.
    pub fn network_changed(&self) {
        self.changes.changed();
    }

    /// How many transfers are running.
    pub fn running(&self) -> usize {
        self.transfers.lock().expect("transfers").len()
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

fn to_i64(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

/// The events that need no state. Debug lines are dropped: they can name
/// addresses, and the ticket must never reach a log.
fn flatten(event: Event) -> Option<Flat> {
    let num = |kind, a, b| {
        Some(Flat {
            kind,
            a,
            b,
            ..Flat::default()
        })
    };
    match event {
        Event::Ticket { ticket, summary } => Some(Flat {
            kind: kind::TICKET,
            text: Some(ticket),
            extra: Some(summary_json(&summary)),
            ..Flat::default()
        }),
        Event::Connected => num(kind::CONNECTED, 0, 0),
        Event::Peer { name } => Some(Flat {
            kind: kind::PEER,
            text: Some(name),
            ..Flat::default()
        }),
        Event::OtherDeviceTried => num(kind::OTHER_DEVICE_TRIED, 0, 0),
        Event::Released => num(kind::RELEASED, 0, 0),
        Event::Left => num(kind::LEFT, 0, 0),
        Event::Offer { .. } => None,
        Event::Accepted { resumed } => num(kind::ACCEPTED, to_i64(resumed), 0),
        Event::Path(path) => num(
            kind::PATH,
            i64::from(matches!(path, srsendd_core::Path::Relay)),
            0,
        ),
        Event::PeerNetwork { local } => num(kind::PEER_NETWORK, i64::from(local), 0),
        Event::Progress { done, total } => num(kind::PROGRESS, to_i64(done), to_i64(total)),
        Event::Waiting { attempt } => num(kind::WAITING, i64::from(attempt), 0),
        Event::ViaRelay => num(kind::VIA_RELAY, 0, 0),
        Event::Reconnecting { attempt } => num(kind::RECONNECTING, i64::from(attempt), 0),
        Event::FileDone { path, size } => Some(Flat {
            kind: kind::FILE_DONE,
            text: Some(path),
            a: to_i64(size),
            ..Flat::default()
        }),
        Event::Text(text) => Some(Flat {
            kind: kind::TEXT,
            text: Some(text),
            ..Flat::default()
        }),
        Event::Warning(text) => Some(Flat {
            kind: kind::WARNING,
            text: Some(text),
            ..Flat::default()
        }),
        Event::Debug(_) => None,
        // The enum is not exhaustive for other crates' sake; a new event the
        // app does not know yet is ignored, not fatal.
        #[allow(unreachable_patterns)]
        _ => None,
    }
}

fn failed(error: &Error) -> Flat {
    let a = match error {
        Error::Declined => failure::DECLINED,
        Error::Cancelled => failure::CANCELLED,
        Error::Stopped => failure::STOPPED,
        Error::Verify(_) => failure::VERIFY,
        Error::Failed(_) => failure::FAILED,
        Error::Lost(_) => failure::LOST,
        Error::Busy => failure::BUSY,
        Error::Released => failure::RELEASED,
    };
    Flat {
        kind: kind::FAILED,
        a,
        text: Some(error.to_string()),
        ..Flat::default()
    }
}

/// The offer in brief, as JSON the app parses with `org.json`:
/// `{"files":3,"bytes":14,"text":false,"top":[{"name":"a","folder":false,"files":1,"bytes":4}]}`.
/// Names are the peer's, unescaped: the app makes them safe to show.
#[must_use]
pub fn summary_json(summary: &Summary) -> String {
    let top: Vec<_> = summary
        .top
        .iter()
        .map(|t| {
            serde_json::json!({
                "name": t.name,
                "folder": t.folder,
                "files": t.files,
                "bytes": t.bytes,
            })
        })
        .collect();
    serde_json::json!({
        "files": summary.files,
        "bytes": summary.bytes,
        "text": summary.text,
        "top": top,
    })
    .to_string()
}

/// A listed file: `size < 0` marks an empty folder.
#[must_use]
pub fn item(
    path: String,
    size: i64,
    mtime: i64,
    open: impl Fn() -> std::io::Result<std::fs::File> + Send + Sync + 'static,
) -> ContentItem {
    match u64::try_from(size) {
        Ok(size) => ContentItem::File {
            path,
            size,
            mtime: u64::try_from(mtime).unwrap_or(0),
            open: Opener::new(open),
        },
        Err(_) => ContentItem::Folder { path },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc as std_mpsc;
    use std::time::Duration;

    use super::*;

    struct Collect(Mutex<std_mpsc::Sender<(i64, Flat)>>);

    impl Callback for Collect {
        fn event(&self, handle: i64, event: Flat) {
            let _ = self.0.lock().unwrap().send((handle, event));
        }
    }

    fn collector() -> (Arc<Collect>, std_mpsc::Receiver<(i64, Flat)>) {
        let (tx, rx) = std_mpsc::channel();
        (Arc::new(Collect(Mutex::new(tx))), rx)
    }

    fn next(rx: &std_mpsc::Receiver<(i64, Flat)>, want: i32) -> Flat {
        loop {
            let (_, flat) = rx.recv_timeout(Duration::from_secs(60)).expect("an event");
            if flat.kind == want {
                return flat;
            }
            assert_ne!(flat.kind, kind::FAILED, "{flat:?}");
        }
    }

    /// A text goes from one handle to another with no relay and no discovery:
    /// both are on this machine, so the direct address in the ticket is enough.
    #[test]
    fn a_text_crosses_two_handles() {
        let engine = Arc::new(Engine::new());
        let network = Network {
            mdns: false,
            port_mapping: false,
        };
        let (cb, events) = collector();
        let sender = engine.start_send(
            Content::Text("hello from the bridge".to_string()),
            Relay::Off,
            network,
            cb,
        );
        let ticket = next(&events, kind::TICKET);
        assert!(ticket.extra.unwrap().contains("\"text\":true"));
        let ticket = ticket.text.unwrap();
        assert!(ticket.starts_with("srs"));

        let (cb, got) = collector();
        let dir = std::env::temp_dir().join(format!("srsendd-bridge-{}", std::process::id()));
        let receiver = engine.start_receive(
            ticket,
            dir.join("out"),
            dir.join("data"),
            Relay::Off,
            network,
            cb,
        );
        assert_ne!(sender, receiver);
        let offer = next(&got, kind::OFFER);
        assert!(offer.extra.unwrap().contains("\"text\":true"));
        engine.answer(receiver, true);
        let text = next(&got, kind::TEXT);
        assert_eq!(text.text.as_deref(), Some("hello from the bridge"));
        // A text is no file: both ends finish with zero files.
        assert_eq!(next(&got, kind::DONE).a, 0);
        assert_eq!(next(&events, kind::DONE).a, 0);
        // Both handles are gone once they ended.
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(engine.running(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Each side is told what the other calls itself, cleaned, before the
    /// offer. A name set later is for the transfers that start after it, and
    /// an engine without a name sends none.
    #[test]
    fn each_side_is_told_the_name_of_the_other() {
        let engine = Arc::new(Engine::new());
        let network = Network {
            mdns: false,
            port_mapping: false,
        };
        engine.set_name(Some("Google\u{202e} Pixel 8\n".to_string()));
        let (cb, events) = collector();
        engine.start_send(Content::Text("x".to_string()), Relay::Off, network, cb);
        let ticket = next(&events, kind::TICKET).text.unwrap();
        engine.set_name(Some("The tablet".to_string()));
        let (cb, got) = collector();
        let dir = std::env::temp_dir().join(format!("srsendd-bridge-n-{}", std::process::id()));
        let receiver = engine.start_receive(
            ticket,
            dir.join("out"),
            dir.join("data"),
            Relay::Off,
            network,
            cb,
        );
        // The name comes before the question it belongs to.
        let mut before_offer = Vec::new();
        loop {
            let (_, flat) = got.recv_timeout(Duration::from_secs(60)).expect("an event");
            if flat.kind == kind::OFFER {
                break;
            }
            before_offer.push(flat);
        }
        let named: Vec<_> = before_offer
            .iter()
            .filter(|f| f.kind == kind::PEER)
            .map(|f| f.text.clone())
            .collect();
        assert_eq!(named, [Some("Google Pixel 8".to_string())]);
        assert_eq!(
            next(&events, kind::PEER).text.as_deref(),
            Some("The tablet")
        );
        engine.answer(receiver, true);
        next(&got, kind::DONE);
        next(&events, kind::DONE);

        // No name set: nothing is told.
        let engine = Arc::new(Engine::new());
        let (cb, events) = collector();
        engine.start_send(Content::Text("x".to_string()), Relay::Off, network, cb);
        let ticket = next(&events, kind::TICKET).text.unwrap();
        let (cb, got) = collector();
        let receiver = engine.start_receive(
            ticket,
            dir.join("out2"),
            dir.join("data2"),
            Relay::Off,
            network,
            cb,
        );
        loop {
            let (_, flat) = got.recv_timeout(Duration::from_secs(60)).expect("an event");
            assert_ne!(flat.kind, kind::PEER, "{flat:?}");
            if flat.kind == kind::OFFER {
                break;
            }
        }
        engine.answer(receiver, true);
        next(&got, kind::DONE);
        loop {
            let (_, flat) = events
                .recv_timeout(Duration::from_secs(60))
                .expect("an event");
            assert_ne!(flat.kind, kind::PEER, "{flat:?}");
            if flat.kind == kind::DONE {
                break;
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A held sender takes nobody in, and the same receiver gets the offer
    /// once the sender is let go. Holding a receiver or nothing does nothing.
    #[test]
    fn a_held_sender_shows_its_offer_only_when_it_is_let_go() {
        let engine = Arc::new(Engine::new());
        let network = Network {
            mdns: false,
            port_mapping: false,
        };
        let (cb, events) = collector();
        let sender = engine.start_send(Content::Text("x".to_string()), Relay::Off, network, cb);
        let ticket = next(&events, kind::TICKET).text.unwrap();
        engine.hold(sender, true);
        engine.hold(sender + 100, true);
        let (cb, got) = collector();
        let dir = std::env::temp_dir().join(format!("srsendd-bridge-h-{}", std::process::id()));
        let receiver = engine.start_receive(
            ticket,
            dir.join("out"),
            dir.join("data"),
            Relay::Off,
            network,
            cb,
        );
        engine.hold(receiver, true);
        let until = std::time::Instant::now() + Duration::from_secs(4);
        while let Some(left) = until.checked_duration_since(std::time::Instant::now()) {
            if let Ok((_, flat)) = got.recv_timeout(left) {
                assert_ne!(flat.kind, kind::OFFER, "a held sender showed its offer");
                assert_ne!(flat.kind, kind::FAILED, "{flat:?}");
            }
        }
        engine.hold(sender, false);
        next(&got, kind::OFFER);
        engine.answer(receiver, true);
        next(&got, kind::DONE);
        next(&events, kind::DONE);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn declining_is_told_to_both_sides() {
        let engine = Arc::new(Engine::new());
        let network = Network {
            mdns: false,
            port_mapping: false,
        };
        let (cb, events) = collector();
        engine.start_send(Content::Text("x".to_string()), Relay::Off, network, cb);
        let ticket = next(&events, kind::TICKET).text.unwrap();
        let (cb, got) = collector();
        let dir = std::env::temp_dir().join(format!("srsendd-bridge-d-{}", std::process::id()));
        let receiver = engine.start_receive(
            ticket,
            dir.join("out"),
            dir.join("data"),
            Relay::Off,
            network,
            cb,
        );
        next(&got, kind::OFFER);
        engine.answer(receiver, false);
        let sender_end = loop {
            let (_, flat) = events.recv_timeout(Duration::from_secs(60)).unwrap();
            if flat.kind == kind::FAILED {
                break flat;
            }
        };
        assert_eq!(sender_end.a, failure::DECLINED);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_waiting_sender_can_be_stopped() {
        let engine = Arc::new(Engine::new());
        let network = Network {
            mdns: false,
            port_mapping: false,
        };
        let (cb, events) = collector();
        let handle = engine.start_send(Content::Text("x".to_string()), Relay::Off, network, cb);
        next(&events, kind::TICKET);
        engine.stop(handle);
        loop {
            let (_, flat) = events.recv_timeout(Duration::from_secs(30)).unwrap();
            if flat.kind == kind::FAILED {
                // A sender that is stopped cancels; a receiver would be Stopped.
                assert_eq!(flat.a, failure::CANCELLED);
                break;
            }
        }
    }

    #[test]
    fn answers_and_stops_for_unknown_handles_do_nothing() {
        let engine = Engine::new();
        engine.answer(42, true);
        engine.stop(42);
        engine.network_changed();
        assert_eq!(engine.running(), 0);
    }

    #[test]
    fn the_summary_is_json_with_the_peers_names_untouched() {
        let summary = Summary {
            files: 2,
            bytes: 9,
            text: false,
            top: vec![srsendd_core::TopEntry {
                name: "a\u{202e}b\"c".to_string(),
                folder: false,
                files: 1,
                bytes: 4,
            }],
            ..Summary::default()
        };
        let json: serde_json::Value = serde_json::from_str(&summary_json(&summary)).unwrap();
        assert_eq!(json["top"][0]["name"], "a\u{202e}b\"c");
        assert_eq!(json["files"], 2);
    }

    #[test]
    fn debug_lines_never_reach_the_app() {
        assert!(flatten(Event::Debug("relay: https://x".into())).is_none());
    }

    #[test]
    fn a_negative_size_lists_a_folder() {
        let f = item("d".into(), -1, 0, || panic!("not opened"));
        assert!(matches!(f, ContentItem::Folder { .. }));
        let f = item("f".into(), 3, 7, || panic!("not opened"));
        assert!(matches!(
            f,
            ContentItem::File {
                size: 3,
                mtime: 7,
                ..
            }
        ));
    }
}
