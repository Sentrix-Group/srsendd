//! Transfer engine for srsendd.
//!
//! No user interface lives here: both sides report what happens as
//! [`Event`]s, so a command line and a later terminal or graphical front end can
//! be built on the same stream.
#![forbid(unsafe_code)]

mod claim;
mod endpoint;
mod error;
mod event;
mod inbound;
mod recv;
mod resume;
mod send;
mod sink;
mod source;
mod stall;
mod ticket;
mod wire;

pub use endpoint::{Network, NetworkChanges, Relay, data_dir};
pub use error::Error;
pub use event::{Done, Event, LIST_MAX, Path, Summary, TopEntry};
pub use recv::{ReceiveConfig, receive};
pub use send::{Content, ContentItem, Opener, Release, SendConfig, send};
