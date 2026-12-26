//! How the browser engine encrypts, and how to see what was agreed.
//!
//! A browser has no AES instructions it can reach from WebAssembly, so `ring`
//! does AES in software there: about 20 MB/s. ChaCha20-Poly1305 does not need
//! them and is several times faster, so this side asks for it first. AES-128
//! stays in the list because QUIC protects its first packets with it.

use std::cell::RefCell;
use std::sync::Arc;

use iroh::endpoint::{Connection, QuicTransportConfig, VarInt};
use noq::crypto::rustls::HandshakeData;
use rustls::CipherSuite;
use rustls::crypto::CryptoProvider;

/// The window of one stream, as in the program (`srsendd-core`): a relay path
/// has a long round trip, and a small window caps the speed at window / RTT.
const STREAM_WINDOW: u32 = 8_000_000;

/// The provider iroh would use, with ChaCha20-Poly1305 moved to the front of
/// the TLS 1.3 suites. The key exchange order is left alone: X25519MLKEM768
/// stays first.
pub(crate) fn provider() -> Arc<CryptoProvider> {
    let base = iroh::tls::default_provider();
    let mut suites = base.cipher_suites.clone();
    suites.sort_by_key(|s| s.suite() != CipherSuite::TLS13_CHACHA20_POLY1305_SHA256);
    Arc::new(CryptoProvider {
        cipher_suites: suites,
        ..(*base).clone()
    })
}

/// The transport settings of the program, so that both ends of a transfer
/// grant the same window. `bidi` and `uni` are how many streams the peer may
/// open.
///
/// Nobody asks the other side to answer less often: noq 1.7.0 writes that
/// request into a packet without looking at the room left, and the program
/// on the other side then ends by itself now and then (n0-computer/noq#957).
/// It made a browser that receives faster, so turn it on again, here and in
/// the program, when noq has a fix and the two tests that cut the direct path
/// run 150 times with it, six at a time, without one abort.
pub(crate) fn transport(bidi: u32, uni: u32) -> QuicTransportConfig {
    QuicTransportConfig::builder()
        .ack_frequency_config(None)
        .stream_receive_window(VarInt::from_u32(STREAM_WINDOW))
        .max_concurrent_bidi_streams(VarInt::from_u32(bidi))
        .max_concurrent_uni_streams(VarInt::from_u32(uni))
        .build()
}

thread_local! {
    static SUITE: RefCell<String> = const { RefCell::new(String::new()) };
}

struct Watch;

impl log::Log for Watch {
    fn enabled(&self, m: &log::Metadata<'_>) -> bool {
        m.target().starts_with("rustls")
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let text = record.args().to_string();
        if let Some(name) = text.strip_prefix("Using ciphersuite ") {
            SUITE.with(|s| *s.borrow_mut() = name.to_string());
        }
    }

    fn flush(&self) {}
}

/// Starts remembering which cipher suite a client handshake picked. rustls
/// reports it only through its log, and only on the client side.
pub(crate) fn watch() {
    if log::set_logger(&Watch).is_ok() {
        log::set_max_level(log::LevelFilter::Debug);
    }
}

/// What was agreed with the peer: the key exchange group, and (when this end
/// was the TLS client) the cipher suite.
pub(crate) fn negotiated(conn: &Connection) -> String {
    let group = conn
        .handshake_data()
        .and_then(|d| d.downcast::<HandshakeData>().ok())
        .and_then(|d| d.negotiated_key_exchange_group)
        .map_or_else(|| "unknown".to_string(), |g| format!("{g:?}"));
    let suite = SUITE.with(|s| s.borrow().clone());
    if suite.is_empty() {
        format!("key exchange {group}")
    } else {
        format!("key exchange {group}, cipher {suite}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chacha_comes_first_and_aes_128_stays() {
        let p = provider();
        let names: Vec<_> = p.cipher_suites.iter().map(|s| s.suite()).collect();
        assert_eq!(names[0], CipherSuite::TLS13_CHACHA20_POLY1305_SHA256);
        assert!(names.contains(&CipherSuite::TLS13_AES_128_GCM_SHA256));
    }

    #[test]
    fn the_hybrid_key_exchange_stays_first() {
        let p = provider();
        assert_eq!(p.kx_groups[0].name(), rustls::NamedGroup::from(0x11ec));
    }
}
