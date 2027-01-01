//! Nearby: a receiver on the same network is picked from a list, both screens
//! show one code, and the ticket goes over only after the sender said the
//! codes are the same. The transfer itself is the ordinary one.
//!
//! Each side uses an endpoint of its own with a new key, no relay and no port
//! mapping. The receiver announces a name over mDNS while it is [`visible`];
//! the sender only listens. Both use every IPv4 network of the device. Anybody on the network can announce any name, so
//! the name proves nothing: the code does.
//!
//! Two devices that trust each other keep a [`PairSecret`]. When both prove
//! that they have the same one, the caller can leave the code out.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use iroh::endpoint::{
    ConnectOptions, Connection, PortmapperConfig, QuicTransportConfig, RecvStream, SendStream,
    VarInt, presets,
};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, TransportAddr};
use srsendd_proto::name;
use srsendd_proto::nearby::{
    ALPN, ALPN_2, COMPARE_SECS, HELLO, MAX_DEVICES, MAX_TICKET, MAX_TRUSTED, NONCE, PAIR_LABEL,
    Session, Side, TICKET, code, commitment,
};
use swarm_discovery::{Discoverer, DropGuard, IpClass, Peer};
use tokio::sync::{Notify, mpsc};

use crate::endpoint::{self, Follow, NetworkChanges};
use crate::error::{Error, failed, lost};

/// Not "srsendd": that is the service of `--mdns`, which finds a transfer.
const SERVICE: &str = "srsendd-near";
/// Where the name stands in the mDNS answer.
const NAME: &str = "user-data";
/// How often the networks of this device are looked at again.
const LOOK: Duration = Duration::from_secs(2);
/// How long a second try listens for the devices before it asks again.
const AGAIN: Duration = Duration::from_secs(5);
/// One small message of the handover.
const STEP: Duration = Duration::from_secs(10);
const COMPARE: Duration = Duration::from_secs(COMPARE_SECS);
/// After a request that ended without a ticket, nobody is heard for this long.
const PAUSE: Duration = Duration::from_secs(3);
/// The codes a receiver shows before it is quiet.
const CODES: usize = 2;
/// How long a code that was shown counts, from when it left the screen. Longer
/// than one code of a sender can last: the other side knows it two [`STEP`]s
/// before the sender shows it (its nonce, then its answer), and the sender
/// then has [`COMPARE`].
const QUIET: Duration = Duration::from_secs(COMPARE_SECS + 30);

/// A receiver on the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// Its endpoint id, as text. It is new each time the receiver opens its page.
    pub id: String,
    /// What it calls itself, cleaned. It proves nothing.
    pub name: String,
}

fn builder() -> iroh::endpoint::Builder {
    // One small stream. Nobody asks the other side to answer less often, as in
    // the transfer's endpoint (n0-computer/noq#957).
    let transport = QuicTransportConfig::builder()
        .ack_frequency_config(None)
        .max_concurrent_bidi_streams(VarInt::from_u32(1))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        .build();
    Endpoint::builder(presets::Minimal)
        .relay_mode(RelayMode::Disabled)
        .portmapper_config(PortmapperConfig::Disabled)
        .transport_config(transport)
}

fn random() -> [u8; NONCE] {
    iroh::SecretKey::generate().to_bytes()
}

async fn step<T, E: std::fmt::Display>(
    what: impl Future<Output = Result<T, E>>,
) -> Result<T, Error> {
    match tokio::time::timeout(STEP, what).await {
        Ok(r) => r.map_err(lost),
        Err(_) => Err(Error::Lost("the other device did not answer".to_string())),
    }
}

async fn read32(recv: &mut RecvStream) -> Result<[u8; NONCE], Error> {
    let mut bytes = [0; NONCE];
    step(recv.read_exact(&mut bytes)).await?;
    Ok(bytes)
}

/// What two devices that trust each other share. Whoever has it passes for
/// either of them, so it is stored where only the owner can read it.
#[derive(Clone)]
pub struct PairSecret([u8; 32]);

impl PairSecret {
    /// A secret that was stored.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The bytes to store.
    pub fn to_bytes(&self) -> [u8; 32] {
        self.0
    }
}

impl std::fmt::Debug for PairSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PairSecret(..)")
    }
}

fn not_too_many(known: &[PairSecret]) -> Result<(), Error> {
    if known.len() > MAX_TRUSTED {
        return Err(Error::Failed("too many trusted devices".to_string()));
    }
    Ok(())
}

fn find(session: &Session, known: &[PairSecret], side: Side, proofs: &[[u8; 32]]) -> Option<usize> {
    session.find(known.iter().map(|s| &s.0), side, proofs)
}

/// What both sides know after the nonces and the proofs.
struct Agreed {
    code: String,
    known: Option<usize>,
    fresh: Option<PairSecret>,
}

fn agreed(conn: &Connection, session: &Session, known: Option<usize>) -> Result<Agreed, Error> {
    // A pair that knows each other keeps the secret it has.
    let fresh = if known.is_none() && conn.alpn() == ALPN_2 {
        let mut secret = [0; 32];
        conn.export_keying_material(&mut secret, PAIR_LABEL, session.context().as_flattened())
            .map_err(|_| Error::Failed("cannot make a secret for this device".to_string()))?;
        Some(PairSecret(secret))
    } else {
        None
    };
    let code = code(
        &session.sender,
        &session.receiver,
        &session.sender_nonce,
        &session.receiver_nonce,
    );
    Ok(Agreed { code, known, fresh })
}

/// When the tries at a code ended: a code left the screen, or a device that
/// had the receiver's nonce, and so knew the code, went away without a proof.
///
/// Somebody between two devices needs both screens to show one code. The
/// sender's code is fixed for the time to compare, so every code of the
/// receiver that another device gets to know in that time is one more try,
/// shown or not. After [`CODES`] tries no new code is shown until [`QUIET`]
/// has passed since one of them ended. A trusted device proves itself, shows
/// no code and is not held up by this.
#[derive(Debug, Default)]
struct Shown(Mutex<Vec<Instant>>, Notify);

/// A try that counts when this is dropped, unless a proof fitted or a code
/// went to the screen, which counts when it leaves.
struct Tried<'a>(Option<&'a Shown>);

impl Drop for Tried<'_> {
    fn drop(&mut self) {
        if let Some(shown) = self.0 {
            shown.left(Instant::now());
            // Nothing was on the screen: the page hears of it this way.
            shown.1.notify_one();
        }
    }
}

/// Tells a page that its device became quiet without a code on the screen.
#[derive(Debug, Clone)]
pub struct Hush(Arc<Shown>);

impl Hush {
    /// Waits until devices that asked and left without a code being shown
    /// made this one quiet. Gives how long no new code is shown.
    pub async fn began(&self) -> Duration {
        loop {
            self.0.1.notified().await;
            if let Some(left) = self.0.quiet(Instant::now()) {
                return left;
            }
        }
    }
}

impl Shown {
    fn left(&self, at: Instant) {
        let mut ended = self.0.lock().unwrap_or_else(|e| e.into_inner());
        ended.retain(|e| at.saturating_duration_since(*e) < QUIET);
        ended.push(at);
    }

    /// How long no new code is shown, counted from `now`.
    fn quiet(&self, now: Instant) -> Option<Duration> {
        let ended = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let mut left: Vec<Duration> = ended
            .iter()
            .filter_map(|e| QUIET.checked_sub(now.saturating_duration_since(*e)))
            .filter(|d| !d.is_zero())
            .collect();
        left.sort_unstable();
        // Until so many have gone that fewer than `CODES` count.
        left.len().checked_sub(CODES).map(|at| left[at])
    }
}

// ---- mDNS ------------------------------------------------------------------

/// What mDNS heard: the id of a device as text, and what it said.
pub(crate) type Heard = (String, Peer);

