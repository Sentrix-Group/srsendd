//! Limits applied to everything a peer sends, checked before memory is used.

use reliakit_codec::DecodeLimits;

/// Protocol version carried in `Hello`.
pub const VERSION: u32 = 1;
/// ALPN identifier of the protocol.
pub const ALPN: &[u8] = b"srsendd/1";

/// Size of one chunk. Every chunk is hashed with BLAKE3 on its own.
pub const CHUNK: usize = 4 * 1024 * 1024;

/// Largest control frame payload.
pub const MAX_FRAME: usize = 64 * 1024;
/// Most items in one offer.
pub const MAX_ITEMS: u32 = 100_000;
/// Most encoded bytes of all offer frames together.
pub const MAX_OFFER_BYTES: usize = 32 * 1024 * 1024;
/// Most file bytes in one offer (1 TiB).
pub const MAX_TOTAL_BYTES: u64 = 1 << 40;
/// Longest text message.
pub const MAX_TEXT: usize = 32 * 1024;
/// Longest name a device gives itself, in characters.
pub const MAX_DEVICE_NAME: usize = 32;
/// Longest relative path, in bytes.
pub const MAX_PATH: usize = 1024;
/// Longest path component, in bytes.
pub const MAX_COMPONENT: usize = 255;
/// Most components in a path.
pub const MAX_DEPTH: usize = 32;

/// Limits for decoding one control frame.
pub fn decode_limits() -> DecodeLimits {
    DecodeLimits::conservative().with_max_bytes(MAX_FRAME)
}
