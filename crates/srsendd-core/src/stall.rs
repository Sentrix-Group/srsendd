//! Giving up on transfers that stopped moving.

use std::time::{Duration, Instant};

use iroh::endpoint::RecvStream;
use reliakit_timeout::Timeout;

use crate::error::{Error, lost};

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
    progress: impl FnMut(usize),
) -> Result<(), Error> {
    read_exact_or_alive(rx, buf, patience, progress, || None).await
}

/// Like [`read_exact`]. A sign of life, which `alive` gives the time of, ends
/// the silence as data does.
pub(crate) async fn read_exact_or_alive(
    rx: &mut RecvStream,
    buf: &mut [u8],
    patience: Duration,
    mut progress: impl FnMut(usize),
    alive: impl Fn() -> Option<Instant>,
) -> Result<(), Error> {
    let mut got = 0;
    let millis = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
    while got < buf.len() {
        let since = Instant::now();
        let give_up = Timeout::new(millis(patience)).start(0);
        let n = loop {
            // Asked again after the wait: a sign of life may have come in it.
            let quiet = || alive().map_or(since, |at| at.max(since)).elapsed();
            let left = patience.saturating_sub(quiet());
            // `read` is cancel safe, so giving up on the timer loses nothing.
            match tokio::time::timeout(left, rx.read(&mut buf[got..])).await {
                Ok(read) => break read.map_err(lost)?,
                Err(_) if give_up.is_expired(millis(quiet())) => {
                    return Err(Error::Lost("no data for too long".to_string()));
                }
                // The timer may fire a moment before the deadline.
                Err(_) => {}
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
