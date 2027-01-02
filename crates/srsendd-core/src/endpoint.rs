//! Setup of the local endpoint and the things around it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iroh::endpoint::PortmapperConfig;
use iroh::endpoint::{
    BindOpts, Connection, LocalTransportAddr, PathEvent, QuicTransportConfig, VarInt, presets,
};
use iroh::{Endpoint, EndpointAddr, RelayConfig, RelayMap, RelayMode, RelayUrl, TransportAddr};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use reliakit_timeout::Timeout;
use srsendd_proto::limits::ALPN;
use tokio_stream::StreamExt;

use crate::error::{Error, failed};
use crate::event::{Event, Path, Sink, Warned};

/// Which relays to use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Relay {
    /// The srsendd relays only.
    #[default]
    Default,
    /// The srsendd relays, with n0's public relays if neither answers.
    N0,
    /// No relay: only direct connections.
    Off,
    /// One relay at this URL.
    Url(String),
}

/// Ways to find the other side that need no relay and no ticket address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Network {
    /// Announce and look up devices on the local network (mDNS). Off by default.
    pub mdns: bool,
    /// Ask the router to open a port (UPnP, NAT-PMP, PCP).
    pub port_mapping: bool,
}

impl Default for Network {
    fn default() -> Self {
        Self {
            mdns: false,
            port_mapping: true,
        }
    }
}

/// A way for a front end to say that the network changed (Wi-Fi to mobile
/// data, a new address). iroh sees that by itself on most systems, not on
/// Android, where only the platform's connectivity callback knows.
#[derive(Debug, Clone)]
pub struct NetworkChanges(Arc<tokio::sync::watch::Sender<u64>>);

impl NetworkChanges {
    /// A hook nobody has used yet.
    #[must_use]
    pub fn new() -> Self {
        Self(Arc::new(tokio::sync::watch::channel(0).0))
    }

    /// Tells every transfer that holds this hook that the network changed.
    pub fn changed(&self) {
        self.0.send_modify(|n| *n = n.wrapping_add(1));
    }

    /// Hears every change reported from now on.
    pub(crate) fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.0.subscribe()
    }
}

impl Default for NetworkChanges {
    fn default() -> Self {
        Self::new()
    }
}

/// Passes network changes to an endpoint until dropped.
#[derive(Debug)]
pub(crate) struct Follow(Option<tokio::task::JoinHandle<()>>);

impl Drop for Follow {
    fn drop(&mut self) {
        if let Some(task) = self.0.take() {
            task.abort();
        }
    }
}

/// Tells `ep` about every change the front end reports.
pub(crate) fn follow(ep: &Endpoint, changes: Option<&NetworkChanges>) -> Follow {
    let Some(changes) = changes else {
        return Follow(None);
    };
    let mut seen = changes.0.subscribe();
    let ep = ep.clone();
    Follow(Some(tokio::spawn(async move {
        while seen.changed().await.is_ok() {
            ep.network_change().await;
        }
    })))
}

/// Whether an address is on a network of this device's own (a home or office
/// network, a hotspot, a link-local address) and not on the internet.
pub(crate) fn is_local(addr: &std::net::IpAddr) -> bool {
    match addr {
        std::net::IpAddr::V4(a) => a.is_private() || a.is_link_local() || a.is_loopback(),
        std::net::IpAddr::V6(a) => {
            let first = a.segments()[0];
            a.is_loopback()
                || (first & 0xfe00) == 0xfc00 // unique local, fc00::/7
                || (first & 0xffc0) == 0xfe80 // link local, fe80::/10
        }
    }
}

/// Whether the far end of a direct path is on the same link as our end of it.
/// A global IPv6 address is not private, yet two devices on one Wi-Fi network
/// share its /64 prefix and talk straight through the router, never over the
/// internet. `local` is our side of the path, when the system tells it.
pub(crate) fn on_same_link(local: Option<std::net::IpAddr>, remote: &std::net::IpAddr) -> bool {
    match (local, remote) {
        (Some(std::net::IpAddr::V6(ours)), std::net::IpAddr::V6(theirs)) => {
            ours.segments()[..4] == theirs.segments()[..4]
        }
        _ => false,
    }
}

/// Per-stream receive window. The QUIC default limits throughput as soon as the
/// round trip is long.
const STREAM_WINDOW: u32 = 8_000_000;

/// The provider iroh would use, with ChaCha20-Poly1305 first among the TLS 1.3
/// cipher suites. AES-128 stays in the list: QUIC protects its first packets
/// with it. The key exchange order is untouched.
fn chacha_first() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    let base = iroh::tls::default_provider();
    let mut suites = base.cipher_suites.clone();
    suites.sort_by_key(|s| s.suite() != rustls::CipherSuite::TLS13_CHACHA20_POLY1305_SHA256);
    std::sync::Arc::new(rustls::crypto::CryptoProvider {
        cipher_suites: suites,
        ..(*base).clone()
    })
}
/// The relays used unless another one is named: Jakarta and Singapore. iroh
/// takes the nearest one that answers.
///
/// The list is the one a version 2 ticket stands for when it sets the
/// default relays flag, so it lives in the ticket format and not here.
const OUR_RELAYS: [&str; 2] = srsendd_proto::ticket::DEFAULT_RELAYS;
/// How long to wait for a relay before falling back, and how long a sender
/// waits before showing the ticket anyway, so that it also works without
/// internet. Where UDP is blocked, iroh needs just over 3 s to settle on a
/// relay that works, so this has to be longer than that.
const RELAY_WAIT: Duration = Duration::from_secs(5);

/// The relays to start with, and those to add if they do not answer.
#[derive(Clone)]
pub(crate) struct Relays {
    mode: RelayMode,
    fallback: Option<RelayMap>,
    /// Our own relays, all of which go into a ticket.
    ours: Vec<RelayUrl>,
    network: Network,
    /// No direct paths: only a relay can carry anything.
    pub(crate) relay_only: bool,
    /// Tests switch LAN discovery off, so that only the ticket's addresses
    /// are dialled.
    #[cfg(test)]
    pub(crate) no_lookup: bool,
    /// Binds to this address alone: an endpoint that dials the sender on one
    /// network of this device stays on that network, whatever other paths
    /// there are. Tests also use it: with the sender on IPv4 and the receiver
    /// on IPv6 the two cannot reach each other but through what the test
    /// puts between them.
    pub(crate) only: Option<std::net::IpAddr>,
    /// Tests make the wait for a receiver that went away short.
    #[cfg(test)]
    pub(crate) resume_wait: Option<Duration>,
}

impl Relays {
    fn choose(relay: &Relay, ours: &[&str], n0: RelayMap) -> Result<Self, Error> {
        let parse = |url: &str| {
            url.parse::<RelayUrl>()
                .map_err(|e| failed("bad relay URL", e))
        };
        let custom = |urls: &[RelayUrl]| RelayMode::Custom(urls.iter().cloned().collect());
        let (mode, fallback, ours) = match relay {
            Relay::Default | Relay::N0 => {
                let ours = ours
                    .iter()
                    .map(|url| parse(url))
                    .collect::<Result<Vec<_>, _>>()?;
                let fallback = (*relay == Relay::N0).then_some(n0);
                (custom(&ours), fallback, ours)
            }
            Relay::Off => (RelayMode::Disabled, None, Vec::new()),
            Relay::Url(url) => (custom(&[parse(url)?]), None, Vec::new()),
        };
        Ok(Self {
            mode,
            fallback,
            ours,
            network: Network::default(),
            relay_only: false,
            #[cfg(test)]
            no_lookup: false,
            only: None,
            #[cfg(test)]
            resume_wait: None,
        })
    }

    /// The srsendd relays first for [`Relay::Default`], else what was asked.
    /// The same relays without direct paths, or `None` with relays off.
    pub(crate) fn relayed(&self) -> Option<Self> {
        (self.mode != RelayMode::Disabled).then(|| Self {
            relay_only: true,
            ..self.clone()
        })
    }

    /// The same without any relay, for addresses on a network of this
    /// device, bound to the address `from` of this device if there is one.
    pub(crate) fn local(&self, from: Option<std::net::IpAddr>) -> Self {
        Self {
            only: from,
            mode: RelayMode::Disabled,
            fallback: None,
            ours: Vec::new(),
            relay_only: false,
            // Nothing is asked of a router for an endpoint that only dials
            // an address on this network.
            network: Network {
                mdns: false,
                port_mapping: false,
            },
            #[cfg(test)]
            no_lookup: self.no_lookup,
            #[cfg(test)]
            resume_wait: self.resume_wait,
        }
    }

    /// Whether the two sides look for each other on the local network after
    /// an accepted transfer lost its connection, see [`crate::again`].
    pub(crate) fn finds_again(&self) -> bool {
        #[cfg(test)]
        if self.no_lookup {
            return false;
        }
        !self.relay_only
    }

    pub(crate) fn of(relay: &Relay, network: Network) -> Result<Self, Error> {
        let mut relays = Self::choose(relay, &OUR_RELAYS, RelayMode::Default.relay_map())?;
        relays.network = network;
        Ok(relays)
    }
}

