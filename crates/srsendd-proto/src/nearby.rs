//! Nearby: two devices on one network agree on a short code before a ticket
//! is handed over. Only the arithmetic is here.
//!
//! The receiver commits to its nonce before it sees the sender's, and opens
//! it after. Whoever sits between the two cannot choose nonces that give both
//! sides the same code: it would have to guess it, one try in 10 000.

use alloc::format;
use alloc::string::String;

/// The ALPN of the handover. Not the ALPN of a transfer.
pub const ALPN: &[u8] = b"srsendd/nearby/1";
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

#[cfg(test)]
mod tests {
    use super::*;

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
