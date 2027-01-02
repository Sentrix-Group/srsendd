//! Sending side of a transfer.

use std::fs::File;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed, Ordering::SeqCst};
use std::time::Duration;

use bytes::Bytes;
use iroh::Endpoint;
use iroh::endpoint::{Connection, ConnectionError, Incoming};
use srsendd_proto::hash::{self, Root, chunk_count, chunk_len};
use srsendd_proto::limits::{CHUNK, MAX_FRAME, VERSION};
use srsendd_proto::msg::{self, Control, DataHeader, Ext, Have, Item};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;

use crate::again;
use crate::claim::{Check, Claims, Token};
use crate::endpoint::{self, Network, NetworkChanges, Relay, Relays};
use crate::error::{Error, failed, lost};
use crate::event::{Done, Event, Sink, Summary, Warned};
use crate::inbound::{Gate, plausible};
use crate::sink::at;
use crate::source::{self, Entry, Local, Source};
use crate::wire::{self, close};

/// What to send.
#[derive(Debug, Clone)]
pub enum Content {
    /// Files and folders.
    Paths(Vec<PathBuf>),
    /// A text message.
    Text(String),
    /// Files and folders that the front end lists itself, for platforms where
    /// a picker gives handles and not paths (Android). The names follow the
    /// same rules as a walked folder.
    Items(Vec<ContentItem>),
}

/// Gives the open file of an item when it is read. It is called once per
/// attempt to send the file, on a blocking thread.
#[derive(Clone)]
pub struct Opener(Arc<dyn Fn() -> std::io::Result<File> + Send + Sync>);

impl Opener {
    /// Wraps a function that opens the file.
    pub fn new(open: impl Fn() -> std::io::Result<File> + Send + Sync + 'static) -> Self {
        Self(Arc::new(open))
    }

    pub(crate) fn open(&self) -> std::io::Result<File> {
        (self.0)()
    }
}

impl std::fmt::Debug for Opener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Opener")
    }
}

/// One item of [`Content::Items`].
#[derive(Debug, Clone)]
pub enum ContentItem {
    /// A file. `path` is relative and uses `/`; `size` must be what the opened
    /// file holds, or the file counts as changed.
    File {
        /// Relative path.
        path: String,
        /// Size in bytes.
        size: u64,
        /// Modification time, seconds since 1970, or 0.
        mtime: u64,
        /// Opens the file.
        open: Opener,
    },
    /// An empty folder. Folders with files in them are implied by the paths.
    Folder {
        /// Relative path.
        path: String,
    },
}

/// Lets a front end take the transfer back from the device that holds it, so
/// that another device can have it. Cheap to clone; all clones act together.
#[derive(Debug, Clone)]
pub struct Release(Arc<watch::Sender<u64>>);

impl Default for Release {
    fn default() -> Self {
        Self(Arc::new(watch::channel(0).0))
    }
}

impl Release {
    /// A handle for one sender.
    pub fn new() -> Self {
        Self::default()
    }

    /// Frees the transfer now. Without a holder it does nothing.
    pub fn now(&self) {
        self.0.send_modify(|n| *n += 1);
    }

    fn watch(&self) -> watch::Receiver<u64> {
        self.0.subscribe()
    }
}

/// Lets a front end hold a sender without ending the transfer: a phone that
/// fell from Wi-Fi to mobile data and has to ask first. While it is held the
/// sender sends nothing and takes nobody in. The receiver sees a lost
/// connection, keeps what it has and dials again, as after any loss, and the
/// sender waits for it as long as for a receiver that went away. Cheap to
/// clone; all clones act together.
#[derive(Debug, Clone)]
pub struct Hold(Arc<watch::Sender<bool>>);

impl Default for Hold {
    fn default() -> Self {
        Self(Arc::new(watch::channel(false).0))
    }
}

impl Hold {
    /// A handle for one sender, not held.
    pub fn new() -> Self {
        Self::default()
    }

    /// Holds the sender, or lets it go on.
    pub fn set(&self, held: bool) {
        self.0.send_if_modified(|now| {
            let changed = *now != held;
            *now = held;
            changed
        });
    }

    fn watch(&self) -> watch::Receiver<bool> {
        self.0.subscribe()
    }
}

/// Settings of a sender.
#[derive(Debug, Clone)]
pub struct SendConfig {
    /// Frees the transfer for another device.
    pub release: Release,
    /// Holds the sender while a front end asks its person something.
    pub hold: Hold,
    /// What to send.
    pub content: Content,
    /// Relays.
    pub relay: Relay,
    /// Fixed UDP port to listen on, so that a firewall can allow it.
    pub port: Option<u16>,
    /// Local discovery and port mapping.
    pub network: Network,
    /// Where a front end reports that the network changed, if it cannot be seen
    /// from here (Android).
    pub changes: Option<NetworkChanges>,
    /// What this device calls itself to the receiver, see
    /// [`crate::device_name`]. `None` sends no name.
    pub name: Option<String>,
}

/// How long a sender waits for a receiver that went away mid transfer.
const RESUME_WAIT: Duration = Duration::from_secs(5 * 60);
/// Data is handed to QUIC in pieces this size, so that progress moves evenly.
const SLICE: usize = 64 * 1024;

