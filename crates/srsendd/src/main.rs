//! The `srsendd` command line tool.
#![forbid(unsafe_code)]

mod color;
mod format;
mod json;
mod menu;
mod qr;
mod tui;
mod ui;
mod update;

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{CommandFactory, Parser, Subcommand};
use color::{ColorChoice, Palette};
use srsendd_core::{Content, Done, Error, Event, Network, ReceiveConfig, Relay, SendConfig};
use srsendd_proto::limits::MAX_TEXT;
use tokio::sync::{mpsc, watch};
use ui::{Role, Ui};

/// Send files straight to another device.
#[derive(Debug, Parser)]
#[command(name = "srsendd", version = srsendd_core::VERSION_TEXT, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Use only this relay, "off" for none, or "n0" to also allow n0's public relays
    #[arg(long, global = true, value_name = "URL")]
    relay: Option<String>,
    /// When to use color
    #[arg(long, global = true, value_enum, default_value_t)]
    color: ColorChoice,
    /// Announce and look up devices on the local network (mDNS)
    #[arg(long, global = true)]
    mdns: bool,
    /// Accepted for old scripts: mDNS is already off by default
    #[arg(long, global = true, hide = true, conflicts_with = "mdns")]
    no_mdns: bool,
    /// Do not ask the router to open a port (UPnP, NAT-PMP, PCP)
    #[arg(long, global = true)]
    no_port_mapping: bool,
    /// What this device calls itself to the other side [default: the kind of computer]
    #[arg(long, global = true, value_name = "NAME")]
    name: Option<String>,
    /// Print one JSON event per line
    #[arg(long, global = true)]
    json: bool,
    /// Show more detail
    #[arg(short, long, global = true)]
    verbose: bool,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Offer files, folders or text, and print a ticket
    Send {
        /// Files and folders
        #[arg(value_name = "PATH")]
        paths: Vec<PathBuf>,
        /// Send a text message; without a value it is read from stdin
        #[arg(long, num_args = 0..=1, conflicts_with = "paths")]
        text: Option<Option<String>>,
        /// Listen on this UDP port, to allow it through a firewall
        #[arg(long, value_name = "UDP", value_parser = clap::value_parser!(u16).range(1..))]
        port: Option<u16>,
        /// Do not draw the ticket as a QR code
        #[arg(long)]
        no_qr: bool,
    },
    /// Receive what a ticket offers
    Recv {
        /// The ticket the sender printed
        ticket: String,
        /// Where to save
        #[arg(long, value_name = "DIR", default_value = ".")]
        out: PathBuf,
        /// Accept without asking
        #[arg(long)]
        yes: bool,
    },
    /// Ask GitHub whether a newer version is out. Installs nothing
    CheckUpdate,
    /// Print the completions for a shell
    Completions {
        /// The shell
        shell: clap_complete::Shell,
    },
    /// Write the man pages into a folder
    #[command(hide = true)]
    Man {
        /// The folder
        dir: PathBuf,
    },
}

/// The address a phone or a browser opens for a ticket.
pub const WEB: &str = "https://srsendd.com/r/#";

/// `srsendd check-update`: one question to GitHub, and what to run if there is
/// a newer version.
fn check_update() -> ExitCode {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("cannot start: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(update::check()) {
        Ok(update::Found::Current) => {
            println!("srsendd {} is the newest version.", update::MINE);
            ExitCode::SUCCESS
        }
        Ok(update::Found::Newer(version)) => {
            println!("Version {version} is out. You have {}.", update::MINE);
            println!("To install it, run:\n  {}", update::INSTALL);
            println!("{}", update::notes(&version));
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("No answer: {why}");
            ExitCode::FAILURE
        }
    }
}

/// Writes the man pages, made from the options above. They name no version,
/// so that the copies in `crates/srsendd/man` change only with the options.
fn man_pages(dir: &Path) -> std::io::Result<()> {
    clap_mangen::generate_to(Cli::command().version(None::<&str>), dir)
}

/// Android without a Java VM (Termux): `ndk-context` panics inside crates that
/// catch it and fall back. Those lines are noise.
#[cfg(target_os = "android")]
fn quiet_ndk_context_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let ndk = info
            .location()
            .is_some_and(|l| l.file().contains("ndk-context-"));
        if !ndk {
            previous(info);
        }
    }));
}

/// The text to send: the argument, or stdin.
fn read_text(value: Option<String>) -> Result<String, Error> {
    if let Some(text) = value {
        return Ok(text);
    }
    let mut text = String::new();
    std::io::stdin()
        .take(MAX_TEXT as u64 + 1)
        .read_to_string(&mut text)
        .map_err(|e| Error::Failed(format!("cannot read the text: {e}")))?;
    Ok(text)
}

fn content(paths: Vec<PathBuf>, text: Option<Option<String>>) -> Result<Content, Error> {
    match text {
        Some(value) => Ok(Content::Text(read_text(value)?)),
        None if !paths.is_empty() => Ok(Content::Paths(paths)),
        None if !std::io::stdin().is_terminal() => Ok(Content::Text(read_text(None)?)),
        None => Err(Error::Failed(
            "name a file or folder, or use --text".to_string(),
        )),
    }
}

