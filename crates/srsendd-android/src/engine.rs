//! The part of the bridge that knows nothing about Java: it starts transfers on
//! a runtime, turns their events into flat values and hands them to a
//! [`Callback`]. The JNI layer in `lib.rs` is a thin skin over this, so the
//! logic can be tested on any machine.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use srsendd_core::nearby::PairSecret;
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
    /// Something to tell the user. `a` says what, see `warned`; `text` is for a log only.
    pub const WARNING: i32 = 13;
    /// Sender: another device found the transfer and was turned away.
    pub const OTHER_DEVICE_TRIED: i32 = 14;
    /// Sender: the transfer was taken back from the device that held it.
    pub const RELEASED: i32 = 15;
    /// What the other device calls itself, in `text`. Anybody can claim any name.
    pub const PEER: i32 = 16;
    /// Sender: the device that was connected is gone.
    pub const LEFT: i32 = 17;
    /// Nearby, sender: the receivers found. `extra` has one line for each, id, a tab, name.
    pub const NEAR_LIST: i32 = 30;
    /// Nearby, both sides: the code to compare, in `text`. `a` is 0, or the
    /// place of the other device in the list of trusted devices, counted from 1.
    pub const NEAR_CODE: i32 = 31;
    /// Nearby, receiver: the sender confirmed. `text` is the ticket.
    pub const NEAR_TICKET: i32 = 32;
    /// Nearby, sender: the ticket was handed over.
    pub const NEAR_SENT: i32 = 33;
    /// Nearby, both sides: this request ended with nothing handed over. `text` says why.
    /// Receiver: `a` is for how many seconds it shows no new code now, or 0.
    /// It also comes with no request open, when devices asked and left.
    pub const NEAR_ENDED: i32 = 34;
    /// Nearby, both sides: it could not start or has stopped. `text` says why.
    pub const NEAR_CLOSED: i32 = 35;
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

    /// Nearby: the secret to store if the person trusts the other device. It
    /// comes right before [`kind::NEAR_TICKET`] or [`kind::NEAR_SENT`], and
    /// apart from them because events may be printed.
    fn secret(&self, _handle: i64, _secret: PairSecret) {}
}

/// A running transfer, as far as the app can reach it.
struct Transfer {
    stop: watch::Sender<bool>,
    reply: Option<oneshot::Sender<bool>>,
    /// A sender's way to take the transfer back from the device that holds it.
    release: Option<srsendd_core::Release>,
    hold: Option<srsendd_core::Hold>,
}

/// What the sender's page says while it looks for receivers.
enum Order {
    /// The person tapped the device with this id.
    Ask(String),
    /// The codes are the same: hand this ticket over.
    Same(String),
    /// The codes differ.
    Differ,
}

/// A nearby search or announcement, as far as the app can reach it.
struct Near {
    stop: watch::Sender<bool>,
    orders: mpsc::UnboundedSender<Order>,
}

/// What a front end can ask of running transfers.
pub struct Engine {
    runtime: tokio::runtime::Runtime,
    transfers: Mutex<HashMap<i64, Transfer>>,
    near: Mutex<HashMap<i64, Near>>,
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
            near: Mutex::new(HashMap::new()),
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

