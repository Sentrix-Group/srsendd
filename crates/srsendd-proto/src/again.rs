//! Finding each other again on a local network.
//!
//! When both devices of an accepted transfer move to another network at once,
//! such as a hotspot without internet, neither knows the other's new address
//! and no relay can pass it on. The sender then announces itself over mDNS, and
//! the receiver listens. The name that is announced is not the sender's id: it
//! is made from the receiver's claim token, which only the two of them know.

use alloc::vec::Vec;
use core::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use crate::msg::CLAIM_LEN;

/// The mDNS service of these announcements.
pub const SERVICE: &str = "srsendd-again";
/// Bytes of the announced name.
pub const NAME_LEN: usize = 16;
/// The addresses in one announcement.
pub const MAX_ADDRS: usize = 8;
/// Bytes of the check at the end of an announcement.
pub const MAC_LEN: usize = 16;
/// The longest announcement: a number, a count, the addresses and the check.
pub const MAX_SAID: usize = 8 + 1 + MAX_ADDRS * 19 + MAC_LEN;

fn keyed(context: &str, token: &[u8; CLAIM_LEN], sender: &[u8; 32]) -> blake3::Hasher {
    let mut hasher = blake3::Hasher::new_derive_key(context);
    hasher.update(token);
    hasher.update(sender);
    hasher
}

/// The name the sender announces and the receiver listens for. Without the
/// token it tells nothing about the sender's id, and so nothing of the ticket.
/// It is the same for as long as the transfer lasts.
#[must_use]
pub fn name(token: &[u8; CLAIM_LEN], sender: &[u8; 32]) -> [u8; NAME_LEN] {
    let mut name = [0; NAME_LEN];
    let hash = keyed("srsendd 1 find again name", token, sender).finalize();
    name.copy_from_slice(&hash.as_bytes()[..NAME_LEN]);
    name
}

/// The key of the check on what is announced. Only the two devices have it.
#[must_use]
pub fn key(token: &[u8; CLAIM_LEN], sender: &[u8; 32]) -> [u8; 32] {
    *keyed("srsendd 1 find again check", token, sender)
        .finalize()
        .as_bytes()
}

fn mac(key: &[u8; 32], body: &[u8]) -> [u8; MAC_LEN] {
    let mut mac = [0; MAC_LEN];
    mac.copy_from_slice(&blake3::keyed_hash(key, body).as_bytes()[..MAC_LEN]);
    mac
}

/// What the sender announces: a number that only grows, at most
/// [`MAX_ADDRS`] addresses with their ports, and a check over all of it that
/// only a holder of `key` can make. The name is said aloud, so anybody can
/// repeat it: without this check anybody could also say where the sender is.
#[must_use]
pub fn seal(key: &[u8; 32], number: u64, addrs: &[SocketAddr]) -> Vec<u8> {
    let addrs = &addrs[..addrs.len().min(MAX_ADDRS)];
    let mut said = Vec::with_capacity(MAX_SAID);
    said.extend_from_slice(&number.to_be_bytes());
    said.push(addrs.len() as u8);
    for addr in addrs {
        match addr.ip() {
            IpAddr::V4(ip) => {
                said.push(4);
                said.extend_from_slice(&ip.octets());
            }
            IpAddr::V6(ip) => {
                said.push(6);
                said.extend_from_slice(&ip.octets());
            }
        }
        said.extend_from_slice(&addr.port().to_be_bytes());
    }
    let check = mac(key, &said);
    said.extend_from_slice(&check);
    said
}

