//! Control frames over a QUIC stream.

use iroh::endpoint::{Connection, ConnectionError, RecvStream, SendStream};
use srsendd_proto::msg::{self, Control};

use crate::error::{Error, failed, lost};

/// Connection close codes.
pub(crate) mod close {
    pub(crate) const DONE: u32 = 0;
    pub(crate) const CANCELLED: u32 = 1;
    pub(crate) const FAILED: u32 = 2;
}

pub(crate) async fn write(tx: &mut SendStream, message: &Control) -> Result<(), Error> {
    let frame = msg::encode_frame(message).map_err(|e| failed("cannot encode", e))?;
    tx.write_all(&frame).await.map_err(lost)
}

/// Reads one frame and returns it with its payload length.
pub(crate) async fn read(rx: &mut RecvStream) -> Result<(Control, usize), Error> {
    let mut header = [0; 4];
    rx.read_exact(&mut header).await.map_err(lost)?;
    // The length is checked before anything is allocated for it.
    let len = msg::frame_len(header).map_err(|e| failed("bad peer", e))?;
    let mut payload = vec![0; len];
    rx.read_exact(&mut payload).await.map_err(lost)?;
    let message = msg::decode(&payload).map_err(|e| failed("bad peer", e))?;
    Ok((message, len))
}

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
