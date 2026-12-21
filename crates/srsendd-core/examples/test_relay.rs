//! A relay over plain HTTP for tests that need one outside the test process,
//! such as `crates/srsendd-e2e/net/cgnat.sh`. It has no TLS and no QUIC, which
//! to an endpoint looks like a network that blocks UDP. Never run it where
//! others can reach it.
//!
//! `test_relay [PORT]` listens on all addresses, default port 3340.

use iroh_relay::server::{RelayConfig, Server, ServerConfig};

#[tokio::main]
async fn main() {
    let port = std::env::args()
        .nth(1)
        .and_then(|p| p.parse().ok())
        .unwrap_or(3340);
    let mut config = ServerConfig::default();
    config.relay = Some(RelayConfig::new((std::net::Ipv4Addr::UNSPECIFIED, port)));
    let server = Server::spawn(config).await.expect("cannot start the relay");
    println!("relay up on port {port}");
    let _ = tokio::signal::ctrl_c().await;
    server.shutdown().await.ok();
}
