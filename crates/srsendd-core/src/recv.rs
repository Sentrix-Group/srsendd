//! Receiving side of a transfer.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

use iroh::endpoint::{ConnectError, ConnectingError, Connection, ConnectionError};
use iroh::{Endpoint, EndpointAddr, EndpointId, TransportAddr};
use reliakit_backoff::Backoff;
use reliakit_retry::RetryPolicy;
use srsendd_proto::hash::{self, Hash, Root, chunk_count, chunk_len};
use srsendd_proto::limits::{ALPN, CHUNK, VERSION};
use srsendd_proto::msg::{self, Control, DataHeader, Ext, Have, Item};
use srsendd_proto::state::{Offer, OfferAssembler};
use tokio::sync::{mpsc, oneshot, watch};

use crate::again;
use crate::claim;
use crate::endpoint::changed;
use crate::endpoint::{self, Network, NetworkChanges, Relay, Relays};
use crate::error::{Error, failed, lost};
use crate::event::{Done, Event, Sink, Summary, Warned};
use crate::resume::{Store, file_key};
use crate::send::{progress, resume_wait, wait_stop};
use crate::sink::{Output, Place, at, set_received};
use crate::stall;
use crate::wire::{self, close};

/// Settings of a receiver.
#[derive(Debug, Clone)]
pub struct ReceiveConfig {
    /// The sender's ticket.
    pub ticket: String,
    /// Output directory, created only after accepting.
    pub out: PathBuf,
    /// Directory for resume state, see [`crate::data_dir`].
    pub data: PathBuf,
    /// Relays.
    pub relay: Relay,
    /// Local discovery and port mapping.
    pub network: Network,
    /// Where a front end reports that the network changed, if it cannot be seen
    /// from here (Android).
    pub changes: Option<NetworkChanges>,
    /// What this device calls itself to the sender, see
    /// [`crate::device_name`]. `None` sends no name.
    pub name: Option<String>,
    /// Tests only: runs when a direct connection is ready, before the receiver
    /// does anything with it. A test that waits for the event instead acts
    /// some time later, and the receiver may have greeted by then.
    #[cfg(test)]
    pub(crate) at_ready: Option<Hook>,
}

/// Tests only: something to run at a set moment of a receive.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct Hook(pub(crate) Arc<dyn Fn() + Send + Sync>);

#[cfg(test)]
impl std::fmt::Debug for Hook {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Hook")
    }
}

const CONNECT: Duration = Duration::from_secs(30);
/// A dial not through by then is joined by a second one over the relay alone.
const HEDGE: Duration = Duration::from_secs(5);
/// How long an address where the sender was heard on this network has to answer.
const NEAR: Duration = Duration::from_secs(3);
/// How long until the sender is looked for again while no attempt is counted:
/// this device has no network.
const LOOK: Duration = Duration::from_secs(3);
/// Endpoints kept for addresses the sender announced, and addresses tried in one attempt.
const NEAR_ENDPOINTS: usize = 8;
/// An unanswered dial is repeated for this long before the offer is accepted. A
/// sender whose relay died takes up to about a minute to move to another one.
const REACH: Duration = Duration::from_secs(90);
/// The longest wait for the reason after a stream ended on an open connection.
/// Longer in tests, which must not depend on how fast the machine is.
const REASON: Duration = Duration::from_secs(if cfg!(test) { 10 } else { 3 });
/// Entries per resume frame, well under the frame limit.
const HAVE_PER_FRAME: usize = 1000;
/// Data is made durable and recorded at least this often.
const CHECKPOINT_BYTES: u64 = 64 * 1024 * 1024;
const CHECKPOINT_TIME: Duration = Duration::from_secs(5);
/// Verified files are renamed into place at least this often. Each one waiting
/// keeps its folder open, and macOS allows 256 open files.
const BATCH_FILES: usize = 64;

/// A transfer through the relay alone looks for a direct connection after 2, 4,
/// 8, 16 and 32 s, and then every minute.
const SCOUT_FIRST: Duration = Duration::from_secs(2);
const SCOUT_SLOWEST: Duration = Duration::from_secs(60);
/// One such dial is given up after this long. The sender saw nothing of it.
const SCOUT_DIAL: Duration = Duration::from_secs(10);
/// A connection that came up has this long to find a direct path, well under
/// the time a sender waits for a greeting.
const SCOUT_DIRECT: Duration = Duration::from_secs(8);
/// After this many connections in a row that came up and stayed on the relay,
/// the looking stops until the network changes: an older sender prints a line
/// for each of them.
const SCOUT_STRIKES: u32 = 3;
/// How long the session on the relay may go on reading to end on a whole chunk
/// once a direct connection is there.
const BOUNDARY: Duration = Duration::from_secs(3);
/// How long the end of a receive waits for the endpoint of the relay-only dial to close.
const RELAY_CLOSE: Duration = Duration::from_secs(2);
/// How long the sender has to greet on the direct connection.
const GREET: Duration = Duration::from_secs(5);
/// How long the sender has to close the relay connection it was taken over on.
const LET_GO: Duration = Duration::from_secs(5);

/// Test setting: a smaller checkpoint makes resume observable on small files.
fn checkpoint_bytes() -> u64 {
    std::env::var("SRSENDD_CHECKPOINT_BYTES")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|v| *v > 0)
        .unwrap_or(CHECKPOINT_BYTES)
}

/// Connects to the sender, asks whether to accept, and stores what arrives.
/// Lost connections are dialled again, resuming where the data stopped.
pub async fn receive(
    config: ReceiveConfig,
    events: Sink,
    stop: watch::Receiver<bool>,
) -> Result<Done, Error> {
    let relays = Relays::of(&config.relay, config.network)?;
    receive_on(relays, config, events, stop).await
}

