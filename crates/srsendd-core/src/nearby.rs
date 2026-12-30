//! Nearby: a receiver on the same network is picked from a list, both screens
//! show one code, and the ticket goes over only after the sender said the
//! codes are the same. The transfer itself is the ordinary one.
//!
//! Each side uses an endpoint of its own with a new key, no relay and no port
//! mapping. The receiver announces a name over mDNS while it is [`visible`];
//! the sender only listens. Both use every IPv4 network of the device. Anybody on the network can announce any name, so
//! the name proves nothing: the code does.

use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

use iroh::endpoint::{
    Connection, PortmapperConfig, QuicTransportConfig, RecvStream, SendStream, VarInt, presets,
};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, TransportAddr};
use srsendd_proto::name;
use srsendd_proto::nearby::{
    ALPN, COMPARE_SECS, HELLO, MAX_DEVICES, MAX_TICKET, NONCE, TICKET, code, commitment,
};
use swarm_discovery::{Discoverer, DropGuard, IpClass, Peer};
use tokio::sync::mpsc;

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

// ---- mDNS ------------------------------------------------------------------

/// What mDNS heard: the id of a device as text, and what it said.
type Heard = (String, Peer);

/// The id as mDNS carries it.
fn mdns_id(id: EndpointId) -> String {
    data_encoding::BASE32_NOPAD
        .encode(id.as_bytes())
        .to_ascii_lowercase()
}

/// mDNS on every IPv4 network of this device. With the default route alone a
/// VPN hides the Wi-Fi. With a `name` the addresses of `ep` are announced.
/// Dropping the task ends it.
fn mdns(
    ep: &Endpoint,
    name: Option<String>,
    heard: mpsc::Sender<Heard>,
) -> Result<tokio::task::JoinHandle<()>, Error> {
    let no = |e: &dyn std::fmt::Display| failed("cannot use the local network", e);
    let guard = Discoverer::new_interactive(SERVICE.to_string(), mdns_id(ep.id()))
        .with_ip_class(IpClass::Auto)
        // When nobody reads, what was heard is dropped. It is said again soon.
        .with_callback(move |id, peer| drop(heard.try_send((id.to_string(), peer.clone()))))
        .spawn(&tokio::runtime::Handle::current())
        .map_err(|e| no(&e))?;
    let announce = name.is_some();
    if let Some(name) = name {
        guard
            .set_txt_attribute(NAME.to_string(), Some(name))
            .map_err(|e| no(&e))?;
    }
    let ep = ep.clone();
    Ok(tokio::spawn(async move {
        let mut known = BTreeSet::new();
        let mut networks = None;
        loop {
            // Android does not tell the endpoint that a network came or went,
            // and a hotspot that is switched on is no news to the app either.
            let here = local_v4().await;
            if networks
                .replace(here.clone())
                .is_some_and(|before| before != here)
            {
                ep.network_change().await;
            }
            let now: BTreeSet<SocketAddr> = ep.addr().ip_addrs().copied().collect();
            if now != known {
                follow(&guard, &known, &now, announce);
                known = now;
            }
            tokio::time::sleep(LOOK).await;
        }
    }))
}

/// The IPv4 addresses the system has now, asked from the system itself.
async fn local_v4() -> BTreeSet<Ipv4Addr> {
    let state = netwatch::interfaces::State::new().await;
    let all = state.interfaces.values().flat_map(|i| i.addrs());
    all.filter_map(|net| match net.addr() {
        IpAddr::V4(ip) if !ip.is_loopback() => Some(ip),
        _ => None,
    })
    .collect()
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
    _follow: Follow,
}

/// Announces this device under `name` on the local network. `changes` is
/// how a front end says that the network changed.
pub async fn visible(name: &str, changes: Option<&NetworkChanges>) -> Result<Visible, Error> {
    let name = name::device(name).unwrap_or_else(|| crate::device_name().to_string());
    let ep = builder()
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await
        .map_err(|e| failed("cannot open the network", e))?;
    // A receiver does not look at what the others say.
    let mdns = mdns(&ep, Some(name), mpsc::channel(1).0)?;
    let (tx, asked) = mpsc::channel(1);
    let task = tokio::spawn(listen(ep.clone(), tx));
    Ok(Visible {
        _follow: endpoint::follow(&ep, changes),
        ep,
        asked,
        task,
        mdns,
    })
}

