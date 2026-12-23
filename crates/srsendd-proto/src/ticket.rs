//! Tickets: how a sender is named, in text a person can pass on.
//!
//! A ticket reads `srs<version>endpoint<body>`.
//!
//! - Version 1 (the first builds): the body is the network library's own text
//!   form of an endpoint address. Built from this crate it is only parsed, the
//!   library decodes it ([`Parsed::Legacy`]).
//! - Version 2: the body is the address in the compact form below, written
//!   here ([`encode`]) and read here ([`parse`]), so that the program, the app
//!   and the browser build share one encoder and one decoder.
//!
//! The ticket version is its own number. The wire protocol (`srsendd/1`) is
//! unchanged; see `docs/protocol.md`. The word `endpoint` stays in front of
//! the body so that a build that only knows version 1 still recognises the
//! shape and says the ticket is newer, instead of saying it is no ticket.
//! The digits end where the letters begin.
//!
//! # Version 2 body
//!
//! Lower case base32 (RFC 4648 alphabet, no padding) of:
//!
//! ```text
//! flags      1 byte   bit 0: the relays are exactly DEFAULT_RELAYS; other bits are zero
//! id         32 bytes the sender's public key
//! addrs      1 byte   count, then per address: family (4 or 6), the IP bytes, port (2, big endian)
//! relays     only when bit 0 is clear: 1 byte count, then per relay: 1 byte length, the URL
//! ```
//!
//! There is one way to write an address: the flag is set whenever the relays
//! are exactly [`DEFAULT_RELAYS`] (in any order), and a body that spells them
//! out is refused.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use crate::limits::VERSION;

/// Letters in front of the version.
const PREFIX: &str = "srs";
/// What the body starts with. Tickets of the first builds were nothing but a body.
const BODY: &str = "endpoint";

/// The ticket version this build writes.
pub const TICKET_VERSION: u32 = 2;

/// The relays the flag in a version 2 ticket stands for.
///
/// This list is part of the ticket format: a ticket that sets the flag means
/// these URLs, whoever reads it, so it must never change within a ticket
/// version. A test fails if it does. To move a relay, write a new ticket
/// version.
pub const DEFAULT_RELAYS: [&str; 2] = [
    "https://relay-jkt.sentrixgroup.id/",
    "https://relay.sentrixgroup.id/",
];

/// Why a ticket cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketError {
    /// Not a srsendd ticket.
    NotATicket,
    /// Made by a srsendd from before tickets had a version.
    Older,
    /// Made by a newer srsendd, of this ticket version.
    Newer(u32),
}

/// Who a ticket names and where to find them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// The sender's public key.
    pub id: [u8; 32],
    /// Direct addresses.
    pub addrs: Vec<SocketAddr>,
    /// Relay URLs, as the network library writes them.
    pub relays: Vec<String>,
}

/// A ticket after its version was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed<'a> {
    /// Version 1: this is the body for the network library to decode.
    Legacy(&'a str),
    /// Version 2, decoded.
    Current(Address),
}

fn is_default(relays: &[String]) -> bool {
    relays.len() == DEFAULT_RELAYS.len()
        && DEFAULT_RELAYS
            .iter()
            .all(|d| relays.iter().filter(|r| r.as_str() == *d).count() == 1)
}

/// Writes a version 2 ticket.
///
/// More than 255 addresses or relays, or a relay URL over 255 bytes, are cut
/// off: no real sender has them.
pub fn encode(address: &Address) -> String {
    let default = is_default(&address.relays);
    let mut bytes = Vec::with_capacity(64);
    bytes.push(u8::from(default));
    bytes.extend_from_slice(&address.id);
    let addrs = &address.addrs[..address.addrs.len().min(255)];
    bytes.push(addrs.len() as u8);
    for a in addrs {
        match a.ip() {
            IpAddr::V4(ip) => {
                bytes.push(4);
                bytes.extend_from_slice(&ip.octets());
            }
            IpAddr::V6(ip) => {
                bytes.push(6);
                bytes.extend_from_slice(&ip.octets());
            }
        }
        bytes.extend_from_slice(&a.port().to_be_bytes());
    }
    if !default {
        let relays: Vec<&String> = address
            .relays
            .iter()
            .filter(|r| r.len() <= 255)
            .take(255)
            .collect();
        bytes.push(relays.len() as u8);
        for r in relays {
            bytes.push(r.len() as u8);
            bytes.extend_from_slice(r.as_bytes());
        }
    }
    format!("{PREFIX}{TICKET_VERSION}{BODY}{}", base32(&bytes))
}