/// Binds an endpoint. A sender listens and announces itself on the LAN; a
/// receiver only looks. `port` fixes the UDP port instead of a random one.
pub(crate) async fn bind(
    relays: &Relays,
    sender: bool,
    port: Option<u16>,
) -> Result<Endpoint, Error> {
    // A sender accepts one control stream and no data; a receiver the reverse.
    let (bidi, uni): (u32, u32) = if sender { (1, 0) } else { (0, 1) };
    // Nobody asks the other side to answer less often: noq 1.7.0 writes that
    // request into a packet without looking at the room left, and the program
    // then ends by itself now and then (n0-computer/noq#957). It made a
    // browser that receives faster, so turn it on again, here and in the
    // browser engine, when noq has a fix and the two tests that cut the
    // direct path run 150 times with it, six at a time, without one abort.
    let transport = QuicTransportConfig::builder()
        .ack_frequency_config(None)
        .stream_receive_window(VarInt::from_u32(STREAM_WINDOW))
        .max_concurrent_bidi_streams(VarInt::from_u32(bidi))
        .max_concurrent_uni_streams(VarInt::from_u32(uni))
        .build();
    let mut builder = Endpoint::builder(presets::Minimal)
        .relay_mode(relays.mode.clone())
        .transport_config(transport);
    // A receiver is the TLS client and so decides the cipher: ChaCha20 first,
    // the same as the browser, which has no AES hardware to use.
    if !sender {
        builder = builder.crypto_provider(chacha_first());
    }
    if relays.network.mdns && !relays.relay_only {
        builder = builder.address_lookup(
            MdnsAddressLookup::builder()
                .service_name("srsendd")
                .advertise(sender),
        );
    }
    if !relays.network.port_mapping {
        builder = builder.portmapper_config(PortmapperConfig::Disabled);
    }
    if sender {
        builder = builder.alpns(vec![ALPN.to_vec()]);
    }
    #[cfg(test)]
    if relays.no_lookup {
        builder = builder.clear_address_lookup();
    }
    if relays.relay_only {
        builder = builder.clear_ip_transports();
    }
    let port = match relays.only {
        Some(ip) => {
            let addr = std::net::SocketAddr::new(ip, port.unwrap_or(0));
            builder = builder
                .clear_ip_transports()
                .bind_addr(addr.to_string())
                .map_err(|e| failed("bad address", e))?;
            None
        }
        None => port,
    };
    if let Some(port) = port {
        let bad = |e| failed("bad port", e);
        // Without IPv6 on this machine only the IPv4 socket has to work.
        let has_ipv6 = std::net::UdpSocket::bind("[::]:0").is_ok();
        builder = builder
            .clear_ip_transports()
            .bind_addr(format!("0.0.0.0:{port}"))
            .map_err(bad)?
            .bind_addr_with_opts(
                format!("[::]:{port}"),
                BindOpts::default().set_is_required(has_ipv6),
            )
            .map_err(bad)?;
    }
    builder.bind().await.map_err(|e| match port {
        Some(port) => failed(
            &format!("cannot use UDP port {port} (is it already in use?)"),
            e,
        ),
        None => failed("cannot open the network", e),
    })
}

/// Whether a relay connection comes up within `patience`.
async fn online_within(ep: &Endpoint, patience: Duration) -> bool {
    let millis = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
    let deadline = Timeout::new(millis(patience)).start(0);
    let since = Instant::now();
    loop {
        let left = deadline.remaining(millis(since.elapsed()));
        if left == 0 {
            return false;
        }
        let online = tokio::time::timeout(Duration::from_millis(left), ep.online());
        if online.await.is_ok() {
            return true;
        }
    }
}

const NO_RELAY: &str = "the srsendd relays did not answer: only direct connections \
                        work (--relay n0 also allows n0's public relays)";

fn silent(events: &Sink) {
    let _ = events.send(Event::Debug(
        "the srsendd relays did not answer: using the n0 relays".to_string(),
    ));
}

/// Adds the fallback relays to a receiver if the first choice stays silent. It
/// only needs them to help with a direct path: the sender's relay is in the
/// ticket.
pub(crate) async fn fall_back(ep: &Endpoint, relays: &Relays, events: &Sink) {
    let Some(others) = &relays.fallback else {
        return;
    };
    if online_within(ep, RELAY_WAIT).await {
        return;
    }
    silent(events);
    for config in others.relays::<Vec<Arc<RelayConfig>>>() {
        ep.insert_relay(config.url.clone(), config).await;
    }
}

