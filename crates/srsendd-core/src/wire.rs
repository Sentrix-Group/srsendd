//! Control frames over a QUIC stream.

use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream, TransportErrorCode};
use srsendd_proto::limits::VERSION;
use srsendd_proto::msg::{self, Control};

use std::time::Duration;

use crate::error::{Error, failed, lost};
use crate::stall;

/// Connection close codes.
pub(crate) mod close {
    pub(crate) const DONE: u32 = 0;
    pub(crate) const CANCELLED: u32 = 1;
    pub(crate) const FAILED: u32 = 2;
    /// A receiver that has verified and stored everything. Only ever sent after the data
    /// is complete; a receiver that is stopped on purpose closes with `DONE`.
    pub(crate) const STORED: u32 = 3;
}

/// Whether the peer closed the connection saying it verified and stored everything.
pub(crate) fn closed_as_stored(conn: &Connection) -> bool {
    matches!(
        conn.close_reason(),
        Some(ConnectionError::ApplicationClosed(f)) if u32::try_from(f.error_code.into_inner()) == Ok(close::STORED)
    )
}

pub(crate) async fn write(tx: &mut SendStream, message: &Control) -> Result<(), Error> {
    let frame = msg::encode_frame(message).map_err(|e| failed("cannot encode", e))?;
    tx.write_all(&frame).await.map_err(lost)
}

/// Reads one frame and returns it with its payload length.
pub(crate) async fn read(rx: &mut RecvStream) -> Result<(Control, usize), Error> {
    read_within(rx, None).await
}

/// Like [`read`]. With `patience`, silence for that long is a lost connection:
/// a long frame over a slow path still gets through.
pub(crate) async fn read_within(
    rx: &mut RecvStream,
    patience: Option<Duration>,
) -> Result<(Control, usize), Error> {
    async fn fill(
        rx: &mut RecvStream,
        buf: &mut [u8],
        patience: Option<Duration>,
    ) -> Result<(), Error> {
        match patience {
            Some(patience) => stall::read_exact(rx, buf, patience, |_| {}).await,
            None => rx.read_exact(buf).await.map_err(lost),
        }
    }
    let mut header = [0; 4];
    fill(rx, &mut header, patience).await?;
    // The length is checked before anything is allocated for it.
    let len = msg::frame_len(header).map_err(|e| failed("bad peer", e))?;
    let mut payload = vec![0; len];
    fill(rx, &mut payload, patience).await?;
    let message = msg::decode(&payload).map_err(|e| failed("bad peer", e))?;
    Ok((message, len))
}

/// The other side's protocol is not this one.
pub(crate) fn other_version(theirs: u32, who: &str) -> Error {
    if theirs > VERSION {
        Error::Failed(format!(
            "the {who} runs a newer srsendd (protocol {theirs}, yours {VERSION}): update srsendd"
        ))
    } else {
        Error::Failed(format!(
            "the {who} runs an older srsendd (protocol {theirs}, yours {VERSION}): ask them to update srsendd"
        ))
    }
}

/// The error of a failed dial. A sender that speaks no protocol of ours refuses
/// the handshake with the TLS alert for "no application protocol".
pub(crate) fn dial_error(e: &iroh::endpoint::ConnectError) -> Error {
    use iroh::endpoint::{ConnectError, ConnectingError};
    let refused = |source: &ConnectionError| {
        matches!(source, ConnectionError::ConnectionClosed(frame)
            if frame.error_code == TransportErrorCode::crypto(NO_APPLICATION_PROTOCOL))
    };
    match e {
        ConnectError::Connecting {
            source: ConnectingError::ConnectionError { source, .. },
            ..
        }
        | ConnectError::Connection { source, .. }
            if refused(source) =>
        {
            Error::Failed(
                "the sender speaks no protocol this srsendd knows: update srsendd".to_string(),
            )
        }
        _ => lost(e),
    }
}

/// TLS alert `no_application_protocol`.
const NO_APPLICATION_PROTOCOL: u8 = 120;

/// Replaces a connection error with what the peer meant by closing, if it did.
pub(crate) fn explain(conn: &Connection, e: Error) -> Error {
    let Error::Lost(_) = e else { return e };
    let Some(ConnectionError::ApplicationClosed(frame)) = conn.close_reason() else {
        return e;
    };
    match u32::try_from(frame.error_code.into_inner()) {
        Ok(close::CANCELLED) => Error::Cancelled,
        Ok(close::FAILED) => Error::Failed("the other side reported a failure".to_string()),
        _ => e,
    }
}
