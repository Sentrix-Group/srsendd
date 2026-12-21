//! Project automation, run as `cargo xtask <command>`.

use std::process::ExitCode;

fn main() -> ExitCode {
    match std::env::args().nth(1).as_deref() {
        Some("dist") => eprintln!("cargo xtask dist: not implemented yet"),
        _ => eprintln!("usage: cargo xtask dist"),
    }
    ExitCode::FAILURE
}
