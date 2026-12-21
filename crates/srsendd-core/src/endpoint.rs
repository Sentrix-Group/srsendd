//! Setup of the local endpoint and the things around it.

use std::path::PathBuf;
use std::time::Duration;

use iroh::endpoint::{BindOpts, Connection, PathEvent, QuicTransportConfig, VarInt, presets};
use iroh::{Endpoint, RelayMap, RelayMode, RelayUrl, TransportAddr};
use iroh_mdns_address_lookup::MdnsAddressLookup;
use srsendd_proto::limits::ALPN;
use tokio_stream::StreamExt;

use crate::error::{Error, failed};
use crate::event::{Event, Path, Sink};

/// Which relays to use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Relay {
    /// The public n0 relays.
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
/// How long a sender waits for its relay before showing the ticket anyway, so
/// that it also works without internet.
const ONLINE_WAIT: Duration = Duration::from_secs(3);

/// Binds an endpoint. A sender listens and announces itself on the LAN; a
/// receiver only looks. `port` fixes the UDP port instead of a random one.
pub(crate) async fn bind(
    relay: &Relay,
    sender: bool,
    port: Option<u16>,
) -> Result<Endpoint, Error> {
    let relay_mode = match relay {
        Relay::Default => RelayMode::Default,
        Relay::Off => RelayMode::Disabled,
        Relay::Url(url) => RelayMode::Custom(RelayMap::from(
            url.parse::<RelayUrl>()
                .map_err(|e| failed("bad relay URL", e))?,
        )),
    };
    // A sender accepts one control stream and no data; a receiver the reverse.
    let (bidi, uni): (u32, u32) = if sender { (1, 0) } else { (0, 1) };
    let transport = QuicTransportConfig::builder()
        .stream_receive_window(VarInt::from_u32(STREAM_WINDOW))
        .max_concurrent_bidi_streams(VarInt::from_u32(bidi))
        .max_concurrent_uni_streams(VarInt::from_u32(uni))
        .build();
    let mut builder = Endpoint::builder(presets::Minimal)
        .relay_mode(relay_mode)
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

/// Waits until the endpoint has addresses worth putting in a ticket.
pub(crate) async fn ready(ep: &Endpoint, relay: &Relay) {
    if *relay == Relay::Off {
        for _ in 0..40 {
            if ep.addr().ip_addrs().next().is_some() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    } else {
        let _ = tokio::time::timeout(ONLINE_WAIT, ep.online()).await;
    }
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