/// Test setting: a shorter wait makes its end observable.
pub(crate) fn resume_wait() -> Duration {
    std::env::var("SRSENDD_RESUME_WAIT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .map_or(RESUME_WAIT, Duration::from_secs)
}

/// Resolves when the caller asks to stop. Unlike `wait_for` itself it holds no
/// lock guard afterwards, so it can be used in a task.
pub(crate) async fn wait_stop(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|s| *s).await;
}

const HANDSHAKE: Duration = Duration::from_secs(15);
/// How long a device that connected has to greet. Without a limit a silent
/// connection would keep its place for as long as it liked.
const GREETING: Duration = Duration::from_secs(15);

/// How far one receiver got.
#[derive(Default)]
struct Reached {
    /// The receiver greeted. A connection that ends before that was a second
    /// way to dial or a look for a direct path, and is not shown.
    connected: bool,
    accepted: bool,
    /// The receiver closed the connection itself, the way it does when it is stopped.
    peer_stopped: bool,
    /// This side ended the session because it is held.
    held: bool,
    /// Set once the transfer was accepted on this session and data moves.
    data: Arc<std::sync::atomic::AtomicBool>,
    /// Set with `connected`, for the loop that may end a session that has
    /// not greeted when its place is needed.
    greeted: Arc<std::sync::atomic::AtomicBool>,
    /// Counted up when `connected` is set, by the loop that waits for sessions.
    present: Option<Arc<AtomicUsize>>,
    /// Handed in like `present`: what this device calls itself.
    name: Option<Arc<str>>,
}