pub(crate) async fn receive_on(
    relays: Relays,
    config: ReceiveConfig,
    events: Sink,
    mut stop: watch::Receiver<bool>,
) -> Result<Done, Error> {
    let addr = crate::ticket::decode(&config.ticket)?;
    // The token of an earlier run of this transfer, or a new one. It is written to
    // disk when the offer is accepted, before the sender is told: nothing is written
    // while the question is open, and a receiver that is killed after accepting comes
    // back as itself and is not locked out.
    let sender = addr.id.as_bytes().to_vec();
    let before = claim::load(&config.data, &config.out, &sender);
    let token = claim::load_or_new(&config.data, &config.out, &sender);
    let ep = endpoint::bind(&relays, false, None).await?;
    let _follow = endpoint::follow(&ep, config.changes.as_ref());
    let finds_again = relays.finds_again();
    let local = relays.local(None);
    // A transfer that was accepted in an earlier run, or in this one and then
    // lost: its sender may be on this network now, at an address the ticket
    // does not name.
    let newest = again::Newest::default();
    let mut ear = (finds_again && before.is_some())
        .then(|| again::listen(&ep, &token, addr.id, &newest))
        .flatten();
    let relayed = relays.relayed();
    // Beside the dialling: a receiver on a LAN without internet must not wait.
    let fallback = tokio::spawn({
        let (ep, events) = (ep.clone(), events.clone());
        async move {
            endpoint::fall_back(&ep, &relays, &events).await;
        }
    });

    let backoff =
        Backoff::exponential(Duration::from_secs(1), 2).with_max_delay(Duration::from_secs(15));
    let policy = RetryPolicy::new(8, backoff).expect("at least one attempt");
    let mut dialer = Dialer::new(ep.clone(), relayed, local, &addr);
    let mut accepted = None;
    let mut failures = 0;
    // Before the person is asked: since when the sender is dialled, and how
    // many connections were lost.
    let (dialling, mut early) = (Instant::now(), 0);
    let asked = AtomicBool::new(false);
    let moved = Arc::new(AtomicU64::new(0));
    let mut scout = Scout::new(ep.clone(), addr.clone(), config.changes.as_ref());
    // The direct connection a session on the relay moves to, and the relay
    // connection it left.
    let mut direct = None::<Connection>;
    let mut parked = Parked::default();
    let shown = AtomicU64::new(0);
    let mut changes = config.changes.as_ref().map(NetworkChanges::subscribe);
    // Since when no attempt is counted.
    let mut quiet = None::<Instant>;
    let result = loop {
        let before = moved.load(Relaxed);
        let mut cancel = stop.clone();
        // A session that continues one that moved: to the front end it is the same one.
        let continued = direct.is_some();
        let mut connected = false;
        // After accepting, the loop below does the repeating.
        let patience = if accepted.is_some() {
            Duration::ZERO
        } else {
            REACH.saturating_sub(dialling.elapsed())
        };
        let outcome = async {
            let conn = match direct.take() {
                Some(conn) => conn,
                None => {
                    tokio::select! {
                        c = dialer.reach(&addr, &mut ear, patience, &policy, &events) => c?,
                        () = wait_stop(&mut cancel) => return Err(Error::Stopped),
                    }
                }
            };
            connected = true;
            // Connected: nothing more to listen for.
            if let Some(ear) = ear.take()
                && ear.dropped() > 0
            {
                let line = format!(
                    "answers under the sender's name that it did not make: {}",
                    ear.dropped()
                );
                let _ = events.send(Event::Debug(line));
            }
            if !continued {
                let _ = events.send(Event::Connected);
            }
            // A connection that is moved to shows its path once the sender has
            // greeted on it: until then the transfer is where it was.
            let mut watcher = (!continued).then(|| endpoint::watch_path(&conn, events.clone()));
            // Only a connection through the relay alone can never become direct by itself.
            let on_relay = !continued && dialer.via_relay;
            let mut moving = Moving {
                scout: on_relay.then_some(&mut scout),
                continued,
                shown: &shown,
                asked: &asked,
                parked: &mut parked,
                watcher: &mut watcher,
            };
            // The session stops in good order when it is told to, and also
            // when this device moved to another network and nothing arrives.
            let (cut_tx, mut cut) = watch::channel(false);
            let guard = tokio::spawn({
                let (conn, mut stop) = (conn.clone(), cancel.clone());
                let moved = moved.clone();
                let changes = changes.clone();
                async move {
                    // Only once data arrived in this session: before the
                    // offer is accepted a lost connection ends the receive.
                    let data = move || moved.load(Relaxed) > before;
                    tokio::select! {
                        () = wait_stop(&mut stop) => {}
                        () = endpoint::moved_away(&conn, data, changes) => {}
                    }
                    let _ = cut_tx.send(true);
                    cut_tx.closed().await;
                }
            });
            let result = session(
                &conn,
                &config,
                &events,
                &mut accepted,
                &moved,
                &mut cut,
                token,
                &sender,
                &mut moving,
            )
            .await;
            // A sender that ends drops its streams first: their end can be seen
            // before the close that says why. Not for a move, which has no end.
            if matches!(result, Err(Error::Lost(_)))
                && scout.found.is_none()
                && conn.close_reason().is_none()
            {
                tokio::select! {
                    _ = tokio::time::timeout(REASON, conn.closed()) => {}
                    () = wait_stop(&mut cut) => {}
                }
            }
            let result = result.map_err(|e| wire::explain(&conn, e));
            guard.abort();
            let result = match result {
                Err(Error::Stopped) if !*cancel.borrow() => Err(Error::Lost(
                    "the network of this device changed".to_string(),
                )),
                other => other,
            };
            if let Some(watcher) = watcher {
                watcher.abort();
            }
            match (scout.found.take(), &result) {
                // The move: this connection is not closed here. The sender ends
                // its side when the same receiver greets it on the other one.
                (Some(found), Err(Error::Lost(_))) => {
                    parked.conn = Some(conn);
                    direct = Some(found);
                    return result;
                }
                // Found at the very end: not needed any more. It never greeted.
                (Some(found), _) => found.close(close::DONE.into(), b""),
                (None, _) => {}
            }
            // Stopping is not cancelling: the sender keeps waiting.
            let code = match &result {
                Err(Error::Verify(_) | Error::Failed(_)) => close::FAILED,
                // Verified and stored: the sender may count this as success even if
                // the `Complete` message itself was lost.
                Ok(_) => close::STORED,
                _ => close::DONE,
            };
            conn.close(code.into(), b"");
            result
        }
        .await;
        let offline = matches!(outcome, Err(Error::Lost(_)))
            && accepted.is_some()
            && !crate::nearby::has_network().await;
        match outcome {
            // Not lost: moved. No count, no wait, and nothing is shown.
            Err(Error::Lost(_)) if direct.is_some() => {
                dialer.via_relay = false;
            }
            // No network: no attempt is counted, for as long as the sender waits.
            Err(Error::Lost(why)) if accepted.is_some() && offline => {
                if moved.load(Relaxed) > before {
                    (failures, quiet) = (0, None);
                }
                let first = quiet.is_none();
                if quiet.get_or_insert_with(Instant::now).elapsed() >= resume_wait() {
                    break Err(Error::Lost(why));
                }
                if first {
                    let _ = events.send(Event::Debug(why));
                    let _ = events.send(Event::Reconnecting {
                        attempt: failures.max(1),
                    });
                }
                if ear.is_none() && finds_again {
                    ear = again::listen(&ep, &token, addr.id, &newest);
                }
                tokio::select! {
                    () = tokio::time::sleep(LOOK) => {}
                    () = wait_stop(&mut stop) => break Err(Error::Stopped),
                    () = news(&mut ear) => {}
                    () = changed(&mut changes) => {}
                }
            }
            // Only an accepted transfer is worth dialling again on its own.
            Err(Error::Lost(why)) if accepted.is_some() => {
                // The direct connection gave nothing: the relay is the way that
                // works. And the move is not tried again on this network: it
                // could fail the same way every time, and each failure stops
                // the transfer and shows a lost connection.
                if continued && moved.load(Relaxed) == before {
                    dialer.via_relay = true;
                    scout.strikes = SCOUT_STRIKES;
                }
                if moved.load(Relaxed) > before {
                    failures = 0;
                }
                quiet = None;
                failures += 1;
                if failures >= policy.max_attempts() {
                    break Err(Error::Lost(why));
                }
                let _ = events.send(Event::Debug(why));
                let _ = events.send(Event::Reconnecting { attempt: failures });
                if ear.is_none() && finds_again {
                    ear = again::listen(&ep, &token, addr.id, &newest);
                }
                tokio::select! {
                    () = tokio::time::sleep(policy.delay_before_retry(failures)) => {}
                    () = wait_stop(&mut stop) => break Err(Error::Stopped),
                    () = news(&mut ear) => {}
                    // The network changed: the wait is over.
                    () = changed(&mut changes) => {}
                }
            }
            // Connected and lost before the person was asked, as when the
            // sender's network changed: like a dial that got no answer, and
            // for as long. After the question nobody is asked a second time.
            Err(Error::Lost(why))
                if connected && !asked.load(Relaxed) && dialling.elapsed() < REACH =>
            {
                early += 1;
                let _ = events.send(Event::Debug(why));
                let _ = events.send(Event::Waiting { attempt: early });
                tokio::select! {
                    () = tokio::time::sleep(policy.delay_before_retry(early)) => {}
                    () = wait_stop(&mut stop) => break Err(Error::Stopped),
                }
            }
            other => break other,
        }
    };
    // Over for good: the next transfer from this sender starts afresh. Stopped
    // or lost is not over: this receiver is the one the sender waits for.
    // A refusal before anything was accepted (a bad offer) binds nothing at the
    // sender either, so it is over as well.
    if matches!(
        result,
        Ok(_) | Err(Error::Declined | Error::Busy | Error::Released | Error::Verify(_))
    ) || (accepted.is_none() && matches!(result, Err(Error::Failed(_))))
    {
        claim::forget(&config.data, &config.out, &sender);
    }
    if let Some(old) = parked.conn.take() {
        old.close(close::DONE.into(), b"");
    }
    fallback.abort();
    if result.is_ok() {
        // All of it arrived and the sender was told: both endpoints get one
        // short time to close, together.
        let both = async { tokio::join!(dialer.close(), ep.close()) };
        let _ = tokio::time::timeout(endpoint::END_CLOSE, both).await;
    } else {
        // A slow relay still holds what was on its way when the transfer left
        // it: the result does not wait for that to drain. The main endpoint
        // may still carry a stop or a refusal, and gets the time it needs.
        let _ = tokio::time::timeout(RELAY_CLOSE, dialer.close()).await;
        ep.close().await;
    }
    result
}

/// Returns when the sender says where it is now. Never without an ear.
async fn news(ear: &mut Option<again::Ear>) {
    match ear {
        Some(ear) => ear.news().await,
        None => std::future::pending().await,
    }
}

/// When the scout dials next, after `tries` dials and `strikes` connections in
/// a row that came up and stayed on the relay. `None`: not until the network changes.
///
/// The first such connection keeps the short schedule: a direct path that
/// opens just as it comes up is found a few seconds later, not a minute. From
/// the second one the next dial is a minute away, because a sender of 0.1.0
/// shows a warning for each.
fn scout_wait(tries: u32, strikes: u32) -> Option<Duration> {
    if strikes >= SCOUT_STRIKES {
        return None;
    }
    if strikes > 1 {
        return Some(SCOUT_SLOWEST);
    }
    Backoff::exponential(SCOUT_FIRST, 2)
        .with_max_delay(SCOUT_SLOWEST)
        .delay(tries)
}

/// Looks for a direct connection to the sender while a transfer runs through
/// the relay alone. It dials from the normal endpoint and greets nobody: a dial
/// that gets no answer is not seen by the sender at all.
struct Scout {
    ep: Endpoint,
    addr: EndpointAddr,
    changes: Option<watch::Receiver<u64>>,
    tries: u32,
    strikes: u32,
    /// A connection with a direct path, ready to be greeted on.
    found: Option<Connection>,
}

impl Scout {
    fn new(ep: Endpoint, addr: EndpointAddr, changes: Option<&NetworkChanges>) -> Self {
        Self {
            ep,
            addr,
            changes: changes.map(NetworkChanges::subscribe),
            tries: 0,
            strikes: 0,
            found: None,
        }
    }

