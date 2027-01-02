//! Control messages, offered items and their framing.
//!
//! Variant order is part of the wire format: the derive encodes the tag as the
//! zero-based declaration index.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use reliakit_codec::{CodecError, decode_from_slice_exact_with_limits, encode_to_vec};
use reliakit_derive::{CanonicalDecode, CanonicalEncode};

use crate::hash::Hash;
use crate::limits::{MAX_FRAME, decode_limits};

/// Extension map: unknown keys are carried and ignored.
pub type Ext = BTreeMap<u32, Vec<u8>>;

/// One offered thing.
#[derive(Debug, Clone, PartialEq, Eq, CanonicalEncode, CanonicalDecode)]
pub enum Item {
    /// A file at a relative path.
    File {
        /// Path with `/` separators.
        path: String,
        /// Size in bytes.
        size: u64,
        /// Modification time, seconds since the Unix epoch, 0 if unknown.
        mtime: u64,
        /// Extensions.
        ext: Ext,
    },
    /// A directory, listed so that empty ones are kept.
    Folder {
        /// Path with `/` separators.
        path: String,
        /// Extensions.
        ext: Ext,
    },
    /// A text message.
    Text {
        /// The text.
        body: String,
        /// Extensions.
        ext: Ext,
    },
}

impl Item {
    /// Bytes of file data this item stands for.
    pub fn size(&self) -> u64 {
        match self {
            Self::File { size, .. } => *size,
            Self::Text { body, .. } => body.len() as u64,
            Self::Folder { .. } => 0,
        }
    }
}

/// How much of one item the receiver already has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, CanonicalEncode, CanonicalDecode)]
pub struct Have {
    /// Index of the item in the offer.
    pub item: u32,
    /// First chunk the receiver wants, or [`Have::ALL`].
    pub next_chunk: u64,
    /// Hash of chunk `next_chunk - 1`, so the sender can see that its file is
    /// still the same.
    pub last_hash: Hash,
}

impl Have {
    /// The whole file is already stored: do not send it.
    pub const ALL: u64 = u64::MAX;
}

/// Why a transfer stops.
pub mod reason {
    /// The receiver said no.
    pub const DECLINED: u32 = 1;
    /// The receiver could not verify or store the data.
    pub const FAILED: u32 = 2;
    /// The sender is already sending to another receiver. Sent before the
    /// offer, so that this receiver learns nothing about what is offered.
    pub const BUSY: u32 = 3;
    /// The sender took the transfer back from this receiver, to give it to
    /// another device.
    pub const RELEASED: u32 = 4;
}

/// Keys of [`Control::Hello`]'s `ext`: what a side offers beyond version 1.
pub mod hello {
    /// This side takes and sends [`super::Control::Progress`]. A side sends it
    /// only when the other announced it too; a peer that does not know the key
    /// ignores it, which is how builds from before it keep working.
    pub const PROGRESS: u32 = 1;
    /// From the receiver: a random [`CLAIM_LEN`] byte token that stays the same
    /// when the receiver comes back after being stopped or killed, with a new
    /// identity. The sender gives the transfer to the first token that accepts
    /// and turns every other away with [`super::reason::BUSY`]. A receiver that
    /// sends none is an older build: it is served as before while nobody holds
    /// the transfer.
    pub const CLAIM: u32 = 2;
    /// What the device calls itself, as UTF-8: "Pixel 8", "Linux computer",
    /// "Chrome on Windows". Anybody can claim any name, so it says nothing
    /// about who the other side is. The reader cleans it with
    /// [`crate::name::device`] before it is shown; a side that sends none, or
    /// one that is empty after cleaning, has no name.
    pub const NAME: u32 = 3;
    /// From the receiver: it takes [`super::Control::Progress`] from the
    /// sender as a sign of life. A sender sends one now and then while it reads
    /// the part of a file that a resume skips and has no data to send, and
    /// only to a receiver that announced this. The number in it means nothing.
    pub const ALIVE: u32 = 4;
}

/// Length of the token in [`hello::CLAIM`].
pub const CLAIM_LEN: usize = 16;

/// Most [`Control::Progress`] messages a sender takes per second, on average.
pub const PROGRESS_PER_SECOND: u32 = 4;