/// "5 minutes", "1 minute" or "90 seconds".
fn span(d: Duration) -> String {
    let secs = d.as_secs();
    let (n, unit) = if secs >= 60 && secs.is_multiple_of(60) {
        (secs / 60, "minute")
    } else {
        (secs, "second")
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

/// What the sender says when it keeps waiting after an accepted transfer broke.
fn waiting_line(e: &Error, reached: &Reached, wait: Duration) -> String {
    if reached.accepted && reached.peer_stopped {
        format!(
            "The receiver stopped. Waiting up to {} for it to come back.",
            span(wait)
        )
    } else {
        format!("{e}; still waiting")
    }
}

/// Offers the content, waits for a receiver and serves it. Returns after one
/// complete transfer, a refusal, or when `stop` turns true.
pub async fn send(
    config: SendConfig,
    events: Sink,
    stop: watch::Receiver<bool>,
) -> Result<Done, Error> {
    let relays = Relays::of(&config.relay, config.network)?;
    send_on(relays, config, events, stop).await
}

pub(crate) async fn send_on(
    relays: Relays,
    config: SendConfig,
    events: Sink,
    mut stop: watch::Receiver<bool>,
) -> Result<Done, Error> {
    let content = config.content;
    let source = tokio::task::spawn_blocking(move || match content {
        Content::Paths(p) => source::paths(&p),
        Content::Text(t) => source::text(t),
        Content::Items(i) => source::items(i),
    })
    .await
    .map_err(|e| failed("cannot read the files", e))??;
    for skipped in &source.skipped {
        let _ = events.send(Event::Warning(Warned::Skipped, skipped.clone()));
    }
    let summary = Summary::of(source.entries.iter().map(|e| &e.item));
    let Source { entries, .. } = source;
    let entries = Arc::new(entries);

    let ep = endpoint::listen(&relays, config.port, &events).await?;
    let _follow = endpoint::follow(&ep, config.changes.as_ref());
    let ticket = crate::ticket::encode(endpoint::address(&ep, &relays));
    let _ = events.send(Event::Ticket { ticket, summary });

    let name = config
        .name
        .as_deref()
        .and_then(srsendd_proto::name::device)
        .map(Arc::from);
    let wait = resume_wait();
    #[cfg(test)]
    let wait = relays.resume_wait.unwrap_or(wait);
    let result = serve_until_done(
        &ep,
        relays.finds_again(),
        &entries,
        &events,
        &mut stop,
        &config.release,
        &config.hold,
        config.changes.as_ref(),
        name,
        wait,
    )
    .await;
    if result.is_ok() {
        // The receiver has said that all arrived: nothing more to tell it.
        let _ = tokio::time::timeout(endpoint::END_CLOSE, ep.close()).await;
    } else {
        // A stop or an error may still be on its way to the receiver.
        ep.close().await;
    }
    result
}

#[allow(clippy::too_many_arguments)]
async fn serve_until_done(
    ep: &Endpoint,
    finds_again: bool,
    entries: &Arc<Vec<Entry>>,
    events: &Sink,
    stop: &mut watch::Receiver<bool>,
    release: &Release,
    hold: &Hold,
    changes: Option<&NetworkChanges>,
    name: Option<Arc<str>>,
    wait: Duration,
) -> Result<Done, Error> {
    let mut gate = Gate::new();
    let claims = Arc::new(Claims::new());
    let mut freed = release.watch();
    let held = hold.watch();
    let flag = stop.clone();
    let (done_tx, mut done_rx) = mpsc::unbounded_channel::<(u64, Reached, Result<Done, Error>)>();
    // The sessions that run, oldest first.
    let mut running = Vec::<Running>::new();
    let mut started = 0u64;
    // Devices that greeted and whose session has not ended.
    let present = Arc::new(AtomicUsize::new(0));
    // Set while an accepted transfer has lost its receiver.
    let mut deadline = None::<Instant>;
    // Says where this sender is now, only while the device that accepted is away.
    let mut beacon = None::<again::Beacon>;
    loop {
        // The device that accepted is away: the transfer ends when it has
        // been for the whole wait, whoever else is connected. Without a
        // holder (an older receiver) it is as before: the wait runs while
        // nobody is connected.
        let end_at = match claims.away_since() {
            Some(since) => Some(Instant::from_std(since) + wait),
            None => deadline.filter(|_| !gate.in_use()),
        };
        match claims.away() {
            Some(token) if finds_again => {
                if beacon.is_none() {
                    beacon = again::announce(ep, &token);
                }
            }
            _ => beacon = None,
        }
        tokio::select! {
            // The holder comes back in a task of its own: looked at again soon.
            () = tokio::time::sleep(Duration::from_secs(1)), if beacon.is_some() => {}
            incoming = ep.accept() => {
                let Some(incoming) = incoming else {
                    return Err(Error::Failed("the network endpoint closed".to_string()));
                };
                // Held: nobody is taken in, and no reply uses the network.
                if *held.borrow() {
                    incoming.ignore();
                    continue;
                }
                // Every place is taken: the device that was in longest without
                // greeting makes room, so that eight silent ones do not keep
                // the receiver of this transfer out.
                let likely = plausible(&incoming);
                let instead = if likely && gate.full() {
                    let waits = |r: &Running| !r.gave && !r.greeted.load(Relaxed);
                    running.iter().position(waits)
                } else {
                    None
                };
                let take = likely
                    && match instead {
                        Some(_) => gate.admit_instead(),
                        None => gate.admit(),
                    };
                if !take {
                    if let Some(line) = gate.dropped() {
                        let _ = events.send(Event::Debug(line));
                    }
                    // No reply at all: nothing to amplify or to probe.
                    incoming.ignore();
                    continue;
                }
                // It has the place of the device that was in longest without
                // greeting: that one is ended.
                if let Some(old) = instead {
                    running[old].gave = true;
                    let _ = running[old].room.send(true);
                }
                started += 1;
                let id = started;
                let greeted = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let (room, pushed) = watch::channel(false);
                running.push(Running {
                    id,
                    greeted: greeted.clone(),
                    room,
                    gave: false,
                });
                let gone = changes.map(NetworkChanges::subscribe);
                let (entries, events, done) = (entries.clone(), events.clone(), done_tx.clone());
                let stop = flag.clone();
                let held = held.clone();
                let claims = claims.clone();
                let present = present.clone();
                let name = name.clone();
                tokio::spawn(async move {
                    let mut reached = Reached {
                        present: Some(present),
                        name,
                        greeted,
                        ..Reached::default()
                    };
                    let stops = (stop, held, pushed);
                    let result = session(incoming, entries, events, stops, gone, &claims, &mut reached).await;
                    let _ = done.send((id, reached, result));
                });
            }
            Some((id, reached, result)) = done_rx.recv() => {
                // A session that gave its place away has none to give back.
                let gave = match running.iter().position(|r| r.id == id) {
                    Some(at) => running.remove(at).gave,
                    None => false,
                };
                if !gave {
                    gate.release();
                }
                // The session of the last device that greeted is over: unless
                // this ends the transfer, the sender waits with nobody there.
                let last_left = reached.connected && present.fetch_sub(1, SeqCst) == 1;
                match result {
                    Ok(done) => return Ok(done),
                    // A device that only saw the offer said no while another
                    // has the transfer: that one goes on.
                    Err(Error::Declined) if claims.taken() => {
                        if last_left {
                            let _ = events.send(Event::Left);
                        }
                    }
                    Err(e @ (Error::Declined | Error::Cancelled | Error::Verify(_))) => return Err(e),
                    // Another device was turned away, or the holder was
                    // released: the transfer is as it was before, waiting.
                    Err(Error::Busy | Error::Released) => {
                        if !claims.held() {
                            deadline = None;
                        }
                        if last_left {
                            let _ = events.send(Event::Left);
                        }
                    }
                    // The receiver may come back.
                    Err(e) => {
                        if reached.accepted {
                            deadline = Some(Instant::now() + wait);
                        }
                        let line = waiting_line(&e, &reached, wait);
                        let what = if reached.accepted && reached.peer_stopped {
                            Warned::ReceiverStopped
                        } else {
                            Warned::ReceiverLost
                        };
                        // A receiver dials two ways and drops the slower one, and
                        // one on a relay looks for a direct path: neither greets.
                        // A session this side ended to hold is no news either.
                        let _ = events.send(if reached.connected && !reached.held {
                            Event::Warning(what, line)
                        } else {
                            Event::Debug(line)
                        });
                        if last_left {
                            let _ = events.send(Event::Left);
                        }
                    }
                }
            }
            Ok(()) = freed.changed() => {
                if claims.release() {
                    deadline = None;
                    let _ = events.send(Event::Released);
                }
            }
            () = tokio::time::sleep_until(end_at.unwrap_or_else(Instant::now)), if end_at.is_some() => {
                // Over, and for everybody: it is not freed for another device.
                return Err(Error::Lost("the receiver did not come back".to_string()));
            }
            () = wait_stop(stop) => {
                // Sessions watch the same flag and close their connections.
                while !running.is_empty() {
                    match done_rx.recv().await {
                        Some((id, ..)) => running.retain(|r| r.id != id),
                        None => break,
                    }
                }
                return Err(Error::Cancelled);
            }
        }
    }
}

/// A session that runs, for the loop that takes devices in.
struct Running {
    id: u64,
    greeted: Arc<std::sync::atomic::AtomicBool>,
    /// Tells the session that its place is needed.
    room: watch::Sender<bool>,
    /// Its place went to another device: it is not given back a second time.
    gave: bool,
}

/// Why a session that had not greeted was ended.
const NO_ROOM: &str = "it did not greet, and its place was needed";

async fn session(
    incoming: Incoming,
    entries: Arc<Vec<Entry>>,
    events: Sink,
    stops: (
        watch::Receiver<bool>,
        watch::Receiver<bool>,
        watch::Receiver<bool>,
    ),
    changes: Option<watch::Receiver<u64>>,
    claims: &Claims,
    reached: &mut Reached,
) -> Result<Done, Error> {
    let (mut stop, mut held, mut room) = stops;
    // Every place is taken and this device has not greeted: it makes room.
    // One that has greeted stays.
    let greeted = reached.greeted.clone();
    let pushed = async {
        wait_stop(&mut room).await;
        if greeted.load(Relaxed) {
            std::future::pending::<()>().await;
        }
    };
    tokio::pin!(pushed);
    let conn = tokio::select! {
        conn = tokio::time::timeout(HANDSHAKE, async { incoming.await }) => conn
            .map_err(|_| Error::Lost("handshake timed out".to_string()))?
            .map_err(lost)?,
        () = &mut pushed => return Err(Error::Lost(NO_ROOM.to_string())),
    };
    // Nothing is said about a connection before its greeting was read: a receiver
    // dials more than one way and uses one.
    let mut watcher = None;
    let data = reached.data.clone();
    let result = tokio::select! {
        () = &mut pushed => Err(Error::Lost(NO_ROOM.to_string())),
        r = serve(&conn, entries, &events, claims, reached, &mut watcher) => r.map_err(|e| wire::explain(&conn, e)),
        () = wait_stop(&mut stop) => Err(Error::Cancelled),
        // Held: the connection ends the way a lost one does, so the receiver
        // keeps what it has and comes back.
        () = wait_stop(&mut held) => {
            reached.held = true;
            Err(Error::Lost("held on this side".to_string()))
        }
        // The addresses of this device changed while data moved, and nothing
        // comes back: the receiver is not where it was. Not waited out.
        () = endpoint::moved_away(&conn, move || data.load(Relaxed), changes) => {
            Err(Error::Lost("the network of this device changed".to_string()))
        }
    };
    if let Some(watcher) = watcher {
        watcher.abort();
    }
    if reached.held {
        conn.close(close::DONE.into(), b"");
        return result;
    }
    // A stream that the receiver stopped is seen a moment before the close frame that says
    // why: a receiver whose disk is full or whose file could not be written closes
    // with "failed". Without this wait the sender would say only "sending stopped by peer"
    // and would take a receiver that was stopped on purpose for a broken connection.
    let result = match result {
        Err(Error::Lost(_)) if conn.close_reason().is_none() => {
            let _ = tokio::time::timeout(Duration::from_secs(1), conn.closed()).await;
            result.map_err(|e| wire::explain(&conn, e))
        }
        other => other,
    };
    // A close with the plain "done" code before the end is the receiver being stopped on purpose.
    if matches!(result, Err(Error::Lost(_)))
        && matches!(
            conn.close_reason(),
            Some(ConnectionError::ApplicationClosed(f)) if u32::try_from(f.error_code.into_inner()) == Ok(close::DONE)
        )
    {
        reached.peer_stopped = true;
    }
    let code = match &result {
        Ok(_) | Err(Error::Declined | Error::Busy | Error::Released) => close::DONE,
        Err(Error::Cancelled) => close::CANCELLED,
        Err(Error::Lost(_)) => close::DONE,
        Err(_) => close::FAILED,
    };
    conn.close(code.into(), b"");
    result
}

async fn serve(
    conn: &Connection,
    entries: Arc<Vec<Entry>>,
    events: &Sink,
    claims: &Claims,
    reached: &mut Reached,
    watcher: &mut Option<tokio::task::JoinHandle<()>>,
) -> Result<Done, Error> {
    // Set once everything was handed to the network: only then can a receiver's
    // "verified and stored" close count as the end of the transfer.
    let mut sent = None::<Done>;
    let result = serve_inner(conn, entries, events, claims, reached, watcher, &mut sent).await;
    match result {
        Err(Error::Lost(_)) if wire::closed_as_stored(conn) => match sent {
            // `Complete` was lost on the way, the close frame was not.
            Some(done) => {
                let _ = events.send(Event::Progress {
                    done: done.bytes,
                    total: done.bytes,
                });
                Ok(done)
            }
            None => Err(Error::Failed(
                "the receiver said it had stored everything before all data was sent".to_string(),
            )),
        },
        other => other,
    }
}

async fn serve_inner(
    conn: &Connection,
    entries: Arc<Vec<Entry>>,
    events: &Sink,
    claims: &Claims,
    reached: &mut Reached,
    watcher: &mut Option<tokio::task::JoinHandle<()>>,
    sent: &mut Option<Done>,
) -> Result<Done, Error> {
    let (mut tx, mut rx) = tokio::time::timeout(HANDSHAKE, conn.accept_bi())
        .await
        .map_err(|_| Error::Lost("the receiver opened no stream".to_string()))?
        .map_err(lost)?;
    let greeting = tokio::time::timeout(GREETING, wire::read(&mut rx))
        .await
        .map_err(|_| Error::Lost("the device did not greet".to_string()))??
        .0;
    if matches!(greeting, Control::Hello { .. }) {
        reached.connected = true;
        reached.greeted.store(true, Relaxed);
        if let Some(present) = &reached.present {
            present.fetch_add(1, SeqCst);
        }
        let _ = events.send(Event::Connected);
        *watcher = Some(endpoint::watch_path(conn, events.clone()));
    }
    let data = reached.data.clone();
    let accepted = &mut reached.accepted;
    let (reports, token, alive) = match greeting {
        Control::Hello { version, ext } if version == VERSION => {
            if let Some(name) = ext
                .get(&msg::hello::NAME)
                .and_then(|n| srsendd_proto::name::device_from(n))
            {
                let _ = events.send(Event::Peer { name });
            }
            (
                ext.contains_key(&msg::hello::PROGRESS),
                ext.get(&msg::hello::CLAIM)
                    .and_then(|t| Token::try_from(t.as_slice()).ok()),
                ext.contains_key(&msg::hello::ALIVE),
            )
        }
        Control::Hello { version, .. } => return Err(wire::other_version(version, "receiver")),
        _ => return Err(Error::Failed("the receiver did not greet us".to_string())),
    };
    // Announced to everyone: a receiver that does not know a key ignores it.
    let mut ext = Ext::from([(msg::hello::PROGRESS, vec![1])]);
    if let Some(name) = &reached.name {
        ext.insert(msg::hello::NAME, name.as_bytes().to_vec());
    }
    wire::write(
        &mut tx,
        &Control::Hello {
            version: VERSION,
            ext,
        },
    )
    .await?;
    // Before the offer: a device that is turned away learns nothing about it.
    let mut kick = None;
    match claims.check(token) {
        Check::Free => {}
        Check::Own(rx) => kick = Some(rx),
        Check::Busy => {
            let _ = events.send(Event::OtherDeviceTried);
            return turn_away(conn, &mut tx, msg::reason::BUSY, Error::Busy).await;
        }
        Check::Released => {
            return turn_away(conn, &mut tx, msg::reason::RELEASED, Error::Released).await;
        }
    }
    // A session counts for its device once that device holds the transfer.
    let own = kick.is_some();
    // Also when this session is ended from outside, in the middle: the
    // device is then away like after any other end, and is looked for.
    let mut going = Going {
        claims,
        token,
        own,
        data: &data,
        told: false,
    };
    let result = serve_offer(
        conn,
        tx,
        rx,
        entries,
        events,
        claims,
        token,
        kick,
        reports,
        alive,
        (accepted, &data),
        sent,
    )
    .await;
    going.told = true;
    if kick_or_bound(claims, token, &result) && (own || reached.accepted) {
        claims.left(token);
    }
    if token.is_none() && reached.accepted {
        claims.nameless_left();
    }
    result
}

/// Tells the claims that a session is over when it is dropped before its end.
struct Going<'a> {
    claims: &'a Claims,
    token: Option<Token>,
    own: bool,
    /// Set once the transfer was accepted on this session.
    data: &'a std::sync::atomic::AtomicBool,
    told: bool,
}

impl Drop for Going<'_> {
    fn drop(&mut self) {
        if self.told {
            return;
        }
        let accepted = self.data.load(Relaxed);
        if self.token.is_some() && (self.own || accepted) {
            self.claims.left(self.token);
        }
        if self.token.is_none() && accepted {
            self.claims.nameless_left();
        }
    }
}