/// The number and the addresses of an announcement, or `None` when the check
/// does not fit or anything else is wrong with it. The check is looked at
/// before anything else is read.
#[must_use]
pub fn open(key: &[u8; 32], said: &[u8]) -> Option<(u64, Vec<SocketAddr>)> {
    if said.len() > MAX_SAID || said.len() < 9 + MAC_LEN {
        return None;
    }
    let (body, check) = said.split_at(said.len() - MAC_LEN);
    // Every byte is compared: the time tells nothing about where it differs.
    let differs = mac(key, body)
        .iter()
        .zip(check)
        .fold(0, |all, (a, b)| all | (a ^ b));
    if differs != 0 {
        return None;
    }
    let number = u64::from_be_bytes(body[..8].try_into().ok()?);
    let count = usize::from(body[8]);
    if count > MAX_ADDRS {
        return None;
    }
    let mut rest = &body[9..];
    let mut addrs = Vec::with_capacity(count);
    for _ in 0..count {
        let (kind, after) = rest.split_first()?;
        let len = match kind {
            4 => 4,
            6 => 16,
            _ => return None,
        };
        if after.len() < len + 2 {
            return None;
        }
        let (ip, after) = after.split_at(len);
        let ip = if len == 4 {
            IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(ip).ok()?))
        } else {
            IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(ip).ok()?))
        };
        let port = u16::from_be_bytes([after[0], after[1]]);
        addrs.push(SocketAddr::new(ip, port));
        rest = &after[2..];
    }
    rest.is_empty().then_some((number, addrs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_is_fixed_by_the_token_and_the_sender_and_shows_neither() {
        let (token, sender) = ([7; CLAIM_LEN], [9; 32]);
        let one = name(&token, &sender);
        assert_eq!(one, name(&token, &sender));
        assert_ne!(one, name(&[8; CLAIM_LEN], &sender));
        assert_ne!(one, name(&token, &[1; 32]));
        assert_ne!(one[..], sender[..NAME_LEN]);
        assert_ne!(one[..], token[..]);
        // The format is part of what two versions must agree on.
        let hex: alloc::string::String = one.iter().map(|b| alloc::format!("{b:02x}")).collect();
        assert_eq!(hex.len(), 2 * NAME_LEN);
    }

    fn at(text: &str) -> SocketAddr {
        text.parse().unwrap()
    }

    #[test]
    fn what_is_announced_opens_only_with_the_key_and_unchanged() {
        let k = key(&[7; CLAIM_LEN], &[9; 32]);
        let addrs = [at("192.168.43.1:4001"), at("[fd00::1]:4002")];
        let said = seal(&k, 5, &addrs);
        assert_eq!(open(&k, &said), Some((5, addrs.to_vec())));
        assert_eq!(open(&k, &seal(&k, 6, &[])), Some((6, Vec::new())));
        // Another transfer, or a stranger: another key.
        assert_eq!(open(&key(&[8; CLAIM_LEN], &[9; 32]), &said), None);
        assert_ne!(k, key(&[7; CLAIM_LEN], &[1; 32]));
        // Any byte changed, cut short, or with more behind it.
        for i in 0..said.len() {
            let mut bad = said.clone();
            bad[i] ^= 1;
            assert_eq!(open(&k, &bad), None, "byte {i}");
        }
        assert_eq!(open(&k, &said[..said.len() - 1]), None);
        assert_eq!(open(&k, &[]), None);
        let mut long = said.clone();
        long.push(0);
        assert_eq!(open(&k, &long), None);
    }

    #[test]
    fn an_announcement_never_holds_more_than_the_limit() {
        let k = [3; 32];
        let many: Vec<SocketAddr> = (0..40)
            .map(|n| SocketAddr::from(([10, 0, 0, n], 9)))
            .collect();
        let said = seal(&k, 1, &many);
        assert!(said.len() <= MAX_SAID);
        assert_eq!(open(&k, &said).unwrap().1, many[..MAX_ADDRS]);
        // The longest there is, all IPv6, fits one TXT string as base64.
        let six: Vec<SocketAddr> = (0..8)
            .map(|n| at(&alloc::format!("[fd00::{n}]:9")))
            .collect();
        assert_eq!(seal(&k, u64::MAX, &six).len(), MAX_SAID);
        assert!(MAX_SAID.div_ceil(3) * 4 < 254);
    }
}