/// Returns when the program is told to end other than by Ctrl+C: by `kill`,
/// or by its terminal that closes. Unix only; elsewhere it never returns.
pub async fn told_to_end() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let both = (
            signal(SignalKind::terminate()),
            signal(SignalKind::hangup()),
        );
        if let (Ok(mut end), Ok(mut hangup)) = both {
            tokio::select! {
                _ = end.recv() => return,
                _ = hangup.recv() => return,
            }
        }
    }
    std::future::pending().await
}

async fn wait_stop(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|s| *s).await;
}

async fn run(cli: Cli, command: Command) -> u8 {
    let role = match command {
        Command::Send { .. } => Role::Send,
        Command::Recv { .. } => Role::Receive,
        // Printed in main, they never come here.
        Command::CheckUpdate | Command::Completions { .. } | Command::Man { .. } => return 0,
    };
    let palette = Palette::resolve(
        cli.color,
        std::io::stdout().is_terminal(),
        std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
        std::env::var_os("TERM").is_some_and(|v| v == "dumb"),
        cli.json,
    );
    let mut ui = Ui::new(role, palette, cli.json, cli.verbose);
    ui.title();

    let relay = match cli.relay.as_deref() {
        None => Relay::Default,
        Some("off") => Relay::Off,
        Some("n0") => Relay::N0,
        Some(url) => Relay::Url(url.to_string()),
    };
    let network = Network {
        mdns: cli.mdns,
        port_mapping: !cli.no_port_mapping,
    };
    // A name that is empty once it is cleaned is no name: the default stands.
    let name = cli
        .name
        .as_deref()
        .and_then(srsendd_proto::name::device)
        .unwrap_or_else(|| srsendd_core::device_name().to_string());
    let (events, mut inbox) = mpsc::unbounded_channel();
    let (stop, stopped) = watch::channel(false);
    tokio::spawn(async move {
        let asked = async || {
            tokio::select! {
                res = tokio::signal::ctrl_c() => res.is_ok(),
                () = told_to_end() => true,
            }
        };
        if asked().await {
            let _ = stop.send(true);
        }
        // A second Ctrl+C does not wait for a clean close.
        if asked().await {
            std::process::exit(3);
        }
    });

    let mut yes = false;
    let transfer: tokio::task::JoinHandle<Result<Done, Error>> = match command {
        Command::Send {
            paths,
            text,
            port,
            no_qr,
        } => {
            ui.show_qr(!no_qr);
            let content = match content(paths, text) {
                Ok(c) => c,
                Err(e) => return ui.result(Err(e)),
            };
            let release = srsendd_core::Release::new();
            watch_for_free(&release);
            let config = SendConfig {
                release,
                hold: Default::default(),
                content,
                relay,
                port,
                network,
                changes: None,
                name: Some(name),
            };
            tokio::spawn(srsendd_core::send(config, events, stopped.clone()))
        }
        Command::Recv {
            ticket,
            out,
            yes: accept,
        } => {
            yes = accept;
            let data = match srsendd_core::data_dir() {
                Ok(d) => d,
                Err(e) => return ui.result(Err(e)),
            };
            let config = ReceiveConfig {
                ticket,
                out,
                data,
                relay,
                network,
                changes: None,
                name: Some(name),
            };
            tokio::spawn(srsendd_core::receive(config, events, stopped.clone()))
        }
        Command::CheckUpdate | Command::Completions { .. } | Command::Man { .. } => return 0,
    };

    let mut stopped = stopped;
    while let Some(event) = inbox.recv().await {
        match event {
            Event::Offer { summary, reply } => {
                ui.offer(&summary, None);
                if yes {
                    let _ = reply.send(true);
                    continue;
                }
                ui.prompt();
                // A plain thread: a blocked read must not keep the program alive.
                let (answer_tx, answer) = tokio::sync::oneshot::channel();
                std::thread::spawn(move || {
                    let mut line = String::new();
                    let read = std::io::stdin().read_line(&mut line);
                    let line = line.trim().to_ascii_lowercase();
                    let _ = answer_tx.send(read.is_ok() && (line == "y" || line == "yes"));
                });
                let mut reply = reply;
                tokio::select! {
                    a = answer => { let _ = reply.send(a.unwrap_or(false)); }
                    () = reply.closed() => {}
                    // Dropping the answer would decline: leave it open
                    // until the transfer has stopped.
                    () = wait_stop(&mut stopped) => reply.closed().await,
                }
            }
            other => ui.event(other),
        }
    }
    let result = transfer
        .await
        .unwrap_or_else(|e| Err(Error::Failed(format!("internal error: {e}"))));
    ui.result(result)
}

/// `f` and Enter frees the transfer for another device. Ctrl+C always cancels,
/// held or not.
fn watch_for_free(release: &srsendd_core::Release) {
    let release = release.clone();
    // A plain thread: a blocked read must not keep the program alive.
    std::thread::spawn(move || {
        let mut line = String::new();
        loop {
            #[cfg(unix)]
            wait_for_line();
            if !std::io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
                break;
            }
            if matches!(line.trim().to_ascii_lowercase().as_str(), "f" | "free") {
                release.now();
            }
            line.clear();
        }
    });
}