    /// Returns when `found` is set, which may be never.
    async fn run(&mut self) {
        loop {
            let wait = scout_wait(self.tries, self.strikes);
            let changes = &mut self.changes;
            let changed = tokio::select! {
                () = async {
                    match wait {
                        Some(wait) => tokio::time::sleep(wait).await,
                        None => std::future::pending().await,
                    }
                } => false,
                () = async {
                    let heard = match changes {
                        Some(changes) => changes.changed().await.is_ok(),
                        None => false,
                    };
                    if !heard {
                        std::future::pending::<()>().await;
                    }
                } => true,
            };
            if changed {
                (self.tries, self.strikes) = (0, 0);
            }
            self.tries = self.tries.saturating_add(1);
            let dial = self.ep.connect(self.addr.clone(), ALPN);
            let Ok(Ok(conn)) = tokio::time::timeout(SCOUT_DIAL, dial).await else {
                continue;
            };
            if check_identity(self.addr.id, conn.remote_id()).is_err() {
                conn.close(close::DONE.into(), b"");
                self.strikes = SCOUT_STRIKES;
                continue;
            }
            if tokio::time::timeout(SCOUT_DIRECT, endpoint::direct(&conn))
                .await
                .is_ok()
            {
                self.found = Some(conn);
                return;
            }
            conn.close(close::DONE.into(), b"");
            self.strikes += 1;
        }
    }
}

/// What a session knows about moving from the relay to a direct connection.
struct Moving<'a> {
    /// Set for a session on the connection through the relay alone.
    scout: Option<&'a mut Scout>,
    /// This session continues one that moved: the front end hears no second
    /// `Accepted`, and its progress does not go back.
    continued: bool,
    /// The most progress the front end was shown.
    shown: &'a AtomicU64,
    /// Set once the person was asked about the offer.
    asked: &'a AtomicBool,
    /// What is left of the session that moved.
    parked: &'a mut Parked,
    /// Reports the path of this session's connection, once it is the one in use.
    watcher: &'a mut Option<tokio::task::JoinHandle<()>>,
}

/// The relay connection of a session that moved, and its streams. Nothing of
/// it is closed or dropped from here before a new session has greeted: to the
/// sender a closed connection is a receiver that was stopped, and an ended
/// stream a connection that was lost. The sender ends its side itself when the
/// same receiver greets it again.
#[derive(Default)]
struct Parked {
    conn: Option<Connection>,
    control: Option<(iroh::endpoint::SendStream, iroh::endpoint::RecvStream)>,
    data: Option<iroh::endpoint::RecvStream>,
}

/// Lets go of the parked connection once the sender has.
fn let_go(old: Parked) {
    tokio::spawn(async move {
        if let Some(conn) = &old.conn {
            let _ = tokio::time::timeout(LET_GO, conn.closed()).await;
            conn.close(close::DONE.into(), b"");
        }
        drop(old);
    });
}

/// How the receiver reaches the sender.
///
/// A sender that receives UDP but cannot send it never completes a direct
/// handshake: it takes the first packet's path for the connection, answers over
/// it and drops the copy that came through the relay. So a dial that is not
/// through after [`HEDGE`] is joined by one from an endpoint without direct
/// paths, to the relay URL alone, and the first to connect wins.
struct Dialer {
    direct: Endpoint,
    /// What to build the relay-only endpoint from, if a relay can be used.
    relayed: Option<Relays>,
    relay_endpoint: Option<Endpoint>,
    /// What to build an endpoint for an address the sender announced: no relay.
    local: Relays,
    /// One endpoint for each such address, at most [`NEAR_ENDPOINTS`], kept
    /// from one attempt to the next and closed with the dialer. One for
    /// each, because an endpoint that met somebody else at one address does
    /// not reach the sender at the next.
    near: Vec<(SocketAddr, Endpoint)>,
    /// Whether the last connection went through the relay-only endpoint.
    via_relay: bool,
    told: bool,
}

impl Dialer {
    fn new(direct: Endpoint, relayed: Option<Relays>, local: Relays, addr: &EndpointAddr) -> Self {
        Self {
            direct,
            relayed: relayed.filter(|_| addr.relay_urls().next().is_some()),
            relay_endpoint: None,
            local,
            near: Vec::new(),
            via_relay: false,
            told: false,
        }
    }

    /// Dials until the sender answers or `patience` is over. Only silence is
    /// worth repeating: a failed handshake or a wrong identity stays wrong.
    async fn reach(
        &mut self,
        addr: &EndpointAddr,
        ear: &mut Option<again::Ear>,
        patience: Duration,
        policy: &RetryPolicy,
        events: &Sink,
    ) -> Result<Connection, Error> {
        let start = Instant::now();
        let mut attempt = 0;
        loop {
            match self.dial(addr, ear, events).await {
                Ok(conn) => return Ok(conn),
                Err((_, Silent(true))) if start.elapsed() < patience => {
                    attempt += 1;
                    let _ = events.send(Event::Waiting { attempt });
                    tokio::select! {
                        () = tokio::time::sleep(policy.delay_before_retry(attempt)) => {}
                        // The sender says where it is: the wait is over.
                        () = news(ear) => {}
                    }
                }
                Err((e, _)) => return Err(e),
            }
        }
    }

    /// One attempt: the ticket's ways, and beside them the addresses the
    /// sender announced on this network, also the ones it announces while
    /// this attempt runs. What is heard never ends the dial of the ticket's
    /// ways and never counts against them. Held, only addresses on a network
    /// of this device are dialled: no relay, and of the ticket only those.
    async fn dial(
        &mut self,
        addr: &EndpointAddr,
        ear: &mut Option<again::Ear>,
        events: &Sink,
    ) -> Result<Connection, (Error, Silent)> {
        let Self {
            direct,
            relayed,
            relay_endpoint,
            local,
            near,
            via_relay,
            told,
        } = self;
        let relay_first = *via_relay;
        let ticket = async {
            dial_ticket(
                direct,
                relayed.as_ref(),
                relay_endpoint,
                told,
                relay_first,
                addr,
                events,
            )
            .await
        };
        tokio::pin!(ticket);
        let mut ticket_failed = None;
        let mut tried = Vec::new();
        loop {
            let fresh = targets(ear, &tried);
            if fresh.is_empty()
                && let Some(failure) = ticket_failed.take()
            {
                return Err(failure);
            }
            tokio::select! {
                r = &mut ticket, if ticket_failed.is_none() => match r {
                    Ok((conn, relay)) => {
                        *via_relay = relay;
                        return Ok(conn);
                    }
                    Err(e) => ticket_failed = Some(e),
                },
                conn = dial_near(local, near, addr.id, &fresh), if !fresh.is_empty() => {
                    if let Some(conn) = conn {
                        *via_relay = false;
                        return Ok(conn);
                    }
                    tried.extend(fresh.iter().copied());
                }
                // The sender says where it is now: also where it was tried before.
                () = news(ear), if fresh.is_empty() => tried.clear(),
            }
        }
    }

    /// Closes the endpoints this made itself.
    async fn close(&self) {
        if let Some(ep) = &self.relay_endpoint {
            ep.close().await;
        }
        for (_, ep) in &self.near {
            ep.close().await;
        }
    }
}

/// Where the sender said it is on a network of this device, and was not
/// tried in this attempt.
fn targets(ear: &mut Option<again::Ear>, tried: &[SocketAddr]) -> Vec<SocketAddr> {
    let all = ear.as_mut().map(again::Ear::heard).unwrap_or_default();
    let mut fresh = Vec::new();
    for at in all {
        if !tried.contains(&at) && !fresh.contains(&at) && fresh.len() < NEAR_ENDPOINTS {
            fresh.push(at);
        }
    }
    fresh
}

/// Dials the sender at each of `at`, one after the other.
async fn dial_near(
    local: &Relays,
    near: &mut Vec<(SocketAddr, Endpoint)>,
    id: EndpointId,
    at: &[SocketAddr],
) -> Option<Connection> {
    for at in at {
        let ep = match near.iter().find(|(known, _)| known == at) {
            Some((_, ep)) => ep.clone(),
            None => {
                let Ok(ep) = endpoint::bind(local, false, None).await else {
                    continue;
                };
                if near.len() >= NEAR_ENDPOINTS {
                    let (_, old) = near.remove(0);
                    let _ = tokio::time::timeout(Duration::from_secs(1), old.close()).await;
                }
                near.push((*at, ep.clone()));
                ep
            }
        };
        let to = EndpointAddr::from_parts(id, [TransportAddr::Ip(*at)]);
        if let Ok(Ok(conn)) = tokio::time::timeout(NEAR, connect(&ep, to)).await {
            return Some(conn);
        }
    }
    None
}

