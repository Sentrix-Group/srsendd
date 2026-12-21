//! Tickets: the sender's address with the protocol version in front.

use iroh::EndpointAddr;
use iroh_tickets::{Ticket, endpoint::EndpointTicket};
use srsendd_proto::ticket::{TicketError, unwrap, wrap};

use crate::error::Error;

pub(crate) fn encode(addr: EndpointAddr) -> String {
    wrap(&Ticket::encode_string(&EndpointTicket::new(addr)))
}

pub(crate) fn decode(text: &str) -> Result<EndpointAddr, Error> {
    let body = unwrap(text).map_err(|e| {
        Error::Failed(match e {
            TicketError::NotATicket => "that is not a srsendd ticket".to_string(),
            TicketError::Older => {
                "that ticket is from an older srsendd: ask the sender to update srsendd".to_string()
            }
            TicketError::Newer(v) => {
                format!("that ticket is from a newer srsendd (protocol {v}): update srsendd")
            }
        })
    })?;
    let ticket: EndpointTicket = Ticket::decode_string(body)
        .map_err(|_| Error::Failed("that is not a srsendd ticket".to_string()))?;
    Ok(ticket.endpoint_addr().clone())
}
