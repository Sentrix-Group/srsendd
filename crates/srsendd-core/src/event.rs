//! What a transfer reports while it runs.

use std::collections::BTreeMap;

use srsendd_proto::msg::Item;
use tokio::sync::oneshot;

/// How the data travels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Path {
    /// Straight to the other device.
    Direct,
    /// Through a relay.
    Relay,
}

/// A top-level entry of an offer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopEntry {
    /// First path component, not yet escaped for printing.
    pub name: String,
    /// Whether it is a folder.
    pub folder: bool,
    /// Files below it, 1 for a file.
    pub files: u64,
    /// Bytes below it.
    pub bytes: u64,
}

/// An offer in brief.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Summary {
    /// Number of files.
    pub files: u64,
    /// Sum of all sizes.
    pub bytes: u64,
    /// Whether this is a text message.
    pub text: bool,
    /// Top-level entries, sorted by name.
    pub top: Vec<TopEntry>,
    /// Every file and its size, only for offers of at most [`LIST_MAX`].
    pub listing: Vec<(String, u64)>,
}

/// Offers with more files than this are summarised by top-level entry.
pub const LIST_MAX: usize = 10;

impl Summary {
    pub(crate) fn of<'a>(items: impl Iterator<Item = &'a Item>) -> Self {
        let mut sum = Self::default();
        let mut top = BTreeMap::<&str, TopEntry>::new();
        for item in items {
            sum.bytes += item.size();
            let (path, file) = match item {
                Item::File { path, .. } => (path, true),
                Item::Folder { path, .. } => (path, false),
                Item::Text { .. } => {
                    sum.text = true;
                    continue;
                }
            };
            sum.files += u64::from(file);
            if file && sum.listing.len() <= LIST_MAX {
                sum.listing.push((path.clone(), item.size()));
            }
            let (name, nested) = match path.split_once('/') {
                Some((first, _)) => (first, true),
                None => (path.as_str(), false),
            };
            let entry = top.entry(name).or_insert_with(|| TopEntry {
                name: name.to_string(),
                folder: false,
                files: 0,
                bytes: 0,
            });
            entry.folder |= nested || !file;
            entry.files += u64::from(file);
            entry.bytes += item.size();
        }
        sum.top = top.into_values().collect();
        if sum.listing.len() > LIST_MAX {
            sum.listing.clear();
        }
        sum
    }
}

/// A finished transfer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Done {
    /// Files transferred, including ones an earlier run had completed.
    pub files: u64,
    /// Sum of all sizes.
    pub bytes: u64,
    /// Bytes this run moved over the connection.
    pub moved: u64,
}

/// What a warning is about, for a front end that has its own words for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Warned {
    /// No relay answered: only direct connections work.
    NoRelay,
    /// Something that is not a regular file was left out.
    Skipped,
    /// A received file could not be marked as downloaded.
    NotMarked,
    /// The receiver stopped and may come back.
    ReceiverStopped,
    /// The connection to a receiver was lost; the sender waits on.
    ReceiverLost,
}

/// Something that happened.
#[derive(Debug)]
pub enum Event {
    /// The sender waits; the receiver needs this ticket.
    Ticket {
        /// The ticket.
        ticket: String,
        /// What is offered.
        summary: Summary,
    },
    /// A connection to the peer is up.
    Connected,
    /// What the other device calls itself, cleaned and at most 32 characters.
    /// It comes before [`Event::Offer`] on a receiver and after
    /// [`Event::Connected`] on a sender, once per connection, and not at all
    /// from a device that sends no name (0.1.0). Anybody can claim any name.
    Peer {
        /// The name.
        name: String,
    },
    /// Sender: the last device that was connected went away and the transfer
    /// goes on waiting. An [`Event::Connected`] follows when one comes.
    Left,
    /// The transfer is held to this device's own networks (see [`crate::Hold`])
    /// and the other device was not reached there. It goes on looking.
    Far,
    /// Sender: another device found this transfer and was turned away before
    /// it saw what is offered, because a device already holds it.
    OtherDeviceTried,
    /// Sender: the transfer was taken back from the device that held it, and
    /// waits for any device again.
    Released,
    /// The receiver must decide. Send `true` to accept.
    Offer {
        /// What is offered.
        summary: Summary,
        /// Where the answer goes. Dropping it declines.
        reply: oneshot::Sender<bool>,
    },
    /// Data is about to flow.
    Accepted {
        /// Bytes an earlier attempt already stored.
        resumed: u64,
    },
    /// The route changed.
    Path(Path),
    /// Sent after a direct [`Event::Path`]: whether the other device's address
    /// is on a local network (Wi-Fi, hotspot) or on the internet. The command
    /// line ignores it.
    PeerNetwork {
        /// Whether the address is private or link-local.
        local: bool,
    },
    /// Bytes done so far, out of the total.
    Progress {
        /// Done.
        done: u64,
        /// Total.
        total: u64,
    },
    /// The sender has not answered yet and another attempt follows.
    Waiting {
        /// Attempts so far, from 1.
        attempt: u32,
    },
    /// The sender did not answer directly: the relay alone is tried now.
    ViaRelay,
    /// The connection dropped and another attempt follows.
    Reconnecting {
        /// Attempt number, from 1.
        attempt: u32,
    },
    /// One file is complete (and, on the receiver, verified and in place).
    FileDone {
        /// Path, not yet escaped for printing.
        path: String,
        /// Size.
        size: u64,
    },
    /// A received text message, not yet escaped for printing.
    Text(String),
    /// Something the user should know: what it is about, and the words of the command line.
    Warning(Warned, String),
    /// Detail for verbose output.
    Debug(String),
}

/// Where events go. A front end that stopped listening is not an error.
pub(crate) type Sink = tokio::sync::mpsc::UnboundedSender<Event>;