    fn near<F, Fut>(self: &Arc<Self>, run: F) -> i64
    where
        F: FnOnce(i64, watch::Receiver<bool>, mpsc::UnboundedReceiver<Order>) -> Fut,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        let handle = self.next.fetch_add(1, Ordering::Relaxed);
        let (stop, stopped) = watch::channel(false);
        let (orders, inbox) = mpsc::unbounded_channel();
        self.near
            .lock()
            .expect("near")
            .insert(handle, Near { stop, orders });
        let work = run(handle, stopped, inbox);
        let engine = Arc::clone(self);
        self.runtime.spawn(async move {
            work.await;
            engine.near.lock().expect("near").remove(&handle);
        });
        handle
    }

    /// Announces this device to senders on the same network until
    /// [`Engine::near_stop`]. `known` are the secrets of the trusted devices.
    /// Returns the handle.
    pub fn near_visible(
        self: &Arc<Self>,
        callback: Arc<dyn Callback>,
        known: Vec<PairSecret>,
    ) -> i64 {
        let name = self.name().unwrap_or_default();
        let changes = self.changes.clone();
        self.near(move |handle, stop, _orders| {
            visible(handle, name, changes, known, stop, callback)
        })
    }

    /// Looks for receivers on the same network until [`Engine::near_stop`].
    /// `known` are the secrets of the trusted devices. Returns the handle.
    pub fn near_find(self: &Arc<Self>, callback: Arc<dyn Callback>, known: Vec<PairSecret>) -> i64 {
        let changes = self.changes.clone();
        self.near(move |handle, stop, orders| find(handle, changes, known, stop, orders, callback))
    }

    fn order(&self, handle: i64, order: Order) {
        if let Some(n) = self.near.lock().expect("near").get(&handle) {
            let _ = n.orders.send(order);
        }
    }

    /// Sender: the person tapped the device with this id.
    pub fn near_ask(&self, handle: i64, id: String) {
        self.order(handle, Order::Ask(id));
    }

    /// Sender: the person compared the codes. With `ticket` they are the same
    /// and it is handed over; without, nothing is.
    pub fn near_answer(&self, handle: i64, ticket: Option<String>) {
        self.order(handle, ticket.map_or(Order::Differ, Order::Same));
    }

    /// Ends a search or an announcement.
    pub fn near_stop(&self, handle: i64) {
        if let Some(n) = self.near.lock().expect("near").get(&handle) {
            let _ = n.stop.send(true);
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

fn near_event(kind: i32, text: impl Into<String>) -> Flat {
    Flat {
        kind,
        text: Some(text.into()),
        ..Flat::default()
    }
}

/// The code, and which trusted device it is, if any.
fn near_code(code: &str, known: Option<usize>) -> Flat {
    Flat {
        a: known.map_or(0, |at| to_i64(at as u64 + 1)),
        ..near_event(kind::NEAR_CODE, code)
    }
}

async fn stopped(stop: &mut watch::Receiver<bool>) {
    while !*stop.borrow() {
        if stop.changed().await.is_err() {
            return;
        }
    }
}

/// The receiver's side of nearby: announce, show each code, pass the ticket on.
async fn visible(
    handle: i64,
    name: String,
    changes: NetworkChanges,
    known: Vec<PairSecret>,
    mut stop: watch::Receiver<bool>,
    callback: Arc<dyn Callback>,
) {
    let mut seen = match srsendd_core::nearby::visible_knowing(&name, Some(&changes), known).await {
        Ok(seen) => seen,
        Err(e) => return callback.event(handle, near_event(kind::NEAR_CLOSED, e.to_string())),
    };
    let hush = seen.hush();
    loop {
        let asked = tokio::select! {
            () = stopped(&mut stop) => break,
            // Nothing was on the screen, and the page must still say it.
            left = hush.began() => {
                let ended = near_event(kind::NEAR_ENDED, "");
                callback.event(handle, Flat { a: to_i64(left.as_secs().max(1)), ..ended });
                continue;
            }
            asked = seen.asked() => asked,
        };
        let Some(asked) = asked else { break };
        callback.event(handle, near_code(&asked.code, asked.known));
        let ticket = tokio::select! {
            () = stopped(&mut stop) => break,
            ticket = asked.ticket_and_secret() => ticket,
        };
        match ticket {
            Ok((ticket, secret)) => {
                if let Some(secret) = secret {
                    callback.secret(handle, secret);
                }
                callback.event(handle, near_event(kind::NEAR_TICKET, ticket));
            }
            Err(e) => {
                let quiet = seen.quiet().map_or(0, |left| to_i64(left.as_secs().max(1)));
                let ended = near_event(kind::NEAR_ENDED, e.to_string());
                callback.event(handle, Flat { a: quiet, ..ended });
            }
        }
    }
    seen.close().await;
    callback.event(handle, near_event(kind::NEAR_CLOSED, ""));
}

/// The sender's side of nearby: list the receivers, ask one, hand the ticket over.
async fn find(
    handle: i64,
    changes: NetworkChanges,
    known: Vec<PairSecret>,
    mut stop: watch::Receiver<bool>,
    mut orders: mpsc::UnboundedReceiver<Order>,
    callback: Arc<dyn Callback>,
) {
    let mut finder = match srsendd_core::nearby::finder_knowing(Some(&changes), known).await {
        Ok(finder) => finder,
        Err(e) => return callback.event(handle, near_event(kind::NEAR_CLOSED, e.to_string())),
    };
    // The code on the screen, until the person has answered.
    let mut shown = None;
    loop {
        tokio::select! {
            () = stopped(&mut stop) => break,
            list = finder.changed() => {
                let Some(list) = list else { break };
                let lines: String = list.iter().map(|d| format!("{}\t{}\n", d.id, d.name)).collect();
                callback.event(handle, Flat { kind: kind::NEAR_LIST, extra: Some(lines), ..Flat::default() });
            }
            order = orders.recv() => match order {
                None => break,
                Some(Order::Ask(id)) => {
                    // The page may be left while the other device is asked.
                    let asked = tokio::select! {
                        () = stopped(&mut stop) => break,
                        asked = finder.ask(&id) => asked,
                    };
                    match asked {
                    Ok(code) => {
                        callback.event(handle, near_code(&code.code, code.known));
                        shown = Some(code);
                    }
                    Err(e) => callback.event(handle, near_event(kind::NEAR_ENDED, e.to_string())),
                    }
                }
                Some(Order::Same(ticket)) => {
                    let Some(code) = shown.take() else { continue };
                    match code.confirm_and_secret(&ticket).await {
                        Ok(secret) => {
                            if let Some(secret) = secret {
                                callback.secret(handle, secret);
                            }
                            callback.event(handle, near_event(kind::NEAR_SENT, ""));
                        }
                        Err(e) => callback.event(handle, near_event(kind::NEAR_ENDED, e.to_string())),
                    }
                }
                Some(Order::Differ) => {
                    if let Some(code) = shown.take() {
                        code.differ();
                    }
                }
            },
        }
    }
    drop(shown);
    finder.close().await;
    callback.event(handle, near_event(kind::NEAR_CLOSED, ""));
}

/// The number the app knows a warning by. 0 is one it has no words for.
fn warned(what: srsendd_core::Warned) -> i64 {
    use srsendd_core::Warned;
    match what {
        Warned::NoRelay => 1,
        Warned::Skipped => 2,
        Warned::NotMarked => 3,
        Warned::ReceiverStopped => 4,
        Warned::ReceiverLost => 5,
        _ => 0,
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
        Event::Warning(what, text) => Some(Flat {
            kind: kind::WARNING,
            text: Some(text),
            a: warned(what),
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

    /// The app has its words by these numbers: they must not move.
    #[test]
    fn every_warning_keeps_its_number() {
        use srsendd_core::Warned;
        let all = [
            Warned::NoRelay,
            Warned::Skipped,
            Warned::NotMarked,
            Warned::ReceiverStopped,
            Warned::ReceiverLost,
        ];
        assert_eq!(all.map(warned), [1, 2, 3, 4, 5]);
    }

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

    /// The id of the receiver with this name. Another test may announce itself
    /// at the same time.
    fn named(rx: &std_mpsc::Receiver<(i64, Flat)>, name: &str) -> String {
        loop {
            let list = next(rx, kind::NEAR_LIST).extra.unwrap();
            let mut lines = list.lines().filter_map(|l| l.split_once('\t'));
            if let Some((id, _)) = lines.find(|(_, n)| *n == name) {
                return id.to_string();
            }
        }
    }

    /// Nearby through the bridge: the sender finds the receiver, both get one
    /// code, and the ticket arrives only after the sender said "same".
    #[test]
    fn nearby_hands_a_ticket_over_after_the_code() {
        // Made up: it has the form of a ticket and is nobody's.
        let ticket = "srs2endpointabcdefghijklmnopqrstuvwxyz234567";
        let engine = Arc::new(Engine::new());
        engine.set_name(Some("Budi's phone".to_string()));
        let (rcb, receiver_events) = collector();
        let receiver = engine.near_visible(rcb, Vec::new());
        let (scb, sender_events) = collector();
        let sender = engine.near_find(scb, Vec::new());
        let id = named(&sender_events, "Budi's phone");
        engine.near_ask(sender, id.to_string());
        let code = next(&sender_events, kind::NEAR_CODE).text.unwrap();
        assert_eq!(next(&receiver_events, kind::NEAR_CODE).text.unwrap(), code);
        // "Different": the receiver hears that it ended, and gets no ticket.
        engine.near_answer(sender, None);
        next(&receiver_events, kind::NEAR_ENDED);
        // Again, after the pause that follows a refusal: now "same".
        std::thread::sleep(Duration::from_secs(4));
        engine.near_ask(sender, id.to_string());
        next(&sender_events, kind::NEAR_CODE);
        next(&receiver_events, kind::NEAR_CODE);
        engine.near_answer(sender, Some(ticket.to_string()));
        assert_eq!(
            next(&receiver_events, kind::NEAR_TICKET).text.unwrap(),
            ticket
        );
        next(&sender_events, kind::NEAR_SENT);
        engine.near_stop(sender);
        engine.near_stop(receiver);
        next(&sender_events, kind::NEAR_CLOSED);
        next(&receiver_events, kind::NEAR_CLOSED);
    }

    /// Keeps the secrets apart from the events, as the app does.
    struct Trusting(Arc<Collect>, Mutex<std_mpsc::Sender<PairSecret>>);

    impl Callback for Trusting {
        fn event(&self, handle: i64, event: Flat) {
            self.0.event(handle, event);
        }

        fn secret(&self, _handle: i64, secret: PairSecret) {
            let _ = self.1.lock().unwrap().send(secret);
        }
    }

    /// One handover through the bridge. Gives the place each side was told
    /// (sender, receiver), the secrets that came, and every event as text.
    fn handover(
        name: &str,
        sender_knows: Vec<PairSecret>,
        receiver_knows: Vec<PairSecret>,
    ) -> ((i64, i64), Vec<PairSecret>, String) {
        // Made up: it has the form of a ticket and is nobody's.
        let ticket = "srs2endpointabcdefghijklmnopqrstuvwxyz234567";
        let engine = Arc::new(Engine::new());
        engine.set_name(Some(name.to_string()));
        let (tx, secrets) = std_mpsc::channel();
        let (events, receiver_events) = collector();
        let receiver = engine.near_visible(
            Arc::new(Trusting(events, Mutex::new(tx.clone()))),
            receiver_knows,
        );
        let (events, sender_events) = collector();
        let sender = engine.near_find(Arc::new(Trusting(events, Mutex::new(tx))), sender_knows);
        let mut seen = String::new();
        let id = named(&sender_events, name);
        engine.near_ask(sender, id);
        let at_sender = next(&sender_events, kind::NEAR_CODE);
        let at_receiver = next(&receiver_events, kind::NEAR_CODE);
        assert_eq!(at_sender.text, at_receiver.text);
        engine.near_answer(sender, Some(ticket.to_string()));
        let sent = next(&sender_events, kind::NEAR_SENT);
        let got = next(&receiver_events, kind::NEAR_TICKET);
        assert_eq!(got.text.as_deref(), Some(ticket));
        let places = (at_sender.a, at_receiver.a);
        for flat in [at_sender, at_receiver, sent, got] {
            seen.push_str(&format!("{flat:?}"));
        }
        engine.near_stop(sender);
        engine.near_stop(receiver);
        next(&sender_events, kind::NEAR_CLOSED);
        next(&receiver_events, kind::NEAR_CLOSED);
        (places, secrets.try_iter().collect(), seen)
    }

    /// A new pair gets one secret, each side its own copy. With it both are
    /// told who the other is, and once one side removed it, neither is.
    #[test]
    fn nearby_knows_a_trusted_device_until_it_is_removed() {
        let other = PairSecret::from_bytes([7; 32]);
        let (places, secrets, seen) = handover("Trusted test", vec![], vec![]);
        assert_eq!(places, (0, 0));
        // Plain assert: a failure must not print a secret.
        assert!(secrets.len() == 2, "each side gets one");
        let (a, b) = (&secrets[0], &secrets[1]);
        assert!(a.to_bytes() == b.to_bytes(), "both have the same");
        // Neither an event nor the secret itself shows it when printed.
        for text in [seen, format!("{a:?}")] {
            assert!(!text.contains(&format!("{:?}", a.to_bytes())));
            let hex: String = a.to_bytes().iter().map(|b| format!("{b:02x}")).collect();
            assert!(!text.to_lowercase().contains(&hex));
        }

        let (places, secrets, _) = handover(
            "Trusted test 2",
            vec![a.clone()],
            vec![other.clone(), b.clone()],
        );
        assert_eq!(places, (1, 2));
        assert!(secrets.is_empty(), "a known pair keeps its secret");

        // Removed at the receiver: the code again, and a new secret.
        let (places, secrets, _) = handover("Trusted test 3", vec![a.clone()], vec![other]);
        assert_eq!(places, (0, 0));
        assert!(secrets.len() == 2, "each side gets a new one");
        assert!(secrets[0].to_bytes() != a.to_bytes(), "not the old one");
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

    /// One engine sends the same files to three receivers at once, each with a
    /// ticket of its own. All get the same bytes, one that declines disturbs
    /// nobody, and no file is opened before its receiver accepted.
    #[test]
    fn three_receivers_get_the_same_files_at_once_with_a_ticket_each() {
        use std::sync::atomic::AtomicUsize;

        const FILES: usize = 6;
        const SENDS: usize = 4;
        let dir = std::env::temp_dir().join(format!("srsendd-bridge-m-{}", std::process::id()));
        let from = dir.join("from");
        std::fs::create_dir_all(&from).unwrap();
        // Made up, more than one chunk (4 MiB) in the first file.
        let data: Vec<Vec<u8>> = (0..FILES)
            .map(|f| {
                let len = if f == 0 { 5_000_000 } else { 70_000 + f };
                (0..len)
                    .map(|i| ((i * 31 + i / 251) as u8) ^ f as u8)
                    .collect()
            })
            .collect();
        for (f, bytes) in data.iter().enumerate() {
            std::fs::write(from.join(format!("{f}.bin")), bytes).unwrap();
        }
        let engine = Arc::new(Engine::new());
        let network = Network {
            mdns: false,
            port_mapping: false,
        };
        let opened: Vec<_> = (0..SENDS).map(|_| Arc::new(AtomicUsize::new(0))).collect();
        let sends: Vec<_> = opened
            .iter()
            .map(|opened| {
                let items = (0..FILES)
                    .map(|f| {
                        let local = from.join(format!("{f}.bin"));
                        let opened = opened.clone();
                        let size = to_i64(data[f].len() as u64);
                        item(format!("{f}.bin"), size, 0, move || {
                            opened.fetch_add(1, Ordering::SeqCst);
                            std::fs::File::open(&local)
                        })
                    })
                    .collect();
                let (cb, events) = collector();
                engine.start_send(Content::Items(items), Relay::Off, network, cb);
                let ticket = next(&events, kind::TICKET).text.unwrap();
                (ticket, events)
            })
            .collect();
        for (n, (ticket, _)) in sends.iter().enumerate() {
            // Plain assert: a failure must not print a ticket.
            assert!(sends[..n].iter().all(|(other, _)| other != ticket));
        }
        let receivers: Vec<_> = sends
            .iter()
            .enumerate()
            .map(|(n, (ticket, _))| {
                let (cb, got) = collector();
                let handle = engine.start_receive(
                    ticket.clone(),
                    dir.join(format!("out{n}")),
                    dir.join(format!("data{n}")),
                    Relay::Off,
                    network,
                    cb,
                );
                next(&got, kind::OFFER);
                (handle, got)
            })
            .collect();
        for opened in &opened {
            assert_eq!(opened.load(Ordering::SeqCst), 0, "opened before an answer");
        }
        assert_eq!(engine.running(), 2 * SENDS, "all of them run at once");
        // The last one says no. The others go on.
        for (n, (handle, _)) in receivers.iter().enumerate() {
            engine.answer(*handle, n + 1 < SENDS);
        }
        for (n, (_, events)) in sends.iter().enumerate().take(SENDS - 1) {
            assert_eq!(next(&receivers[n].1, kind::DONE).a, to_i64(FILES as u64));
            assert_eq!(next(events, kind::DONE).a, to_i64(FILES as u64));
            assert_eq!(opened[n].load(Ordering::SeqCst), FILES);
            for (f, bytes) in data.iter().enumerate() {
                let got = std::fs::read(dir.join(format!("out{n}/{f}.bin"))).unwrap();
                // Every byte: stricter than a hash.
                assert!(got == *bytes, "receiver {n}, file {f}");
            }
        }
        let (_, refused) = &sends[SENDS - 1];
        let end = loop {
            let (_, flat) = refused.recv_timeout(Duration::from_secs(60)).unwrap();
            if flat.kind == kind::FAILED {
                break flat;
            }
        };
        assert_eq!(end.a, failure::DECLINED);
        assert_eq!(opened[SENDS - 1].load(Ordering::SeqCst), 0);
        assert!(!dir.join(format!("out{}", SENDS - 1)).exists());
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

    /// The pairs of `tests/fixtures/send-names.tsv`: a name as another app or
    /// a folder gives it, and the name the Android app sends the file under.
    fn send_names() -> Vec<(String, String)> {
        fn plain(text: &str) -> String {
            let mut out = String::new();
            let mut rest = text.chars();
            while let Some(c) = rest.next() {
                match (c, rest.clone().next()) {
                    ('\\', Some('\\')) => {
                        rest.next();
                        out.push('\\');
                    }
                    ('\\', Some('u')) => {
                        rest.next();
                        let code: String = rest.by_ref().take(4).collect();
                        let code = u32::from_str_radix(&code, 16).unwrap();
                        out.push(char::from_u32(code).unwrap());
                    }
                    _ => out.push(c),
                }
            }
            out
        }
        include_str!("../tests/fixtures/send-names.tsv")
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let (raw, sent) = line.split_once('\t').unwrap();
                (plain(raw), plain(sent))
            })
            .collect()
    }

    /// A file whose name the engine refuses fails the whole send, before a
    /// ticket exists. The app cannot rename a file of another app, so it
    /// sends it under a name the engine takes: every one of them is offered.
    #[test]
    fn a_refused_name_fails_the_send_and_the_name_the_app_sends_is_taken() {
        fn unopened() -> std::io::Result<std::fs::File> {
            Err(std::io::Error::other("not opened in this test"))
        }
        let engine = Arc::new(Engine::new());
        let network = Network {
            mdns: false,
            port_mapping: false,
        };
        let names = send_names();
        assert!(names.len() > 10);
        for (raw, _) in names.iter().filter(|(raw, sent)| raw != sent) {
            let (cb, events) = collector();
            let items = vec![item(raw.clone(), 1, 0, unopened)];
            engine.start_send(Content::Items(items), Relay::Off, network, cb);
            let end = loop {
                let (_, flat) = events.recv_timeout(Duration::from_secs(30)).unwrap();
                assert_ne!(flat.kind, kind::TICKET, "{raw:?} was offered");
                if flat.kind == kind::FAILED {
                    break flat;
                }
            };
            assert_eq!(end.a, failure::FAILED, "{raw:?}");
            let why = end.text.unwrap();
            assert!(why.starts_with("cannot send"), "{raw:?}: {why}");
        }
        // Two names of the list may become one: the app tells them apart, see its test.
        let sent: std::collections::BTreeSet<&String> =
            names.iter().map(|(_, sent)| sent).collect();
        let items = sent
            .iter()
            .map(|name| item((*name).clone(), 1, 0, unopened))
            .collect();
        let (cb, events) = collector();
        let handle = engine.start_send(Content::Items(items), Relay::Off, network, cb);
        let summary = next(&events, kind::TICKET).extra.unwrap();
        assert!(
            summary.contains(&format!("\"files\":{}", sent.len())),
            "{summary}"
        );
        engine.stop(handle);
    }

    /// The engine checks the length of a file and reads it at any place. What
    /// an app hands over through a pipe or a socket has no length, so it is
    /// not sent after the receiver accepted: the app must copy it first.
    ///
    /// How the receiver learns of it is left open. The end of the data and the
    /// reason for it travel apart: with the reason first it fails at once,
    /// with the end first it takes the connection for lost and dials again.
    #[cfg(unix)]
    #[test]
    fn a_file_that_is_a_pipe_is_not_sent() {
        use std::io::Write;
        use std::os::fd::OwnedFd;
        use std::os::unix::net::UnixStream;

        let engine = Arc::new(Engine::new());
        let network = Network {
            mdns: false,
            port_mapping: false,
        };
        let open = || {
            let (mut write, read) = UnixStream::pair()?;
            write.write_all(b"hello")?;
            Ok(std::fs::File::from(OwnedFd::from(read)))
        };
        let (cb, events) = collector();
        let items = vec![item("voice.ogg".to_string(), 5, 0, open)];
        let sender = engine.start_send(Content::Items(items), Relay::Off, network, cb);
        let ticket = next(&events, kind::TICKET).text.unwrap();
        let (cb, got) = collector();
        let dir = std::env::temp_dir().join(format!("srsendd-bridge-p-{}", std::process::id()));
        let receiver = engine.start_receive(
            ticket,
            dir.join("out"),
            dir.join("data"),
            Relay::Off,
            network,
            cb,
        );
        next(&got, kind::OFFER);
        engine.answer(receiver, true);
        // The sender names the file, whether it waits on after that or ends.
        loop {
            let (_, flat) = events.recv_timeout(Duration::from_secs(60)).unwrap();
            assert_ne!(flat.kind, kind::DONE, "a pipe was sent");
            let named = flat
                .text
                .as_deref()
                .is_some_and(|t| t.starts_with("voice.ogg changed while sending"));
            if named && matches!(flat.kind, kind::WARNING | kind::FAILED) {
                break;
            }
            assert_ne!(flat.kind, kind::FAILED, "{flat:?}");
        }
        engine.stop(receiver);
        engine.stop(sender);
        loop {
            let (_, flat) = got.recv_timeout(Duration::from_secs(60)).unwrap();
            assert!(
                !matches!(flat.kind, kind::FILE_DONE | kind::DONE),
                "a pipe arrived: {flat:?}"
            );
            if flat.kind == kind::FAILED {
                break;
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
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
