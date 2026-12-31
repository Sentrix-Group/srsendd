//! Nearby: two devices on one network agree on a short code before a ticket
//! is handed over. Only the arithmetic is here.
//!
//! The receiver commits to its nonce before it sees the sender's, and opens
//! it after. Whoever sits between the two cannot choose nonces that give both
//! sides the same code: it would have to guess it, one try in 10 000.
//!
//! In version 2 two devices that trust each other share a secret. Each proves
//! that it has it, for this session alone, and no code is needed.

use alloc::format;
use alloc::string::String;

/// The ALPN of the handover. Not the ALPN of a transfer.
pub const ALPN: &[u8] = b"srsendd/nearby/1";
/// The ALPN of the handover with proofs of trusted devices.
pub const ALPN_2: &[u8] = b"srsendd/nearby/2";
/// The first byte a sender writes.
pub const HELLO: u8 = 1;
/// The byte before a ticket, and the byte that says it arrived.
pub const TICKET: u8 = 2;
/// The bytes of a nonce, of a commitment and of an endpoint id.
pub const NONCE: usize = 32;
/// A ticket is about a hundred bytes. More than this is not one.
pub const MAX_TICKET: usize = 1024;
/// The devices a list holds.
pub const MAX_DEVICES: usize = 20;
/// How long the two people have to compare the code.
pub const COMPARE_SECS: u64 = 60;
/// The trusted devices a device can have, and the proofs a sender always writes.
pub const MAX_TRUSTED: usize = 32;
/// The label of the TLS exporter that gives a new pair its secret.
pub const PAIR_LABEL: &[u8] = b"srsendd nearby 2 pair secret";

fn hash(label: &str, parts: &[&[u8; 32]]) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new_derive_key(label);
    for part in parts {
        hasher.update(*part);
    }
    *hasher.finalize().as_bytes()
}

/// What the receiver sends first: it fixes its nonce without showing it.
pub fn commitment(sender: &[u8; 32], receiver: &[u8; 32], receiver_nonce: &[u8; 32]) -> [u8; 32] {
    hash(
        "srsendd nearby 1 commitment",
        &[sender, receiver, receiver_nonce],
    )
}

/// The four digits both screens show.
pub fn code(
    sender: &[u8; 32],
    receiver: &[u8; 32],
    sender_nonce: &[u8; 32],
    receiver_nonce: &[u8; 32],
) -> String {
    let h = hash(
        "srsendd nearby 1 code",
        &[sender, receiver, sender_nonce, receiver_nonce],
    );
    let n = u32::from_le_bytes([h[0], h[1], h[2], h[3]]) % 10_000;
    format!("{n:04}")
}

/// Who made a proof. The proof of one side is worth nothing as that of the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The device that has the ticket.
    Sender,
    /// The device that gets it.
    Receiver,
}

/// What a proof and a new pair secret are bound to.
#[derive(Debug, Clone, Copy)]
pub struct Session {
    /// The sender's endpoint id.
    pub sender: [u8; 32],
    /// The receiver's endpoint id.
    pub receiver: [u8; 32],
    /// The sender's nonce.
    pub sender_nonce: [u8; 32],
    /// The receiver's nonce.
    pub receiver_nonce: [u8; 32],
}

impl Session {
    /// Both ids and both nonces in a row: the context of the TLS exporter.
    pub fn context(&self) -> [[u8; 32]; 4] {
        [
            self.sender,
            self.receiver,
            self.sender_nonce,
            self.receiver_nonce,
        ]
    }

    /// Shows that `side` has `secret`. Comparing two of them takes the same
    /// time whatever is in them.
    pub fn proof(&self, secret: &[u8; 32], side: Side) -> blake3::Hash {
        let label: &[u8] = match side {
            Side::Sender => b"srsendd nearby 2 sender proof",
            Side::Receiver => b"srsendd nearby 2 receiver proof",
        };
        let mut hasher = blake3::Hasher::new_keyed(secret);
        hasher.update(label);
        hasher.update(self.context().as_flattened());
        hasher.finalize()
    }