impl Visible {
    /// The next sender that picked this device and agreed on a code with it.
    /// `None` when the announcement has ended.
    pub async fn asked(&mut self) -> Option<Asked> {
        self.asked.recv().await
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
async fn listen(ep: Endpoint, tx: mpsc::Sender<Asked>) {
    let busy = Arc::new(AtomicBool::new(false));
    while let Some(incoming) = ep.accept().await {
        if busy.swap(true, SeqCst) {
            incoming.refuse();
            continue;
        }
        let (ep, tx, busy) = (ep.clone(), tx.clone(), busy.clone());
        tokio::spawn(async move {
            let free = Free(busy.clone());
            let agreed = async {
                let conn = step(incoming.accept().map_err(lost)?).await?;
                agree_as_receiver(&ep, conn).await
            };
            match agreed.await {
                Ok((code, conn, recv, send)) => {
                    let asked = Asked {
                        code,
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

/// Lets the next sender in when it is dropped.
#[derive(Debug)]
struct Free(Arc<AtomicBool>);

impl Drop for Free {
    fn drop(&mut self) {
        self.0.store(false, SeqCst);
    }
}

async fn agree_as_receiver(
    ep: &Endpoint,
    conn: Connection,
) -> Result<(String, Connection, RecvStream, SendStream), Error> {
    let (mut send, mut recv) = step(conn.accept_bi()).await?;
    let mut hello = [0; 1];
    step(recv.read_exact(&mut hello)).await?;
    if hello[0] != HELLO {
        return Err(Error::Failed("not a nearby request".to_string()));
    }
    let (sender, receiver) = (conn.remote_id(), ep.id());
    let mine = random();
    // The nonce is fixed before the sender's is seen, and shown after.
    let fixed = commitment(sender.as_bytes(), receiver.as_bytes(), &mine);
    step(send.write_all(&fixed)).await?;
    let theirs = read32(&mut recv).await?;
    step(send.write_all(&mine)).await?;
    let code = code(sender.as_bytes(), receiver.as_bytes(), &theirs, &mine);
    Ok((code, conn, recv, send))
}

/// A sender that picked this device. Show [`Asked::code`], then wait for the ticket.
#[derive(Debug)]
pub struct Asked {
    /// The four digits to compare with the sender's screen.
    pub code: String,
    conn: Connection,
    recv: RecvStream,
    send: SendStream,
    free: Free,
}

impl Asked {
    /// The ticket, once the sender said the codes are the same. An error when
    /// it said they differ, went away or took too long: nothing was received.
    pub async fn ticket(mut self) -> Result<String, Error> {
        let got = tokio::time::timeout(COMPARE + STEP, read_ticket(&mut self.recv)).await;
        let ticket = match got {
            Ok(Ok(ticket)) => ticket,
            Ok(Err(e)) => return self.refused(e).await,
            Err(_) => {
                let e = Error::Failed("the sender did not confirm the code in time".to_string());
                return self.refused(e).await;
            }
        };
        // The sender waits for this byte before it says the ticket arrived.
        let _ = step(self.send.write_all(&[TICKET])).await;
        let _ = self.send.finish();
        let _ = tokio::time::timeout(STEP, self.conn.closed()).await;
        Ok(ticket)
    }

    async fn refused(self, e: Error) -> Result<String, Error> {
        self.conn.close(VarInt::from_u32(1), b"no ticket");
        let free = self.free;
        // The door opens again after a pause, without making the page wait.
        tokio::spawn(async move {
            tokio::time::sleep(PAUSE).await;
            drop(free);
        });
        Err(e)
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
    let ep = builder()
        .bind()
        .await
        .map_err(|e| failed("cannot open the network", e))?;
    let (tx, heard) = mpsc::channel(64);
    let mdns = mdns(&ep, None, tx)?;
    Ok(Finder {
        _follow: endpoint::follow(&ep, changes),
        ep,
        heard,
        mdns,
        seen: BTreeMap::new(),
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
    pub async fn ask(&mut self, id: &str) -> Result<Code, Error> {
        let first = match self.addr_of(id) {
            Some(addr) => self.ask_at(addr).await,
            None => Err(Error::Failed("that device is gone".to_string())),
        };
        let Err(first) = first else { return first };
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

    fn addr_of(&self, id: &str) -> Option<EndpointAddr> {
        let found = self.seen.iter().find(|(seen, _)| seen.to_string() == id);
        found.map(|(_, (_, addr))| addr.clone())
    }

    async fn ask_at(&self, addr: EndpointAddr) -> Result<Code, Error> {
        let receiver = addr.id;
        let conn = step(self.ep.connect(addr, ALPN)).await?;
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
        Ok(Code {
            code: code(sender.as_bytes(), receiver.as_bytes(), &mine, &theirs),
            conn,
            send,
            recv,
            since: Instant::now(),
        })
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
    conn: Connection,
    send: SendStream,
    recv: RecvStream,
    since: Instant,
}

impl Code {
    /// The person said the codes are the same: hands the ticket over. After
    /// the time to compare, or when the receiver is gone, nothing is sent.
    pub async fn confirm(mut self, ticket: &str) -> Result<(), Error> {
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
        Ok(())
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
}