/// Lets so many messages a second through, with a short burst: for
/// [`Control::Progress`], which a peer can send as often as it likes. The caller
/// supplies the clock, since this crate has none.
#[derive(Debug, Clone)]
pub struct RateGate {
    per_second: u64,
    /// Thousandths of a message.
    tokens: u64,
    at_ms: u64,
}

impl RateGate {
    /// A gate that starts with a burst of two seconds' worth.
    pub const fn new(per_second: u32, now_ms: u64) -> Self {
        Self {
            per_second: per_second as u64,
            tokens: per_second as u64 * 2000,
            at_ms: now_ms,
        }
    }

    /// Whether a message arriving at `now_ms` is let through.
    pub fn take(&mut self, now_ms: u64) -> bool {
        let burst = self.per_second * 2000;
        let gained = now_ms
            .saturating_sub(self.at_ms)
            .saturating_mul(self.per_second);
        self.tokens = self.tokens.saturating_add(gained).min(burst);
        self.at_ms = self.at_ms.max(now_ms);
        if self.tokens >= 1000 {
            self.tokens -= 1000;
            true
        } else {
            false
        }
    }
}

/// A message on the control stream.
#[derive(Debug, Clone, PartialEq, Eq, CanonicalEncode, CanonicalDecode)]
pub enum Control {
    /// Opens the session, both directions.
    Hello {
        /// Protocol version.
        version: u32,
        /// Extensions.
        ext: Ext,
    },
    /// Announces an offer. `count` items follow in [`Control::Items`] frames.
    Offer {
        /// Number of items.
        count: u32,
        /// Sum of the item sizes.
        total_bytes: u64,
        /// Extensions.
        ext: Ext,
    },
    /// The next items of the offer.
    Items {
        /// Items in offer order.
        items: Vec<Item>,
        /// Extensions.
        ext: Ext,
    },
    /// What the receiver already has, sent before [`Control::Accept`].
    Resume {
        /// Partly or completely stored items.
        have: Vec<Have>,
        /// Extensions.
        ext: Ext,
    },
    /// The receiver wants the data.
    Accept {
        /// Extensions.
        ext: Ext,
    },
    /// Either side stops the transfer. See [`reason`].
    Cancel {
        /// Why.
        reason: u32,
        /// Extensions.
        ext: Ext,
    },
    /// The receiver has verified and stored everything.
    Complete {
        /// Extensions.
        ext: Ext,
    },
    /// How much of the offer the receiver holds, from the receiver while the
    /// data flows. Only after both `Hello`s announced [`hello::PROGRESS`].
    /// Always the last variant: the tag is the wire format.
    Progress {
        /// Bytes of the offer received, counting what a resume already had.
        bytes: u64,
        /// Extensions.
        ext: Ext,
    },
}

/// A frame that cannot be produced or accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    /// Longer than [`MAX_FRAME`].
    TooLarge(usize),
    /// The payload does not decode.
    Codec(CodecError),
}

impl core::fmt::Display for FrameError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooLarge(n) => write!(f, "frame of {n} bytes is over the {MAX_FRAME} byte limit"),
            Self::Codec(e) => write!(f, "bad message: {}", e.message()),
        }
    }
}

impl core::error::Error for FrameError {}

/// Encodes a message as a `u32` little-endian length followed by the payload.
pub fn encode_frame(msg: &Control) -> Result<Vec<u8>, FrameError> {
    let payload = encode_to_vec(msg).map_err(FrameError::Codec)?;
    if payload.len() > MAX_FRAME {
        return Err(FrameError::TooLarge(payload.len()));
    }
    let mut out = Vec::with_capacity(4 + payload.len());
    out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Checks a length prefix before a buffer is allocated for it.
pub fn frame_len(header: [u8; 4]) -> Result<usize, FrameError> {
    let len = u32::from_le_bytes(header) as usize;
    if len > MAX_FRAME {
        return Err(FrameError::TooLarge(len));
    }
    Ok(len)
}

/// Decodes a payload. Unknown variants and trailing bytes are errors.
pub fn decode(payload: &[u8]) -> Result<Control, FrameError> {
    if payload.len() > MAX_FRAME {
        return Err(FrameError::TooLarge(payload.len()));
    }
    decode_from_slice_exact_with_limits(payload, decode_limits()).map_err(FrameError::Codec)
}

/// Header in front of each file on the data stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataHeader {
    /// Index of the item, or [`DataHeader::END`] after the last file.
    pub item: u32,
    /// First chunk that follows.
    pub start_chunk: u64,
}