/// One attempt with what the ticket says: both ways, the second with a
/// delay. The way that worked before goes first. Says which way it was.
async fn dial_ticket(
    direct: &Endpoint,
    relays: Option<&Relays>,
    slot: &mut Option<Endpoint>,
    told: &mut bool,
    relay_first: bool,
    addr: &EndpointAddr,
    events: &Sink,
) -> Result<(Connection, bool), (Error, Silent)> {
    let Some(relays) = relays else {
        return connect(direct, addr.clone())
            .await
            .map(|conn| (conn, false));
    };
    let (direct_wait, relay_wait) = if relay_first {
        (HEDGE, Duration::ZERO)
    } else {
        (Duration::ZERO, HEDGE)
    };
    let straight = async {
        tokio::time::sleep(direct_wait).await;
        connect(direct, addr.clone()).await
    };
    let relay = async {
        tokio::time::sleep(relay_wait).await;
        if !std::mem::replace(told, true) {
            let _ = events.send(Event::ViaRelay);
        }
        let ep = match slot {
            Some(ep) => ep,
            None => {
                // A new identity, so that nothing is shared with the
                // direct attempt.
                let ep = endpoint::bind(relays, false, None)
                    .await
                    .map_err(|e| (e, Silent(false)))?;
                slot.insert(ep)
            }
        };
        let mut relay_addr = EndpointAddr::new(addr.id);
        for url in addr.relay_urls() {
            relay_addr = relay_addr.with_relay_url(url.clone());
        }
        connect(ep, relay_addr).await
    };
    first(straight, relay).await
}

/// The first of two dials to connect, and whether it was the second one. Fails
/// only when both have, with the error that says more than silence if there is
/// one.
async fn first<T>(
    one: impl Future<Output = Result<T, (Error, Silent)>>,
    two: impl Future<Output = Result<T, (Error, Silent)>>,
) -> Result<(T, bool), (Error, Silent)> {
    tokio::pin!(one, two);
    let (failure, other_is_two) = tokio::select! {
        r = &mut one => match r {
            Ok(value) => return Ok((value, false)),
            Err(e) => (e, true),
        },
        r = &mut two => match r {
            Ok(value) => return Ok((value, true)),
            Err(e) => (e, false),
        },
    };
    let other = if other_is_two { two.await } else { one.await };
    match other {
        Ok(value) => Ok((value, other_is_two)),
        Err(e) if failure.1.0 => Err(e),
        Err(_) => Err(failure),
    }
}

/// Whether a dial failed because nothing came back.
#[derive(Debug)]
struct Silent(bool);

async fn connect(ep: &Endpoint, addr: EndpointAddr) -> Result<Connection, (Error, Silent)> {
    let expected = addr.id;
    // A full handshake every time: 0-RTT data could be replayed.
    let conn = tokio::time::timeout(CONNECT, ep.connect(addr, ALPN))
        .await
        .map_err(|_| {
            let e = Error::Lost("the sender did not answer".to_string());
            (e, Silent(true))
        })?
        .map_err(|e| {
            let silent = matches!(
                e,
                ConnectError::Connecting {
                    source: ConnectingError::ConnectionError {
                        source: ConnectionError::TimedOut,
                        ..
                    },
                    ..
                } | ConnectError::Connection {
                    source: ConnectionError::TimedOut,
                    ..
                }
            );
            (wire::dial_error(&e), Silent(silent))
        })?;
    check_identity(expected, conn.remote_id()).map_err(|e| (e, Silent(false)))?;
    Ok(conn)
}

/// The peer must be the one named in the ticket.
fn check_identity(expected: EndpointId, actual: EndpointId) -> Result<(), Error> {
    if expected == actual {
        Ok(())
    } else {
        Err(Error::Failed(
            "the peer is not the one in the ticket".to_string(),
        ))
    }
}

#[allow(clippy::too_many_arguments)]
async fn session(
    conn: &Connection,
    config: &ReceiveConfig,
    events: &Sink,
    accepted: &mut Option<Hash>,
    moved: &AtomicU64,
    stop: &mut watch::Receiver<bool>,
    token: claim::Token,
    sender: &[u8],
    moving: &mut Moving<'_>,
) -> Result<Done, Error> {
    // Nothing is written to disk before this returns, so it can be dropped.
    let (mut tx, mut rx, offer, reports) = tokio::select! {
        biased;
        () = wait_stop(stop) => return Err(Error::Stopped),
        r = async {
            let name = config.name.as_deref();
            let agree = agree(conn, events, accepted, moving.asked, token, name);
            if moving.continued {
                // Already accepted, so nobody is asked: only the sender can be slow.
                tokio::time::timeout(GREET, agree).await.unwrap_or_else(|_| {
                    Err(Error::Lost("the direct connection did not answer".to_string()))
                })
            } else {
                agree.await
            }
        } => r?,
    };
    // The sender has greeted and made its offer here, so it has ended its side
    // of the connection this one replaces.
    if moving.parked.conn.is_some() {
        let_go(std::mem::take(moving.parked));
    }
    if moving.watcher.is_none() {
        *moving.watcher = Some(endpoint::watch_path(conn, events.clone()));
    }
    // Accepted: the token is kept before the sender hears it.
    claim::save(&config.data, &config.out, sender, &token)?;
    let result = receive_accepted(
        conn, &mut tx, &mut rx, offer, reports, config, events, moved, stop, moving,
    )
    .await;
    // Moving: the streams stay open with the connection.
    if moving.parked.data.is_some() {
        moving.parked.control = Some((tx, rx));
    }
    result
}

/// Greets the sender, reads the offer and gets the user's answer.
async fn agree(
    conn: &Connection,
    events: &Sink,
    accepted: &mut Option<Hash>,
    asked: &AtomicBool,
    token: claim::Token,
    name: Option<&str>,
) -> Result<
    (
        iroh::endpoint::SendStream,
        iroh::endpoint::RecvStream,
        Offer,
        bool,
    ),
    Error,
> {
    let (mut tx, mut rx) = conn.open_bi().await.map_err(lost)?;
    let mut ext = Ext::from([
        (msg::hello::PROGRESS, vec![1]),
        (msg::hello::CLAIM, token.to_vec()),
        (msg::hello::ALIVE, vec![1]),
    ]);
    // A sender that does not know the key ignores it.
    if let Some(name) = name.and_then(srsendd_proto::name::device) {
        ext.insert(msg::hello::NAME, name.into_bytes());
    }
    wire::write(
        &mut tx,
        &Control::Hello {
            version: VERSION,
            ext,
        },
    )
    .await?;
    // Accepted before, so nobody is asked this time: a sender that says
    // nothing is one that is gone, and the transfer dials again.
    let patience = accepted.is_some().then_some(stall::GIVE_UP);
    let reports = match wire::read_within(&mut rx, patience).await?.0 {
        Control::Hello { version, ext } if version == VERSION => {
            if let Some(name) = ext
                .get(&msg::hello::NAME)
                .and_then(|n| srsendd_proto::name::device_from(n))
            {
                let _ = events.send(Event::Peer { name });
            }
            ext.contains_key(&msg::hello::PROGRESS)
        }
        Control::Hello { version, .. } => return Err(wire::other_version(version, "sender")),
        _ => return Err(Error::Failed("the sender did not greet us".to_string())),
    };
    let offer = read_offer(&mut rx, patience).await?;
    let id = offer.id();
    match accepted {
        Some(agreed) if *agreed != id => {
            return Err(Error::Failed(
                "the sender changed the offer; run recv again".to_string(),
            ));
        }
        Some(_) => {}
        None => {
            asked.store(true, Relaxed);
            let (reply, answer) = oneshot::channel();
            let _ = events.send(Event::Offer {
                summary: Summary::of(offer.items.iter()),
                reply,
            });
            let yes = tokio::select! {
                a = answer => a.unwrap_or(false),
                e = conn.closed() => return Err(lost(e)),
            };
            if !yes {
                wire::write(
                    &mut tx,
                    &Control::Cancel {
                        reason: msg::reason::DECLINED,
                        ext: Ext::new(),
                    },
                )
                .await?;
                let _ = tx.finish();
                let _ = tokio::time::timeout(Duration::from_secs(3), conn.closed()).await;
                return Err(Error::Declined);
            }
            *accepted = Some(id);
        }
    }
    Ok((tx, rx, offer, reports))
}

/// What the sender says on the control stream after the offer was accepted: a
/// refusal, when another device was first (busy) or this one was released, or
/// a sign of life while it reads what a resume skips, whose time goes into
/// `alive` as milliseconds since `born`, plus one. It never returns for a
/// stream that simply ends: the connection says what happened to that.
async fn from_sender(
    rx: &mut iroh::endpoint::RecvStream,
    born: Instant,
    alive: &AtomicU64,
) -> Error {
    loop {
        return match wire::read(rx).await {
            Ok((Control::Cancel { reason, .. }, _)) if reason == msg::reason::BUSY => Error::Busy,
            Ok((Control::Cancel { reason, .. }, _)) if reason == msg::reason::RELEASED => {
                Error::Released
            }
            Ok((Control::Progress { .. }, _)) => {
                let at = u64::try_from(born.elapsed().as_millis()).unwrap_or(u64::MAX - 1);
                alive.store(at + 1, Relaxed);
                continue;
            }
            Ok(_) => Error::Failed("the sender sent something unexpected".to_string()),
            Err(Error::Lost(_)) => std::future::pending().await,
            Err(e) => e,
        };
    }
}

