//! `site-gen <out-dir>` writes the website. `site-gen brand` writes the logo
//! files of the repository (the brand folder and the Android drawables).

use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    if std::env::args_os().nth(1).is_some_and(|a| a == "brand") {
        let root = site_gen::web_dir().join("..");
        return match site_gen::brand::write(&root) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        };
    }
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