/// The id as mDNS carries it.
pub(crate) fn mdns_id(id: EndpointId) -> String {
    data_encoding::BASE32_NOPAD
        .encode(id.as_bytes())
        .to_ascii_lowercase()
}

/// Makes the text of an attribute from the addresses that are announced.
pub(crate) type Signer = Box<dyn Fn(&BTreeSet<SocketAddr>) -> String + Send + Sync>;

/// What one use of mDNS says about this device, beside listening.
#[derive(Default)]
pub(crate) struct Said {
    /// Announces the local addresses of the endpoint.
    pub(crate) addrs: bool,
    /// The name of the device, for Nearby.
    pub(crate) name: Option<String>,
    /// An attribute that is made again whenever the addresses change.
    pub(crate) signed: Option<(&'static str, Signer)>,
    /// Starts afresh this often: all that was heard is let go of.
    pub(crate) renew: Option<Duration>,
}

/// mDNS for `service` on every IPv4 network of this device, as `id`. With the
/// default route alone a VPN hides the Wi-Fi. Dropping the task ends it.
pub(crate) fn mdns(
    ep: &Endpoint,
    service: &str,
    id: String,
    said: Said,
    heard: mpsc::Sender<Heard>,
) -> Result<tokio::task::JoinHandle<()>, Error> {
    let no = |e: &dyn std::fmt::Display| failed("cannot use the local network", e);
    let Said {
        addrs: announce,
        name,
        signed,
        renew,
    } = said;
    let service = service.to_string();
    let make = move || -> Result<DropGuard, Error> {
        let heard = heard.clone();
        let guard = Discoverer::new_interactive(service.clone(), id.clone())
            .with_ip_class(IpClass::Auto)
            // When nobody reads, what was heard is dropped. It is said again soon.
            .with_callback(move |id, peer| drop(heard.try_send((id.to_string(), peer.clone()))))
            .spawn(&tokio::runtime::Handle::current())
            .map_err(|e| no(&e))?;
        if let Some(name) = &name {
            guard
                .set_txt_attribute(NAME.to_string(), Some(name.clone()))
                .map_err(|e| no(&e))?;
        }
        Ok(guard)
    };
    let mut guard = make()?;
    let ep = ep.clone();
    Ok(tokio::spawn(async move {
        let mut known = BTreeSet::new();
        let mut networks = None;
        let mut made = Instant::now();
        loop {
            // The library keeps every name it hears for its service, and
            // nothing bounds that: starting afresh does.
            if renew.is_some_and(|every| made.elapsed() >= every)
                && let Ok(fresh) = make()
            {
                guard = fresh;
                known = BTreeSet::new();
                made = Instant::now();
            }
            // Android does not tell the endpoint that a network came or went,
            // and a hotspot that is switched on is no news to the app either.
            let (here, ours) = local().await;
            if networks
                .replace(here.clone())
                .is_some_and(|before| before != here)
            {
                ep.network_change().await;
            }
            // Only addresses of this device's own interfaces that are not on
            // the internet: not what a relay or a router says it is seen as.
            let now: BTreeSet<SocketAddr> = ep
                .addr()
                .ip_addrs()
                .filter(|a| ours.contains(&a.ip()) && endpoint::is_local(&a.ip()))
                .copied()
                .collect();
            if now != known {
                follow(&guard, &known, &now, announce);
                if let Some((key, sign)) = &signed {
                    let _ = guard.set_txt_attribute((*key).to_string(), Some(sign(&now)));
                }
                known = now;
            }
            tokio::time::sleep(LOOK).await;
        }
    }))
}

/// The IPv4 addresses of this device that are not its loopback, and all its
/// addresses, asked from the system itself.
async fn local() -> (BTreeSet<Ipv4Addr>, BTreeSet<IpAddr>) {
    let state = netwatch::interfaces::State::new().await;
    let all: BTreeSet<IpAddr> = state
        .interfaces
        .values()
        .flat_map(|i| i.addrs())
        .map(|net| net.addr())
        .collect();
    let v4 = all
        .iter()
        .filter_map(|ip| match ip {
            IpAddr::V4(ip) if !ip.is_loopback() => Some(*ip),
            _ => None,
        })
        .collect();
    (v4, all)
}

/// Whether this device is on any network now: an address that is not its own
/// loopback, and not the link-local IPv6 address every interface has.
pub(crate) async fn has_network() -> bool {
    let state = netwatch::interfaces::State::new().await;
    let mut all = state.interfaces.values().flat_map(|i| i.addrs());
    all.any(|net| match net.addr() {
        IpAddr::V4(ip) => !ip.is_loopback(),
        IpAddr::V6(ip) => !ip.is_loopback() && (ip.segments()[0] & 0xffc0) != 0xfe80,
    })
}

/// The IPv4 addresses the system has now, asked from the system itself.
pub(crate) async fn local_v4() -> BTreeSet<Ipv4Addr> {
    local().await.0
}

/// Brings mDNS from the addresses it knows to the ones this device has now.
fn follow(
    guard: &DropGuard,
    old: &BTreeSet<SocketAddr>,
    new: &BTreeSet<SocketAddr>,
    announce: bool,
) {
    let v4 = |set: &BTreeSet<SocketAddr>| -> BTreeSet<Ipv4Addr> {
        set.iter()
            .filter_map(|a| match a.ip() {
                IpAddr::V4(ip) => Some(ip),
                IpAddr::V6(_) => None,
            })
            .collect()
    };
    let (before, after) = (v4(old), v4(new));
    for gone in before.difference(&after) {
        guard.remove_interface_v4(*gone);
    }
    for added in after.difference(&before) {
        guard.add_interface_v4(*added);
    }
    if announce {
        // Not `remove_all`: it would take the name away too.
        for gone in old.difference(new) {
            guard.remove_addr(gone.ip());
        }
        for addr in new {
            guard.add(addr.port(), vec![addr.ip()]);
        }
    }
}

// ---- The receiver ---------------------------------------------------------

/// A receiver that announces itself. Dropping it ends the announcement.
#[derive(Debug)]
pub struct Visible {
    ep: Endpoint,
    asked: mpsc::Receiver<Asked>,
    task: tokio::task::JoinHandle<()>,
    mdns: tokio::task::JoinHandle<()>,
    shown: Arc<Shown>,
    _follow: Follow,
}

/// Announces this device under `name` on the local network. `changes` is
/// how a front end says that the network changed.
pub async fn visible(name: &str, changes: Option<&NetworkChanges>) -> Result<Visible, Error> {
    visible_knowing(name, changes, Vec::new()).await
}

/// As [`visible`], for a device that trusts others: `known` holds the secret
/// of each, at most [`MAX_TRUSTED`].
pub async fn visible_knowing(
    name: &str,
    changes: Option<&NetworkChanges>,
    known: Vec<PairSecret>,
) -> Result<Visible, Error> {
    not_too_many(&known)?;
    let name = name::device(name).unwrap_or_else(|| crate::device_name().to_string());
    let ep = builder()
        // The receiver's order decides: version 2 when the sender has it.
        .alpns(vec![ALPN_2.to_vec(), ALPN.to_vec()])
        .bind()
        .await
        .map_err(|e| failed("cannot open the network", e))?;
    // A receiver does not look at what the others say.
    let id = mdns_id(ep.id());
    let mdns = mdns(
        &ep,
        SERVICE,
        id,
        Said {
            addrs: true,
            name: Some(name),
            ..Said::default()
        },
        mpsc::channel(1).0,
    )?;
    let (tx, asked) = mpsc::channel(1);
    let shown = Arc::new(Shown::default());
    let task = tokio::spawn(listen(ep.clone(), tx, known.into(), shown.clone()));
    Ok(Visible {
        _follow: endpoint::follow(&ep, changes),
        ep,
        asked,
        task,
        mdns,
        shown,
    })
}

impl Visible {
    /// The next sender that picked this device and agreed on a code with it.
    /// `None` when the announcement has ended.
    pub async fn asked(&mut self) -> Option<Asked> {
        self.asked.recv().await
    }

