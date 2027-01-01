//! Wire protocol types and rules for srsendd (ALPN `srsendd/1`).
//!
//! This crate does no I/O: no async runtime, no networking, no filesystem. It is
//! `no_std` so that direct use of `std::fs` or `std::net` does not compile, and
//! CI rejects runtime or networking crates in its dependency tree.
//!
//! See `docs/protocol.md`.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod again;
pub mod hash;
pub mod limits;
pub mod msg;
pub mod name;
pub mod nearby;
pub mod state;
pub mod ticket;
