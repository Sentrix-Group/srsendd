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

    // The engine of the web app: the same program as in a browser tab.
    let mut engine = Command::new(&cargo);
    engine
        .current_dir(&root)
        .args(["build", "--locked", "--release", "-p", "srsendd-wasm"]);
    engine.args(["--target", "wasm32-unknown-unknown", "--target-dir"]);
    run(engine.arg(root.join("target")))?;

    let mut generate = Command::new(&cargo);
    generate
        .current_dir(&root)
        .args(["run", "--locked", "-p", "site-gen", "--"]);
    run(generate.arg(&dist))?;

    let mut bindgen = Command::new("wasm-bindgen");
    bindgen.args(["--target", "web", "--no-typescript", "--out-dir"]);
    bindgen.arg(dist.join("assets"));
    run(bindgen.arg(root.join("target/wasm32-unknown-unknown/release/site_wasm.wasm")))?;

    let mut bindgen = Command::new("wasm-bindgen");
    bindgen.args(["--target", "web", "--no-typescript", "--out-dir"]);
    bindgen.arg(dist.join("assets/engine"));
    run(bindgen.arg(root.join("target/wasm32-unknown-unknown/release/srsendd_wasm.wasm")))
}

/// One SGR parameter string as SVG attributes.
fn style(code: &str) -> String {
    let parts: Vec<&str> = code.split(';').collect();
    let bold = if parts.first() == Some(&"1") {
        r#" font-weight="bold""#
    } else {
        ""
    };
    match parts.iter().position(|p| *p == "38") {
        Some(i) if parts.len() >= i + 5 => format!(
            r#"{bold} fill="rgb({},{},{})""#,
            parts[i + 2],
            parts[i + 3],
            parts[i + 4]
        ),
        _ => bold.to_string(),
    }
}

/// Renders captured terminal output, with its ANSI colors, as an SVG picture.
fn screenshot(input: &str) -> String {
    const CHAR: f64 = 8.4;
    const LINE: u32 = 18;
    let escape = |t: &str| {
        t.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let (mut body, mut columns, mut rows) = (String::new(), 0, 0);
    for line in input.lines() {
        // What a terminal shows after a carriage return and erase-line.
        let line = line.rsplit("\r\x1b[2K").next().unwrap_or(line);
        rows += 1;
        let mut spans = String::new();
        let mut width = 0;
        let mut attributes = String::new();
        for (i, piece) in line.split("\x1b[").enumerate() {
            let text = if i == 0 {
                piece
            } else {
                let Some((code, text)) = piece.split_once('m') else {
                    continue;
                };
                attributes = if code == "0" {
                    String::new()
                } else {
                    style(code)
                };
                text
            };
            if !text.is_empty() {
                width += text.chars().count();
                spans += &format!("<tspan{attributes}>{}</tspan>", escape(text));
            }
        }
        columns = columns.max(width);
        body += &format!(
            "<text x=\"16\" y=\"{}\" xml:space=\"preserve\">{spans}</text>\n",
            rows * LINE + 10
        );
    }
    let width = (columns as f64 * CHAR) as u32 + 32;
    let height = rows * LINE + 28;
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" \
         viewBox=\"0 0 {width} {height}\" font-family=\"monospace\" font-size=\"14\">\n\
         <rect width=\"100%\" height=\"100%\" rx=\"8\" fill=\"#141414\"/>\n\
         <g fill=\"#e6e6e6\">\n{body}</g>\n</svg>\n"
    )
}

/// `cargo xtask screenshot <captured output> <out.svg>`
fn screenshot_file() -> Result<(), String> {
    let mut args = std::env::args_os().skip(2);
    let (Some(input), Some(output)) = (args.next(), args.next()) else {
        return Err("usage: cargo xtask screenshot <input> <out.svg>".to_string());
    };
    let text = fs::read_to_string(input).map_err(|e| e.to_string())?;
    fs::write(output, screenshot(&text)).map_err(|e| e.to_string())
}

fn install_hint(problem: &str) -> String {
    format!(
        "wasm-bindgen {problem}; run: cargo install wasm-bindgen-cli --version {WASM_BINDGEN} --locked"
    )
}

fn main() -> ExitCode {
    let result = match std::env::args().nth(1).as_deref() {
        Some("site") => site(),
        Some("screenshot") => screenshot_file(),
        Some("dist") => Err("cargo xtask dist: not implemented yet".to_string()),
        _ => Err("usage: cargo xtask <site|dist|screenshot>".to_string()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