/// Returns when a line can be read. The system stops a program in the background
/// (`&`, or Ctrl+Z and `bg`) that reads from the terminal, so there this waits.
#[cfg(unix)]
fn wait_for_line() {
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    let stdin = std::io::stdin();
    if !stdin.is_terminal() {
        return;
    }
    let background =
        || rustix::termios::tcgetpgrp(&stdin).is_ok_and(|g| g != rustix::process::getpgrp());
    let second = Timespec {
        tv_sec: 1,
        tv_nsec: 0,
    };
    loop {
        if background() {
            std::thread::sleep(std::time::Duration::from_secs(1));
            continue;
        }
        let ready = poll(&mut [PollFd::new(&stdin, PollFlags::IN)], Some(&second));
        // It may have gone to the background while it waited.
        if !matches!(ready, Ok(0) | Err(rustix::io::Errno::INTR)) && !background() {
            return;
        }
    }
}

/// Runs the full screen. `None` when it cannot start, so the plain menu can be shown instead.
fn run_screen() -> Option<ExitCode> {
    if std::env::var_os("SRSENDD_PLAIN_MENU").is_some() || !tui::available() {
        return None;
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .ok()?;
    let outcome = match runtime.block_on(tui::run()) {
        Ok(outcome) => outcome,
        Err(_) => return None,
    };
    runtime.shutdown_background();
    for line in &outcome.lines {
        println!("{line}");
    }
    // A window opened by a double click on Windows closes with the program.
    if cfg!(windows) && !outcome.lines.is_empty() {
        println!("\nPress Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    Some(ExitCode::from(outcome.code))
}

fn main() -> ExitCode {
    #[cfg(target_os = "android")]
    quiet_ndk_context_panics();
    let mut cli = Cli::parse();
    // No command: a menu for a person at a terminal (a double click on Windows),
    // the help text for everything else. Scripts and --json never see the menu.
    let mut from_menu = false;
    let command = match cli.command.take() {
        Some(Command::Completions { shell }) => {
            clap_complete::generate(
                shell,
                &mut Cli::command(),
                "srsendd",
                &mut std::io::stdout(),
            );
            return ExitCode::SUCCESS;
        }
        Some(Command::CheckUpdate) => return check_update(),
        Some(Command::Man { dir }) => {
            return match man_pages(&dir) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("cannot write the man pages: {e}");
                    ExitCode::FAILURE
                }
            };
        }
        Some(c) => c,
        None if !cli.json && std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => {
            // The full screen first; the plain menu when it cannot start
            // (or when SRSENDD_PLAIN_MENU is set).
            if let Some(code) = run_screen() {
                return code;
            }
            let home = std::env::var_os("USERPROFILE")
                .or_else(|| std::env::var_os("HOME"))
                .map(PathBuf::from);
            let choice = menu::run(
                &mut std::io::stdin().lock(),
                &mut std::io::stdout(),
                home.as_deref(),
                Path::exists,
            );
            from_menu = true;
            match choice {
                menu::Choice::Quit => return ExitCode::SUCCESS,
                menu::Choice::Send(paths) => Command::Send {
                    paths,
                    text: None,
                    port: None,
                    no_qr: false,
                },
                menu::Choice::Receive { ticket, out } => Command::Recv {
                    ticket,
                    out,
                    yes: false,
                },
            }
        }
        None => {
            let _ = Cli::command().print_help();
            return ExitCode::SUCCESS;
        }
    };
    // One worker: a single connection is driven by one task, and more workers
    // mostly add wake-ups.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build();
    let code = match runtime {
        Ok(runtime) => {
            let code = runtime.block_on(run(cli, command));
            // Do not wait for a thread still blocked on stdin.
            runtime.shutdown_background();
            code
        }
        Err(e) => {
            eprintln!("cannot start: {e}");
            1
        }
    };
    // A window opened by a double click closes with the program: hold it until
    // a key, so that the result (and an error) can be read.
    if from_menu {
        println!("\nPress Enter to close.");
        let _ = std::io::stdin().read_line(&mut String::new());
    }
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The man pages in `crates/srsendd/man` are the ones the options make.
    /// After a change of the options: `cargo run -p srsendd -- man crates/srsendd/man`.
    #[test]
    fn the_man_pages_match_the_options() {
        let made = std::env::temp_dir().join(format!("srsendd-man-{}", std::process::id()));
        std::fs::create_dir_all(&made).unwrap();
        man_pages(&made).unwrap();
        let kept = Path::new(env!("CARGO_MANIFEST_DIR")).join("man");
        let names = |dir: &Path| {
            let mut names: Vec<_> = std::fs::read_dir(dir)
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            names.sort();
            names
        };
        assert_eq!(names(&made), names(&kept));
        for name in names(&made) {
            let read = |dir: &Path| std::fs::read_to_string(dir.join(&name)).unwrap();
            assert_eq!(read(&made), read(&kept), "{name:?}");
        }
        std::fs::remove_dir_all(&made).unwrap();
    }
}