/// The accepted part, which may write to disk.
#[allow(clippy::too_many_arguments)]
async fn receive_accepted(
    conn: &Connection,
    tx: &mut iroh::endpoint::SendStream,
    rx: &mut iroh::endpoint::RecvStream,
    offer: Offer,
    reports: bool,
    config: &ReceiveConfig,
    events: &Sink,
    moved: &AtomicU64,
    stop: &mut watch::Receiver<bool>,
    moving: &mut Moving<'_>,
) -> Result<Done, Error> {
    // Accepted: from here on the disk may be written.
    let done = if let Some(Item::Text { body, .. }) = offer.items.first() {
        wire::write(tx, &Control::Accept { ext: Ext::new() }).await?;
        let _ = events.send(Event::Accepted { resumed: 0 });
        let _ = events.send(Event::Text(body.clone()));
        moved.fetch_add(offer.total_bytes, Relaxed);
        Done {
            files: 0,
            bytes: offer.total_bytes,
            moved: offer.total_bytes,
        }
    } else {
        match receive_files(
            conn,
            tx,
            rx,
            reports,
            config,
            events,
            Arc::new(offer),
            moved,
            stop,
            moving,
        )
        .await
        {
            Ok(done) => done,
            Err(e @ (Error::Verify(_) | Error::Failed(_))) => {
                let cancel = Control::Cancel {
                    reason: msg::reason::FAILED,
                    ext: Ext::new(),
                };
                let _ = wire::write(tx, &cancel).await;
                let _ = tx.finish();
                let _ = tokio::time::timeout(Duration::from_secs(3), conn.closed()).await;
                return Err(e);
            }
            Err(e) => return Err(e),
        }
    };
    // The data is safe; telling the sender is best effort.
    let complete = Control::Complete { ext: Ext::new() };
    if wire::write(tx, &complete).await.is_ok() && tx.finish().is_ok() {
        let _ = tokio::time::timeout(Duration::from_secs(5), conn.closed()).await;
    }
    Ok(done)
}

async fn read_offer(
    rx: &mut iroh::endpoint::RecvStream,
    patience: Option<Duration>,
) -> Result<Offer, Error> {
    let refused = |e| failed("bad peer", e);
    let (count, total_bytes) = match wire::read_within(rx, patience).await?.0 {
        Control::Offer {
            count, total_bytes, ..
        } => (count, total_bytes),
        // Turned away before any of the offer was sent.
        Control::Cancel { reason, .. } if reason == msg::reason::BUSY => return Err(Error::Busy),
        Control::Cancel { reason, .. } if reason == msg::reason::RELEASED => {
            return Err(Error::Released);
        }
        _ => return Err(Error::Failed("the sender made no offer".to_string())),
    };
    let mut offer = OfferAssembler::new(count, total_bytes).map_err(refused)?;
    loop {
        let (message, len) = wire::read_within(rx, patience).await?;
        let Control::Items { items, .. } = message else {
            return Err(Error::Failed("the offer was cut short".to_string()));
        };
        if offer.push(items, len).map_err(refused)? {
            return offer.finish().map_err(refused);
        }
    }
}

/// What the receiver already holds, and the keys the records are filed under.
struct Plan {
    keys: Vec<Hash>,
    have: Vec<Option<Have>>,
    resumed: u64,
}

fn plan(offer: &Offer, out: &Output, store: &Store, sender: &[u8]) -> Result<Plan, Error> {
    let io = |e| failed("cannot use the output folder", e);
    let mut plan = Plan {
        keys: vec![[0; 32]; offer.items.len()],
        have: vec![None; offer.items.len()],
        resumed: 0,
    };
    let mut seen = None;
    for (i, item) in offer.items.iter().enumerate() {
        let Item::File {
            path, size, mtime, ..
        } = item
        else {
            if let Item::Folder { path, .. } = item {
                out.folder(path).map_err(io)?;
            }
            continue;
        };
        // Every folder is looked at here, before the sender is told yes: a
        // name that a file of the person has fails now, not in the middle.
        if let Some((folder, _)) = path.rsplit_once('/')
            && seen != Some(folder)
        {
            out.can_hold(folder).map_err(io)?;
            seen = Some(folder);
        }
        let key = file_key(out.path(), path, *size, *mtime);
        plan.keys[i] = key;
        let done = store.done(&key)?;
        let chunks = store.chunks(&key)?;
        if done.is_none() && chunks.is_empty() {
            continue;
        }
        let place = out.place(path).map_err(io)?;
        let part = place.part();
        if let Some(done) = done {
            let name = done.rsplit('/').next().unwrap_or_default();
            let part_exists = place.file_len(&part).is_some();
            // Complete by its name, size and time: the content is not read
            // again. Without a time that is too little, but for the sender
            // that sent this very file.
            let same = *mtime != 0 || store.done_from(&key, sender)?;
            if same && !part_exists && place.file_len(name) == Some(*size) {
                plan.have[i] = Some(Have {
                    item: i as u32,
                    next_chunk: Have::ALL,
                    last_hash: [0; 32],
                });
                plan.resumed += size;
                continue;
            }
            // Stopped between reserving the name and renaming onto it.
            if part_exists && place.file_len(name) == Some(0) {
                let _ = place.dir.remove_file(name);
            }
        }
        let good = verified_prefix(&place, &part, *size, &chunks);
        if good > 0 {
            plan.have[i] = Some(Have {
                item: i as u32,
                next_chunk: good as u64,
                last_hash: chunks[good - 1],
            });
            plan.resumed += (*size).min(good as u64 * CHUNK as u64);
        }
    }
    Ok(plan)
}

/// Leading chunks that are recorded and still hash to the record on disk.
fn verified_prefix(place: &Place, part: &str, size: u64, hashes: &[Hash]) -> usize {
    let Ok(file) = place.open(part, false) else {
        return 0;
    };
    let mut buf = vec![0; CHUNK];
    hashes
        .iter()
        .enumerate()
        .take_while(|(i, hash)| {
            let index = *i as u64;
            let buf = &mut buf[..chunk_len(size, index)];
            !buf.is_empty()
                && at::read_exact(&file, buf, index * CHUNK as u64).is_ok()
                && hash::chunk(buf) == **hash
        })
        .count()
}

enum Work {
    Begin { item: usize, start: u64 },
    Chunk { data: Vec<u8>, hash: Hash },
    End { root: Hash },
}