    /// How long this device shows no new code, because it showed several
    /// that nobody confirmed. `None` when the next sender gets one. A trusted
    /// device is let in all the same.
    pub fn quiet(&self) -> Option<Duration> {
        self.shown.quiet(Instant::now())
    }

    /// For the page: hears when this device becomes quiet with no code shown.
    pub fn hush(&self) -> Hush {
        Hush(self.shown.clone())
    }

    /// Ends the announcement and tells a sender that is still there.
    pub async fn close(self) {
        self.task.abort();
        self.mdns.abort();
        self.ep.close().await;
    }

    #[cfg(test)]
    fn addr(&self) -> EndpointAddr {
        self.ep.addr()
    }
}

impl Drop for Visible {
    fn drop(&mut self) {
        self.task.abort();
        self.mdns.abort();
    }
}

/// Takes one sender at a time. The others are refused at the door.
async fn listen(
    ep: Endpoint,
    tx: mpsc::Sender<Asked>,
    known: Arc<[PairSecret]>,
    shown: Arc<Shown>,
) {
    let busy = Arc::new(AtomicBool::new(false));
    while let Some(incoming) = ep.accept().await {
        if busy.swap(true, SeqCst) {
            incoming.refuse();
            continue;
        }
        let (ep, tx, busy, known) = (ep.clone(), tx.clone(), busy.clone(), known.clone());
        let shown = shown.clone();
        tokio::spawn(async move {
            let mut free = Free(busy.clone(), None);
            let agreed = async {
                let conn = step(incoming.accept().map_err(lost)?).await?;
                agree_as_receiver(&ep, conn, &known, &shown).await
            };
            let agreed = agreed.await;
            match agreed {
                Ok((agreed, conn, recv, send)) => {
                    // A code goes on the screen: it counts when it leaves.
                    if agreed.known.is_none() {
                        free.1 = Some(shown);
                    }
                    let asked = Asked {
                        code: agreed.code,
                        known: agreed.known,
                        fresh: agreed.fresh,
                        conn,
                        recv,
                        send,
                        free,
                    };
                    // Nobody waits for it: the page is gone.
                    let _ = tx.send(asked).await;
                }
                Err(_) => {
                    // Somebody who only knocks cannot keep the door busy without a pause.
                    tokio::time::sleep(PAUSE).await;
                    drop(free);
                }
            }
        });
    }
}

/// Lets the next sender in when it is dropped, and notes a code that was shown.
#[derive(Debug)]
struct Free(Arc<AtomicBool>, Option<Arc<Shown>>);

impl Drop for Free {
    fn drop(&mut self) {
        if let Some(shown) = &self.1 {
            shown.left(Instant::now());
        }
        self.0.store(false, SeqCst);
    }
}

async fn agree_as_receiver(
    ep: &Endpoint,
    conn: Connection,
    known: &[PairSecret],
    shown: &Shown,
) -> Result<(Agreed, Connection, RecvStream, SendStream), Error> {
    let (mut send, mut recv) = step(conn.accept_bi()).await?;
    let mut hello = [0; 1];
    step(recv.read_exact(&mut hello)).await?;
    if hello[0] != HELLO {
        return Err(Error::Failed("not a nearby request".to_string()));
    }
    let quiet = || {
        conn.close(VarInt::from_u32(1), b"quiet");
        Error::Failed("too many codes were shown".to_string())
    };
    // Version 1 has no proof: it can only ask for a code.
    if conn.alpn() != ALPN_2 && shown.quiet(Instant::now()).is_some() {
        return Err(quiet());
    }
    let (sender, receiver) = (conn.remote_id(), ep.id());
    let mine = random();
    // The nonce is fixed before the sender's is seen, and shown after.
    let fixed = commitment(sender.as_bytes(), receiver.as_bytes(), &mine);
    step(send.write_all(&fixed)).await?;
    let theirs = read32(&mut recv).await?;
    // With this nonce the other side knows the code before anything is shown,
    // so from here on it is a try. Not while quiet: nothing can be shown then.
    let mut tried = Tried(shown.quiet(Instant::now()).is_none().then_some(shown));
    step(send.write_all(&mine)).await?;
    let session = Session {
        sender: *sender.as_bytes(),
        receiver: *receiver.as_bytes(),
        sender_nonce: theirs,
        receiver_nonce: mine,
    };
    let mut found = None;
    if conn.alpn() == ALPN_2 {
        let mut proofs = [[0; 32]; MAX_TRUSTED];
        step(recv.read_exact(proofs.as_flattened_mut())).await?;
        found = find(&session, known, Side::Sender, &proofs);
        // Before the answer, so that the sender shows no code either.
        if found.is_none() && shown.quiet(Instant::now()).is_some() {
            return Err(quiet());
        }
        // A trusted device: no code, and no try.
        if found.is_some() {
            tried.0 = None;
        }
        // Without a match the answer has the same size and says nothing.
        let answer = match found {
            Some(at) => *session.proof(&known[at].0, Side::Receiver).as_bytes(),
            None => random(),
        };
        step(send.write_all(&answer)).await?;
    }
    let agreed = agreed(&conn, &session, found)?;
    // The code goes on the screen and counts when it leaves.
    tried.0 = None;
    Ok((agreed, conn, recv, send))
}

/// A sender that picked this device. Show [`Asked::code`], then wait for the ticket.
#[derive(Debug)]
pub struct Asked {
    /// The four digits to compare with the sender's screen.
    pub code: String,
    /// The place of the sender in the list of trusted devices. `None` when it
    /// is not one of them: only the code tells who it is.
    pub known: Option<usize>,
    fresh: Option<PairSecret>,
    conn: Connection,
    recv: RecvStream,
    send: SendStream,
    free: Free,
}

impl Asked {
    /// The ticket, once the sender said the codes are the same. An error when
    /// it said they differ, went away or took too long: nothing was received.
    pub async fn ticket(self) -> Result<String, Error> {
        Ok(self.ticket_and_secret().await?.0)
    }

    /// As [`Asked::ticket`], with the secret to store if the person trusts the
    /// sender from now on. `None` when it is known already or has version 1.
    ///
    /// That a ticket came is only the sender's word that the codes are the
    /// same. Ask the person at this device too before the secret is stored.
    pub async fn ticket_and_secret(mut self) -> Result<(String, Option<PairSecret>), Error> {
        let got = tokio::time::timeout(COMPARE + STEP, read_ticket(&mut self.recv)).await;
        let ticket = match got {
            Ok(Ok(ticket)) => ticket,
            Ok(Err(e)) => return Err(self.refused(e)),
            Err(_) => {
                let e = Error::Failed("the sender did not confirm the code in time".to_string());
                return Err(self.refused(e));
            }
        };
        // The sender waits for this byte before it says the ticket arrived.
        let _ = step(self.send.write_all(&[TICKET])).await;
        let _ = self.send.finish();
        let _ = tokio::time::timeout(STEP, self.conn.closed()).await;
        Ok((ticket, self.fresh))
    }