    /// The place in `known` of the secret that one of `proofs` by `side` was
    /// made with. All are looked at, also after one fits.
    pub fn find<'a>(
        &self,
        known: impl IntoIterator<Item = &'a [u8; 32]>,
        side: Side,
        proofs: &[[u8; 32]],
    ) -> Option<usize> {
        let mut found = None;
        for (at, secret) in known.into_iter().enumerate() {
            let right = self.proof(secret, side);
            for proof in proofs {
                if right == *proof {
                    found = found.or(Some(at));
                }
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SESSION: Session = Session {
        sender: [1; 32],
        receiver: [2; 32],
        sender_nonce: [3; 32],
        receiver_nonce: [4; 32],
    };

    #[test]
    fn a_proof_fits_its_secret_and_no_other() {
        let known = [[7; 32], [8; 32], [9; 32]];
        let proof = *SESSION.proof(&[8; 32], Side::Sender).as_bytes();
        let all = [[0; 32], proof, [255; 32]];
        assert_eq!(SESSION.find(&known, Side::Sender, &all), Some(1));
        assert_eq!(SESSION.find(&known[..1], Side::Sender, &all), None);
        assert_eq!(SESSION.find(&[], Side::Sender, &all), None);
        assert_eq!(SESSION.find(&known, Side::Sender, &[]), None);
        // One bit off is not a proof.
        let mut off = proof;
        off[31] ^= 1;
        assert_eq!(SESSION.find(&known, Side::Sender, &[off]), None);
    }

    #[test]
    fn a_proof_of_one_side_is_not_one_of_the_other() {
        let known = [[7; 32]];
        for (made, asked) in [
            (Side::Sender, Side::Receiver),
            (Side::Receiver, Side::Sender),
        ] {
            let proof = *SESSION.proof(&known[0], made).as_bytes();
            assert_eq!(SESSION.find(&known, made, &[proof]), Some(0));
            assert_eq!(SESSION.find(&known, asked, &[proof]), None);
        }
    }

    #[test]
    fn a_proof_does_not_fit_another_session() {
        let known = [[7; 32]];
        let x = [5; 32];
        let swapped = Session {
            sender: SESSION.receiver,
            receiver: SESSION.sender,
            ..SESSION
        };
        let others = [
            Session {
                sender: x,
                ..SESSION
            },
            Session {
                receiver: x,
                ..SESSION
            },
            Session {
                sender_nonce: x,
                ..SESSION
            },
            Session {
                receiver_nonce: x,
                ..SESSION
            },
            swapped,
        ];
        for side in [Side::Sender, Side::Receiver] {
            let proof = *SESSION.proof(&known[0], side).as_bytes();
            for other in &others {
                assert_eq!(other.find(&known, side, &[proof]), None, "{other:?}");
            }
        }
    }

    /// Fixed for good: devices of different versions must agree on it.
    #[test]
    fn a_proof_is_the_keyed_hash_of_label_ids_and_nonces() {
        let mut text = b"srsendd nearby 2 sender proof".to_vec();
        for part in 1..5u8 {
            text.extend_from_slice(&[part; 32]);
        }
        let right = blake3::keyed_hash(&[7; 32], &text);
        assert_eq!(SESSION.proof(&[7; 32], Side::Sender), right);
    }

    #[test]
    fn the_code_has_four_digits_and_depends_on_every_part() {
        let (a, b, c, d) = ([1; 32], [2; 32], [3; 32], [4; 32]);
        let one = code(&a, &b, &c, &d);
        assert_eq!(one.len(), 4);
        assert!(one.bytes().all(|x| x.is_ascii_digit()));
        assert_eq!(one, code(&a, &b, &c, &d));
        // Each part changed alone: 32 codes of 10 000 cannot all be the first.
        let mut same = 0;
        for i in 5..13u8 {
            let x = [i; 32];
            for other in [
                code(&x, &b, &c, &d),
                code(&a, &x, &c, &d),
                code(&a, &b, &x, &d),
                code(&a, &b, &c, &x),
            ] {
                same += usize::from(other == one);
            }
        }
        assert!(same < 3, "{same} of 32 codes did not change");
        // The two sides are not interchangeable.
        assert_ne!(commitment(&a, &b, &c), commitment(&b, &a, &c));
        assert_ne!(commitment(&a, &b, &c), commitment(&a, &b, &d));
    }
}