#[allow(clippy::too_many_arguments)]
async fn receive_files(
    conn: &Connection,
    tx: &mut iroh::endpoint::SendStream,
    rx: &mut iroh::endpoint::RecvStream,
    reports: bool,
    config: &ReceiveConfig,
    events: &Sink,
    offer: Arc<Offer>,
    moved: &AtomicU64,
    stop: &mut watch::Receiver<bool>,
    moving: &mut Moving<'_>,
) -> Result<Done, Error> {
    let (out, data, list) = (config.out.clone(), config.data.clone(), offer.clone());
    let sender = conn.remote_id().as_bytes().to_vec();
    let from = sender.clone();
    let (out, store, plan) = tokio::task::spawn_blocking(move || {
        let out = Output::create(&out).map_err(|e| failed("cannot use the output folder", e))?;
        let store = Store::open(&data, out.path())?;
        let plan = plan(&list, &out, &store, &from)?;
        Ok::<_, Error>((out, store, plan))
    })
    .await
    .map_err(|e| failed("preparing stopped", e))??;

    let list: Vec<Have> = plan.have.iter().flatten().copied().collect();
    for part in list.chunks(HAVE_PER_FRAME) {
        let resume = Control::Resume {
            have: part.to_vec(),
            ext: Ext::new(),
        };
        wire::write(tx, &resume).await?;
    }
    wire::write(tx, &Control::Accept { ext: Ext::new() }).await?;
    if !moving.continued {
        let _ = events.send(Event::Accepted {
            resumed: plan.resumed,
        });
    }

    // The sender may still answer on the control stream: a second device that
    // accepts after the first is told it is busy there. The stream stays open
    // for that, so that the sender's answer is not written into a stopped stream.
    let (born, alive) = (Instant::now(), AtomicU64::new(0));
    let from_sender = from_sender(rx, born, &alive);
    tokio::pin!(from_sender);
    let mut stream = tokio::select! {
        biased;
        e = &mut from_sender => return Err(e),
        s = conn.accept_uni() => s.map_err(lost)?,
        e = conn.closed() => return Err(lost(e)),
        () = wait_stop(stop) => return Err(Error::Stopped),
        // The sender opens it at once: one that does not is dialled again.
        () = tokio::time::sleep(stall::GIVE_UP) => {
            return Err(Error::Lost("the sender sent no data".to_string()));
        }
    };
    let done = Arc::new(AtomicU64::new(plan.resumed));
    // What the front end is shown. After a move the part of a chunk that is
    // read again was shown already: the number waits, it does not go back.
    let floor = if moving.continued {
        moving.shown.load(Relaxed)
    } else {
        0
    };
    let shown = Arc::new(AtomicU64::new(plan.resumed.max(floor)));
    let ticker = progress(
        shown.clone(),
        offer.total_bytes,
        offer.total_bytes,
        events.clone(),
    );
    let (work, queue) = mpsc::channel::<Work>(8);
    let writer = Writer {
        offer: offer.clone(),
        out,
        store,
        keys: plan.keys,
        sender,
        events: events.clone(),
        checkpoint: checkpoint_bytes(),
    };
    let writer = tokio::task::spawn_blocking(move || writer.run(queue));

    let mut finished: HashMap<usize, ()> = plan
        .have
        .iter()
        .flatten()
        .filter(|h| h.next_chunk == Have::ALL)
        .map(|h| (h.item as usize, ()))
        .collect();
    let mut session_bytes = 0;
    // Set when a direct connection is ready: the reading stops at the next
    // chunk boundary. The value says whether it stopped for that.
    let stop_at_chunk = std::sync::atomic::AtomicBool::new(false);
    let network = async {
        loop {
            if stop_at_chunk.load(Relaxed) {
                return Ok(true);
            }
            let mut header = [0; DataHeader::LEN];
            stall::read_exact(&mut stream, &mut header, stall::GIVE_UP, |_| {}).await?;
            let header = DataHeader::decode(header);
            if header.item == DataHeader::END {
                return Ok::<_, Error>(false);
            }
            let index = header.item as usize;
            let Some(Item::File { size, .. }) = offer.items.get(index) else {
                return Err(Error::Failed("data for something not offered".to_string()));
            };
            let resume_at = plan.have[index].map_or(0, |h| h.next_chunk);
            if finished.insert(index, ()).is_some()
                || (header.start_chunk != 0 && header.start_chunk != resume_at)
            {
                return Err(Error::Failed("data out of order".to_string()));
            }
            let start = header.start_chunk;
            let begin = Work::Begin { item: index, start };
            if work.send(begin).await.is_err() {
                return Ok(false);
            }
            // Before the first byte of a resumed file the sender hashes what it
            // skips, which takes a while for a large one.
            let skipped = start.saturating_mul(CHUNK as u64);
            let mut patience = stall::GIVE_UP + Duration::from_secs(skipped / 20_000_000);
            #[cfg(test)]
            if let Some(Item::File { path, .. }) = offer.items.get(index)
                && path.ends_with(crate::send::slow::ENDING)
            {
                patience = crate::send::slow::GIVE_UP;
            }
            for chunk in start..chunk_count(*size) {
                if stop_at_chunk.load(Relaxed) {
                    return Ok(true);
                }
                let mut data = vec![0; chunk_len(*size, chunk)];
                let progress = |n: usize| {
                    let here = done.fetch_add(n as u64, Relaxed) + n as u64;
                    shown.fetch_max(here, Relaxed);
                    moved.fetch_add(n as u64, Relaxed);
                    session_bytes += n as u64;
                };
                // While the sender reads what is skipped it says so.
                let life = || match alive.load(Relaxed) {
                    0 => None,
                    at => Some(born + Duration::from_millis(at - 1)),
                };
                stall::read_exact_or_alive(&mut stream, &mut data, patience, progress, life)
                    .await?;
                patience = stall::GIVE_UP;
                let mut hash = [0; 32];
                stall::read_exact(&mut stream, &mut hash, patience, |_| {}).await?;
                if work.send(Work::Chunk { data, hash }).await.is_err() {
                    return Ok(false);
                }
            }
            let mut root = [0; 32];
            stall::read_exact(&mut stream, &mut root, patience, |_| {}).await?;
            if work.send(Work::End { root }).await.is_err() {
                return Ok(false);
            }
        }
    };
    // Tells the sender twice a second how many bytes are here, if it asked.
    //
    // The sender may stop reading the control stream, and then a write waits
    // for room that never comes. So the frame waits in `pending` and goes out
    // through `write`, which takes what fits and can be dropped without losing
    // or splitting anything: reading data and the stop request are never held
    // behind it, and at most one frame is in flight.
    let mut tick = tokio::time::interval(Duration::from_millis(500));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last = u64::MAX;
    let (mut pending, mut sent) = (Vec::<u8>::new(), 0usize);
    let scout = moving.scout.take();
    let network = {
        tokio::pin!(network);
        let scouting = async {
            match scout {
                Some(scout) => scout.run().await,
                None => std::future::pending().await,
            }
        };
        tokio::pin!(scouting);
        // Set once a direct connection is ready: by then the reading stops, on
        // a whole chunk or not. The direct connection is never given up for it.
        let mut by = None::<tokio::time::Instant>;
        loop {
            tokio::select! {
                biased;
                () = wait_stop(stop) => break Err(Error::Stopped),
                e = &mut from_sender => break Err(e),
                r = &mut network => break r,
                () = &mut scouting, if by.is_none() => {
                    #[cfg(test)]
                    if let Some(hook) = &config.at_ready {
                        (hook.0)();
                    }
                    let _ = events.send(Event::Debug(
                        "a direct connection is ready: moving to it".to_string(),
                    ));
                    stop_at_chunk.store(true, Relaxed);
                    by = Some(tokio::time::Instant::now() + BOUNDARY);
                }
                () = tokio::time::sleep_until(by.unwrap_or_else(tokio::time::Instant::now)), if by.is_some() => {
                    break Ok(true);
                }
                n = tx.write(&pending[sent..]), if sent < pending.len() => match n {
                    Ok(n) => {
                        sent += n;
                        if sent == pending.len() {
                            (pending, sent) = (Vec::new(), 0);
                        }
                    }
                    // The data stream shows a broken connection.
                    Err(_) => (pending, sent) = (Vec::new(), 0),
                },
                _ = tick.tick(), if reports && pending.is_empty() => {
                    let bytes = done.load(Relaxed);
                    if bytes != last {
                        last = bytes;
                        let message = Control::Progress { bytes, ext: Ext::new() };
                        if let Ok(frame) = msg::encode_frame(&message) {
                            pending = frame;
                        }
                    }
                }
            }
        }
    };
    // A frame that was begun is finished, so that the control stream stays whole
    // for `Complete` or `Cancel`; a sender that does not read gets a moment, not more.
    if sent > 0 && sent < pending.len() {
        let rest = &pending[sent..];
        let _ = tokio::time::timeout(Duration::from_secs(2), tx.write_all(rest)).await;
    }
    drop(work);
    // The writer finishes what arrived even if the network failed or the
    // receiver was stopped, so that the next run resumes from it.
    let written = writer.await.map_err(|e| failed("writing stopped", e))?;
    drop(ticker);
    moving.shown.fetch_max(shown.load(Relaxed), Relaxed);
    let (out, store, keys) = written?;
    if network? {
        moving.parked.data = Some(stream);
        // Everything verified is recorded; the rest comes on the direct connection.
        return Err(Error::Lost("moving to a direct connection".to_string()));
    }

    let files: Vec<usize> = offer
        .items
        .iter()
        .enumerate()
        .filter(|(_, i)| matches!(i, Item::File { .. }))
        .map(|(n, _)| n)
        .collect();
    if files.iter().any(|i| !finished.contains_key(i)) {
        return Err(Error::Failed("the sender left files out".to_string()));
    }
    tokio::task::spawn_blocking(move || {
        drop(out);
        store.forget(&keys)
    })
    .await
    .map_err(|e| failed("cleaning up stopped", e))??;
    let _ = events.send(Event::Progress {
        done: offer.total_bytes,
        total: offer.total_bytes,
    });
    Ok(Done {
        files: files.len() as u64,
        bytes: offer.total_bytes,
        moved: session_bytes,
    })
}

/// The disk side: verifies, writes, records and renames, on its own thread.
struct Writer {
    offer: Arc<Offer>,
    out: Output,
    store: Store,
    keys: Vec<Hash>,
    /// The sender, for the record of each finished file.
    sender: Vec<u8>,
    events: Sink,
    checkpoint: u64,
}

/// The file being written.
struct Open {
    item: usize,
    place: Place,
    file: File,
    next: u64,
    records: Vec<(u64, Hash)>,
}

/// A verified file waiting to be renamed.
struct Ready {
    item: usize,
    place: Place,
}

impl Writer {
    fn run(self, mut queue: mpsc::Receiver<Work>) -> Result<(Output, Store, Vec<Hash>), Error> {
        let mut open: Option<Open> = None;
        let mut ready: Vec<Ready> = Vec::new();
        let (mut unsynced, mut ready_bytes) = (0u64, 0u64);
        let mut synced = Instant::now();
        let mut placed = Instant::now();
        let mut result = Ok(());
        while let Some(work) = queue.blocking_recv() {
            result = (|| {
                match work {
                    Work::Begin { item, start } => {
                        open = Some(self.begin(item, start, &mut ready)?);
                    }
                    Work::Chunk { data, hash } => {
                        let o = open.as_mut().ok_or_else(out_of_order)?;
                        if hash::chunk(&data) != hash {
                            return Err(Error::Verify(format!("{}: damaged chunk", o.place.name)));
                        }
                        at::write_all(&o.file, &data, o.next * CHUNK as u64).map_err(disk)?;
                        o.records.push((o.next, hash));
                        o.next += 1;
                        unsynced += data.len() as u64;
                        if unsynced >= self.checkpoint || synced.elapsed() >= CHECKPOINT_TIME {
                            self.checkpoint(o)?;
                            (unsynced, synced) = (0, Instant::now());
                        }
                    }
                    Work::End { root } => {
                        let o = open.take().ok_or_else(out_of_order)?;
                        let size = self.offer.items[o.item].size();
                        self.finish(o, root, &mut ready)?;
                        ready_bytes += size;
                        if ready.len() >= BATCH_FILES
                            || ready_bytes >= self.checkpoint
                            || placed.elapsed() >= CHECKPOINT_TIME
                        {
                            self.place(&mut ready)?;
                            (ready_bytes, placed) = (0, Instant::now());
                        }
                    }
                }
                Ok(())
            })();
            if result.is_err() {
                break;
            }
        }
        // Keep what is already good, whatever ended the loop.
        let kept = open.as_mut().map_or(Ok(()), |o| self.checkpoint(o));
        let placed = self.place(&mut ready);
        result.and(kept).and(placed)?;
        Ok((self.out, self.store, self.keys))
    }