    fn refused(self, e: Error) -> Error {
        self.conn.close(VarInt::from_u32(1), b"no ticket");
        let mut free = self.free;
        // The code leaves the screen now: the page can say at once if it is quiet.
        if let Some(shown) = free.1.take() {
            shown.left(Instant::now());
        }
        // The door opens again after a pause, without making the page wait.
        tokio::spawn(async move {
            tokio::time::sleep(PAUSE).await;
            drop(free);
        });
        e
    }
}

async fn read_ticket(recv: &mut RecvStream) -> Result<String, Error> {
    let mut head = [0; 3];
    recv.read_exact(&mut head)
        .await
        .map_err(|_| Error::Declined)?;
    let len = usize::from(u16::from_be_bytes([head[1], head[2]]));
    if head[0] != TICKET || len == 0 || len > MAX_TICKET {
        return Err(Error::Failed("not a ticket".to_string()));
    }
    let mut bytes = vec![0; len];
    step(recv.read_exact(&mut bytes)).await?;
    String::from_utf8(bytes).map_err(|_| Error::Failed("not a ticket".to_string()))
}

// ---- The sender -----------------------------------------------------------

/// A sender that listens for receivers. It announces nothing.
pub struct Finder {
    ep: Endpoint,
    heard: mpsc::Receiver<Heard>,
    mdns: tokio::task::JoinHandle<()>,
    seen: BTreeMap<EndpointId, (String, EndpointAddr)>,
    known: Vec<PairSecret>,
    _follow: Follow,
}

impl Drop for Finder {
    fn drop(&mut self) {
        self.mdns.abort();
    }
}

impl std::fmt::Debug for Finder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Finder({} devices)", self.seen.len())
    }
}

/// Starts to listen for receivers on the local network. `changes` is how a
/// front end says that the network changed.
pub async fn finder(changes: Option<&NetworkChanges>) -> Result<Finder, Error> {
    finder_knowing(changes, Vec::new()).await
}

/// As [`finder`], for a device that trusts others: `known` holds the secret
/// of each, at most [`MAX_TRUSTED`].
pub async fn finder_knowing(
    changes: Option<&NetworkChanges>,
    known: Vec<PairSecret>,
) -> Result<Finder, Error> {
    not_too_many(&known)?;
    let ep = builder()
        .bind()
        .await
        .map_err(|e| failed("cannot open the network", e))?;
    let (tx, heard) = mpsc::channel(64);
    let mdns = mdns(&ep, SERVICE, mdns_id(ep.id()), Said::default(), tx)?;
    Ok(Finder {
        _follow: endpoint::follow(&ep, changes),
        ep,
        heard,
        mdns,
        seen: BTreeMap::new(),
        known,
    })
}

impl Finder {
    /// Waits until the list changes and gives the new one, sorted by name.
    /// `None` when listening has ended.
    pub async fn changed(&mut self) -> Option<Vec<Device>> {
        loop {
            let before = self.list();
            let heard = self.heard.recv().await?;
            self.take(heard);
            let now = self.list();
            if now != before {
                return Some(now);
            }
        }
    }

    /// Puts what one device said over mDNS into the list.
    fn take(&mut self, (id, peer): Heard) {
        let Some(id) = endpoint_id(&id) else { return };
        if id == self.ep.id() {
            return;
        }
        if peer.is_expiry() {
            self.seen.remove(&id);
            return;
        }
        let named = peer.txt_attribute(NAME).flatten().and_then(name::device);
        // Without a name it is not one of ours.
        let Some(named) = named else { return };
        if self.seen.len() >= MAX_DEVICES && !self.seen.contains_key(&id) {
            return;
        }
        let addrs = peer
            .addrs()
            .iter()
            .map(|(ip, port)| TransportAddr::Ip(SocketAddr::new(*ip, *port)));
        self.seen
            .insert(id, (named, EndpointAddr::from_parts(id, addrs)));
    }

    fn list(&self) -> Vec<Device> {
        let mut list: Vec<Device> = self
            .seen
            .iter()
            .map(|(id, (name, _))| Device {
                id: id.to_string(),
                name: name.clone(),
            })
            .collect();
        list.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        list
    }

    /// Asks the device with this id and agrees on a code with it. When that
    /// fails, the network is looked at again and the device is asked once more.
    ///
    /// Only a device that could not be reached is asked again. Once this side
    /// sent its nonce the other one knows the code, and a second try would be
    /// a second code for one pick.
    pub async fn ask(&mut self, id: &str) -> Result<Code, Error> {
        let first = match self.addr_of(id) {
            Some(addr) => match self.reach(addr).await {
                Ok(conn) => return self.agree(conn).await,
                Err(e) => e,
            },
            None => Error::Failed("that device is gone".to_string()),
        };
        self.ep.network_change().await;
        // Until the device says where it is now, or for a few seconds.
        let _ = tokio::time::timeout(AGAIN, async {
            while let Some(heard) = self.heard.recv().await {
                let it = endpoint_id(&heard.0).is_some_and(|e| e.to_string() == id)
                    && !heard.1.is_expiry();
                self.take(heard);
                if it {
                    break;
                }
            }
        })
        .await;
        match self.addr_of(id) {
            Some(addr) => self.ask_at(addr).await,
            None => Err(first),
        }
    }

    async fn ask_at(&self, addr: EndpointAddr) -> Result<Code, Error> {
        self.agree(self.reach(addr).await?).await
    }

    fn addr_of(&self, id: &str) -> Option<EndpointAddr> {
        let found = self.seen.iter().find(|(seen, _)| seen.to_string() == id);
        found.map(|(_, (_, addr))| addr.clone())
    }

    async fn reach(&self, addr: EndpointAddr) -> Result<Connection, Error> {
        // A receiver that has only version 1 takes that one.
        let both = ConnectOptions::new().with_additional_alpns(vec![ALPN.to_vec()]);
        step(async {
            let connecting = self.ep.connect_with_opts(addr, ALPN_2, both).await;
            connecting
                .map_err(|e| e.to_string())?
                .await
                .map_err(|e| e.to_string())
        })
        .await
    }

    async fn agree(&self, conn: Connection) -> Result<Code, Error> {
        let receiver = conn.remote_id();
        let (mut send, mut recv) = step(conn.open_bi()).await?;
        step(send.write_all(&[HELLO])).await?;
        let fixed = read32(&mut recv).await?;
        let mine = random();
        step(send.write_all(&mine)).await?;
        let theirs = read32(&mut recv).await?;
        let sender = self.ep.id();
        if commitment(sender.as_bytes(), receiver.as_bytes(), &theirs) != fixed {
            conn.close(VarInt::from_u32(1), b"commitment");
            return Err(Error::Failed(
                "the other device did not keep to its number".to_string(),
            ));
        }
        let session = Session {
            sender: *sender.as_bytes(),
            receiver: *receiver.as_bytes(),
            sender_nonce: mine,
            receiver_nonce: theirs,
        };
        let mut found = None;
        if conn.alpn() == ALPN_2 {
            step(send.write_all(self.proofs(&session).as_flattened())).await?;
            let answer = read32(&mut recv).await?;
            found = find(&session, &self.known, Side::Receiver, &[answer]);
        }
        let agreed = agreed(&conn, &session, found)?;
        Ok(Code {
            code: agreed.code,
            known: agreed.known,
            fresh: agreed.fresh,
            conn,
            send,
            recv,
            since: Instant::now(),
        })
    }

    /// One proof for each trusted device, filled up with random bytes. Proofs
    /// look random too, so sorting them hides which are real and their order.
    fn proofs(&self, session: &Session) -> [[u8; 32]; MAX_TRUSTED] {
        let mut proofs = std::array::from_fn(|_| random());
        for (to, secret) in proofs.iter_mut().zip(&self.known) {
            *to = *session.proof(&secret.0, Side::Sender).as_bytes();
        }
        proofs.sort_unstable();
        proofs
    }

    /// Stops listening.
    pub async fn close(self) {
        self.mdns.abort();
        self.ep.close().await;
    }
}

/// The endpoint id that an mDNS name stands for.
fn endpoint_id(text: &str) -> Option<EndpointId> {
    let bytes = data_encoding::BASE32_NOPAD
        .decode(text.to_ascii_uppercase().as_bytes())
        .ok()?;
    EndpointId::from_bytes(&bytes.try_into().ok()?).ok()
}