/// Binds a sender's endpoint and waits until it has addresses worth putting in
/// a ticket.
pub(crate) async fn listen(
    relays: &Relays,
    port: Option<u16>,
    events: &Sink,
) -> Result<Endpoint, Error> {
    let mut ep = bind(relays, true, port).await?;
    if relays.mode == RelayMode::Disabled {
        for _ in 0..40 {
            if ep.addr().ip_addrs().next().is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    } else if !online_within(&ep, RELAY_WAIT).await {
        if let Some(others) = &relays.fallback {
            silent(events);
            // A new endpoint with the whole n0 set lets iroh choose among them as it
            // does by itself. Added one by one, the first to connect would win.
            ep.close().await;
            let others = Relays {
                mode: RelayMode::Custom(others.clone()),
                fallback: None,
                ours: Vec::new(),
                network: relays.network,
                relay_only: relays.relay_only,
                #[cfg(test)]
                no_lookup: relays.no_lookup,
                only: relays.only,
                #[cfg(test)]
                resume_wait: relays.resume_wait,
            };
            ep = bind(&others, true, port).await?;
            online_within(&ep, RELAY_WAIT).await;
        } else if !relays.ours.is_empty() {
            let _ = events.send(Event::Warning(Warned::NoRelay, NO_RELAY.to_string()));
        }
    }
    for url in ep.addr().relay_urls() {
        let _ = events.send(Event::Debug(format!("relay: {url}")));
    }
    Ok(ep)
}

/// What goes into the ticket. An endpoint listens on one relay at a time and
/// moves to another if that one dies, so the ticket names all of ours and the
/// receiver finds it on either.
pub(crate) fn address(ep: &Endpoint, relays: &Relays) -> EndpointAddr {
    let addr = ep.addr();
    // After the fallback to n0 ours are not in use. Without a fallback they are
    // named even when none answered yet: one may still come up.
    if relays.fallback.is_some() && !addr.relay_urls().any(|url| relays.ours.contains(url)) {
        return addr;
    }
    relays
        .ours
        .iter()
        .fold(addr, |addr, url| addr.with_relay_url(url.clone()))
}

/// The route told last: the kind of path and, for a direct one, whether it
/// stays on a local network.
#[derive(Default)]
struct Route(Option<(Path, Option<bool>)>);

impl Route {
    /// What to tell about the path selected now; nothing when the route is the same.
    fn follow(&mut self, theirs: &TransportAddr, ours: &LocalTransportAddr) -> Vec<Event> {
        let path = if theirs.is_relay() {
            Path::Relay
        } else {
            Path::Direct
        };
        let mine = match ours {
            LocalTransportAddr::Ip(ip) => *ip,
            _ => None,
        };
        let local = match theirs {
            TransportAddr::Ip(ip) => Some(is_local(&ip.ip()) || on_same_link(mine, &ip.ip())),
            _ => None,
        };
        let before = self.0.replace((path, local));
        let mut news = Vec::new();
        if before.map(|b| b.0) != Some(path) {
            news.push(Event::Path(path));
        }
        if let Some(local) = local
            && before != Some((path, Some(local)))
        {
            news.push(Event::PeerNetwork { local });
        }
        news
    }
}

/// Reports the selected path now and whenever the route changes.
pub(crate) fn watch_path(conn: &Connection, events: Sink) -> tokio::task::JoinHandle<()> {
    // Subscribe before the snapshot so that nothing is missed.
    let mut changes = conn.path_events();
    let mut route = Route::default();
    if let Some(p) = conn.paths().iter().find(|p| p.is_selected()) {
        for event in route.follow(p.remote_addr(), p.local_addr()) {
            let _ = events.send(event);
        }
    }
    tokio::spawn(async move {
        while let Some(change) = changes.next().await {
            if let PathEvent::Selected {
                remote_addr,
                local_addr,
                ..
            } = change
            {
                for event in route.follow(&remote_addr, &local_addr) {
                    let _ = events.send(event);
                }
            }
        }
    })
}

/// How often the addresses of this device are read while data moves.
const ADDRESS_LOOK: Duration = Duration::from_secs(2);
/// After the addresses of this device changed, a connection on which nothing
/// arrives for this long is taken for lost. QUIC alone would say so after 30 s.
/// Longer than the 5 s after which an idle path is pinged, so that a session
/// that is well and only has nothing to send is not cut when some other
/// interface of the device changes.
const MOVED_QUIET: Duration = Duration::from_secs(8);

/// Returns when the front end says that the network changed. Never without
/// such a front end.
pub(crate) async fn changed(changes: &mut Option<tokio::sync::watch::Receiver<u64>>) {
    let heard = match changes {
        Some(changes) => changes.changed().await.is_ok(),
        None => false,
    };
    if !heard {
        std::future::pending::<()>().await;
    }
}

/// Returns once the addresses of this device changed while `data` was set and
/// nothing arrived on `conn` for [`MOVED_QUIET`] after that: this device, or
/// both, moved to another network, and the other end is not where it was.
/// Never without a change of addresses: a weak link is left to QUIC.
pub(crate) async fn moved_away(
    conn: &Connection,
    data: impl Fn() -> bool,
    mut changes: Option<tokio::sync::watch::Receiver<u64>>,
) {
    let mut here = crate::nearby::local_v4().await;
    loop {
        tokio::select! {
            () = tokio::time::sleep(ADDRESS_LOOK) => {}
            () = changed(&mut changes) => {}
        }
        let now = crate::nearby::local_v4().await;
        if now == here {
            continue;
        }
        here = now;
        // Before the offer is accepted a lost connection ends the receive.
        if !data() {
            continue;
        }
        let before = conn.stats().udp_rx.bytes;
        tokio::time::sleep(MOVED_QUIET).await;
        if conn.stats().udp_rx.bytes == before {
            return;
        }
    }
}

/// Returns once the selected path of `conn` is a direct one, and never if it
/// does not become one. Says nothing to anybody.
pub(crate) async fn direct(conn: &Connection) {
    // Subscribe before the snapshot so that nothing is missed.
    let mut changes = conn.path_events();
    let now = conn
        .paths()
        .iter()
        .any(|p| p.is_selected() && !p.remote_addr().is_relay());
    if now {
        return;
    }
    while let Some(change) = changes.next().await {
        if let PathEvent::Selected { remote_addr, .. } = change
            && !remote_addr.is_relay()
        {
            return;
        }
    }
    std::future::pending().await
}

/// Where resume state is kept: `SRSENDD_DATA_DIR`, else the platform's per-user
/// data directory.
pub fn data_dir() -> Result<PathBuf, Error> {
    let var = |name: &str| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    if let Some(dir) = var("SRSENDD_DATA_DIR") {
        return Ok(dir);
    }
    let base = if cfg!(windows) {
        var("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        var("XDG_DATA_HOME")
            .filter(|p| p.is_absolute())
            .or_else(|| var("HOME").map(|h| h.join(".local/share")))
    };
    base.map(|b| b.join("srsendd")).ok_or_else(|| {
        Error::Failed("no home directory: set SRSENDD_DATA_DIR for the resume state".to_string())
    })
}

/// What a computer calls itself when nobody chose a name: what kind of
/// computer it is. Not the host name and not the account: those often hold
/// the owner's name.
pub fn device_name() -> &'static str {
    if cfg!(windows) {
        "Windows computer"
    } else if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(target_os = "linux") {
        "Linux computer"
    } else {
        "Computer"
    }
}

/// How long the end of a complete transfer waits for its endpoints to close.
/// A closed connection is kept for three timeouts of its slowest path, which
/// is half a minute after a relay with a queue. Both sides have said all they
/// had to say by then, so nothing is lost when the wait is cut. After a
/// stop, a cancel or an error the close is not cut: it may still carry the word.
pub(crate) const END_CLOSE: Duration = Duration::from_secs(2);

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use iroh_relay::server::{RelayConfig as ServerRelay, Server, ServerConfig};
    use tokio::sync::{mpsc, watch};

    use super::*;
    use crate::error::Error;
    use crate::event::Done;
    use crate::recv::{ReceiveConfig, receive_on};
    use crate::send::{Content, SendConfig, send_on};

    /// The terminal screen and the Android app build their configuration from
    /// `Network::default()`, so this is what they do.
    #[test]
    fn local_network_discovery_is_off_by_default() {
        let network = Network::default();
        assert!(!network.mdns);
        assert!(network.port_mapping);
    }

    /// A relay on loopback, over plain HTTP and without QUIC, which to the
    /// endpoint looks like a network that blocks UDP.
    async fn relay_server() -> (Server, String) {
        let mut config = ServerConfig::default();
        config.relay = Some(ServerRelay::new((Ipv4Addr::LOCALHOST, 0)));
        let server = Server::spawn(config).await.unwrap();
        let url = format!("http://{}/", server.http_addr().unwrap());
        (server, url)
    }

    /// An address where nothing listens.
    fn dead() -> String {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}/", socket.local_addr().unwrap())
    }

    /// The relays the endpoint ends up on, those a ticket would name, and what
    /// it said.
    async fn settle(relays: Relays) -> (Vec<String>, Vec<String>, String) {
        let (events, mut inbox) = mpsc::unbounded_channel();
        let ep = listen(&relays, None, &events).await.unwrap();
        let urls = ep.addr().relay_urls().map(ToString::to_string).collect();
        let ticket = address(&ep, &relays)
            .relay_urls()
            .map(ToString::to_string)
            .collect();
        ep.close().await;
        drop(events);
        let mut said = String::new();
        while let Some(Event::Debug(line) | Event::Warning(_, line)) = inbox.recv().await {
            said.push_str(&line);
        }
        (urls, ticket, said)
    }

    fn map(url: &str) -> RelayMap {
        RelayMap::from(url.parse::<RelayUrl>().unwrap())
    }

    fn sorted(mut urls: Vec<String>) -> Vec<String> {
        urls.sort();
        urls
    }

    /// Jakarta and Singapore stand in as two local relays, with n0 behind.
    async fn one_of_ours_down(down: usize) {
        let (_up, up) = relay_server().await;
        let (_n0, n0) = relay_server().await;
        let mut ours = [up.clone(), up.clone()];
        ours[down] = dead();
        let list = [ours[0].as_str(), ours[1].as_str()];
        let relays = Relays::choose(&Relay::N0, &list, map(&n0)).unwrap();
        let (urls, ticket, said) = settle(relays).await;
        assert_eq!(urls, [up]);
        assert!(!said.contains("did not answer"), "{said}");
        // The ticket still names both, in case the other comes back.
        assert_eq!(sorted(ticket), sorted(ours.to_vec()));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn jakarta_down_leaves_singapore() {
        one_of_ours_down(0).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn singapore_down_leaves_jakarta() {
        one_of_ours_down(1).await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn by_default_n0_is_not_used_when_both_of_ours_are_down() {
        let (_n0, n0) = relay_server().await;
        let list = [dead(), dead()];
        let list = [list[0].as_str(), list[1].as_str()];
        let relays = Relays::choose(&Relay::Default, &list, map(&n0)).unwrap();
        let (urls, ticket, said) = settle(relays).await;
        assert_eq!(urls, Vec::<String>::new());
        // Ours stay in the ticket, in case one comes up.
        assert_eq!(sorted(ticket), sorted(list.map(String::from).to_vec()));
        assert!(said.contains("--relay n0"), "{said}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn both_of_ours_down_falls_back_to_n0_when_asked() {
        let (_n0, n0) = relay_server().await;
        let list = [dead(), dead()];
        let list = [list[0].as_str(), list[1].as_str()];
        let relays = Relays::choose(&Relay::N0, &list, map(&n0)).unwrap();
        let (urls, ticket, said) = settle(relays).await;
        assert_eq!(urls, std::slice::from_ref(&n0));
        assert_eq!(ticket, [n0]);
        assert!(said.contains("did not answer"), "{said}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_receiver_adds_the_fallback_when_ours_are_silent() {
        let (_n0, n0) = relay_server().await;
        let relays = Relays::choose(&Relay::N0, &[&dead()], map(&n0)).unwrap();
        let ep = bind(&relays, false, None).await.unwrap();
        let (events, _inbox) = mpsc::unbounded_channel();
        fall_back(&ep, &relays, &events).await;
        assert!(online_within(&ep, RELAY_WAIT).await);
        ep.close().await;
    }

    /// A running receiver of a ticket, and what it reports.
    struct Receiving {
        out: std::path::PathBuf,
        done: tokio::task::JoinHandle<Result<Done, Error>>,
        events: mpsc::UnboundedReceiver<Event>,
        stop: watch::Sender<bool>,
    }

    /// A folder in the temporary folder with nothing in it. A process id comes
    /// back, and a receiver does not overwrite: next to a file an earlier run
    /// left, the new one gets another name and the test would read the old one.
    fn empty_folder(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_receiver_in_a_test_starts_from_an_empty_folder() {
        let name = format!("srsendd-core-{}-left", std::process::id());
        let out = std::env::temp_dir().join(&name).join("out");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("big.bin"), b"from an earlier run").unwrap();
        let dir = empty_folder(&name);
        assert!(!dir.exists());
    }

    fn receiving(relays: Relays, ticket: String) -> Receiving {
        receiving_with(relays, ticket, None)
    }

    /// A receiver that runs `at_ready` at the moment a direct connection is
    /// ready, before it does anything with it.
    fn receiving_with(
        relays: Relays,
        ticket: String,
        at_ready: Option<crate::recv::Hook>,
    ) -> Receiving {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let dir = empty_folder(&format!(
            "srsendd-core-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        let out = dir.join("out");
        let config = ReceiveConfig {
            ticket,
            out: out.clone(),
            data: dir.join("data"),
            relay: Relay::Default,
            network: Network::default(),
            changes: None,
            at_ready,
            name: Some("A receiver".to_string()),
        };
        let (sink, events) = mpsc::unbounded_channel();
        let (stop, stopped) = watch::channel(false);
        let done = tokio::spawn(receive_on(relays, config, sink, stopped));
        Receiving {
            out,
            done,
            events,
            stop,
        }
    }

    /// A running sender of a text.
    struct Sending {
        done: tokio::task::JoinHandle<Result<Done, Error>>,
        ticket: String,
        /// The relay it listens on, empty without one.
        home: String,
        _events: mpsc::UnboundedReceiver<Event>,
        stop: watch::Sender<bool>,
    }

    async fn sending(relays: Relays) -> Sending {
        sending_on(relays, None).await
    }

    async fn sending_on(relays: Relays, port: Option<u16>) -> Sending {
        let config = SendConfig {
            release: Default::default(),
            hold: Default::default(),
            content: Content::Text("hello".to_string()),
            relay: Relay::Default,
            port,
            network: Network::default(),
            changes: None,
            name: Some("A sender".to_string()),
        };
        let (sink, mut events) = mpsc::unbounded_channel();
        let (stop, stopped) = watch::channel(false);
        let done = tokio::spawn(send_on(relays, config, sink, stopped));
        let mut home = String::new();
        loop {
            match events.recv().await.unwrap() {
                Event::Debug(line) => {
                    if let Some(url) = line.strip_prefix("relay: ") {
                        home = url.to_string();
                    }
                }
                Event::Ticket { ticket, .. } => {
                    return Sending {
                        done,
                        ticket,
                        home,
                        _events: events,
                        stop,
                    };
                }
                _ => {}
            }
        }
    }

    fn relay_only(list: &[&str]) -> Relays {
        let mut relays = Relays::choose(&Relay::Default, list, RelayMap::empty()).unwrap();
        relays.relay_only = true;
        relays
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_sender_that_answers_is_not_dialled_a_second_way() {
        let (_up, url) = relay_server().await;
        let sender = sending(relay_only(&[&url])).await;
        let mut receiver = receiving(relay_only(&[&url]), sender.ticket.clone());
        while let Some(event) = receiver.events.recv().await {
            match event {
                Event::ViaRelay | Event::Waiting { .. } => panic!("{event:?}"),
                Event::Offer { reply, .. } => reply.send(true).unwrap(),
                _ => {}
            }
        }
        receiver.done.await.unwrap().unwrap();
        sender.done.await.unwrap().unwrap();
    }

    /// `recv` starts right after the sender's relay died, before the sender has
    /// moved. One command must be enough.
    #[tokio::test(flavor = "multi_thread")]
    async fn one_recv_follows_the_sender_to_the_other_relay() {
        let (first, first_url) = relay_server().await;
        let (second, second_url) = relay_server().await;
        let list = [first_url.as_str(), second_url.as_str()];
        let sender = sending(relay_only(&list)).await;
        let _survivor = if sender.home == first_url {
            first.shutdown().await.unwrap();
            second
        } else {
            second.shutdown().await.unwrap();
            first
        };

        let start = Instant::now();
        let mut receiver = receiving(relay_only(&list), sender.ticket.clone());
        let mut waited = 0;
        while let Some(event) = receiver.events.recv().await {
            match event {
                Event::Waiting { .. } => waited += 1,
                Event::Offer { reply, .. } => reply.send(true).unwrap(),
                _ => {}
            }
        }
        // How long the sender takes to move depends on iroh, and is sometimes
        // under the 30 s of the first dial: either way one command is enough.
        println!("received after {:?}, {waited} repeats", start.elapsed());
        receiver.done.await.unwrap().unwrap();
        sender.done.await.unwrap().unwrap();
    }

    /// Files that a front end lists itself: opened when their turn comes, not
    /// before the receiver accepted, and once each.
    #[tokio::test(flavor = "multi_thread")]
    async fn listed_items_are_opened_lazily_and_arrive() {
        use std::io::Write;
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

        use crate::send::{ContentItem, Opener};

        let dir = std::env::temp_dir().join(format!("srsendd-items-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let opened = Arc::new(AtomicUsize::new(0));
        let mut items = Vec::new();
        let mut expected = Vec::new();
        for (name, body) in [
            ("a.txt", "alpha".as_bytes().to_vec()),
            ("sub dir/b \u{e9}.bin", vec![7u8; 5_000_000]),
            ("sub dir/deep/c.txt", Vec::new()),
        ] {
            let local = dir.join(format!("f{}", expected.len()));
            std::fs::File::create(&local)
                .unwrap()
                .write_all(&body)
                .unwrap();
            let counter = opened.clone();
            items.push(ContentItem::File {
                path: name.to_string(),
                size: body.len() as u64,
                mtime: 1_700_000_000,
                open: Opener::new(move || {
                    counter.fetch_add(1, SeqCst);
                    std::fs::File::open(&local)
                }),
            });
            expected.push((name, body));
        }
        items.push(ContentItem::Folder {
            path: "empty".to_string(),
        });

        let (_up, url) = relay_server().await;
        let changes = NetworkChanges::new();
        let config = SendConfig {
            release: Default::default(),
            hold: Default::default(),
            content: Content::Items(items),
            relay: Relay::Default,
            port: None,
            network: Network::default(),
            changes: Some(changes.clone()),
            name: Some("A sender".to_string()),
        };
        let (sink, mut sent) = mpsc::unbounded_channel();
        let (_stop, stopped) = watch::channel(false);
        let sender = tokio::spawn(send_on(relay_only(&[&url]), config, sink, stopped));
        let ticket = loop {
            if let Event::Ticket { ticket, .. } = sent.recv().await.unwrap() {
                break ticket;
            }
        };
        assert_eq!(opened.load(SeqCst), 0, "nothing is opened for the offer");

        let mut receiver = receiving(relay_only(&[&url]), ticket);
        let receiver_out = receiver.out.clone();
        while let Some(event) = receiver.events.recv().await {
            if let Event::Offer { reply, summary } = event {
                assert_eq!(summary.files, 3);
                assert_eq!(opened.load(SeqCst), 0, "nothing is opened before Accept");
                reply.send(true).unwrap();
                // A report of a changed network in the middle is harmless.
                changes.changed();
            }
        }
        let done = receiver.done.await.unwrap().unwrap();
        sender.await.unwrap().unwrap();
        assert_eq!(done.files, 3);
        assert_eq!(opened.load(SeqCst), 3, "each file is opened once");
        let out = receiver_out;
        for (name, body) in expected {
            assert_eq!(std::fs::read(out.join(name)).unwrap(), body, "{name}");
        }
        assert!(out.join("empty").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A sender written by hand: takes the next connection and reads its
    /// greeting, and makes an offer of this item if there is one.
    async fn greeted(
        ep: &Endpoint,
        item: Option<srsendd_proto::msg::Item>,
    ) -> (
        Connection,
        iroh::endpoint::SendStream,
        iroh::endpoint::RecvStream,
    ) {
        use srsendd_proto::limits::VERSION;
        use srsendd_proto::msg::{Control, Ext};

        let conn = ep.accept().await.unwrap().await.unwrap();
        let (mut tx, mut rx) = conn.accept_bi().await.unwrap();
        let hello = crate::wire::read(&mut rx).await.unwrap().0;
        assert!(matches!(hello, Control::Hello { .. }));
        if let Some(item) = item {
            let ext = Ext::new();
            for message in [
                Control::Hello {
                    version: VERSION,
                    ext: ext.clone(),
                },
                Control::Offer {
                    count: 1,
                    total_bytes: 5,
                    ext: ext.clone(),
                },
                Control::Items {
                    items: vec![item],
                    ext,
                },
            ] {
                crate::wire::write(&mut tx, &message).await.unwrap();
            }
        }
        (conn, tx, rx)
    }

    /// Five bytes to offer.
    fn hello() -> srsendd_proto::msg::Item {
        srsendd_proto::msg::Item::Text {
            body: "hello".to_string(),
            ext: srsendd_proto::msg::Ext::new(),
        }
    }

    /// Closes with this code. A sender that ends drops its streams first, so
    /// the receiver may see the end of the stream before the code, or the code
    /// at once. With `end_first` the end has arrived before the code is sent.
    async fn closes(
        conn: &Connection,
        mut tx: iroh::endpoint::SendStream,
        code: u32,
        end_first: bool,
    ) {
        if end_first {
            tx.finish().unwrap();
            let _ = tx.stopped().await;
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        conn.close(code.into(), b"");
    }

    async fn by_hand() -> (Endpoint, Receiving) {
        let relays = Relays::choose(&Relay::Off, &[], RelayMap::empty()).unwrap();
        let (events, _) = mpsc::unbounded_channel();
        let ep = listen(&relays, None, &events).await.unwrap();
        let receiver = receiving(relays, crate::ticket::encode(ep.addr()));
        (ep, receiver)
    }

    /// The sender's network changes just after the receiver connected: that
    /// connection is gone before anybody was asked. The receiver dials again.
    /// `None` leaves the connection open after the stream ended.
    async fn dialled_again(code: Option<u32>, end_first: bool) {
        let (ep, mut receiver) = by_hand().await;
        let sender = tokio::spawn(async move {
            let (first, mut tx, _rx) = greeted(&ep, None).await;
            match code {
                Some(code) => closes(&first, tx, code, end_first).await,
                None => tx.finish().unwrap(),
            }
            let (conn, _tx, mut rx) = greeted(&ep, Some(hello())).await;
            let answer = crate::wire::read(&mut rx).await.unwrap().0;
            assert!(matches!(answer, srsendd_proto::msg::Control::Accept { .. }));
            let _ = crate::wire::read(&mut rx).await;
            conn.close(crate::wire::close::DONE.into(), b"");
            ep.close().await;
        });
        let (mut asked, mut waiting) = (0, 0);
        while let Some(event) = receiver.events.recv().await {
            match event {
                Event::Waiting { .. } => waiting += 1,
                Event::Offer { reply, .. } => {
                    asked += 1;
                    reply.send(true).unwrap();
                }
                _ => {}
            }
        }
        let done = receiver.done.await.unwrap();
        assert!(
            done.is_ok(),
            "{code:?} {end_first}: the receiver gave up: {done:?}"
        );
        assert_eq!((asked, waiting), (1, 1), "{code:?} {end_first}");
        sender.await.unwrap();
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_connection_lost_before_the_offer_is_dialled_again() {
        use crate::wire::close;
        // The last one is no code of ours.
        for code in [close::DONE, close::STORED, 77] {
            for end_first in [false, true] {
                dialled_again(Some(code), end_first).await;
            }
        }
        dialled_again(None, true).await;
    }

    /// Once the person was asked, a lost connection ends the receive: nobody
    /// is asked twice, and nothing is accepted or written by itself.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_connection_lost_while_the_question_is_open_ends_the_receive() {
        let (ep, mut receiver) = by_hand().await;
        let (shown, on_screen) = tokio::sync::oneshot::channel();
        let sender = tokio::spawn(async move {
            let (conn, ..) = greeted(&ep, Some(hello())).await;
            on_screen.await.unwrap();
            conn.close(crate::wire::close::DONE.into(), b"");
            // Longer than the wait before a second dial.
            let again = tokio::time::timeout(Duration::from_secs(4), ep.accept()).await;
            ep.close().await;
            again.is_ok_and(|incoming| incoming.is_some())
        });
        let mut shown = Some(shown);
        let mut open = Vec::new();
        while let Some(event) = receiver.events.recv().await {
            match event {
                Event::Offer { reply, .. } => {
                    open.push(reply);
                    if let Some(shown) = shown.take() {
                        shown.send(()).unwrap();
                    }
                }
                Event::Accepted { .. } | Event::Waiting { .. } | Event::Text(_) => {
                    panic!("{event:?}")
                }
                _ => {}
            }
        }
        let ended = receiver.done.await.unwrap();
        assert!(matches!(ended, Err(Error::Lost(_))), "{ended:?}");
        assert_eq!(open.len(), 1, "asked more than once");
        assert!(!sender.await.unwrap(), "dialled again after the question");
        assert!(
            !receiver.out.parent().unwrap().exists(),
            "something was written"
        );
    }

    /// What a receiver must make of the two codes that say why.
    fn reasons() -> [(u32, Error); 2] {
        let failed = "the other side reported a failure".to_string();
        [
            (crate::wire::close::CANCELLED, Error::Cancelled),
            (crate::wire::close::FAILED, Error::Failed(failed)),
        ]
    }

    /// What the sender says before the offer is its word, not a loss.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_refusal_before_the_offer_is_not_dialled_again() {
        for end_first in [false, true] {
            for (code, want) in reasons() {
                let (ep, mut receiver) = by_hand().await;
                let (conn, tx, _rx) = greeted(&ep, None).await;
                closes(&conn, tx, code, end_first).await;
                while let Some(event) = receiver.events.recv().await {
                    assert!(
                        !matches!(event, Event::Waiting { .. }),
                        "{want:?} {end_first}: {event:?}"
                    );
                }
                assert_eq!(receiver.done.await.unwrap(), Err(want));
                ep.close().await;
            }
        }
    }

    /// Turned away with a message, which is read before the end of the stream
    /// whatever the connection does after it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_receiver_turned_away_before_the_offer_does_not_dial_again() {
        use srsendd_proto::msg::{Control, Ext, reason};
        for (reason, want) in [
            (reason::BUSY, Error::Busy),
            (reason::RELEASED, Error::Released),
        ] {
            let (ep, mut receiver) = by_hand().await;
            let (conn, mut tx, _rx) = greeted(&ep, None).await;
            let ext = Ext::new();
            let version = srsendd_proto::limits::VERSION;
            let greeting = Control::Hello {
                version,
                ext: ext.clone(),
            };
            crate::wire::write(&mut tx, &greeting).await.unwrap();
            let refusal = Control::Cancel { reason, ext };
            crate::wire::write(&mut tx, &refusal).await.unwrap();
            closes(&conn, tx, crate::wire::close::DONE, true).await;
            while let Some(event) = receiver.events.recv().await {
                assert!(!matches!(event, Event::Waiting { .. }), "{event:?}");
            }
            assert_eq!(receiver.done.await.unwrap(), Err(want));
            ep.close().await;
        }
    }

    /// The same while data moves: the data stream ends, then the code comes.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_sender_that_ends_while_data_moves_is_not_dialled_again() {
        for end_first in [false, true] {
            for (code, want) in reasons() {
                let (ep, mut receiver) = by_hand().await;
                let file = srsendd_proto::msg::Item::File {
                    path: "a.txt".to_string(),
                    size: 5,
                    mtime: 0,
                    ext: srsendd_proto::msg::Ext::new(),
                };
                let ending = tokio::spawn(async move {
                    let (conn, _tx, mut rx) = greeted(&ep, Some(file)).await;
                    loop {
                        let answer = crate::wire::read(&mut rx).await.unwrap().0;
                        if matches!(answer, srsendd_proto::msg::Control::Accept { .. }) {
                            break;
                        }
                    }
                    let mut data = conn.open_uni().await.unwrap();
                    data.write_all(b"he").await.unwrap();
                    closes(&conn, data, code, end_first).await;
                    ep
                });
                while let Some(event) = receiver.events.recv().await {
                    match event {
                        Event::Offer { reply, .. } => reply.send(true).unwrap(),
                        Event::Reconnecting { .. } => {
                            panic!("{want:?} {end_first}: {event:?}")
                        }
                        _ => {}
                    }
                }
                assert_eq!(receiver.done.await.unwrap(), Err(want));
                ending.await.unwrap().close().await;
            }
        }
    }

    #[tokio::test]
    async fn listed_items_follow_the_same_name_rules() {
        use crate::send::{ContentItem, Opener};

        for bad in ["../x", "/abs", "a//b", "a/./b", "", "con\u{0}trol", "a\\b"] {
            let item = ContentItem::File {
                path: bad.to_string(),
                size: 0,
                mtime: 0,
                open: Opener::new(|| panic!("must not be opened")),
            };
            let source = crate::source::items(vec![item]);
            assert!(source.is_err(), "{bad:?} was accepted");
        }
        assert!(crate::source::items(Vec::new()).is_err(), "nothing to send");
    }

    #[test]
    fn local_addresses_are_told_from_the_internet() {
        let local = |s: &str| is_local(&s.parse().unwrap());
        for yes in [
            "192.168.1.5",
            "10.0.0.2",
            "172.16.4.4",
            "172.31.255.1",
            "169.254.1.1",
            "127.0.0.1",
            "fd00::1",
            "fe80::1",
            "::1",
        ] {
            assert!(local(yes), "{yes}");
        }
        for no in [
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "203.0.113.9",
            "2001:db8::1",
            "2a00:1450::1",
        ] {
            assert!(!local(no), "{no}");
        }
    }

    #[test]
    fn a_global_ipv6_address_on_our_own_link_is_not_the_internet() {
        let ip = |s: &str| -> std::net::IpAddr { s.parse().unwrap() };
        // Two phones on one Wi-Fi network: the same /64 of a global prefix.
        let ours = Some(ip("2a00:1450:4001:80b::1234"));
        let theirs = ip("2a00:1450:4001:80b:aaaa:bbbb:cccc:dddd");
        assert!(
            !is_local(&theirs),
            "not private, which is the whole problem"
        );
        assert!(on_same_link(ours, &theirs));
        // Another network of the same provider, a neighbouring /64: the internet.
        assert!(!on_same_link(ours, &ip("2a00:1450:4001:80c::1")));
        // Unknown local side, or a family that cannot match: no claim.
        assert!(!on_same_link(None, &theirs));
        assert!(!on_same_link(Some(ip("192.168.1.5")), &theirs));
        assert!(!on_same_link(ours, &ip("8.8.8.8")));
    }

    #[test]
    fn a_direct_path_that_moves_to_the_local_network_is_told() {
        let ip = |a: &str| TransportAddr::Ip(a.parse().unwrap());
        let relay = TransportAddr::Relay("https://relay.example".parse().unwrap());
        let ours = LocalTransportAddr::Ip(None);
        let mut route = Route::default();
        let mut told = |theirs: &TransportAddr| -> Vec<String> {
            route
                .follow(theirs, &ours)
                .iter()
                .map(|e| match e {
                    Event::Path(path) => format!("{path:?}"),
                    Event::PeerNetwork { local } => format!("local {local}"),
                    _ => unreachable!(),
                })
                .collect()
        };
        assert_eq!(told(&relay), ["Relay"]);
        assert_eq!(told(&ip("203.0.113.7:1")), ["Direct", "local false"]);
        assert_eq!(told(&ip("192.168.1.5:1")), ["local true"]);
        // Another address on the same network is no news.
        assert!(told(&ip("192.168.1.6:1")).is_empty());
        assert_eq!(told(&ip("203.0.113.7:1")), ["local false"]);
        assert_eq!(told(&relay), ["Relay"]);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_receiver_waiting_for_a_silent_sender_can_be_stopped() {
        let (_up, url) = relay_server().await;
        let nobody = EndpointAddr::new(iroh::SecretKey::generate().public())
            .with_relay_url(url.parse().unwrap());
        let ticket = crate::ticket::encode(nobody);
        let mut receiver = receiving(relay_only(&[&url]), ticket);
        while let Some(event) = receiver.events.recv().await {
            if matches!(event, Event::Waiting { .. }) {
                receiver.stop.send(true).unwrap();
                break;
            }
        }
        let done = tokio::time::timeout(Duration::from_secs(5), receiver.done);
        assert!(matches!(done.await.unwrap().unwrap(), Err(Error::Stopped)));
    }

    /// A relay that is further away than the direct path, as real ones are: a
    /// TCP forwarder that holds everything for a while.
    async fn distant(url: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        const DELAY: Duration = Duration::from_millis(100);
        let target = url
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let (client, _) = listener.accept().await.unwrap();
                let server = tokio::net::TcpStream::connect(&target).await.unwrap();
                let (client, server) = (client.into_split(), server.into_split());
                for (mut from, mut to) in [(client.0, server.1), (server.0, client.1)] {
                    let (held, mut due) = tokio::sync::mpsc::unbounded_channel();
                    tokio::spawn(async move {
                        let mut bytes = vec![0u8; 65536];
                        while let Ok(n @ 1..) = from.read(&mut bytes).await {
                            let at = tokio::time::Instant::now() + DELAY;
                            if held.send((at, bytes[..n].to_vec())).is_err() {
                                break;
                            }
                        }
                    });
                    tokio::spawn(async move {
                        while let Some((at, bytes)) = due.recv().await {
                            tokio::time::sleep_until(at).await;
                            if to.write_all(&bytes).await.is_err() {
                                break;
                            }
                        }
                    });
                }
            }
        });
        format!("http://{address}")
    }

    /// A sender that receives UDP and cannot send it, as far as the direct path
    /// goes: a forwarder that carries packets towards the sender and drops the
    /// replies. The relay works.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_sender_that_cannot_send_udp_is_reached_through_the_relay() {
        let (_up, url) = relay_server().await;
        // Were the relay copy to arrive first, the handshake would take it.
        let url = distant(&url).await;
        let port = std::net::UdpSocket::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let relays = || {
            let mut relays = Relays::choose(&Relay::Default, &[&url], RelayMap::empty()).unwrap();
            relays.no_lookup = true;
            relays
        };
        let sender = sending_on(relays(), Some(port)).await;

        let inward = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let forwarder = inward.local_addr().unwrap();
        let carried = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let count = carried.clone();
        let forward = tokio::spawn(async move {
            let mut packet = vec![0u8; 65536];
            loop {
                // Windows reports an ICMP refusal here; carry on.
                let Ok((n, from)) = inward.recv_from(&mut packet).await else {
                    continue;
                };
                // What the sender answers ends here.
                if from.port() != port {
                    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let _ = inward.send_to(&packet[..n], ("127.0.0.1", port)).await;
                }
            }
        });

        let real = crate::ticket::decode(&sender.ticket).unwrap();
        let addr = EndpointAddr::new(real.id)
            .with_relay_url(url.parse().unwrap())
            .with_ip_addr(forwarder);
        let ticket = crate::ticket::encode(addr);
        let start = Instant::now();
        let mut receiver = receiving(relays(), ticket);
        let (mut waited, mut via_relay) = (0, 0);
        let mut offered = None;
        while let Some(event) = receiver.events.recv().await {
            match event {
                Event::Waiting { .. } => waited += 1,
                Event::ViaRelay => via_relay += 1,
                Event::Offer { reply, .. } => {
                    offered = Some(start.elapsed());
                    reply.send(true).unwrap();
                }
                _ => {}
            }
        }
        receiver.done.await.unwrap().unwrap();
        sender.done.await.unwrap().unwrap();
        forward.abort();
        assert!(
            carried.load(std::sync::atomic::Ordering::Relaxed) > 0,
            "the direct path was never used: nothing was tested"
        );
        // Without the second dial this takes the 30 s timeout of the first.
        let offered = offered.unwrap();
        println!("offer after {offered:?}");
        assert!(offered < Duration::from_secs(15), "{offered:?}");
        assert_eq!((waited, via_relay), (0, 1));
    }

    /// A relay with little room: a TCP forwarder that lets this many bytes a
    /// second through each way, so that a transfer through it lasts. The
    /// number can be changed while it runs.
    async fn narrow(url: &str, bytes_per_second: Arc<std::sync::atomic::AtomicU64>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let target = url
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let (client, _) = listener.accept().await.unwrap();
                let server = tokio::net::TcpStream::connect(&target).await.unwrap();
                let (client, server) = (client.into_split(), server.into_split());
                for (mut from, mut to) in [(client.0, server.1), (server.0, client.1)] {
                    let bytes_per_second = bytes_per_second.clone();
                    tokio::spawn(async move {
                        let mut bytes = vec![0u8; 16 * 1024];
                        while let Ok(n @ 1..) = from.read(&mut bytes).await {
                            if to.write_all(&bytes[..n]).await.is_err() {
                                break;
                            }
                            let speed = bytes_per_second.load(std::sync::atomic::Ordering::Relaxed);
                            let pause = n as u64 * 1_000_000 / speed;
                            tokio::time::sleep(Duration::from_micros(pause)).await;
                        }
                    });
                }
            }
        });
        format!("http://{address}")
    }

    /// Issue #109. A sender that is held ends the session without ending the
    /// transfer and takes nobody in. The receiver sees a lost connection,
    /// keeps what it has, and gets the rest once the sender is let go.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_held_sender_sends_nothing_and_goes_on_when_it_is_let_go() {
        use std::io::Write;
        let dir = empty_folder(&format!("srsendd-hold-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let body: Vec<u8> = (0..16 * 1024 * 1024)
            .map(|i| (i % 251) as u8 ^ (i >> 16) as u8)
            .collect();
        let file = dir.join("big.bin");
        std::fs::File::create(&file)
            .unwrap()
            .write_all(&body)
            .unwrap();

        // Through a relay with little room, so that the transfer lasts.
        let (_up, url) = relay_server().await;
        let speed = Arc::new(std::sync::atomic::AtomicU64::new(1024 * 1024));
        let url = narrow(&url, speed.clone()).await;
        let hold = crate::send::Hold::new();
        let config = SendConfig {
            release: Default::default(),
            hold: hold.clone(),
            content: Content::Paths(vec![file.clone()]),
            name: None,
            relay: Relay::Default,
            port: None,
            network: Network::default(),
            changes: None,
        };
        let (sink, mut sent) = mpsc::unbounded_channel();
        let (_stop, stopped) = watch::channel(false);
        let sender = tokio::spawn(send_on(relay_only(&[&url]), config, sink, stopped));
        let ticket = loop {
            if let Event::Ticket { ticket, .. } = sent.recv().await.unwrap() {
                break ticket;
            }
        };
        let mut receiver = receiving(relay_only(&[&url]), ticket);
        // Until the receiver holds more than one whole chunk: whole chunks
        // are what it keeps after a loss. Not a time: a slow machine starts late.
        let chunk = srsendd_proto::limits::CHUNK as u64;
        let before = loop {
            match receiver.events.recv().await.unwrap() {
                Event::Offer { reply, .. } => reply.send(true).unwrap(),
                Event::Progress { done, .. } if done >= chunk + chunk / 2 => break done,
                _ => {}
            }
        };
        assert!(before < body.len() as u64, "it was over before the hold");

        hold.set(true);
        let lost = tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                if let Event::Reconnecting { .. } = receiver.events.recv().await.unwrap() {
                    break;
                }
            }
        })
        .await;
        assert!(lost.is_ok(), "the receiver did not see the hold as a loss");
        while sent.try_recv().is_ok() {}
        // Held: the receiver dials, nobody takes it in, and nothing moves.
        let got_in = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                if let Event::Accepted { .. } | Event::Progress { .. } =
                    receiver.events.recv().await.unwrap()
                {
                    break;
                }
            }
        })
        .await;
        assert!(got_in.is_err(), "data moved while the sender was held");
        while let Ok(event) = sent.try_recv() {
            assert!(
                !matches!(event, Event::Connected | Event::Accepted { .. }),
                "the held sender took a receiver in"
            );
        }

        // Let go: the same receiver comes back by itself and gets the rest.
        speed.store(1 << 40, std::sync::atomic::Ordering::Relaxed);
        hold.set(false);
        let mut resumed = None;
        let done = tokio::time::timeout(Duration::from_secs(120), async {
            loop {
                match receiver.events.recv().await {
                    Some(Event::Accepted { resumed: r }) => resumed = Some(r),
                    Some(_) => {}
                    None => break,
                }
            }
            receiver.done.await.unwrap()
        })
        .await
        .expect("the transfer did not go on after the hold");
        done.unwrap();
        sender.await.unwrap().unwrap();
        // What had arrived was kept, not sent again.
        assert!(
            resumed.is_some_and(|r| r >= chunk),
            "resumed at {resumed:?}"
        );
        assert!(std::fs::read(receiver.out.join("big.bin")).unwrap() == body);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A device that only saw the offer says no while another device is
    /// receiving: that device gets everything, and the sender ends well.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_no_from_another_device_does_not_end_a_running_transfer() {
        use std::io::Write;
        let dir = empty_folder(&format!("srsendd-other-no-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let body: Vec<u8> = (0..16 * 1024 * 1024)
            .map(|i| (i % 251) as u8 ^ (i >> 16) as u8)
            .collect();
        let file = dir.join("big.bin");
        std::fs::File::create(&file)
            .unwrap()
            .write_all(&body)
            .unwrap();

        // Through a relay with little room, so that the transfer lasts.
        let (_up, url) = relay_server().await;
        let speed = Arc::new(std::sync::atomic::AtomicU64::new(1024 * 1024));
        let url = narrow(&url, speed.clone()).await;
        let config = SendConfig {
            release: Default::default(),
            hold: Default::default(),
            content: Content::Paths(vec![file.clone()]),
            name: None,
            relay: Relay::Default,
            port: None,
            network: Network::default(),
            changes: None,
        };
        let (sink, mut sent) = mpsc::unbounded_channel();
        let (_stop, stopped) = watch::channel(false);
        let sender = tokio::spawn(send_on(relay_only(&[&url]), config, sink, stopped));
        let ticket = loop {
            if let Event::Ticket { ticket, .. } = sent.recv().await.unwrap() {
                break ticket;
            }
        };
        // The other device gets the offer and does not answer yet.
        let mut other = receiving(relay_only(&[&url]), ticket.clone());
        let answer = loop {
            if let Event::Offer { reply, .. } = other.events.recv().await.unwrap() {
                break reply;
            }
        };
        let mut receiver = receiving(relay_only(&[&url]), ticket);
        let before = loop {
            match receiver.events.recv().await.unwrap() {
                Event::Offer { reply, .. } => reply.send(true).unwrap(),
                Event::Progress { done, .. } if done > 0 => break done,
                _ => {}
            }
        };
        assert!(before < body.len() as u64, "it was over before the no");

        answer.send(false).unwrap();
        let said_no = tokio::time::timeout(Duration::from_secs(30), other.done)
            .await
            .expect("the other device did not end");
        assert!(matches!(said_no.unwrap(), Err(Error::Declined)));

        speed.store(1 << 40, std::sync::atomic::Ordering::Relaxed);
        let done = tokio::time::timeout(Duration::from_secs(120), async {
            while receiver.events.recv().await.is_some() {}
            receiver.done.await.unwrap()
        })
        .await
        .expect("the transfer did not go on after the no");
        done.unwrap();
        sender.await.unwrap().unwrap();
        assert!(std::fs::read(receiver.out.join("big.bin")).unwrap() == body);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a transfer that started on the relay showed while a direct path came up.
    struct Moved {
        /// Each path the receiver showed, and whether the direct path was open by then.
        paths: Vec<(Path, bool)>,
        reconnecting: u32,
        /// `Connected` and `Accepted` on the receiver.
        connected: u32,
        accepted: u32,
        /// The progress the receiver showed went down at some point.
        went_back: bool,
        /// What the sender showed as trouble.
        warnings: Vec<String>,
        /// How often the receiver had a direct connection ready to move to.
        ready: u32,
        done: Done,
        took: Duration,
    }

    /// What the direct path does once the receiver has a direct connection
    /// ready, before it greets on it.
    #[derive(Clone, Copy, PartialEq)]
    enum Then {
        /// It stays open.
        Stays,
        /// It is cut both ways.
        Cut,
        /// It is cut, and open again once the transfer is back on the relay:
        /// a move that failed on a path that works.
        CutAndBack,
    }

    /// Issue #108. The direct path is shut when the receiver dials, so the dial
    /// through the relay alone wins. The path opens when the receiver holds
    /// `open_at` bytes. `then` says what it does once the receiver has a direct
    /// connection ready.
    async fn relay_then_direct(
        name: &str,
        size: usize,
        relay_speed: u64,
        open_at: u64,
        then: Then,
    ) -> Moved {
        use std::io::Write;
        use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
        const SHUT: u8 = 0;
        const OPEN: u8 = 1;
        const CUT: u8 = 2;

        let began = std::time::Instant::now();
        let dir = std::env::temp_dir().join(format!("srsendd-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let body: Vec<u8> = (0..size)
            .map(|i| (i % 251) as u8 ^ (i >> 16) as u8)
            .collect();
        let file = dir.join("big.bin");
        std::fs::File::create(&file)
            .unwrap()
            .write_all(&body)
            .unwrap();

        let (_up, url) = relay_server().await;
        let speed = Arc::new(std::sync::atomic::AtomicU64::new(relay_speed));
        let url = narrow(&url, speed.clone()).await;
        let port = std::net::UdpSocket::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        // The sender has IPv4 alone and the receiver IPv6 alone, so the
        // forwarder below is the only direct way between them. On one machine
        // the receiver otherwise reaches the sender's own address as soon as
        // it hears of it, and a path that the test cut went on working.
        let relays = |only: std::net::IpAddr| {
            let mut relays = Relays::choose(&Relay::Default, &[&url], RelayMap::empty()).unwrap();
            relays.no_lookup = true;
            relays.only = Some(only);
            relays
        };
        let v4 = std::net::IpAddr::from(std::net::Ipv4Addr::LOCALHOST);
        let v6 = std::net::IpAddr::from(std::net::Ipv6Addr::LOCALHOST);
        let config = SendConfig {
            release: Default::default(),
            hold: Default::default(),
            content: Content::Paths(vec![file.clone()]),
            relay: Relay::Default,
            port: Some(port),
            network: Network::default(),
            changes: None,
            name: Some("A sender".to_string()),
        };
        let (sink, mut sent) = mpsc::unbounded_channel();
        let (_stop, stopped) = watch::channel(false);
        let sender = tokio::spawn(send_on(relays(v4), config, sink, stopped));
        let ticket = loop {
            if let Event::Ticket { ticket, .. } = sent.recv().await.unwrap() {
                break ticket;
            }
        };

        // The direct path: a forwarder between the two. Shut, it carries packets
        // to the sender and drops the answers, as in the test above. Cut, it
        // carries nothing.
        let state = Arc::new(AtomicU8::new(SHUT));
        // One socket towards the receiver and one towards the sender.
        let inward = tokio::net::UdpSocket::bind((v6, 0)).await.unwrap();
        let outward = tokio::net::UdpSocket::bind((v4, 0)).await.unwrap();
        let forwarder = inward.local_addr().unwrap();
        let gate = state.clone();
        let forward = tokio::spawn(async move {
            let (mut coming, mut going) = (vec![0u8; 65536], vec![0u8; 65536]);
            let mut receiver = None;
            loop {
                tokio::select! {
                    got = inward.recv_from(&mut coming) => {
                        let Ok((n, from)) = got else { continue };
                        receiver = Some(from);
                        if gate.load(SeqCst) != CUT {
                            let _ = outward.send_to(&coming[..n], (v4, port)).await;
                        }
                    }
                    got = outward.recv_from(&mut going) => {
                        let Ok((n, from)) = got else { continue };
                        if from.port() != port {
                            continue;
                        }
                        if let (OPEN, Some(to)) = (gate.load(SeqCst), receiver) {
                            let _ = inward.send_to(&going[..n], to).await;
                        }
                    }
                }
            }
        });

        let real = crate::ticket::decode(&ticket).unwrap();
        let addr = EndpointAddr::new(real.id)
            .with_relay_url(url.parse().unwrap())
            .with_ip_addr(forwarder);
        // What the path does once a direct connection is ready is done at that
        // moment, in the receiver's own task. Done on the event instead, it
        // came some time later: now and then the receiver had greeted on the
        // direct connection by then, and the move that was to fail went well.
        let at_ready = {
            let (state, speed) = (state.clone(), speed.clone());
            let first = std::sync::atomic::AtomicBool::new(true);
            crate::recv::Hook(Arc::new(move || {
                if then != Then::Stays {
                    if first.swap(false, SeqCst) {
                        state.store(CUT, SeqCst);
                    }
                    // The relay must not be slow to dial again. With `Cut`
                    // what is tested is over by then.
                    speed.store(64 * 1024 * 1024, SeqCst);
                }
            }))
        };
        let mut receiver = receiving_with(relays(v6), crate::ticket::encode(addr), Some(at_ready));
        let out = receiver.out.clone();

        let mut moved = Moved {
            paths: Vec::new(),
            reconnecting: 0,
            connected: 0,
            accepted: 0,
            went_back: false,
            warnings: Vec::new(),
            ready: 0,
            done: Done {
                files: 0,
                bytes: 0,
                moved: 0,
            },
            took: Duration::ZERO,
        };
        let mut opened = false;
        let mut shown = 0;
        // The transfer is timed from its first path, not the making of the file before it.
        let mut first = None::<std::time::Instant>;
        // With `CutAndBack`: when the path opened again.
        let mut back = None::<std::time::Instant>;
        while let Some(event) = receiver.events.recv().await {
            match event {
                Event::Offer { reply, .. } => reply.send(true).unwrap(),
                Event::Connected => moved.connected += 1,
                Event::Accepted { .. } => moved.accepted += 1,
                Event::Path(path) => {
                    println!("{:?} {path:?} at {shown} bytes", began.elapsed());
                    first.get_or_insert_with(std::time::Instant::now);
                    moved.paths.push((path, opened));
                    if then == Then::CutAndBack && moved.reconnecting > 0 && back.is_none() {
                        // Back on the relay: the direct path works again, and
                        // the relay is slow enough for a second look to come.
                        println!("{:?} open again", began.elapsed());
                        speed.store(relay_speed, SeqCst);
                        state.store(OPEN, SeqCst);
                        back = Some(std::time::Instant::now());
                    }
                }
                Event::Reconnecting { .. } => moved.reconnecting += 1,
                Event::Debug(line) if line.contains("direct connection is ready") => {
                    moved.ready += 1;
                    if then != Then::Stays && moved.ready == 1 {
                        println!("{:?} cut", began.elapsed());
                    }
                }
                Event::Progress { done, .. } => {
                    moved.went_back |= done < shown;
                    shown = shown.max(done);
                    // Long enough for a second look to have come.
                    if back.is_some_and(|at| at.elapsed() > Duration::from_millis(5500)) {
                        speed.store(64 * 1024 * 1024, SeqCst);
                    }
                    if !opened && done >= open_at {
                        assert_eq!(
                            moved.paths.last().map(|p| p.0),
                            Some(Path::Relay),
                            "the relay did not win first: nothing was tested"
                        );
                        println!("{:?} open at {done} bytes", began.elapsed());
                        state.store(OPEN, SeqCst);
                        opened = true;
                    }
                }
                _ => {}
            }
        }
        moved.done = receiver.done.await.unwrap().unwrap();
        println!("{:?} received", began.elapsed());
        sender.await.unwrap().unwrap();
        forward.abort();
        assert!(opened, "the direct path was never opened");
        assert_eq!(std::fs::read(out.join("big.bin")).unwrap(), body);
        assert_eq!(moved.done.bytes, size as u64);
        while let Ok(event) = sent.try_recv() {
            if let Event::Warning(_, line) = event {
                moved.warnings.push(line);
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        if let Some(home) = out.parent() {
            let _ = std::fs::remove_dir_all(home);
        }
        moved.took = first.map_or(began.elapsed(), |at| at.elapsed());
        println!("{:?} in all; paths {:?}", moved.took, moved.paths);
        moved
    }

    /// What every move must look like: once to the direct path, and to neither
    /// side a lost connection or a second start.
    fn a_quiet_move(moved: &Moved) {
        let after: Vec<Path> = moved.paths.iter().filter(|p| p.1).map(|p| p.0).collect();
        assert_eq!(
            after,
            [Path::Direct],
            "the transfer did not move to the direct path once: {after:?}"
        );
        assert_eq!(moved.reconnecting, 0, "shown as a lost connection");
        assert_eq!(
            (moved.connected, moved.accepted),
            (1, 1),
            "shown as a new start"
        );
        assert!(!moved.went_back, "the progress went back");
        assert!(
            moved.warnings.is_empty(),
            "the sender showed a move as trouble: {:?}",
            moved.warnings
        );
        assert!(moved.took < Duration::from_secs(20), "{:?}", moved.took);
    }

    /// Issue #108: the direct path opens while most of the file is still to come.
    /// A chunk takes about a second through this relay, so the session on it
    /// ends on a whole chunk: nothing that was verified is sent again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_transfer_that_started_on_the_relay_moves_to_a_direct_path_that_opens() {
        const SIZE: usize = 40 * 1024 * 1024;
        let chunk = srsendd_proto::limits::CHUNK as u64;
        let moved =
            relay_then_direct("move", SIZE, 4 * 1024 * 1024, 2 * 1024 * 1024, Then::Stays).await;
        a_quiet_move(&moved);
        let kept = SIZE as u64 - moved.done.moved;
        assert!(
            kept >= chunk && kept.is_multiple_of(chunk),
            "{kept} bytes were kept from the relay"
        );
    }

    /// The same on a relay where one chunk takes far longer than the receiver
    /// waits for its end: the move happens all the same, in the middle of the
    /// chunk, and that chunk is read again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_slow_relay_does_not_keep_the_transfer_from_moving() {
        const SIZE: usize = 12 * 1024 * 1024;
        let moved = relay_then_direct("slow", SIZE, 256 * 1024, 256 * 1024, Then::Stays).await;
        a_quiet_move(&moved);
        // No chunk was whole yet, so all of it came over the direct path.
        assert_eq!(moved.done.moved, SIZE as u64);
    }

    /// The direct path opens and is cut again before the receiver has greeted
    /// on it. The transfer goes on, and the sender, which never got a greeting
    /// on that path, shows no trouble: its session on the relay stays as it was
    /// until the receiver greets it again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_direct_path_that_closes_again_does_not_break_the_transfer() {
        const SIZE: usize = 3 * 1024 * 1024;
        let moved = relay_then_direct("cut", SIZE, 256 * 1024, 256 * 1024, Then::Cut).await;
        assert!(
            moved.warnings.is_empty(),
            "the sender showed trouble: {:?}",
            moved.warnings
        );
        assert!(moved.reconnecting <= 1, "{}", moved.reconnecting);
    }

    /// A move that failed is not tried again. The sender's greeting does not
    /// arrive on the direct connection, the transfer goes back to the relay,
    /// and then the direct path works again: the receiver leaves it alone and
    /// finishes on the relay. Trying again could fail the same way each time,
    /// and every failure is a lost connection on the screen.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_move_that_failed_is_not_tried_again() {
        // More than the chunk that the session on the relay may still finish.
        const SIZE: usize = 12 * 1024 * 1024;
        let moved = relay_then_direct("once", SIZE, 256 * 1024, 256 * 1024, Then::CutAndBack).await;
        assert_eq!(
            moved.ready, 1,
            "the receiver went for the direct path again"
        );
        assert!(moved.reconnecting <= 1, "{}", moved.reconnecting);
        let paths: Vec<Path> = moved.paths.iter().map(|p| p.0).collect();
        assert!(
            paths.iter().all(|p| *p == Path::Relay),
            "the transfer did not stay on the relay: {paths:?}"
        );
        assert!(
            moved.warnings.is_empty(),
            "the sender showed trouble: {:?}",
            moved.warnings
        );
    }

    /// A connection that never greets is a second way to dial or a look for a
    /// direct path: the sender says nothing about it but one line for the log.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_connection_that_does_not_greet_is_not_shown_by_the_sender() {
        let off = || Relays::choose(&Relay::Off, &[], RelayMap::empty()).unwrap();
        let mut sender = sending(off()).await;
        let addr = crate::ticket::decode(&sender.ticket).unwrap();
        let ep = bind(&off(), false, None).await.unwrap();
        let conn = ep.connect(addr, srsendd_proto::limits::ALPN).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        conn.close(0u32.into(), b"");
        let mut lines = Vec::new();
        let wait = tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(event) = sender._events.recv().await {
                match event {
                    Event::Debug(line) if line.contains("still waiting") => {
                        lines.push(line);
                        // A moment more, for anything that should not come.
                        tokio::time::sleep(Duration::from_millis(300)).await;
                        while let Ok(event) = sender._events.try_recv() {
                            assert!(matches!(event, Event::Debug(_)), "{event:?}");
                        }
                        return;
                    }
                    Event::Debug(_) => {}
                    other => panic!("the sender showed {other:?}"),
                }
            }
        })
        .await;
        assert!(wait.is_ok(), "no line for the log");
        assert_eq!(lines.len(), 1, "{lines:?}");
        ep.close().await;
        sender.stop.send(true).unwrap();
        let _ = sender.done.await;
    }

    /// A device connects, sees the offer and goes away without an answer: the
    /// sender is told that nobody is there, once, and again that somebody is
    /// when the next device comes.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_sender_learns_that_the_connected_device_left() {
        let off = || Relays::choose(&Relay::Off, &[], RelayMap::empty()).unwrap();
        let mut sender = sending(off()).await;
        let mut first = receiving(off(), sender.ticket.clone());
        let _unanswered = loop {
            if let Event::Offer { reply, .. } = first.events.recv().await.unwrap() {
                break reply;
            }
        };
        first.stop.send(true).unwrap();
        let _ = first.done.await;
        let mut seen = Vec::new();
        let left = tokio::time::timeout(Duration::from_secs(20), async {
            while let Some(event) = sender._events.recv().await {
                match event {
                    Event::Connected => seen.push("connected"),
                    Event::Left => {
                        seen.push("left");
                        return;
                    }
                    _ => {}
                }
            }
        })
        .await;
        assert!(left.is_ok(), "the sender was not told: {seen:?}");
        assert_eq!(seen, ["connected", "left"]);

        let mut second = receiving(off(), sender.ticket.clone());
        while let Some(event) = second.events.recv().await {
            if let Event::Offer { reply, .. } = event {
                reply.send(true).unwrap();
            }
        }
        second.done.await.unwrap().unwrap();
        sender.done.await.unwrap().unwrap();
        while let Ok(event) = sender._events.try_recv() {
            match event {
                Event::Connected => seen.push("connected"),
                Event::Left => seen.push("left"),
                _ => {}
            }
        }
        assert_eq!(seen, ["connected", "left", "connected"]);
    }

    /// A way to the relay at `url` on which everything takes `each_way` longer.
    /// Once `deaf` is set, nothing more comes back to those who connected
    /// after `late` was set.
    async fn far(
        url: &str,
        each_way: Duration,
        late: Arc<std::sync::atomic::AtomicBool>,
        deaf: Arc<std::sync::atomic::AtomicBool>,
    ) -> String {
        use std::sync::atomic::Ordering::SeqCst;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let target = url
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_string();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let (client, _) = listener.accept().await.unwrap();
                let came_late = late.load(SeqCst);
                let server = tokio::net::TcpStream::connect(&target).await.unwrap();
                let (client, server) = (client.into_split(), server.into_split());
                let ways = [(client.0, server.1, false), (server.0, client.1, came_late)];
                for (mut from, mut to, back_to_late) in ways {
                    let (queue, mut due) = mpsc::unbounded_channel();
                    tokio::spawn(async move {
                        let mut bytes = vec![0u8; 16 * 1024];
                        while let Ok(n @ 1..) = from.read(&mut bytes).await {
                            let at = tokio::time::Instant::now() + each_way;
                            if queue.send((at, bytes[..n].to_vec())).is_err() {
                                break;
                            }
                        }
                    });
                    let deaf = deaf.clone();
                    tokio::spawn(async move {
                        while let Some((at, bytes)) = due.recv().await {
                            tokio::time::sleep_until(at).await;
                            if back_to_late && deaf.load(SeqCst) {
                                continue;
                            }
                            if to.write_all(&bytes).await.is_err() {
                                break;
                            }
                        }
                    });
                }
            }
        });
        format!("http://{address}")
    }

    /// A complete transfer ends soon when the goodbye is not answered. The
    /// only way between the two is a relay two seconds away, there and back,
    /// and from the moment the text has arrived nothing comes back to the
    /// receiver. A closed connection that hears nothing is kept for three
    /// timeouts of its path.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_complete_transfer_ends_soon_when_the_goodbye_is_not_answered() {
        use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
        const EACH_WAY: Duration = Duration::from_millis(500);
        let (late, deaf) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let (_up, url) = relay_server().await;
        let url = far(&url, EACH_WAY, late.clone(), deaf.clone()).await;
        let sender = sending(relay_only(&[&url])).await;
        late.store(true, SeqCst);
        let mut receiver = receiving(relay_only(&[&url]), sender.ticket.clone());
        let sender_done = tokio::spawn(async move {
            let result = sender.done.await.unwrap();
            (result, std::time::Instant::now())
        });

        // From the text on the receiver's side to each side's result.
        let mut shown = None;
        while let Some(event) = receiver.events.recv().await {
            match event {
                Event::Offer { reply, .. } => reply.send(true).unwrap(),
                Event::Text(text) => {
                    assert_eq!(text, "hello");
                    deaf.store(true, SeqCst);
                    shown = Some(std::time::Instant::now());
                }
                _ => {}
            }
        }
        let shown = shown.expect("the text did not arrive");
        let received = receiver.done.await.unwrap().map(|_| shown.elapsed());
        let (sent, at) = sender_done.await.unwrap();
        let sent = sent.map(|_| at.duration_since(shown));
        println!("ENDS received {received:?} sent {sent:?}");
        let (received, sent) = (received.unwrap(), sent.unwrap());
        // The sender hears that all arrived after one trip, and closes. The
        // receiver waits five seconds for the sender's goodbye, and closes.
        let slack = Duration::from_millis(1500);
        assert!(
            sent < EACH_WAY * 2 + END_CLOSE + slack,
            "the sender ended after {sent:?}"
        );
        assert!(
            received < Duration::from_secs(5) + END_CLOSE + slack,
            "the receiver ended after {received:?}"
        );
    }

    /// The ticket names one identity and another answers at its address.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_wrong_identity_is_not_dialled_again() {
        let off = || Relays::choose(&Relay::Off, &[], RelayMap::empty()).unwrap();
        let sender = sending(off()).await;
        let mut wrong = crate::ticket::decode(&sender.ticket).unwrap();
        wrong.id = iroh::SecretKey::generate().public();
        let ticket = crate::ticket::encode(wrong);
        let mut receiver = receiving(off(), ticket);
        while let Some(event) = receiver.events.recv().await {
            assert!(!matches!(event, Event::Waiting { .. }), "dialled again");
        }
        assert!(receiver.done.await.unwrap().is_err());
        sender.stop.send(true).unwrap();
        let _ = sender.done.await;
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_named_relay_is_the_only_one() {
        let (_named, named) = relay_server().await;
        let (_n0, n0) = relay_server().await;
        let url = Relay::Url(named.clone());
        let relays = Relays::choose(&url, &[&dead()], map(&n0)).unwrap();
        let (urls, ticket, _) = settle(relays).await;
        assert_eq!(urls, std::slice::from_ref(&named));
        assert_eq!(ticket, [named]);
        // Also when it is down: asking for one relay never adds others.
        let url = Relay::Url(dead());
        let relays = Relays::choose(&url, &[&dead()], map(&n0)).unwrap();
        assert!(settle(relays).await.0.is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn off_means_no_relay() {
        let (_n0, n0) = relay_server().await;
        let relays = Relays::choose(&Relay::Off, &[&dead()], map(&n0)).unwrap();
        assert!(relays.fallback.is_none());
        let (urls, ticket, _) = settle(relays).await;
        assert!(urls.is_empty() && ticket.is_empty());
    }

    #[test]
    fn the_default_is_our_two_relays_and_n0_only_when_asked() {
        let ours: RelayMap = OUR_RELAYS
            .iter()
            .map(|url| url.parse::<RelayUrl>().unwrap())
            .collect();
        let relays = Relays::of(&Relay::Default, Network::default()).unwrap();
        assert!(relays.mode == RelayMode::Custom(ours.clone()));
        assert_eq!(relays.ours.len(), 2);
        assert!(relays.fallback.is_none());
        let relays = Relays::of(&Relay::N0, Network::default()).unwrap();
        assert!(relays.mode == RelayMode::Custom(ours));
        assert!(!relays.fallback.unwrap().is_empty());
    }
}

#[cfg(test)]
mod cipher_tests {
    use super::chacha_first;

    #[test]
    fn a_receiver_asks_for_chacha_first_and_keeps_aes_128() {
        let p = chacha_first();
        let names: Vec<_> = p.cipher_suites.iter().map(|s| s.suite()).collect();
        assert_eq!(
            names[0],
            rustls::CipherSuite::TLS13_CHACHA20_POLY1305_SHA256
        );
        assert!(names.contains(&rustls::CipherSuite::TLS13_AES_128_GCM_SHA256));
        assert_eq!(p.kx_groups[0].name(), rustls::NamedGroup::from(0x11ec));
    }
}