    fn begin(&self, item: usize, start: u64, ready: &mut Vec<Ready>) -> Result<Open, Error> {
        let Item::File { path, size, .. } = &self.offer.items[item] else {
            return Err(out_of_order());
        };
        let place = self.out.place(path).map_err(disk)?;
        // On a disk that ignores case, `Dir/a` and `dir/a` have one partial
        // file. A file that waits for its name gets it before that is reused.
        if !ready.is_empty() && place.file_len(&place.part()).is_some() {
            self.place(ready)?;
        }
        let file = place.open(&place.part(), true).map_err(disk)?;
        file.set_len((*size).min(start.saturating_mul(CHUNK as u64)))
            .map_err(disk)?;
        // Stale records must go; a commit costs a sync, so only when there are any.
        if start == 0 && !self.store.chunks(&self.keys[item])?.is_empty() {
            self.store.forget(&[self.keys[item]])?;
        }
        Ok(Open {
            item,
            place,
            file,
            next: start,
            records: Vec::new(),
        })
    }

    /// Data first, then the records that vouch for it.
    fn checkpoint(&self, open: &mut Open) -> Result<(), Error> {
        if open.records.is_empty() {
            return Ok(());
        }
        open.file.sync_data().map_err(disk)?;
        self.store
            .add_chunks(&self.keys[open.item], &open.records)?;
        open.records.clear();
        Ok(())
    }

    /// Checks the root against the bytes on disk.
    fn finish(&self, mut open: Open, root: Hash, ready: &mut Vec<Ready>) -> Result<(), Error> {
        let Item::File { size, .. } = &self.offer.items[open.item] else {
            return Err(out_of_order());
        };
        // No chunk records here: the file is renamed within one checkpoint
        // interval, and a commit per small file would dominate the transfer.
        open.records.clear();
        open.file.sync_all().map_err(disk)?;
        let mut actual = Root::new();
        // As large as the first chunk: a small file needs no room for a whole one.
        let mut buf = vec![0; chunk_len(*size, 0)];
        for index in 0..chunk_count(*size) {
            let buf = &mut buf[..chunk_len(*size, index)];
            at::read_exact(&open.file, buf, index * CHUNK as u64).map_err(disk)?;
            actual.push(&hash::chunk(buf));
        }
        if actual.finish() != root {
            self.store.forget(&[self.keys[open.item]])?;
            // Nothing can continue it without its records: the partial file goes.
            drop(open.file);
            let _ = open.place.dir.remove_file(open.place.part());
            return Err(Error::Verify(format!(
                "{}: the file does not match its root hash",
                open.place.name
            )));
        }
        ready.push(Ready {
            item: open.item,
            place: open.place,
        });
        Ok(())
    }

    /// Gives verified files their final names: reserve, record, rename.
    fn place(&self, ready: &mut Vec<Ready>) -> Result<(), Error> {
        if ready.is_empty() {
            return Ok(());
        }
        let mut names = Vec::with_capacity(ready.len());
        // A name that is kept free and then not used is given back.
        let give_back = |ready: &[Ready], names: &[(String, String)]| {
            for (r, (_, name)) in ready.iter().zip(names) {
                unreserve(&r.place, name);
            }
        };
        for r in ready.iter() {
            let name = match r.place.reserve() {
                Ok(name) => name,
                Err(e) => {
                    give_back(ready, &names);
                    return Err(disk(e));
                }
            };
            names.push((format!("{}{name}", r.place.folder), name));
        }
        let recorded = self.store.set_done(
            ready
                .iter()
                .zip(&names)
                .map(|(r, (path, _))| (&self.keys[r.item], path.as_str())),
            &self.sender,
        );
        if let Err(e) = recorded {
            give_back(ready, &names);
            return Err(e);
        }
        let mut folders = BTreeMap::new();
        let mut done = Vec::with_capacity(names.len());
        let mut failed = None;
        for (r, (path, name)) in ready.drain(..).zip(names) {
            if failed.is_some() {
                unreserve(&r.place, &name);
                continue;
            }
            let part = r.place.part();
            // Marked while still partial, so the final name is never unmarked.
            // Only when it is there: on Windows the mark would make an empty
            // file, which would then get the final name.
            if r.place.file_len(&part).is_some()
                && let Err(e) = self
                    .out
                    .mark_downloaded(&format!("{}{part}", r.place.folder))
            {
                let _ = self.events.send(Event::Warning(
                    Warned::NotMarked,
                    format!("{path}: could not mark as downloaded: {e}"),
                ));
            }
            // Not a reason to fail when the date cannot be set.
            if let Ok(file) = r.place.open(&part, false) {
                set_received(&file);
            }
            if let Err(e) = r.place.commit(&part, &name) {
                unreserve(&r.place, &name);
                failed = Some(disk(e));
                continue;
            }
            let size = self.offer.items[r.item].size();
            done.push((path, size));
            folders.entry(r.place.folder.clone()).or_insert(r.place);
        }
        if let Some(e) = failed {
            return Err(e);
        }
        // Each folder once, then the files count as done.
        for place in folders.values() {
            place.sync().map_err(disk)?;
        }
        for (path, size) in done {
            let _ = self.events.send(Event::FileDone { path, size });
        }
        Ok(())
    }
}

/// Removes the empty file that kept a name free, when nothing took its place.
fn unreserve(place: &Place, name: &str) {
    if place.file_len(name) == Some(0) {
        let _ = place.dir.remove_file(name);
    }
}

fn out_of_order() -> Error {
    Error::Failed("data out of order".to_string())
}

fn disk(e: std::io::Error) -> Error {
    failed("cannot write", e)
}

#[cfg(test)]
mod tests {
    use iroh::SecretKey;

    use super::*;

    /// An empty folder for one test.
    fn temp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("srsendd-recv-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn file(path: &str, size: usize, mtime: u64) -> Item {
        Item::File {
            path: path.to_string(),
            size: size as u64,
            mtime,
            ext: Ext::new(),
        }
    }

    /// The disk side of a receiver of these items, writing below `dir`.
    fn writer(dir: &std::path::Path, items: Vec<Item>) -> Writer {
        let out = Output::create(&dir.join("out")).unwrap();
        let store = Store::open(&dir.join("data"), out.path()).unwrap();
        let keys = items
            .iter()
            .map(|item| match item {
                Item::File {
                    path, size, mtime, ..
                } => file_key(out.path(), path, *size, *mtime),
                _ => [0; 32],
            })
            .collect();
        let total_bytes = items.iter().map(Item::size).sum();
        Writer {
            offer: Arc::new(Offer { items, total_bytes }),
            out,
            store,
            keys,
            sender: vec![1; 32],
            // Nobody listens: a front end that is gone is not an error.
            events: mpsc::unbounded_channel().0,
            checkpoint: CHECKPOINT_BYTES,
        }
    }

    /// What the network side hands over for one whole file.
    fn whole(item: usize, data: &[u8]) -> Vec<Work> {
        let mut works = vec![Work::Begin { item, start: 0 }];
        let mut root = Root::new();
        for chunk in data.chunks(CHUNK) {
            let hash = hash::chunk(chunk);
            root.push(&hash);
            works.push(Work::Chunk {
                data: chunk.to_vec(),
                hash,
            });
        }
        works.push(Work::End {
            root: root.finish(),
        });
        works
    }

    /// Runs the writer over this work, to its end.
    fn feed(writer: Writer, works: Vec<Work>) -> Result<(Output, Store, Vec<Hash>), Error> {
        let (work, queue) = mpsc::channel(works.len().max(1));
        for w in works {
            assert!(work.try_send(w).is_ok());
        }
        drop(work);
        writer.run(queue)
    }

