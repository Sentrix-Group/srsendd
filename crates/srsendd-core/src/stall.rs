//! Detection of transfers that stopped moving.

use std::time::{Duration, Instant};

use iroh::endpoint::RecvStream;
use reliakit_timeout::Timeout;

use crate::error::{Error, lost};
use crate::event::{Event, Sink};

/// Silence after which the transfer is reported as stalled.
const STALL: Duration = Duration::from_secs(10);
/// Silence after which the connection is given up and dialled again.
pub(crate) const GIVE_UP: Duration = Duration::from_secs(30);

/// Fills `buf` from the stream, watching for silence. `patience` is how long
/// this particular read may stay silent; `progress` is told about every piece.
///
/// Only time spent waiting for the network counts: a slow disk does not.
pub(crate) async fn read_exact(
    rx: &mut RecvStream,
    buf: &mut [u8],
    patience: Duration,
    events: &Sink,
    mut progress: impl FnMut(usize),
) -> Result<(), Error> {
    let mut got = 0;
    let millis = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
    while got < buf.len() {
        let since = Instant::now();
        let give_up = Timeout::new(millis(patience)).start(0);
        let mut stalled = false;
        let n = loop {
            let wait = if stalled {
                patience
            } else {
                STALL.min(patience)
            };
            let left = wait.saturating_sub(since.elapsed());
            // `read` is cancel safe, so giving up on the timer loses nothing.
            match tokio::time::timeout(left, rx.read(&mut buf[got..])).await {
                Ok(read) => break read.map_err(lost)?,
                Err(_) if give_up.is_expired(millis(since.elapsed())) => {
                    return Err(Error::Lost("no data for too long".to_string()));
                }
                Err(_) => {
                    stalled = true;
                    let _ = events.send(Event::Stalled);
                }
            }
        };
        let Some(n) = n else {
            return Err(Error::Lost("the data stream ended early".to_string()));
        };
        got += n;
        progress(n);
    }
    Ok(())
}
