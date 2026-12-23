//! Tickets: the sender's address with the ticket version in front.
//!
//! The format is in `srsendd_proto::ticket`; this turns it into the network
//! library's address and back. Version 1 tickets (the library's own text) are
//! still read.

use iroh::{EndpointAddr, EndpointId, RelayUrl, TransportAddr};
use iroh_tickets::{Ticket, endpoint::EndpointTicket};
use srsendd_proto::ticket::{Address, Parsed, TicketError, encode as write, parse};

use crate::error::Error;

pub(crate) fn encode(addr: EndpointAddr) -> String {
    let mut address = Address {
        id: *addr.id.as_bytes(),
        addrs: Vec::new(),
        relays: Vec::new(),
    };
    for transport in &addr.addrs {
        match transport {
            TransportAddr::Ip(ip) => address.addrs.push(*ip),
            TransportAddr::Relay(url) => address.relays.push(url.to_string()),
            // Other kinds of address are not for a ticket.
            _ => {}
        }
    }
    write(&address)
}

/// The ticket in what a person pasted: the ticket itself, or a link that
/// carries it after the `#` (`https://srsendd.sentrixgroup.id/r/#srs2...`), with
/// any spaces, line breaks or quotes around it.
pub fn plain(text: &str) -> &str {
    let text = text
        .trim()
        .trim_matches(|c| c == '"' || c == '\'' || c == '<' || c == '>')
        .trim();
    if text.starts_with("https://") || text.starts_with("http://") {
        if let Some((_, fragment)) = text.split_once('#') {
            return fragment.trim();
        }
    }
    text
}

pub(crate) fn decode(text: &str) -> Result<EndpointAddr, Error> {
    let text = plain(text);
    let not_ours = || Error::Failed("that is not a srsendd ticket".to_string());
    match parse(text).map_err(|e| {
        Error::Failed(match e {
            TicketError::NotATicket => "that is not a srsendd ticket".to_string(),
            TicketError::Older => {
                "that ticket is from an older srsendd: ask the sender to update srsendd".to_string()
            }
            TicketError::Newer(v) => {
                format!("that ticket is from a newer srsendd (ticket version {v}): update srsendd")
            }
        })
    })? {
        Parsed::Legacy(body) => {
            let ticket: EndpointTicket = Ticket::decode_string(body).map_err(|_| not_ours())?;
            Ok(ticket.endpoint_addr().clone())
        }
        Parsed::Current(address) => {
            let id = EndpointId::from_bytes(&address.id).map_err(|_| not_ours())?;
            let mut addrs: Vec<TransportAddr> =
                address.addrs.into_iter().map(TransportAddr::Ip).collect();
            for url in address.relays {
                addrs.push(TransportAddr::Relay(
                    url.parse::<RelayUrl>().map_err(|_| not_ours())?,
                ));
            }
            Ok(EndpointAddr::from_parts(id, addrs))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr() -> EndpointAddr {
        let id = iroh::SecretKey::from_bytes(&[7; 32]).public();
        EndpointAddr::from_parts(
            id,
            [
                TransportAddr::Ip("192.0.2.10:4000".parse().unwrap()),
                TransportAddr::Relay("https://relay.sentrixgroup.id/".parse().unwrap()),
                TransportAddr::Relay("https://relay-jkt.sentrixgroup.id/".parse().unwrap()),
            ],
        )
    }

    #[test]
    fn a_link_or_a_padded_ticket_is_read_as_the_ticket() {
        let ticket = "srs2endpointABCDEF";
        for text in [
            ticket.to_string(),
            format!("  {ticket}\n"),
            format!("https://srsendd.sentrixgroup.id/r/#{ticket}"),
            format!("  https://srsendd.sentrixgroup.id/r/#{ticket}  \n"),
            format!("\"https://srsendd.sentrixgroup.id/id/r/#{ticket}\""),
            format!("<https://srsendd.sentrixgroup.id/r/#{ticket}>"),
        ] {
            assert_eq!(super::plain(&text), ticket, "{text:?}");
        }
        // A link without a fragment is not a ticket and is left for the parser to refuse.
        assert_eq!(
            super::plain("https://srsendd.sentrixgroup.id/r/"),
            "https://srsendd.sentrixgroup.id/r/"
        );
    }

    #[test]
    fn a_new_ticket_is_version_2_and_reads_back() {
        let a = addr();
        let text = encode(a.clone());
        assert!(text.starts_with("srs2endpoint"), "{text}");
        assert!(text.len() < 100, "{}", text.len());
        let back = decode(&text).unwrap();
        assert_eq!(back.id, a.id);
        assert_eq!(back.addrs, a.addrs);
    }

    #[test]
    fn custom_relays_and_no_relay_survive() {
        for url in [Some("https://relay.example.org/"), None] {
            let mut a = EndpointAddr::new(addr().id);
            a.addrs
                .insert(TransportAddr::Ip("192.0.2.10:4000".parse().unwrap()));
            if let Some(url) = url {
                a.addrs.insert(TransportAddr::Relay(url.parse().unwrap()));
            }
            assert_eq!(decode(&encode(a.clone())).unwrap().addrs, a.addrs);
        }
    }

    #[test]
    fn a_ticket_of_the_first_builds_is_still_read() {
        let a = addr();
        let old = format!(
            "srs1{}",
            Ticket::encode_string(&EndpointTicket::new(a.clone()))
        );
        assert_eq!(decode(&old).unwrap().addrs, a.addrs);
    }
}