    /// `Dir/a.txt` and `dir/a.txt` are one folder and one partial file on a
    /// disk that ignores case. The test folds folder names itself, so it
    /// shows this on every system.
    #[test]
    fn folders_that_differ_only_in_case_keep_both_files() {
        let dir = temp("case-folders");
        let items = vec![file("Dir/a.txt", 5, 1), file("dir/a.txt", 5, 1)];
        let mut writer = writer(&dir, items);
        writer.out.fold = true;
        let mut works = whole(0, b"first");
        works.extend(whole(1, b"other"));
        let result = feed(writer, works).map(drop);
        let read = |name: &str| std::fs::read(dir.join("out/dir").join(name)).ok();
        assert_eq!(
            (result, read("a.txt"), read("a (1).txt")),
            (Ok(()), Some(b"first".to_vec()), Some(b"other".to_vec()))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A receiver calls a file complete by its name, size and time. From a
    /// sender that gives no time that is the name and the size alone: another
    /// file from another sender must not pass for the one already stored.
    #[test]
    fn a_file_without_a_time_is_not_taken_for_one_of_another_sender() {
        let dir = temp("other-sender");
        let items = vec![file("a.bin", 5, 0), file("b.bin", 5, 0)];
        // An earlier transfer stored a.bin and was given up before b.bin:
        // its records stay.
        let (out, store, _) = feed(writer(&dir, items.clone()), whole(0, b"first")).unwrap();
        assert_eq!(std::fs::read(dir.join("out/a.bin")).unwrap(), b"first");
        let offer = Offer {
            items,
            total_bytes: 10,
        };
        let complete = |sender: &[u8]| {
            let plan = plan(&offer, &out, &store, sender).unwrap();
            plan.have[0].map(|h| h.next_chunk)
        };
        // The sender that sent it comes back: nothing is sent again.
        assert_eq!(complete(&[1; 32]), Some(Have::ALL));
        assert_eq!(
            complete(&[2; 32]),
            None,
            "a.bin of another sender, with no time, was called complete unseen"
        );
        drop((out, store));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// With a time the name, the size and the time decide, whoever sends.
    #[test]
    fn a_file_with_a_time_is_complete_for_any_sender() {
        let dir = temp("timed");
        let items = vec![file("a.bin", 5, 1_800_000_000), file("b.bin", 5, 0)];
        let (out, store, _) = feed(writer(&dir, items.clone()), whole(0, b"first")).unwrap();
        let offer = Offer {
            items,
            total_bytes: 10,
        };
        let plan = plan(&offer, &out, &store, &[2; 32]).unwrap();
        assert_eq!(plan.have[0].map(|h| h.next_chunk), Some(Have::ALL));
        drop((out, store));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The person has a file called `photos` and is sent `photos/x.jpg`. That
    /// cannot be stored. It must show before the sender is told yes, not
    /// after other files of the offer were written.
    #[test]
    fn a_folder_name_taken_by_a_file_is_found_before_the_yes() {
        let dir = temp("taken");
        let out = Output::create(&dir.join("out")).unwrap();
        std::fs::write(dir.join("out/photos"), "mine").unwrap();
        let store = Store::open(&dir.join("data"), out.path()).unwrap();
        let offer = Offer {
            items: vec![file("a.jpg", 5, 1), file("photos/x.jpg", 5, 1)],
            total_bytes: 10,
        };
        let error = plan(&offer, &out, &store, &[1; 32])
            .map(drop)
            .expect_err("the plan saw nothing wrong with a folder named like a file");
        assert!(
            error.to_string().contains("photos is not a folder"),
            "{error}"
        );
        assert_eq!(std::fs::read(dir.join("out/photos")).unwrap(), b"mine");
        // Looking makes nothing.
        let offer = Offer {
            items: vec![file("new/deep/x.jpg", 5, 1)],
            total_bytes: 5,
        };
        assert!(plan(&offer, &out, &store, &[1; 32]).is_ok());
        assert!(!dir.join("out/new").exists());
        drop((out, store));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A finished file gets its name in two steps: an empty file keeps the
    /// name free, then the partial file is renamed onto it. When the second
    /// step fails, the empty file must not stay.
    #[test]
    fn a_name_that_was_kept_free_and_not_used_is_given_back() {
        let dir = temp("kept-free");
        let writer = writer(&dir, vec![file("a.txt", 5, 1), file("b.txt", 5, 1)]);
        let verified = |item: usize, name: &str, data: &[u8]| {
            let place = writer.out.place(name).unwrap();
            let part = place.open(&place.part(), true).unwrap();
            at::write_all(&part, data, 0).unwrap();
            Ready { item, place }
        };
        let mut ready = vec![
            verified(0, "a.txt", b"first"),
            verified(1, "b.txt", b"other"),
        ];
        // The partial file of b.txt is gone before it gets its name.
        std::fs::remove_file(dir.join("out").join(ready[1].place.part())).unwrap();
        assert!(writer.place(&mut ready).is_err());
        assert_eq!(std::fs::read(dir.join("out/a.txt")).unwrap(), b"first");
        let left: Vec<_> = std::fs::read_dir(dir.join("out"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(left, ["a.txt"], "an empty b.txt was left behind");
        drop((ready, writer));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn left_in(dir: &std::path::Path) -> Vec<String> {
        let mut left: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        left
    }

    /// A file whose bytes on disk do not give the root the sender named is
    /// refused and its records are dropped. Nothing can continue it, so its
    /// partial file must not stay either.
    #[test]
    fn a_file_that_fails_its_root_check_leaves_no_partial_file() {
        let dir = temp("bad-root");
        let mut works = whole(0, b"first");
        works.pop();
        works.push(Work::End { root: [7; 32] });
        let result = feed(writer(&dir, vec![file("a.bin", 5, 1)]), works).map(drop);
        assert!(matches!(result, Err(Error::Verify(_))), "{result:?}");
        let left = left_in(&dir.join("out"));
        assert!(left.is_empty(), "left behind: {left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What stays when a file is cut off in the middle: the connection was
    /// lost, the person stopped, the sender cancelled or the receiver gave
    /// up. The disk side sees the same each time, the work ends. The partial
    /// file and the records of its whole chunks stay, so that a later run
    /// continues. Nothing removes them when no later run comes.
    #[test]
    fn a_file_cut_off_in_the_middle_keeps_its_partial_file_and_records() {
        let dir = temp("cut-off");
        let data = vec![3; CHUNK + 5];
        let mut works = whole(0, &data);
        // The second chunk and the root never come.
        works.truncate(2);
        let items = vec![file("a.bin", data.len(), 1)];
        let (out, store, keys) = feed(writer(&dir, items), works).unwrap();
        let left = left_in(&dir.join("out"));
        assert_eq!(left.len(), 1, "{left:?}");
        assert!(left[0].starts_with("a.bin.") && left[0].ends_with(".srsendd.part"));
        assert_eq!(
            std::fs::metadata(dir.join("out").join(&left[0]))
                .unwrap()
                .len(),
            CHUNK as u64
        );
        assert_eq!(store.chunks(&keys[0]).unwrap().len(), 1);
        drop((out, store));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A chunk that does not match its hash ends the transfer. The chunks
    /// before it were good: they and their records stay for a later run.
    #[test]
    fn a_damaged_chunk_keeps_the_good_chunks_before_it() {
        let dir = temp("bad-chunk");
        let data = vec![3; CHUNK + 5];
        let mut works = whole(0, &data);
        if let Work::Chunk { data, .. } = &mut works[2] {
            data[0] ^= 1;
        }
        let items = vec![file("a.bin", data.len(), 1)];
        let key = {
            let writer = writer(&dir, items);
            let key = writer.keys[0];
            let result = feed(writer, works).map(drop);
            assert!(matches!(result, Err(Error::Verify(_))), "{result:?}");
            key
        };
        let left = left_in(&dir.join("out"));
        assert_eq!(left.len(), 1, "{left:?}");
        let out = Output::create(&dir.join("out")).unwrap();
        let store = Store::open(&dir.join("data"), out.path()).unwrap();
        assert_eq!(store.chunks(&key).unwrap().len(), 1);
        drop((out, store));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 2, 4, 8, 16 and 32 s, then every minute. One connection that came up
    /// and stayed on the relay changes nothing; after the second the next try
    /// is a minute away, and after three in a row there is none until the
    /// network changes.
    #[test]
    fn the_scout_slows_down_and_stops() {
        let secs = |tries, strikes| scout_wait(tries, strikes).map(|d| d.as_secs());
        let plain: Vec<_> = (0..8).map(|tries| secs(tries, 0)).collect();
        let wanted = [2, 4, 8, 16, 32, 60, 60, 60].map(Some);
        assert_eq!(plain, wanted);
        // The first one that stayed on the relay changes nothing.
        let once: Vec<_> = (0..8).map(|tries| secs(tries, 1)).collect();
        assert_eq!(once, wanted);
        assert_eq!(secs(1, 2), Some(60));
        assert_eq!(secs(5, 2), Some(60));
        assert_eq!(secs(3, 3), None);
        assert_eq!(secs(0, 4), None);
        assert_eq!(secs(u32::MAX, 0), Some(60));
    }

    #[test]
    fn peer_must_match_the_ticket() {
        let a = SecretKey::from_bytes(&[1; 32]).public();
        let b = SecretKey::from_bytes(&[2; 32]).public();
        assert!(check_identity(a, a).is_ok());
        assert!(matches!(check_identity(a, b), Err(Error::Failed(_))));
    }
}