/// The code the sender's screen shows. Dropping it says "different".
#[derive(Debug)]
pub struct Code {
    /// The four digits to compare with the receiver's screen.
    pub code: String,
    /// The place of the receiver in the list of trusted devices. `None` when
    /// it is not one of them: only the code tells who it is.
    pub known: Option<usize>,
    fresh: Option<PairSecret>,
    conn: Connection,
    send: SendStream,
    recv: RecvStream,
    since: Instant,
}

impl Code {
    /// The person said the codes are the same: hands the ticket over. After
    /// the time to compare, or when the receiver is gone, nothing is sent.
    pub async fn confirm(self, ticket: &str) -> Result<(), Error> {
        self.confirm_and_secret(ticket).await.map(drop)
    }

    /// As [`Code::confirm`], with the secret to store if the person trusts the
    /// receiver from now on. `None` when it is known already or has version 1.
    pub async fn confirm_and_secret(mut self, ticket: &str) -> Result<Option<PairSecret>, Error> {
        let len = u16::try_from(ticket.len()).unwrap_or(u16::MAX);
        if ticket.is_empty() || ticket.len() > MAX_TICKET {
            return Err(Error::Failed("not a ticket".to_string()));
        }
        if self.since.elapsed() > COMPARE {
            self.conn.close(VarInt::from_u32(1), b"late");
            return Err(Error::Failed(
                "too late: the code was not confirmed in time".to_string(),
            ));
        }
        let mut message = vec![TICKET];
        message.extend_from_slice(&len.to_be_bytes());
        message.extend_from_slice(ticket.as_bytes());
        step(self.send.write_all(&message)).await?;
        let mut arrived = [0; 1];
        step(self.recv.read_exact(&mut arrived)).await?;
        self.conn.close(VarInt::from_u32(0), b"done");
        Ok(self.fresh.take())
    }

    /// The person said the codes differ. The receiver gets nothing.
    pub fn differ(self) {
        self.conn.close(VarInt::from_u32(1), b"different");
    }
}

impl Drop for Code {
    fn drop(&mut self) {
        // After `confirm` this changes nothing: the connection is closed already.
        self.conn.close(VarInt::from_u32(1), b"gone");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made up: it has the form of a ticket and is nobody's.
    const TICKET_TEXT: &str = "srs2endpointabcdefghijklmnopqrstuvwxyz234567";

    async fn pair() -> (Visible, Finder) {
        (
            visible("Budi's phone", None).await.unwrap(),
            finder(None).await.unwrap(),
        )
    }

    #[tokio::test]
    async fn both_sides_get_one_code_and_the_ticket_follows_the_confirmation() {
        let (mut receiver, sender) = pair().await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        assert_eq!(code.code, asked.code);
        assert_eq!(code.code.len(), 4);
        // Nothing has been sent yet: the receiver is still waiting.
        let waiting = tokio::spawn(asked.ticket());
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!waiting.is_finished(), "a ticket before the confirmation");
        code.confirm(TICKET_TEXT).await.unwrap();
        assert_eq!(waiting.await.unwrap().unwrap(), TICKET_TEXT);
    }

    #[tokio::test]
    async fn different_ends_it_with_nothing_sent() {
        let (mut receiver, sender) = pair().await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        code.differ();
        assert_eq!(asked.ticket().await, Err(Error::Declined));
    }

    #[tokio::test]
    async fn a_second_request_is_refused_while_one_is_compared() {
        let (mut receiver, sender) = pair().await;
        let first = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        let other = finder(None).await.unwrap();
        assert!(other.ask_at(receiver.addr()).await.is_err());
        // The first is not disturbed by it.
        let waiting = tokio::spawn(asked.ticket());
        first.confirm(TICKET_TEXT).await.unwrap();
        assert_eq!(waiting.await.unwrap().unwrap(), TICKET_TEXT);
    }

    /// A receiver that shows another nonce than the one it fixed.
    async fn cheat(ep: Endpoint) {
        let conn = ep.accept().await.unwrap().await.unwrap();
        let (mut send, mut recv) = conn.accept_bi().await.unwrap();
        let mut hello = [0; 1];
        recv.read_exact(&mut hello).await.unwrap();
        let fixed = commitment(conn.remote_id().as_bytes(), ep.id().as_bytes(), &random());
        send.write_all(&fixed).await.unwrap();
        let _ = read32(&mut recv).await.unwrap();
        send.write_all(&random()).await.unwrap();
        conn.closed().await;
    }

    #[tokio::test]
    async fn a_changed_commitment_is_refused() {
        let ep = builder().alpns(vec![ALPN.to_vec()]).bind().await.unwrap();
        let addr = ep.addr();
        let cheater = tokio::spawn(cheat(ep));
        let sender = finder(None).await.unwrap();
        let e = sender.ask_at(addr).await.unwrap_err();
        assert!(e.to_string().contains("did not keep"), "{e}");
        cheater.await.unwrap();
    }

    #[tokio::test]
    async fn somebody_in_the_middle_gives_two_different_codes() {
        // The sender picks the one in the middle, who asks the real receiver.
        let (mut real, sender) = pair().await;
        let mut middle = visible("Budi's phone", None).await.unwrap();
        let to_real = finder(None).await.unwrap();
        let senders = sender.ask_at(middle.addr()).await.unwrap();
        let _held = middle.asked().await.unwrap();
        let _forward = to_real.ask_at(real.addr()).await.unwrap();
        let receivers = real.asked().await.unwrap();
        // The ids differ on the two legs, so the codes do: one chance in 10 000 that they meet.
        assert_ne!(senders.code, receivers.code);
    }

    #[tokio::test]
    async fn long_names_and_large_messages_are_cut_or_refused() {
        // A long name with a line break and a direction mark is cleaned and cut.
        let long = format!("A\u{202E}\n{}", "x".repeat(500));
        let mut receiver = visible(&long, None).await.unwrap();
        let sender = finder(None).await.unwrap();
        // A ticket that is too long is not sent at all.
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        let e = code.confirm(&"t".repeat(MAX_TICKET + 1)).await.unwrap_err();
        assert!(e.to_string().contains("not a ticket"), "{e}");
        assert!(asked.ticket().await.is_err());
    }

    #[tokio::test]
    async fn a_ticket_longer_than_allowed_is_not_read() {
        let (mut receiver, sender) = pair().await;
        let mut code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        // By hand, past the check in `confirm`.
        let len = u16::try_from(MAX_TICKET + 1).unwrap();
        let mut message = vec![TICKET];
        message.extend_from_slice(&len.to_be_bytes());
        message.extend_from_slice(&vec![b't'; MAX_TICKET + 1]);
        let _ = code.send.write_all(&message).await;
        let e = asked.ticket().await.unwrap_err();
        assert!(e.to_string().contains("not a ticket"), "{e}");
    }

    #[tokio::test]
    async fn closing_the_page_ends_the_announcement() {
        let (receiver, sender) = pair().await;
        let addr = receiver.addr();
        receiver.close().await;
        assert!(sender.ask_at(addr).await.is_err());
    }

    #[test]
    fn the_id_goes_into_mdns_and_comes_back() {
        let id = iroh::SecretKey::generate().public();
        let text = mdns_id(id);
        assert_eq!(text.len(), 52);
        assert_eq!(text, text.to_ascii_lowercase());
        assert_eq!(endpoint_id(&text), Some(id));
        for bad in ["", "abc", "not base32!", &text[1..]] {
            assert_eq!(endpoint_id(bad), None, "{bad}");
        }
    }

