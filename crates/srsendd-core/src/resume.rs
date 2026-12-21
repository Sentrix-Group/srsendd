//! Persistence of transfer progress.

/// Records which chunks are safely stored, so a transfer can continue after an
/// interruption. Methods are not defined yet.
pub trait ResumeStore {}
