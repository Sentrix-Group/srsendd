//! `site-gen <out-dir>` writes the website.

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: site-gen <out-dir>");
        return ExitCode::FAILURE;
    };
    let sizes = || -> Result<(), Box<dyn std::error::Error>> {
        site_gen::generate(&out)?;
        for (name, bytes) in site_gen::art::files()? {
            println!("{name}: {} bytes", bytes.len());
        }
        Ok(())
    };
    if let Err(error) = sizes() {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
