//! How a transfer can end without success.

/// Why a transfer did not finish. Messages may hold text from the peer: escape
/// them before printing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The receiver said no.
    Declined,
    /// The sender stopped it.
    Cancelled,
    /// This receiver was stopped; what it has is kept for a resume.
    Stopped,
    /// Data did not match its hash.
    Verify(String),
    /// Anything else that will not get better by trying again.
    Failed(String),
    /// A lost or stalled connection: worth another attempt.
    Lost(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Declined => f.write_str("the receiver declined"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Stopped => f.write_str("stopped"),
            Self::Verify(m) => write!(f, "verification failed: {m}"),
            Self::Failed(m) => f.write_str(m),
            Self::Lost(m) => {
                // The network library's own message often starts the same way.
                let detail = m.strip_prefix("connection lost").unwrap_or(m);
                match detail.trim_start_matches([':', ' ']) {
                    "" => f.write_str("connection lost"),
                    detail => write!(f, "connection lost: {detail}"),
                }
            }
        }
    }
}

impl std::error::Error for Error {}

/// A permanent failure with some context.
pub(crate) fn failed(context: &str, e: impl std::fmt::Display) -> Error {
    Error::Failed(format!("{context}: {e}"))
}

/// A connection problem.
pub(crate) fn lost(e: impl std::fmt::Display) -> Error {
    Error::Lost(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lost_connection_is_named_once() {
        let text = |m: &str| Error::Lost(m.to_string()).to_string();
        assert_eq!(text("connection lost"), "connection lost");
        assert_eq!(text("timed out"), "connection lost: timed out");
        assert_eq!(
            text("connection lost: timed out"),
            "connection lost: timed out"
        );
    }
}