    /// The two find each other over mDNS, as two phones on one Wi-Fi do.
    #[tokio::test]
    async fn two_endpoints_meet_on_one_machine() {
        let mut sender = finder(None).await.unwrap();
        let mut receiver = visible("  Budi's\u{202E}  phone ", None).await.unwrap();
        // The other tests announce themselves at the same time, so it looks for its own.
        let id = receiver.addr().id.to_string();
        let found = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let list = sender.changed().await.unwrap();
                if let Some(device) = list.into_iter().find(|d| d.id == id) {
                    break device;
                }
            }
        })
        .await
        .expect("the receiver was not found over mDNS");
        assert_eq!(found.name, "Budi's phone");
        let code = sender.ask(&found.id).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        assert_eq!(code.code, asked.code);
        let waiting = tokio::spawn(asked.ticket());
        code.confirm(TICKET_TEXT).await.unwrap();
        assert_eq!(waiting.await.unwrap().unwrap(), TICKET_TEXT);
        assert!(sender.ask("nobody").await.is_err());
    }

    /// As after a change of network: the list still has the device, at an
    /// address where it no longer is. The second try asks it where it is now.
    #[tokio::test]
    async fn a_device_at_an_old_address_is_asked_again_at_its_new_one() {
        let mut sender = finder(None).await.unwrap();
        let mut receiver = visible("Budi's phone", None).await.unwrap();
        let id = receiver.addr().id;
        tokio::time::timeout(Duration::from_secs(20), async {
            while !sender.seen.contains_key(&id) {
                sender.changed().await.unwrap();
            }
        })
        .await
        .expect("the receiver was not found over mDNS");
        let nowhere = TransportAddr::Ip("127.0.0.1:9".parse().unwrap());
        let old = EndpointAddr::from_parts(id, [nowhere]);
        sender.seen.get_mut(&id).unwrap().1 = old.clone();
        // Without the second try this is all there is.
        assert!(sender.ask_at(old).await.is_err());
        let code = sender.ask(&id.to_string()).await.unwrap();
        assert_eq!(code.code, receiver.asked().await.unwrap().code);
    }

    // ---- Trusted devices ----

    fn secret(n: u8) -> PairSecret {
        PairSecret::from_bytes([n; 32])
    }

    async fn pair_knowing(receiver: Vec<PairSecret>, sender: Vec<PairSecret>) -> (Visible, Finder) {
        (
            visible_knowing("Budi's phone", None, receiver)
                .await
                .unwrap(),
            finder_knowing(None, sender).await.unwrap(),
        )
    }

    /// Hands the ticket over and gives the secret each side is offered.
    async fn hand_over(code: Code, asked: Asked) -> (Option<PairSecret>, Option<PairSecret>) {
        let waiting = tokio::spawn(asked.ticket_and_secret());
        let senders = code.confirm_and_secret(TICKET_TEXT).await.unwrap();
        let (ticket, receivers) = waiting.await.unwrap().unwrap();
        assert_eq!(ticket, TICKET_TEXT);
        (senders, receivers)
    }

    /// Neither side knows the other, and the code works as it always did.
    async fn only_the_code_helps(receiver: Vec<PairSecret>, sender: Vec<PairSecret>) {
        let (mut receiver, sender) = pair_knowing(receiver, sender).await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (None, None));
        assert_eq!(code.code, asked.code);
        hand_over(code, asked).await;
    }

    #[tokio::test]
    async fn a_new_pair_gets_one_secret_and_is_known_with_it() {
        let (mut receiver, sender) = pair().await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (None, None));
        assert_eq!(code.code, asked.code);
        let (a, b) = hand_over(code, asked).await;
        let (a, b) = (a.unwrap(), b.unwrap());
        assert_eq!(a.to_bytes(), b.to_bytes());

        // The same two again get another secret: it belongs to one session.
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        let (again, _) = hand_over(code, asked).await;
        assert_ne!(again.unwrap().to_bytes(), a.to_bytes());

        // New endpoints, so new ids. Each side finds the secret in its own list.
        let (mut receiver, sender) = pair_knowing(
            vec![secret(1), secret(2), b.clone()],
            vec![a.clone(), secret(3)],
        )
        .await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (Some(0), Some(2)));
        // The secret stays as it is.
        let (senders, receivers) = hand_over(code, asked).await;
        assert!(senders.is_none() && receivers.is_none());

        // It works the other way round too: the receiver of before sends.
        let (mut receiver, sender) = pair_knowing(vec![a], vec![b]).await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (Some(0), Some(0)));
    }

    #[tokio::test]
    async fn a_full_list_is_used_to_its_end_and_a_longer_one_is_refused() {
        let full: Vec<PairSecret> = (0..32).map(secret).collect();
        let (mut receiver, sender) = pair_knowing(full.clone(), vec![secret(31)]).await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (Some(0), Some(31)));
        drop((code, asked));
        let (mut receiver, sender) = pair_knowing(vec![secret(31)], full.clone()).await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (Some(31), Some(0)));
        let more = [full, vec![secret(32)]].concat();
        assert!(visible_knowing("x", None, more.clone()).await.is_err());
        assert!(finder_knowing(None, more).await.is_err());
    }

    #[tokio::test]
    async fn a_secret_on_one_side_only_falls_back_to_the_code() {
        // Never stored, or removed later, by one of the two.
        only_the_code_helps(vec![secret(1)], vec![]).await;
        only_the_code_helps(vec![], vec![secret(1)]).await;
        // It still has others.
        only_the_code_helps(vec![secret(1), secret(2)], vec![secret(3)]).await;
    }

    #[tokio::test]
    async fn a_wrong_secret_falls_back_to_the_code() {
        let mut off = [1; 32];
        off[31] ^= 1;
        only_the_code_helps(vec![secret(1)], vec![PairSecret::from_bytes(off)]).await;
    }

    #[tokio::test]
    async fn no_secret_when_the_code_was_refused() {
        let (mut receiver, sender) = pair().await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        code.differ();
        let e = asked.ticket_and_secret().await.unwrap_err();
        assert_eq!(e, Error::Declined);

        // The sender gets none either when the receiver went away.
        let (mut receiver, sender) = pair().await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        drop(receiver.asked().await.unwrap());
        assert!(code.confirm_and_secret(TICKET_TEXT).await.is_err());
    }

    /// The sender of version 1, by hand, up to its nonce or to its proofs.
    async fn sender_by_hand(
        ep: &Endpoint,
        to: EndpointAddr,
        alpn: &[u8],
    ) -> Result<(Connection, SendStream, RecvStream, Session), Error> {
        let receiver = to.id;
        let conn = step(ep.connect(to, alpn)).await?;
        let (mut send, mut recv) = step(conn.open_bi()).await?;
        step(send.write_all(&[1])).await?;
        let fixed = read32(&mut recv).await?;
        let mine = random();
        step(send.write_all(&mine)).await?;
        let session = Session {
            sender: *ep.id().as_bytes(),
            receiver: *receiver.as_bytes(),
            sender_nonce: mine,
            receiver_nonce: read32(&mut recv).await?,
        };
        let right = commitment(&session.sender, &session.receiver, &session.receiver_nonce);
        assert_eq!(right, fixed);
        Ok((conn, send, recv, session))
    }

    fn code_of(s: &Session) -> String {
        code(&s.sender, &s.receiver, &s.sender_nonce, &s.receiver_nonce)
    }

    #[tokio::test]
    async fn a_sender_of_version_1_reaches_a_new_receiver() {
        let mut receiver = visible_knowing("Budi's phone", None, vec![secret(1)])
            .await
            .unwrap();
        let ep = builder().bind().await.unwrap();
        let (conn, mut send, mut recv, session) =
            sender_by_hand(&ep, receiver.addr(), b"srsendd/nearby/1")
                .await
                .unwrap();
        let asked = receiver.asked().await.unwrap();
        assert_eq!(asked.known, None);
        assert_eq!(asked.code, code_of(&session));
        let waiting = tokio::spawn(asked.ticket_and_secret());
        let mut message = vec![2, 0, u8::try_from(TICKET_TEXT.len()).unwrap()];
        message.extend_from_slice(TICKET_TEXT.as_bytes());
        send.write_all(&message).await.unwrap();
        // Nothing but the byte that says it arrived.
        assert_eq!(recv.read_to_end(100).await.unwrap(), [2]);
        conn.close(VarInt::from_u32(0), b"done");
        let (ticket, secret) = waiting.await.unwrap().unwrap();
        assert_eq!(ticket, TICKET_TEXT);
        assert!(secret.is_none());
    }

    /// A receiver by hand up to its nonce. Gives the session.
    async fn receiver_by_hand(ep: &Endpoint) -> (Connection, SendStream, RecvStream, Session) {
        let conn = ep.accept().await.unwrap().await.unwrap();
        let (mut send, mut recv) = conn.accept_bi().await.unwrap();
        let mut hello = [0; 1];
        recv.read_exact(&mut hello).await.unwrap();
        assert_eq!(hello, [1]);
        let mine = random();
        let (sender, receiver) = (*conn.remote_id().as_bytes(), *ep.id().as_bytes());
        let fixed = commitment(&sender, &receiver, &mine);
        send.write_all(&fixed).await.unwrap();
        let session = Session {
            sender,
            receiver,
            sender_nonce: read32(&mut recv).await.unwrap(),
            receiver_nonce: mine,
        };
        send.write_all(&mine).await.unwrap();
        (conn, send, recv, session)
    }

    #[tokio::test]
    async fn a_new_sender_reaches_a_receiver_of_version_1() {
        let alpns = vec![b"srsendd/nearby/1".to_vec()];
        let ep = builder().alpns(alpns).bind().await.unwrap();
        let addr = ep.addr();
        let old = tokio::spawn(async move {
            let (conn, mut send, mut recv, session) = receiver_by_hand(&ep).await;
            // The ticket is the next thing that comes: no proofs before it.
            let mut message = vec![0; 3 + TICKET_TEXT.len()];
            recv.read_exact(&mut message).await.unwrap();
            assert_eq!(message[..3], [2, 0, TICKET_TEXT.len() as u8]);
            assert_eq!(&message[3..], TICKET_TEXT.as_bytes());
            send.write_all(&[2]).await.unwrap();
            conn.closed().await;
            code_of(&session)
        });
        let sender = finder_knowing(None, vec![secret(1)]).await.unwrap();
        let code = sender.ask_at(addr).await.unwrap();
        assert_eq!(code.known, None);
        let shown = code.code.clone();
        assert!(
            code.confirm_and_secret(TICKET_TEXT)
                .await
                .unwrap()
                .is_none()
        );
        assert_eq!(old.await.unwrap(), shown);
    }

    #[tokio::test]
    async fn proofs_of_another_session_or_of_the_receiver_are_not_taken() {
        let known = secret(1);
        for case in ["right", "another session", "the receiver's"] {
            let mut receiver = visible_knowing("Budi's phone", None, vec![known.clone()])
                .await
                .unwrap();
            let ep = builder().bind().await.unwrap();
            let (_conn, mut send, mut recv, session) =
                sender_by_hand(&ep, receiver.addr(), ALPN_2).await.unwrap();
            let mut before = session;
            before.receiver_nonce = random();
            let proof = match case {
                "right" => session.proof(&known.0, Side::Sender),
                "another session" => before.proof(&known.0, Side::Sender),
                _ => session.proof(&known.0, Side::Receiver),
            };
            let mut proofs: [[u8; 32]; MAX_TRUSTED] = std::array::from_fn(|_| random());
            proofs[17] = *proof.as_bytes();
            send.write_all(proofs.as_flattened()).await.unwrap();
            let answer = read32(&mut recv).await.unwrap();
            let right = case == "right";
            let asked = receiver.asked().await.unwrap();
            assert_eq!(asked.known.is_some(), right, "{case}");
            let proved = session.proof(&known.0, Side::Receiver) == answer;
            assert_eq!(proved, right, "{case}");
        }
    }

    /// A receiver without the secret that sends the sender's own proofs back.
    #[tokio::test]
    async fn a_proof_sent_back_to_the_sender_is_not_taken() {
        for at in [0, 31] {
            let ep = builder().alpns(vec![ALPN_2.to_vec()]).bind().await.unwrap();
            let addr = ep.addr();
            let mirror = tokio::spawn(async move {
                let (conn, mut send, mut recv, _) = receiver_by_hand(&ep).await;
                let mut proofs = [[0; 32]; 32];
                recv.read_exact(proofs.as_flattened_mut()).await.unwrap();
                send.write_all(&proofs[at]).await.unwrap();
                conn.closed().await;
            });
            // With a full list every proof is a real one.
            let sender = finder_knowing(None, (0..32).map(secret).collect())
                .await
                .unwrap();
            let code = sender.ask_at(addr).await.unwrap();
            assert_eq!(code.known, None);
            drop(code);
            mirror.await.unwrap();
        }
    }

    #[tokio::test]
    async fn the_proofs_do_not_show_how_many_are_real_or_their_order() {
        let known = vec![secret(1), secret(2), secret(3)];
        let sender = finder_knowing(None, known.clone()).await.unwrap();
        let mut places = BTreeSet::new();
        for _ in 0..50 {
            let session = Session {
                sender: random(),
                receiver: random(),
                sender_nonce: random(),
                receiver_nonce: random(),
            };
            let proofs = sender.proofs(&session);
            assert_eq!(proofs.iter().collect::<BTreeSet<_>>().len(), MAX_TRUSTED);
            for secret in &known {
                let right = session.proof(&secret.0, Side::Sender);
                places.insert(proofs.iter().position(|p| right == *p).unwrap());
            }
        }
        // 150 places of 32: not the same few every time.
        assert!(places.len() > 16, "{places:?}");
    }

    /// Asks until the receiver hears somebody again, and says how long it took.
    async fn ask_after_the_pause(sender: &Finder, addr: EndpointAddr) -> (Code, Duration) {
        let start = Instant::now();
        loop {
            match sender.ask_at(addr.clone()).await {
                Ok(code) => return (code, start.elapsed()),
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
            assert!(start.elapsed() < PAUSE * 3, "nobody is heard any more");
        }
    }

    #[tokio::test]
    async fn wrong_and_broken_proofs_do_not_stop_the_receiver_or_its_pause() {
        let (mut receiver, friend) = pair_knowing(vec![secret(1)], vec![secret(1)]).await;
        let stranger = finder_knowing(None, (100..132).map(secret).collect())
            .await
            .unwrap();
        let (code, _) = ask_after_the_pause(&stranger, receiver.addr()).await;
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (None, None));
        code.differ();
        assert!(asked.ticket().await.is_err());
        let (code, took) = ask_after_the_pause(&stranger, receiver.addr()).await;
        assert!(took > PAUSE / 2, "no pause: {took:?}");
        let asked = receiver.asked().await.unwrap();
        code.differ();
        assert!(asked.ticket().await.is_err());

        // One that leaves in the middle of its proofs. The receiver is quiet
        // already, so it is no new try, and the page never hears of it.
        let ep = builder().bind().await.unwrap();
        let start = Instant::now();
        let (conn, mut send, ..) = loop {
            match sender_by_hand(&ep, receiver.addr(), ALPN_2).await {
                Ok(it) => break it,
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
            assert!(start.elapsed() < PAUSE * 3, "nobody is heard any more");
        };
        send.write_all(&[0; 500]).await.unwrap();
        conn.close(VarInt::from_u32(0), b"");
        let (code, took) = ask_after_the_pause(&friend, receiver.addr()).await;
        assert!(took > PAUSE / 2, "no pause: {took:?}");
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (Some(0), Some(0)));
        hand_over(code, asked).await;
    }

    // ---- The codes a receiver shows ----

    #[test]
    fn after_two_codes_no_new_one_until_the_first_is_old() {
        let shown = Shown::default();
        let start = Instant::now();
        let at = |secs| start + Duration::from_secs(secs);
        assert_eq!(shown.quiet(start), None);
        shown.left(at(0));
        assert_eq!(shown.quiet(at(1)), None);
        shown.left(at(10));
        // Until the first one is old, then there is room for one more.
        assert_eq!(shown.quiet(at(10)), Some(QUIET - Duration::from_secs(10)));
        assert_eq!(
            shown.quiet(at(QUIET.as_secs() - 1)),
            Some(Duration::from_secs(1))
        );
        assert_eq!(shown.quiet(at(QUIET.as_secs())), None);
        shown.left(at(QUIET.as_secs() + 5));
        assert_eq!(
            shown.quiet(at(QUIET.as_secs() + 5)),
            Some(Duration::from_secs(5))
        );
        assert_eq!(shown.quiet(at(3 * QUIET.as_secs())), None);
        // One code of a sender lasts less than the time a shown code counts.
        assert!(QUIET > COMPARE + 2 * STEP);
    }

    /// Somebody between the two has the sender's code fixed for the time to
    /// compare. Every code it gets onto the receiver's screen in that time is
    /// one more try.
    #[tokio::test]
    async fn one_device_gets_few_codes_from_a_receiver_in_one_compare() {
        let (mut receiver, between) = pair().await;
        let addr = receiver.addr();
        let page = tokio::spawn(async move {
            // The page: every request shows its code, then waits for the ticket.
            while let Some(asked) = receiver.asked().await {
                let _ = asked.ticket().await;
            }
        });
        let start = Instant::now();
        let mut codes = BTreeSet::new();
        while start.elapsed() < COMPARE {
            match between.ask_at(addr.clone()).await {
                // It looks at the code and leaves: "gone", no ticket.
                Ok(code) => drop(codes.insert(code.code.clone())),
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
        page.abort();
        assert!(
            (1..=CODES).contains(&codes.len()),
            "{} codes in one compare",
            codes.len()
        );
    }

    /// A device that takes the receiver's nonce knows the code, and can leave
    /// before anything is shown when it is not the one it needs. Each of these
    /// is a try like a code on the screen.
    #[tokio::test]
    async fn a_device_that_leaves_with_the_receivers_nonce_gets_few_tries() {
        let (mut receiver, friend) = pair_knowing(vec![secret(1)], vec![secret(1)]).await;
        let hush = receiver.hush();
        let ep = builder().bind().await.unwrap();
        let start = Instant::now();
        let mut codes = BTreeSet::new();
        while start.elapsed() < COMPARE && receiver.quiet().is_none() {
            match sender_by_hand(&ep, receiver.addr(), ALPN_2).await {
                Ok((conn, _, _, session)) => {
                    codes.insert(code_of(&session));
                    conn.close(VarInt::from_u32(1), b"gone");
                }
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            }
        }
        assert!(
            (1..=CODES).contains(&codes.len()),
            "{} codes known in one compare",
            codes.len()
        );
        // Nothing was on the screen, and the page is told all the same.
        let left = tokio::time::timeout(STEP, hush.began()).await.unwrap();
        assert!(left > COMPARE && left <= QUIET, "{left:?}");
        assert!(receiver.asked.try_recv().is_err(), "a code was shown");
        // A stranger gets no code now. A trusted device is not held up, and
        // its proof is not one more try.
        tokio::time::sleep(PAUSE + Duration::from_millis(500)).await;
        let stranger = finder_knowing(None, vec![secret(2)]).await.unwrap();
        assert!(stranger.ask_at(receiver.addr()).await.is_err());
        let before = receiver.quiet().unwrap();
        let (code, _) = ask_after_the_pause(&friend, receiver.addr()).await;
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (Some(0), Some(0)));
        hand_over(code, asked).await;
        assert!(receiver.quiet().is_some_and(|left| left <= before));
    }

    #[tokio::test]
    async fn a_quiet_receiver_still_lets_a_trusted_device_in() {
        let (mut receiver, friend) = pair_knowing(vec![secret(1)], vec![secret(1)]).await;
        let stranger = finder_knowing(None, vec![secret(2)]).await.unwrap();
        assert!(receiver.quiet().is_none());
        for _ in 0..CODES {
            let (code, _) = ask_after_the_pause(&stranger, receiver.addr()).await;
            let asked = receiver.asked().await.unwrap();
            code.differ();
            assert!(asked.ticket().await.is_err());
        }
        let quiet = receiver.quiet().expect("not quiet after its codes");
        assert!(quiet > COMPARE && quiet <= QUIET, "{quiet:?}");
        // Neither version gets a code now, and the page hears of neither.
        tokio::time::sleep(PAUSE + Duration::from_millis(500)).await;
        assert!(stranger.ask_at(receiver.addr()).await.is_err());
        tokio::time::sleep(PAUSE + Duration::from_millis(500)).await;
        let ep = builder().bind().await.unwrap();
        let old = sender_by_hand(&ep, receiver.addr(), ALPN).await;
        assert!(old.is_err(), "version 1 got a code from a quiet receiver");
        let (code, _) = ask_after_the_pause(&friend, receiver.addr()).await;
        let asked = receiver.asked().await.unwrap();
        assert_eq!((code.known, asked.known), (Some(0), Some(0)));
        hand_over(code, asked).await;
        // A device that shows no code does not count as one.
        assert!(receiver.quiet().is_some_and(|left| left <= quiet));
    }

    /// A device that leaves after it has the sender's nonce knows the code.
    /// Asking it again by itself would give it a second one for one pick.
    #[tokio::test]
    async fn a_device_that_leaves_with_the_nonce_is_not_asked_again() {
        let ep = builder().alpns(vec![ALPN_2.to_vec()]).bind().await.unwrap();
        let (id, addr) = (ep.id(), ep.addr());
        let leaver = tokio::spawn(async move {
            let mut asked = 0;
            while let Ok(Some(incoming)) = tokio::time::timeout(AGAIN * 2, ep.accept()).await {
                let conn = incoming.await.unwrap();
                let (mut send, mut recv) = conn.accept_bi().await.unwrap();
                let mut hello = [0; 1];
                recv.read_exact(&mut hello).await.unwrap();
                send.write_all(&random()).await.unwrap();
                let _ = read32(&mut recv).await.unwrap();
                conn.close(VarInt::from_u32(1), b"gone");
                asked += 1;
            }
            asked
        });
        let mut sender = finder(None).await.unwrap();
        sender.seen.insert(id, ("Budi's phone".to_string(), addr));
        assert!(sender.ask(&id.to_string()).await.is_err());
        assert_eq!(leaver.await.unwrap(), 1);
    }

    #[tokio::test]
    async fn debug_does_not_show_a_secret() {
        let secret = secret(0xAB);
        assert_eq!(format!("{secret:?}"), "PairSecret(..)");
        let (mut receiver, sender) = pair_knowing(vec![secret.clone()], vec![]).await;
        let code = sender.ask_at(receiver.addr()).await.unwrap();
        let asked = receiver.asked().await.unwrap();
        assert!(format!("{asked:?}").contains("fresh: Some(PairSecret(..))"));
        assert!(format!("{code:?}").contains("fresh: Some(PairSecret(..))"));
        // The whole secret, as bytes and as hex: a part of it can come up by chance.
        let fresh = code.fresh.clone().unwrap();
        for text in [
            format!("{receiver:?}"),
            format!("{sender:?}"),
            format!("{asked:?}"),
            format!("{code:?}"),
        ] {
            for bytes in [secret.to_bytes(), fresh.to_bytes()] {
                let hex = data_encoding::HEXLOWER.encode(&bytes);
                assert!(!text.contains(&format!("{bytes:?}")));
                assert!(!text.to_lowercase().contains(&hex));
            }
        }
    }
}
