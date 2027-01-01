//! Transfer engine for srsendd.
//!
//! No user interface lives here: both sides report what happens as
//! [`Event`]s, so a command line and a later terminal or graphical front end can
//! be built on the same stream.
#![forbid(unsafe_code)]

mod again;
mod claim;
mod endpoint;
mod error;
mod event;
mod hold;
mod inbound;
pub mod nearby;
mod recv;
mod resume;
mod send;
mod sink;
mod source;
mod stall;
mod ticket;
mod wire;

/// The version this build shows: the workspace version, or the text given at
/// build time in `SRSENDD_VERSION` (a nightly build says which one it is).
/// The command line, the full screen and the Android library all show this.
pub const VERSION_TEXT: &str = match option_env!("SRSENDD_VERSION") {
    Some(text) if !text.is_empty() => text,
    _ => env!("CARGO_PKG_VERSION"),
};

pub use endpoint::{Network, NetworkChanges, Relay, data_dir, device_name};
pub use error::Error;
pub use event::{Done, Event, LIST_MAX, Path, Summary, TopEntry, Warned};
pub use hold::{Hold, Net};
pub use recv::{ReceiveConfig, receive};
pub use send::{Content, ContentItem, Opener, Release, SendConfig, send};