/// Reads the version off a ticket and, for version 2, the address.
pub fn parse(text: &str) -> Result<Parsed<'_>, TicketError> {
    let text = text.trim();
    let Some(rest) = text.strip_prefix(PREFIX) else {
        return Err(if text.starts_with(BODY) {
            TicketError::Older
        } else {
            TicketError::NotATicket
        });
    };
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (version, body) = rest.split_at(digits);
    // One way to write a number: no `srs01`.
    let padded = version.len() > 1 && version.starts_with('0');
    if version.is_empty() || padded || !body.starts_with(BODY) {
        return Err(TicketError::NotATicket);
    }
    let body = &body[BODY.len()..];
    match version.parse::<u32>() {
        Ok(v) if v == VERSION => Ok(Parsed::Legacy(&text[PREFIX.len() + digits..])),
        Ok(v) if v == TICKET_VERSION => decode(body)
            .map(Parsed::Current)
            .ok_or(TicketError::NotATicket),
        Ok(v) if v > TICKET_VERSION => Err(TicketError::Newer(v)),
        Ok(_) => Err(TicketError::Older),
        // More digits than a version has.
        Err(_) => Err(TicketError::Newer(u32::MAX)),
    }
}

fn decode(body: &str) -> Option<Address> {
    let bytes = unbase32(body)?;
    let mut r = Reader(&bytes);
    let flags = r.byte()?;
    if flags > 1 {
        return None;
    }
    let id: [u8; 32] = r.take(32)?.try_into().ok()?;
    let mut addrs = Vec::new();
    for _ in 0..r.byte()? {
        let ip = match r.byte()? {
            4 => IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(r.take(4)?).ok()?)),
            6 => IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(r.take(16)?).ok()?)),
            _ => return None,
        };
        let port = u16::from_be_bytes(r.take(2)?.try_into().ok()?);
        addrs.push(SocketAddr::new(ip, port));
    }
    let relays: Vec<String> = if flags == 1 {
        DEFAULT_RELAYS.iter().map(|&s| String::from(s)).collect()
    } else {
        let mut relays = Vec::new();
        for _ in 0..r.byte()? {
            let len = usize::from(r.byte()?);
            let url = core::str::from_utf8(r.take(len)?).ok()?;
            if !(url.starts_with("https://") || url.starts_with("http://"))
                || !url.bytes().all(|b| b.is_ascii_graphic())
            {
                return None;
            }
            relays.push(String::from(url));
        }
        // The flag is how the default relays are written, and the only way.
        if is_default(&relays) {
            return None;
        }
        relays
    };
    if !r.0.is_empty() {
        return None;
    }
    Some(Address { id, addrs, relays })
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n)?;
        self.0 = tail;
        Some(head)
    }
}

const ALPHABET: &[u8; 32] = b"abcdefghijklmnopqrstuvwxyz234567";

fn base32(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 8 / 5 + 1);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &b in bytes {
        buffer = (buffer << 8) | u32::from(b);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            out.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
        }
    }
    if bits > 0 {
        out.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
    }
    out
}