impl DataHeader {
    /// Encoded length.
    pub const LEN: usize = 12;
    /// Item index that ends the stream.
    pub const END: u32 = u32::MAX;

    /// Encodes the header.
    pub fn encode(self) -> [u8; Self::LEN] {
        let mut out = [0; Self::LEN];
        out[..4].copy_from_slice(&self.item.to_le_bytes());
        out[4..].copy_from_slice(&self.start_chunk.to_le_bytes());
        out
    }

    /// Decodes a header.
    pub fn decode(bytes: [u8; Self::LEN]) -> Self {
        let [a, b, c, d, rest @ ..] = bytes;
        Self {
            item: u32::from_le_bytes([a, b, c, d]),
            start_chunk: u64::from_le_bytes(rest),
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::vec;

    use super::*;

    fn samples() -> Vec<Control> {
        let mut ext = Ext::new();
        ext.insert(7, vec![1, 2, 3]);
        vec![
            Control::Hello {
                version: 1,
                ext: ext.clone(),
            },
            Control::Offer {
                count: 3,
                total_bytes: 5,
                ext: Ext::new(),
            },
            Control::Items {
                items: vec![
                    Item::File {
                        path: "a/b".into(),
                        size: 3,
                        mtime: 9,
                        ext: ext.clone(),
                    },
                    Item::Folder {
                        path: "d".into(),
                        ext: Ext::new(),
                    },
                    Item::Text {
                        body: "hi".into(),
                        ext: Ext::new(),
                    },
                ],
                ext: Ext::new(),
            },
            Control::Resume {
                have: vec![Have {
                    item: 0,
                    next_chunk: 4,
                    last_hash: [8; 32],
                }],
                ext: Ext::new(),
            },
            Control::Accept { ext: Ext::new() },
            Control::Cancel {
                reason: reason::DECLINED,
                ext: Ext::new(),
            },
            Control::Complete { ext },
            Control::Progress {
                bytes: 7,
                ext: Ext::new(),
            },
        ]
    }

    #[test]
    fn roundtrip_every_variant() {
        for msg in samples() {
            let frame = encode_frame(&msg).unwrap();
            let len = frame_len(frame[..4].try_into().unwrap()).unwrap();
            assert_eq!(len, frame.len() - 4);
            assert_eq!(decode(&frame[4..]).unwrap(), msg);
        }
    }

    #[test]
    fn the_gate_allows_a_burst_and_then_the_rate() {
        let mut gate = RateGate::new(4, 0);
        let first = (0..100).filter(|_| gate.take(0)).count();
        assert_eq!(first, 8);
        // A second later four more, however many ask.
        let later = (0..100).filter(|_| gate.take(1000)).count();
        assert_eq!(later, 4);
        // A clock that goes back gains nothing.
        assert!(!gate.take(0));
    }

    #[test]
    fn variant_tags_are_stable() {
        for (tag, msg) in samples().iter().enumerate() {
            assert_eq!(encode_to_vec(msg).unwrap()[..4], (tag as u32).to_le_bytes());
        }
    }

    #[test]
    fn unknown_variant_and_trailing_bytes_are_rejected() {
        assert!(matches!(
            decode(&99u32.to_le_bytes()),
            Err(FrameError::Codec(_))
        ));
        let mut payload = encode_to_vec(&Control::Accept { ext: Ext::new() }).unwrap();
        payload.push(0);
        assert!(decode(&payload).is_err());
    }

    #[test]
    fn claim_of_4_billion_items_is_rejected() {
        // Items (tag 2), then a Vec length of 4 billion and nothing else.
        let mut payload = 2u32.to_le_bytes().to_vec();
        payload.extend_from_slice(&4_000_000_000u32.to_le_bytes());
        assert!(matches!(decode(&payload), Err(FrameError::Codec(_))));
    }

    #[test]
    fn oversize_frame_is_rejected_from_its_header() {
        assert!(frame_len((MAX_FRAME as u32 + 1).to_le_bytes()).is_err());
        assert!(frame_len(u32::MAX.to_le_bytes()).is_err());
    }

    #[test]
    fn data_header_roundtrip() {
        let h = DataHeader {
            item: 3,
            start_chunk: 1 << 40,
        };
        assert_eq!(DataHeader::decode(h.encode()), h);
    }
}