/// What a front end needs to know about how a session of the holder ended.
fn kick_or_bound(claims: &Claims, token: Option<Token>, result: &Result<Done, Error>) -> bool {
    match result {
        // Finished or declined: nobody holds it any more.
        Ok(_) | Err(Error::Declined | Error::Verify(_)) => {
            claims.end(token);
            false
        }
        _ => token.is_some(),
    }
}

/// Tells a receiver why it gets nothing, and waits for it to take that in.
async fn turn_away(
    conn: &Connection,
    tx: &mut iroh::endpoint::SendStream,
    why: u32,
    error: Error,
) -> Result<Done, Error> {
    wire::write(
        tx,
        &Control::Cancel {
            reason: why,
            ext: Ext::new(),
        },
    )
    .await?;
    let _ = tx.finish();
    let _ = tokio::time::timeout(Duration::from_secs(3), conn.closed()).await;
    Err(error)
}

#[allow(clippy::too_many_arguments)]
async fn serve_offer(
    conn: &Connection,
    mut tx: iroh::endpoint::SendStream,
    mut rx: iroh::endpoint::RecvStream,
    entries: Arc<Vec<Entry>>,
    events: &Sink,
    claims: &Claims,
    token: Option<Token>,
    mut kick: Option<watch::Receiver<u64>>,
    reports: bool,
    alive: bool,
    accepted: (&mut bool, &std::sync::atomic::AtomicBool),
    sent: &mut Option<Done>,
) -> Result<Done, Error> {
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

    // The transfer is this receiver's from here on. Two receivers that both
    // saw the offer: the first to accept keeps it.
    match claims.bind(token, kick.is_some()) {
        Ok(Some(rx)) => kick = Some(rx),
        Ok(None) => {}
        Err(()) => {
            let _ = events.send(Event::OtherDeviceTried);
            return turn_away(conn, &mut tx, msg::reason::BUSY, Error::Busy).await;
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
    *accepted.0 = true;
    accepted.1.store(true, Relaxed);
    let _ = events.send(Event::Accepted { resumed });
    let files = entries
        .iter()
        .filter(|e| matches!(e.item, Item::File { .. }))
        .count() as u64;

    let transfer = async {
        let mut moved = 0;
        // Short of the total until the receiver confirms: queued is not received.
        let mut ticker = None;
        let done = Arc::new(AtomicU64::new(resumed));
        let acked = Arc::new(AtomicU64::new(resumed));
        let listener = tokio::spawn(listen(rx, reports, done.clone(), acked.clone()));
        if !text {
            let held = total_bytes.saturating_sub(1);
            // What the percentage shows: what the receiver says it holds if it
            // says so, else what was handed to the network.
            let shown = if reports { acked } else { done.clone() };
            ticker = Some(progress(shown, held, total_bytes, events.clone()));
            let control = alive.then_some(&mut tx);
            moved = send_data(conn, entries.clone(), have, events, &done, control).await?;
        }
        *sent = Some(Done {
            files,
            bytes: total_bytes,
            moved: if text { total_bytes } else { moved },
        });

        let answer = listener
            .await
            .map_err(|e| failed("listening stopped", e))??;
        drop(ticker);
        match answer {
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
    };
    tokio::select! {
        r = transfer => r,
        // Taken over by the same receiver coming back, or released.
        () = async {
            match &mut kick {
                Some(k) => { let _ = k.changed().await; }
                None => std::future::pending::<()>().await,
            }
        } => Err(Error::Released),
    }
}

/// Reads the receiver while the data flows, up to its answer. Progress it
/// reports is not trusted: it never goes down, never passes what was sent, and
/// more than [`msg::PROGRESS_PER_SECOND`] a second are dropped unread.
async fn listen(
    mut rx: iroh::endpoint::RecvStream,
    agreed: bool,
    sent: Arc<AtomicU64>,
    acked: Arc<AtomicU64>,
) -> Result<Control, Error> {
    let start = Instant::now();
    let mut gate = msg::RateGate::new(msg::PROGRESS_PER_SECOND, 0);
    loop {
        match wire::read(&mut rx).await?.0 {
            Control::Progress { bytes, .. } => {
                // Not agreed: a receiver that sends it anyway is ignored.
                if agreed && gate.take(start.elapsed().as_millis() as u64) {
                    // Never above what was sent, never back.
                    acked.fetch_max(bytes.min(sent.load(Relaxed)), Relaxed);
                }
            }
            other => return Ok(other),
        }
    }
}

/// Tests only: a file with this ending is on a slow disk. The sender takes a
/// second for each chunk it reads where a resume skips, and the receiver's
/// wait for such a file is short, so that a test need not last minutes.
#[cfg(test)]
pub(crate) mod slow {
    use std::time::Duration;

    pub(crate) const ENDING: &str = ".slow";
    pub(crate) const PER_CHUNK: Duration = Duration::from_secs(1);
    pub(crate) const GIVE_UP: Duration = Duration::from_secs(3);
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

/// Stops the reporting when the transfer ends, however it ends.
pub(crate) struct Ticker(tokio::task::JoinHandle<()>);

impl Drop for Ticker {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Reports progress five times a second, never more than `most`.
pub(crate) fn progress(done: Arc<AtomicU64>, most: u64, total: u64, events: Sink) -> Ticker {
    Ticker(tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_millis(200));
        loop {
            tick.tick().await;
            let _ = events.send(Event::Progress {
                done: done.load(Relaxed).min(most),
                total,
            });
        }
    }))
}

enum Piece {
    Frame(Vec<u8>),
    Data(Vec<u8>),
    FileEnd(u32, [u8; 32]),
    /// Still reading what a resume skips: nothing to send yet.
    Alive,
}

/// How often a sender that reads what a resume skips says that it is there.
const ALIVE_EVERY: Duration = Duration::from_secs(5);

async fn send_data(
    conn: &Connection,
    entries: Arc<Vec<Entry>>,
    have: Vec<Option<Have>>,
    events: &Sink,
    done: &AtomicU64,
    mut control: Option<&mut iroh::endpoint::SendStream>,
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
                // Hands the buffer to QUIC without copying it.
                let mut rest = Bytes::from(bytes);
                while !rest.is_empty() {
                    let slice = rest.split_to(rest.len().min(SLICE));
                    let len = slice.len() as u64;
                    stream.write_chunk(slice).await.map_err(lost)?;
                    done.fetch_add(len, Relaxed);
                    moved += len;
                }
            }
            // Only to a receiver that said it takes this: an older one does not.
            Piece::Alive => {
                if let Some(control) = control.as_deref_mut() {
                    let alive = Control::Progress {
                        bytes: 0,
                        ext: Ext::new(),
                    };
                    wire::write(control, &alive).await?;
                }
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

fn alive_every(_path: &str) -> Duration {
    #[cfg(test)]
    if _path.ends_with(slow::ENDING) {
        return Duration::from_millis(500);
    }
    ALIVE_EVERY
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
        let file = match &entry.local {
            Local::Path(local) => {
                let meta = std::fs::symlink_metadata(local).map_err(changed)?;
                if !meta.is_file() || meta.len() != *size {
                    return Err(Error::Failed(format!("{path} changed while sending")));
                }
                File::open(local).map_err(changed)?
            }
            Local::Open(opener) => {
                let file = opener.open().map_err(changed)?;
                if file.metadata().map_err(changed)?.len() != *size {
                    return Err(Error::Failed(format!("{path} changed while sending")));
                }
                file
            }
        };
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
        let mut said = std::time::Instant::now();
        for chunk in 0..chunk_count(*size) {
            let buf = read(chunk)?;
            let hash = hash::chunk(&buf);
            root.push(&hash);
            if chunk >= start {
                put!(Piece::Data(buf));
                put!(Piece::Frame(hash.to_vec()));
            } else if out.is_closed() {
                // Nothing is sent for what is skipped, so a receiver that is
                // gone shows only here.
                return Ok(());
            } else if said.elapsed() >= alive_every(path) {
                said = std::time::Instant::now();
                put!(Piece::Alive);
            }
            #[cfg(test)]
            if chunk < start && path.ends_with(slow::ENDING) {
                std::thread::sleep(slow::PER_CHUNK);
            }
        }
        put!(Piece::FileEnd(index as u32, root.finish()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::Local;

    /// A listed file whose size is not what it was said to be is not sent.
    #[test]
    fn a_listed_file_that_changed_size_is_reported() {
        let local = std::env::temp_dir().join(format!("srsendd-short-{}", std::process::id()));
        std::fs::write(&local, b"four").unwrap();
        let entry = Entry {
            item: Item::File {
                path: srsendd_proto::name::path("f.txt").unwrap(),
                size: 10, // more than the file holds
                mtime: 0,
                ext: srsendd_proto::msg::Ext::new(),
            },
            local: Local::Open(Opener::new(move || File::open(&local))),
        };
        let (out, _kept) = mpsc::channel(4);
        let error = read_files(&[entry], &[None], &out).unwrap_err().to_string();
        assert!(error.contains("changed while sending"), "{error}");
    }

    /// Bytes that do not repeat from chunk to chunk.
    fn noise(len: usize) -> Vec<u8> {
        let mut state = 0x9e37_79b9_u32;
        (0..len)
            .map(|_| {
                state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (state >> 24) as u8
            })
            .collect()
    }

    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("srsendd-send-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Where a resume skips, the sender reads and hashes and sends nothing.
    /// When the receiver is gone meanwhile, the reading ends there: it does
    /// not go on to the end of what is skipped, beside the reader of the
    /// receiver that came back.
    #[test]
    fn a_reader_stops_in_the_skip_when_nobody_listens() {
        let dir = temp("skip-stops");
        let data = noise(5 * CHUNK);
        let local = dir.join("big.slow");
        std::fs::write(&local, &data).unwrap();
        let entry = Entry {
            item: Item::File {
                path: "big.slow".to_string(),
                size: data.len() as u64,
                mtime: 0,
                ext: Ext::new(),
            },
            local: Local::Path(local),
        };
        let have = Have {
            item: 0,
            next_chunk: 4,
            last_hash: hash::chunk(&data[3 * CHUNK..4 * CHUNK]),
        };
        let (out, mut pieces) = mpsc::channel(4);
        let reader = std::thread::spawn(move || {
            let begun = std::time::Instant::now();
            read_files(&[entry], &[Some(have)], &out).unwrap();
            begun.elapsed()
        });
        // The header says where the data begins. Then the receiver is gone.
        let Some(Piece::Frame(header)) = pieces.blocking_recv() else {
            panic!("no header");
        };
        assert_eq!(
            DataHeader::decode(header.try_into().unwrap()).start_chunk,
            4
        );
        drop(pieces);
        let took = reader.join().unwrap();
        assert!(
            took < 2 * slow::PER_CHUNK,
            "the reader went on for {took:?} after the receiver was gone"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A resume of a file on a slow disk: the sender needs longer for what it
    /// skips than a receiver waits in silence. The receiver must not take
    /// that for a lost connection.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_resume_from_a_slow_disk_is_waited_for() {
        use crate::recv::{ReceiveConfig, receive};
        use crate::resume::{Store, file_key};
        use crate::sink::{Output, unix_seconds};

        let dir = temp("slow-resume");
        let data = noise(6 * CHUNK);
        let local = dir.join("big.slow");
        std::fs::write(&local, &data).unwrap();
        let mtime = unix_seconds(std::fs::metadata(&local).unwrap().modified().unwrap());

        // The receiver holds the first five chunks from an earlier run.
        {
            let out = Output::create(&dir.join("out")).unwrap();
            let place = out.place("big.slow").unwrap();
            let part = place.open(&place.part(), true).unwrap();
            at::write_all(&part, &data[..5 * CHUNK], 0).unwrap();
            part.sync_all().unwrap();
            let key = file_key(out.path(), "big.slow", data.len() as u64, mtime);
            let held: Vec<_> = data[..5 * CHUNK]
                .chunks(CHUNK)
                .enumerate()
                .map(|(i, chunk)| (i as u64, hash::chunk(chunk)))
                .collect();
            let store = Store::open(&dir.join("data"), out.path()).unwrap();
            store.add_chunks(&key, &held).unwrap();
        }

        let config = SendConfig {
            release: Default::default(),
            hold: Default::default(),
            content: Content::Paths(vec![local]),
            relay: Relay::Off,
            port: None,
            network: Network::default(),
            changes: None,
            name: None,
        };
        let (sink, mut sent) = mpsc::unbounded_channel();
        let (_stop_send, stopped) = watch::channel(false);
        let sender = tokio::spawn(send(config, sink, stopped));
        let ticket = loop {
            if let Event::Ticket { ticket, .. } = sent.recv().await.unwrap() {
                break ticket;
            }
        };
        let config = ReceiveConfig {
            ticket,
            out: dir.join("out"),
            data: dir.join("data"),
            relay: Relay::Off,
            network: Network::default(),
            changes: None,
            name: None,
            at_ready: None,
        };
        let (sink, mut events) = mpsc::unbounded_channel();
        let (_stop_recv, stopped) = watch::channel(false);
        let mut receiver = tokio::spawn(receive(config, sink, stopped));
        let (mut resumed, mut why) = (0, String::new());
        let result = loop {
            tokio::select! {
                r = &mut receiver => break r.unwrap(),
                Some(event) = events.recv() => match event {
                    Event::Offer { reply, .. } => {
                        let _ = reply.send(true);
                    }
                    Event::Accepted { resumed: held } => resumed = held,
                    Event::Debug(line) => why = line,
                    Event::Reconnecting { .. } => {
                        panic!("the receiver gave up while the sender read what it skips: {why}");
                    }
                    _ => {}
                },
            }
        };
        assert_eq!(resumed, 5 * CHUNK as u64);
        assert_eq!(result.map(|done| done.bytes), Ok(data.len() as u64));
        assert!(sender.await.unwrap().is_ok());
        assert!(std::fs::read(dir.join("out/big.slow")).unwrap() == data);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod waiting_tests {
    use super::*;

    #[test]
    fn the_wait_is_named_in_minutes_or_seconds() {
        assert_eq!(span(Duration::from_secs(300)), "5 minutes");
        assert_eq!(span(Duration::from_secs(60)), "1 minute");
        assert_eq!(span(Duration::from_secs(90)), "90 seconds");
        assert_eq!(span(Duration::from_secs(1)), "1 second");
    }

    #[test]
    fn a_stopped_receiver_is_not_a_lost_connection() {
        let lost = Error::Lost("connection lost".to_string());
        let wait = Duration::from_secs(300);
        let stopped = Reached {
            connected: true,
            accepted: true,
            peer_stopped: true,
            present: None,
            held: false,
            data: Arc::default(),
            greeted: Arc::default(),
            name: None,
        };
        assert_eq!(
            waiting_line(&lost, &stopped, wait),
            "The receiver stopped. Waiting up to 5 minutes for it to come back."
        );
        let broken = Reached {
            connected: true,
            accepted: true,
            peer_stopped: false,
            present: None,
            held: false,
            data: Arc::default(),
            greeted: Arc::default(),
            name: None,
        };
        assert_eq!(
            waiting_line(&lost, &broken, wait),
            "connection lost; still waiting"
        );
        let early = Reached {
            connected: true,
            accepted: false,
            peer_stopped: true,
            present: None,
            held: false,
            data: Arc::default(),
            greeted: Arc::default(),
            name: None,
        };
        assert_eq!(
            waiting_line(&lost, &early, wait),
            "connection lost; still waiting"
        );
    }
}
