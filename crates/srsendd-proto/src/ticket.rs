//! The version in front of a ticket, so that a ticket from another version of
//! srsendd is recognised before anything is dialled.
//!
//! A ticket reads `srs<version><body>`, where the body is the endpoint ticket
//! the network library makes. It always starts with a letter, so the digits end
//! where the letters begin.

use alloc::format;
use alloc::string::String;

use crate::limits::VERSION;

/// Letters in front of the version.
const PREFIX: &str = "srs";
/// What the body starts with, as made by the network library. Tickets of the
/// first builds were nothing but a body.
const BODY: &str = "endpoint";

/// Why a ticket cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TicketError {
    /// Not a srsendd ticket.
    NotATicket,
    /// Made by a srsendd from before tickets had a version.
    Older,
    /// Made by a newer srsendd, of this protocol version.
    Newer(u32),
}

/// Puts this version in front of an endpoint ticket.
pub fn wrap(body: &str) -> String {
    format!("{PREFIX}{VERSION}{body}")
}

/// Takes the version off a ticket and returns the endpoint ticket.
pub fn unwrap(text: &str) -> Result<&str, TicketError> {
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
    match version.parse::<u32>() {
        Ok(v) if v == VERSION => Ok(body),
        Ok(v) if v > VERSION => Err(TicketError::Newer(v)),
        Ok(_) => Err(TicketError::Older),
        // More digits than a version has.
        Err(_) => Err(TicketError::Newer(u32::MAX)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_ticket_round_trips() {
        let text = wrap("endpointabc234");
        assert_eq!(text, "srs1endpointabc234");
        assert_eq!(unwrap(&text), Ok("endpointabc234"));
        assert_eq!(unwrap("  srs1endpointabc234\n"), Ok("endpointabc234"));
    }

    #[test]
    fn other_versions_are_named() {
        assert_eq!(unwrap("srs2endpointabc"), Err(TicketError::Newer(2)));
        assert_eq!(unwrap("srs10endpointabc"), Err(TicketError::Newer(10)));
        assert_eq!(unwrap("srs0endpointabc"), Err(TicketError::Older));
        assert_eq!(unwrap("endpointabc"), Err(TicketError::Older));
        assert_eq!(
            unwrap("srs99999999999999endpointabc"),
            Err(TicketError::Newer(u32::MAX))
        );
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
        ] {
            assert_eq!(unwrap(text), Err(TicketError::NotATicket), "{text:?}");
        }
    }
}
