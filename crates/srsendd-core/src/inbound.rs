//! Filtering of inbound connections before and during the handshake.
//!
//! `accept()` returning proves nothing: the endpoint's own relay address
//! discovery packets surface there too.

use std::time::{Duration, Instant};

use iroh::endpoint::Incoming;
use reliakit_bulkhead::Bulkhead;
use reliakit_ratelimit::RateLimiter;
/// What the ALPN of every version of the protocol starts with.
const FAMILY: &[u8] = b"srsendd/";

/// Handshakes and sessions that may run at the same time.
const CONCURRENT: usize = 8;
/// Handshake attempts allowed in a burst, and refilled every second.
const BURST: u64 = 20;
const PER_SECOND: u64 = 5;
const LOG_EVERY: Duration = Duration::from_secs(10);

/// False only for what cannot be a srsendd client: an Initial packet that does
/// not decrypt, or a readable ClientHello without our ALPN. A ClientHello split
/// over several packets has no readable ALPN list and is let through.
pub(crate) fn plausible(incoming: &Incoming) -> bool {
    match incoming.decrypt() {
        None => false,
        Some(initial) => match initial.alpns() {
            None => true,
            // Any version of ours: the handshake refuses one this build does
            // not speak with a reply that tells the other side to update.
            Some(mut alpns) => alpns.any(|a| a.is_ok_and(|a| a.as_ref().starts_with(FAMILY))),
        },
    }
}

/// Caps on inbound attempts and on what gets logged about the dropped ones.
pub(crate) struct Gate {
    start: Instant,
    rate: RateLimiter,
    slots: Bulkhead,
    dropped: u64,
    logged: Option<Instant>,
}

impl Gate {
    pub(crate) fn new() -> Self {
        Self {
            start: Instant::now(),
            rate: RateLimiter::new(BURST, PER_SECOND, 1000),
            slots: Bulkhead::new(CONCURRENT),
            dropped: 0,
            logged: None,
        }
    }

    /// Takes a slot, or says no. Call [`Gate::release`] when the attempt ends.
    pub(crate) fn admit(&mut self) -> bool {
        let now = u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX);
        if self.slots.is_full() || !self.rate.try_acquire_one(now) {
            return false;
        }
        self.slots.try_acquire_one()
    }

    /// Whether every place is taken.
    pub(crate) fn full(&self) -> bool {
        self.slots.is_full()
    }

    /// For an attempt that gets the place of another one, which is ended for
    /// it: only the rate is asked, and no place is taken.
    pub(crate) fn admit_instead(&mut self) -> bool {
        let now = u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX);
        self.rate.try_acquire_one(now)
    }

    pub(crate) fn in_use(&self) -> bool {
        !self.slots.is_empty()
    }

    pub(crate) fn release(&mut self) {
        self.slots.release_one();
    }

    /// Counts a dropped attempt. Returns a line at most once per ten seconds.
    pub(crate) fn dropped(&mut self) -> Option<String> {
        self.dropped += 1;
        if self.logged.is_some_and(|t| t.elapsed() < LOG_EVERY) {
            return None;
        }
        self.logged = Some(Instant::now());
        Some(format!("inbound packets ignored: {}", self.dropped))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_limits_burst_and_concurrency() {
        let mut gate = Gate::new();
        let admitted = (0..100).filter(|_| gate.admit()).count();
        assert_eq!(admitted, CONCURRENT);
        let mut gate = Gate::new();
        let admitted = (0..100)
            .filter(|_| {
                let ok = gate.admit();
                if ok {
                    gate.release();
                }
                ok
            })
            .count();
        assert_eq!(admitted as u64, BURST);
    }

    #[test]
    fn dropped_attempts_are_logged_once_per_interval() {
        let mut gate = Gate::new();
        assert!(gate.dropped().is_some());
        assert!((0..1000).all(|_| gate.dropped().is_none()));
    }
}