/// Reads base32 in either case. The padding bits must be zero, so that one
/// byte string has one text.
fn unbase32(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 5 / 8);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        let value = match c.to_ascii_lowercase() {
            c @ b'a'..=b'z' => c - b'a',
            c @ b'2'..=b'7' => c - b'2' + 26,
            _ => return None,
        };
        buffer = (buffer << 5) | u32::from(value);
        bits += 5;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    // Leftover bits are padding: fewer than five and all zero.
    (bits < 5 && buffer & ((1 << bits) - 1) == 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(relays: &[&str]) -> Address {
        Address {
            id: core::array::from_fn(|i| i as u8 * 7 + 1),
            addrs: alloc::vec![
                "192.168.1.20:51234".parse().unwrap(),
                "[fe80::1]:4000".parse().unwrap()
            ],
            relays: relays.iter().map(|&r| String::from(r)).collect(),
        }
    }

    /// Fails when the list the flag stands for changes. If you mean to change it, add a ticket version.
    #[test]
    fn the_default_relays_are_part_of_the_format() {
        assert_eq!(
            DEFAULT_RELAYS,
            [
                "https://relay-jkt.sentrixgroup.id/",
                "https://relay.sentrixgroup.id/"
            ]
        );
        assert_eq!(TICKET_VERSION, 2);
    }

    #[test]
    fn a_ticket_round_trips() {
        for relays in [
            &DEFAULT_RELAYS[..],
            &[][..],
            &["https://relay.example.org/"][..],
            &["https://a.example/", "https://b.example/"][..],
        ] {
            let a = address(relays);
            let text = encode(&a);
            assert!(text.starts_with("srs2endpoint"), "{text}");
            let back = match parse(&text) {
                Ok(Parsed::Current(back)) => back,
                other => panic!("{other:?}"),
            };
            assert_eq!(back.id, a.id);
            assert_eq!(back.addrs, a.addrs);
            let mut want = a.relays.clone();
            let mut got = back.relays.clone();
            want.sort();
            got.sort();
            assert_eq!(got, want);
            // Surrounding space is not part of it.
            assert!(parse(&alloc::format!("  {text}\n")).is_ok());
        }
    }

    #[test]
    fn the_default_relays_cost_one_bit() {
        let with = encode(&address(&DEFAULT_RELAYS));
        let without = encode(&address(&[]));
        // No relay: one count byte. Default: nothing. Both far below spelling them out.
        assert!(with.len() <= without.len());
        let spelled = encode(&address(&[
            "https://relay-jkt.sentrixgroup.id/",
            "https://relay.sentrixgroup.id/x",
        ]));
        assert!(spelled.len() > with.len() + 60);
        // Either order is the same ticket.
        let (a, b) = (DEFAULT_RELAYS[0], DEFAULT_RELAYS[1]);
        assert_eq!(encode(&address(&[a, b])), encode(&address(&[b, a])));
    }

    #[test]
    fn spelling_out_the_default_relays_is_refused() {
        // flags 0, the real default list written out: not the canonical form.
        let mut bytes = alloc::vec![0u8];
        bytes.extend_from_slice(&[9; 32]);
        bytes.push(0);
        bytes.push(2);
        for r in DEFAULT_RELAYS {
            bytes.push(r.len() as u8);
            bytes.extend_from_slice(r.as_bytes());
        }
        let text = alloc::format!("srs2endpoint{}", base32(&bytes));
        assert_eq!(parse(&text), Err(TicketError::NotATicket));
    }

    #[test]
    fn damaged_bodies_are_refused() {
        let good = encode(&address(&DEFAULT_RELAYS));
        assert!(parse(&good).is_ok());
        // Cut short, extended, a bad character, a set padding bit.
        assert!(parse(&good[..good.len() - 3]).is_err());
        assert!(parse(&alloc::format!("{good}aa")).is_err());
        assert!(parse(&alloc::format!("{good}!")).is_err());
        assert!(parse("srs2endpoint").is_err());
        assert!(parse("srs2endpointa").is_err());
        // Flags with an unknown bit.
        let mut bytes = alloc::vec![2u8];
        bytes.extend_from_slice(&[0; 33]);
        assert!(parse(&alloc::format!("srs2endpoint{}", base32(&bytes))).is_err());
    }

    #[test]
    fn base32_has_one_text_per_byte_string() {
        for len in 0..40usize {
            let bytes: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let text = base32(&bytes);
            assert_eq!(unbase32(&text), Some(bytes));
        }
        // "a" is 5 zero bits: padding only, an empty string. "b" has a set padding bit.
        assert_eq!(unbase32("aa"), Some(alloc::vec![0]));
        assert_eq!(unbase32("ab"), None);
        assert_eq!(unbase32("AA"), Some(alloc::vec![0]));
    }

    #[test]
    fn a_version_1_ticket_is_handed_to_the_library() {
        assert_eq!(
            parse("srs1endpointabc234"),
            Ok(Parsed::Legacy("endpointabc234"))
        );
        assert_eq!(
            parse("  srs1endpointabc234\n"),
            Ok(Parsed::Legacy("endpointabc234"))
        );
    }

    #[test]
    fn other_versions_are_named() {
        assert_eq!(parse("srs3endpointabc"), Err(TicketError::Newer(3)));
        assert_eq!(parse("srs10endpointabc"), Err(TicketError::Newer(10)));
        assert_eq!(parse("srs0endpointabc"), Err(TicketError::Older));
        assert_eq!(parse("endpointabc"), Err(TicketError::Older));
        assert_eq!(
            parse("srs99999999999999endpointabc"),
            Err(TicketError::Newer(u32::MAX))
        );
    }

    #[test]
    fn a_build_that_only_knows_version_1_calls_a_version_2_ticket_newer() {
        // What the old code did, in full: the body must start with "endpoint", then compare the number.
        let text = encode(&address(&DEFAULT_RELAYS));
        let rest = text.strip_prefix("srs").unwrap();
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let (version, body) = rest.split_at(digits);
        assert!(body.starts_with("endpoint"));
        assert!(version.parse::<u32>().unwrap() > VERSION);
    }

    #[test]
    fn anything_else_is_not_a_ticket() {
        for text in [
            "",
            "srs",
            "srs1",
            "srsendpointabc",
            "srs1abc",
            "hello",
            "srs1 endpointabc",
            "srs01endpointabc",
            "srs00endpointabc",
            "srs2abc",
        ] {
            assert_eq!(parse(text), Err(TicketError::NotATicket), "{text:?}");
        }
    }
}
