//! Project automation, run as `cargo xtask <command>`.

use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

/// Must equal the `wasm-bindgen` version in the workspace manifest.
const WASM_BINDGEN: &str = "0.2.130";

fn run(command: &mut Command) -> Result<(), String> {
    let status = command.status().map_err(|e| format!("{command:?}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{command:?}: {status}"))
    }
}

/// Builds the website into `web/dist`.
fn site() -> Result<(), String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let dist = root.join("web/dist");

    let found = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .map_err(|_| install_hint("is not installed"))?;
    if String::from_utf8_lossy(&found.stdout)
        .split_whitespace()
        .nth(1)
        != Some(WASM_BINDGEN)
    {
        return Err(install_hint("has another version"));
    }

    if dist.exists() {
        fs::remove_dir_all(&dist).map_err(|e| e.to_string())?;
    }
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut build = Command::new(&cargo);
    build
        .current_dir(&root)
        .args(["build", "--locked", "--release"]);
    build.args([
        "-p",
        "site-wasm",
        "--target",
        "wasm32-unknown-unknown",
        "--target-dir",
    ]);
    run(build.arg(root.join("target")))?;

    let mut generate = Command::new(&cargo);
    generate
        .current_dir(&root)
        .args(["run", "--locked", "-p", "site-gen", "--"]);
    run(generate.arg(&dist))?;

    let mut bindgen = Command::new("wasm-bindgen");
    bindgen.args(["--target", "web", "--no-typescript", "--out-dir"]);
    bindgen.arg(dist.join("assets"));
    run(bindgen.arg(root.join("target/wasm32-unknown-unknown/release/site_wasm.wasm")))
}

fn install_hint(problem: &str) -> String {
    format!(
        "wasm-bindgen {problem}; run: cargo install wasm-bindgen-cli --version {WASM_BINDGEN} --locked"
    )
}

fn main() -> ExitCode {
    let result = match std::env::args().nth(1).as_deref() {
        Some("site") => site(),
        Some("dist") => Err("cargo xtask dist: not implemented yet".to_string()),
        _ => Err("usage: cargo xtask <site|dist>".to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
