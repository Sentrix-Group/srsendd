//! Setup of the local endpoint and the things around it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iroh::endpoint::{BindOpts, Connection, PathEvent, QuicTransportConfig, VarInt, presets};
use iroh::{Endpoint, EndpointAddr, RelayConfig, RelayMap, RelayMode, RelayUrl, TransportAddr};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use reliakit_timeout::Timeout;
use srsendd_proto::limits::ALPN;
use tokio_stream::StreamExt;

use crate::error::{Error, failed};
use crate::event::{Event, Path, Sink};

/// Which relays to use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Relay {
    /// The srsendd relays, with the public n0 relays if neither answers.
    #[default]
    Default,
    /// No relay: only direct connections.
    Off,
    /// One relay at this URL.
    Url(String),
}

/// Per-stream receive window. The QUIC default limits throughput as soon as the
/// round trip is long.
const STREAM_WINDOW: u32 = 8_000_000;
/// The relays used unless another one is named: Jakarta and Singapore. iroh
/// takes the nearest one that answers.
const OUR_RELAYS: [&str; 2] = [
    "https://relay-jkt.sentrixgroup.id/",
    "https://relay.sentrixgroup.id/",
];
/// How long to wait for a relay before falling back, and how long a sender
/// waits before showing the ticket anyway, so that it also works without
/// internet. Where UDP is blocked, iroh needs just over 3 s to settle on a
/// relay that works, so this has to be longer than that.
const RELAY_WAIT: Duration = Duration::from_secs(5);

/// The relays to start with, and those to add if they do not answer.
pub(crate) struct Relays {
    mode: RelayMode,
    fallback: Option<RelayMap>,
    /// Our own relays, all of which go into a ticket.
    ours: Vec<RelayUrl>,
}

impl Relays {
    fn choose(relay: &Relay, ours: &[&str], n0: RelayMap) -> Result<Self, Error> {
        let parse = |url: &str| {
            url.parse::<RelayUrl>()
                .map_err(|e| failed("bad relay URL", e))
        };
        let custom = |urls: &[RelayUrl]| RelayMode::Custom(urls.iter().cloned().collect());
        let (mode, fallback, ours) = match relay {
            Relay::Default => {
                let ours = ours
                    .iter()
                    .map(|url| parse(url))
                    .collect::<Result<Vec<_>, _>>()?;
                (custom(&ours), Some(n0), ours)
            }
            Relay::Off => (RelayMode::Disabled, None, Vec::new()),
            Relay::Url(url) => (custom(&[parse(url)?]), None, Vec::new()),
        };
        Ok(Self {
            mode,
            fallback,
            ours,
        })
    }

    /// The srsendd relays first for [`Relay::Default`], else what was asked.
    pub(crate) fn of(relay: &Relay) -> Result<Self, Error> {
        Self::choose(relay, &OUR_RELAYS, RelayMode::Default.relay_map())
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
    let transport = QuicTransportConfig::builder()
        .stream_receive_window(VarInt::from_u32(STREAM_WINDOW))
        .max_concurrent_bidi_streams(VarInt::from_u32(bidi))
        .max_concurrent_uni_streams(VarInt::from_u32(uni))
        .build();
    let mut builder = Endpoint::builder(presets::Minimal)
        .relay_mode(relays.mode.clone())
        .transport_config(transport)
        .address_lookup(
            MdnsAddressLookup::builder()
                .service_name("srsendd")
                .advertise(sender),
        );
    if sender {
        builder = builder.alpns(vec![ALPN.to_vec()]);
    }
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
    } else if !online_within(&ep, RELAY_WAIT).await
        && let Some(others) = &relays.fallback
    {
        silent(events);
        // A new endpoint with the whole n0 set lets iroh choose among them as it
        // does by itself. Added one by one, the first to connect would win.
        ep.close().await;
        let others = Relays {
            mode: RelayMode::Custom(others.clone()),
            fallback: None,
            ours: Vec::new(),
        };
        ep = bind(&others, true, port).await?;
        online_within(&ep, RELAY_WAIT).await;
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
    // After the fallback to n0 ours are not in use.
    if !addr.relay_urls().any(|url| relays.ours.contains(url)) {
        return addr;
    }
    relays
        .ours
        .iter()
        .fold(addr, |addr, url| addr.with_relay_url(url.clone()))
}

/// Reports the selected path now and whenever it changes.
pub(crate) fn watch_path(conn: &Connection, events: Sink) -> tokio::task::JoinHandle<()> {
    // Subscribe before the snapshot so that nothing is missed.
    let mut changes = conn.path_events();
    let kind = |addr: &TransportAddr| {
        if addr.is_relay() {
            Path::Relay
        } else {
            Path::Direct
        }
    };
    let mut last = None;
    if let Some(p) = conn.paths().iter().find(|p| p.is_selected()) {
        last = Some(kind(p.remote_addr()));
        let _ = events.send(Event::Path(kind(p.remote_addr())));
    }
    tokio::spawn(async move {
        while let Some(change) = changes.next().await {
            if let PathEvent::Selected { remote_addr, .. } = change
                && last != Some(kind(&remote_addr))
            {
                last = Some(kind(&remote_addr));
                let _ = events.send(Event::Path(kind(&remote_addr)));
            }
        }
    })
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

#[cfg(test)]
mod tests {
    use std::net::Ipv4Addr;

    use iroh_relay::server::{RelayConfig as ServerRelay, Server, ServerConfig};
    use tokio::sync::mpsc;

    use super::*;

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
        while let Some(Event::Debug(line)) = inbox.recv().await {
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
        let relays = Relays::choose(&Relay::Default, &list, map(&n0)).unwrap();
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
    async fn both_of_ours_down_falls_back_to_n0() {
        let (_n0, n0) = relay_server().await;
        let list = [dead(), dead()];
        let list = [list[0].as_str(), list[1].as_str()];
        let relays = Relays::choose(&Relay::Default, &list, map(&n0)).unwrap();
        let (urls, ticket, said) = settle(relays).await;
        assert_eq!(urls, std::slice::from_ref(&n0));
        assert_eq!(ticket, [n0]);
        assert!(said.contains("did not answer"), "{said}");
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_receiver_adds_the_fallback_when_ours_are_silent() {
        let (_n0, n0) = relay_server().await;
        let relays = Relays::choose(&Relay::Default, &[&dead()], map(&n0)).unwrap();
        let ep = bind(&relays, false, None).await.unwrap();
        let (events, _inbox) = mpsc::unbounded_channel();
        fall_back(&ep, &relays, &events).await;
        assert!(online_within(&ep, RELAY_WAIT).await);
        ep.close().await;
    }

    /// The sender's relay dies after the ticket was made. Direct paths are off,
    /// so only the other relay can carry the connection.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_old_ticket_works_after_the_senders_relay_dies() {
        let (first, first_url) = relay_server().await;
        let (second, second_url) = relay_server().await;
        let list = [first_url.as_str(), second_url.as_str()];
        let relays = Relays::choose(&Relay::Default, &list, RelayMap::empty()).unwrap();
        let (events, _inbox) = mpsc::unbounded_channel();
        let sender = listen(&relays, None, &events).await.unwrap();
        let ticket = address(&sender, &relays);
        let home = sender.addr().relay_urls().next().unwrap().to_string();
        let _survivor = if home == first_url {
            first.shutdown().await.unwrap();
            second
        } else {
            second.shutdown().await.unwrap();
            first
        };

        let accept = tokio::spawn({
            let sender = sender.clone();
            async move {
                while let Some(incoming) = sender.accept().await {
                    if let Ok(conn) = incoming.await {
                        conn.closed().await;
                    }
                }
            }
        });
        let receiver = Endpoint::builder(presets::Minimal)
            .relay_mode(relays.mode.clone())
            .clear_ip_transports()
            .bind()
            .await
            .unwrap();
        let mut only_relays = EndpointAddr::new(ticket.id);
        for url in ticket.relay_urls() {
            only_relays = only_relays.with_relay_url(url.clone());
        }
        let start = Instant::now();
        let connected = loop {
            let attempt = receiver.connect(only_relays.clone(), ALPN);
            if let Ok(Ok(conn)) = tokio::time::timeout(Duration::from_secs(10), attempt).await {
                break Some(conn);
            }
            if start.elapsed() > Duration::from_secs(90) {
                break None;
            }
        };
        println!(
            "connected {} after {:?}",
            connected.is_some(),
            start.elapsed()
        );
        assert!(connected.is_some(), "the old ticket stopped working");
        drop(connected);
        receiver.close().await;
        accept.abort();
        sender.close().await;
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
    fn the_default_is_our_two_relays_with_n0_behind_them() {
        let relays = Relays::of(&Relay::Default).unwrap();
        let ours: RelayMap = OUR_RELAYS
            .iter()
            .map(|url| url.parse::<RelayUrl>().unwrap())
            .collect();
        assert!(relays.mode == RelayMode::Custom(ours));
        assert_eq!(relays.ours.len(), 2);
        assert!(!relays.fallback.unwrap().is_empty());
    }
}
