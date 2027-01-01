//! Turns events into human text or JSON lines.

use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

use srsendd_core::{Done, Error, Event, Path, Summary};
use srsendd_proto::name::escape;

use crate::color::Palette;
use crate::format::{Meter, clock, count, progress, session_rate, shorten, size, status};
use crate::json::{self, Value};
use crate::qr;

/// Top-level entries shown before the rest is only counted.
const TOP_SHOWN: usize = 8;
/// Time between progress lines when the output is not a terminal.
const PLAIN_EVERY: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Send,
    Receive,
}

pub struct Ui {
    role: Role,
    palette: Palette,
    json: bool,
    verbose: bool,
    tty: bool,
    width: usize,
    path: Option<Path>,
    started: Option<Instant>,
    /// Bytes that were already there when this session was accepted.
    resumed: u64,
    /// When all bytes were done: closing the connection is not transfer time.
    ended: Option<Instant>,
    /// Whether a live line is on screen and must be ended before other output.
    live: bool,
    printed: Instant,
    /// Whether the final progress line was printed.
    complete: bool,
    meter: Meter,
    /// The longest silence of the stall that is going on.
    stalled: Option<Duration>,
    text: Option<String>,
    /// Draw the ticket as a QR code under it (a terminal, not --no-qr).
    qr: bool,
    /// What the other device calls itself, once it said so.
    peer: Option<String>,
}

/// A line beside the JSON events. A closed pipe must not stop a transfer here
/// either, and `eprintln!` would.
fn said(line: &str) {
    let _ = writeln!(std::io::stderr(), "{line}");
}

fn path_word(path: Option<Path>) -> &'static str {
    match path {
        Some(Path::Direct) => "direct",
        Some(Path::Relay) => "relay",
        None => "",
    }
}

impl Ui {
    pub fn new(role: Role, palette: Palette, json: bool, verbose: bool) -> Self {
        let tty = std::io::stdout().is_terminal();
        // `COLUMNS` covers captures where there is no terminal to ask.
        let width = terminal_size::terminal_size()
            .map(|(w, _)| usize::from(w.0))
            .or_else(|| std::env::var("COLUMNS").ok()?.parse().ok())
            .unwrap_or(80)
            .max(20);
        Self {
            role,
            palette,
            json,
            verbose,
            tty,
            width,
            path: None,
            qr: false,
            started: None,
            resumed: 0,
            ended: None,
            live: false,
            printed: Instant::now(),
            complete: false,
            meter: Meter::default(),
            stalled: None,
            text: None,
            peer: None,
        }
    }

    fn out(&mut self, line: &str) {
        let mut stdout = std::io::stdout().lock();
        if self.live {
            let _ = writeln!(stdout);
            self.live = false;
        }
        // A closed pipe must not stop a transfer.
        let _ = writeln!(stdout, "{line}");
    }

    fn json(&mut self, event: &str, fields: Vec<(&'static str, Value)>) {
        let line = json::line(event, fields);
        self.out(&line);
    }

    fn section(&mut self, name: &str) {
        let name = self.palette.heading(name);
        self.out("");
        self.out(&name);
    }

    fn row(&mut self, label: &str, value: &str) {
        let label = self.palette.label(&format!("{label:<8}"));
        self.out(&format!("{label} {value}"));
    }

    pub fn title(&mut self) {
        if !self.json {
            let name = match self.role {
                Role::Send => "srsendd · Send",
                Role::Receive => "srsendd · Receive",
            };
            let name = self.palette.title(name);
            self.out(&name);
        }
    }

    /// Turns the QR code under the ticket on or off. It is only ever drawn on
    /// a terminal wide enough for it, and never with `--json`.
    pub fn show_qr(&mut self, on: bool) {
        self.qr = on;
    }

    pub fn offer(&mut self, summary: &Summary, ticket: Option<&str>) {
        if self.json {
            let entries = summary
                .top
                .iter()
                .map(|e| {
                    Value::Object(vec![
                        ("name", Value::Str(e.name.clone())),
                        ("folder", e.folder.into()),
                        ("files", e.files.into()),
                        ("bytes", e.bytes.into()),
                    ])
                })
                .collect();
            let role = match self.role {
                Role::Send => "send",
                Role::Receive => "receive",
            };
            let mut fields = vec![
                ("role", role.into()),
                ("files", summary.files.into()),
                ("total_bytes", summary.bytes.into()),
                ("text", summary.text.into()),
                ("entries", Value::List(entries)),
            ];
            if let Some(ticket) = ticket {
                fields.push(("ticket", ticket.into()));
                fields.push(("link", Value::Str(format!("{}{ticket}", crate::WEB))));
            }
            self.json("offer", fields);
            return;
        }
        self.section("Offer");
        // The name the sender gave itself. Anybody can claim any name.
        if let (Role::Receive, Some(peer)) = (self.role, self.peer.clone()) {
            self.row("From", &peer);
        }
        if summary.text {
            self.row("Text", &size(summary.bytes));
        } else {
            self.row("Files", &summary.files.to_string());
            self.row("Size", &size(summary.bytes));
            self.names(summary);
        }
        if let Some(ticket) = ticket {
            self.section("Ticket");
            // Never wrapped or shortened: it is copied whole.
            self.out(ticket);
            self.out("");
            // Too narrow a terminal would break the code into rows that cannot be scanned.
            let fits = qr::columns(ticket).is_some_and(|n| n <= self.width);
            if let (true, true, Some(lines)) = (
                self.qr && self.tty,
                fits,
                qr::lines(ticket, self.palette.is_enabled()),
            ) {
                for line in lines {
                    self.out(&line);
                }
                self.out("");
            }
            let tip = self.palette.label("Tip: run srsendd recv <ticket> there");
            self.out("Waiting for a receiver.");
            self.out(&tip);
        }
    }

    fn names(&mut self, summary: &Summary) {
        // Names are cut to fit; the size column stays.
        let longest = summary
            .listing
            .iter()
            .map(|(name, _)| name.chars().count())
            .chain(summary.top.iter().map(|e| e.name.chars().count() + 1))
            .max()
            .unwrap_or(0);
        let room = self.width.min(72).saturating_sub(12).min(longest);
        if !summary.listing.is_empty() {
            for (name, bytes) in &summary.listing {
                let name = shorten(&escape(name, false), room);
                self.out(&format!("  {name:<room$} {}", size(*bytes)));
            }
            return;
        }
        for entry in summary.top.iter().take(TOP_SHOWN) {
            let mark = if entry.folder { "/" } else { "" };
            let name = shorten(&format!("{}{mark}", escape(&entry.name, false)), room);
            self.out(&format!("  {name:<room$} {}", size(entry.bytes)));
            if entry.folder {
                let files = self.palette.label(&count(entry.files, "file"));
                self.out(&format!("    {files}"));
            }
        }
        if summary.top.len() > TOP_SHOWN {
            let more = summary.top.len() - TOP_SHOWN;
            self.out(&format!("  and {more} more at the top level"));
        }
    }

    pub fn event(&mut self, event: Event) {
        match event {
            Event::Ticket { ticket, summary } => self.offer(&summary, Some(&ticket)),
            // Answered by the caller, which shows it with [`Ui::offer`].
            Event::Offer { .. } => {}
            Event::OtherDeviceTried => {
                if self.json {
                    self.json("other_device_tried", vec![]);
                } else {
                    let line = self.palette.warn(
                        "Another device tried this transfer and was turned away. \
                         Type f and Enter to free it for another device.",
                    );
                    self.out(&line);
                }
            }
            Event::Released => {
                if self.json {
                    self.json("released", vec![]);
                } else {
                    let line = self.palette.warn("Freed. Waiting for any device again.");
                    self.out(&line);
                }
            }
            Event::Connected => {
                if !self.json && self.verbose {
                    self.out("Connected.");
                }
            }
            // Every connection says it again: once is enough.
            Event::Peer { name } if self.peer.as_deref() == Some(name.as_str()) => {}
            Event::Peer { name } => {
                if self.json {
                    self.json("peer", vec![("name", name.as_str().into())]);
                } else if matches!(self.role, Role::Send) {
                    self.out(&format!("Connected to {name}."));
                }
                self.peer = Some(name);
            }
            // The warning line before it already says so.
            Event::Left => {}
            Event::Accepted { resumed } => {
                self.started = Some(Instant::now());
                self.resumed = resumed;
                self.meter = Meter::default();
                self.stalled = None;
                self.complete = false;
                if self.json {
                    self.json("accepted", vec![("resumed_bytes", resumed.into())]);
                    return;
                }
                self.section("Transfer");
                if resumed > 0 {
                    self.row("Resumed", &format!("{} already there", size(resumed)));
                }
                self.printed = Instant::now();
            }
            Event::Path(path) => {
                self.path = Some(path);
                if !self.json && self.verbose {
                    self.out(&format!("Path: {}", path_word(Some(path))));
                }
            }
            // For app front ends: the command line shows the route only.
            Event::PeerNetwork { .. } => {}
            Event::Progress { done, total } => self.progress(done, total),
            Event::Waiting { attempt } => {
                if self.json {
                    self.json("waiting", vec![("attempt", u64::from(attempt).into())]);
                } else {
                    let line = self
                        .palette
                        .warn("Still trying to reach the sender. Ctrl+C stops.");
                    self.out(&line);
                }
            }
            Event::ViaRelay => {
                if self.json {
                    self.json("via_relay", vec![]);
                } else {
                    let line = self.palette.warn("Trying through the relay.");
                    self.out(&line);
                }
            }
            Event::Reconnecting { attempt } => {
                if self.json {
                    self.json("reconnecting", vec![("attempt", u64::from(attempt).into())]);
                } else {
                    let line = self
                        .palette
                        .warn(&format!("Connection lost. Reconnecting ({attempt})."));
                    self.out(&line);
                }
            }
            Event::FileDone { path, size: bytes } => {
                if self.json {
                    self.json(
                        "file_done",
                        vec![("path", Value::Str(path)), ("size", bytes.into())],
                    );
                } else if self.verbose {
                    let path = escape(&path, false);
                    self.out(&format!("done {path} ({})", size(bytes)));
                }
            }
            Event::Text(body) => self.text = Some(body),
            Event::Warning(_, message) => {
                let message = escape(&message, false);
                if self.json {
                    said(&format!("warning: {message}"));
                } else {
                    let line = format!("{} {message}", self.palette.warn("Warning:"));
                    self.out(&line);
                }
            }
            Event::Debug(message) => {
                if self.verbose {
                    let message = escape(&message, false);
                    if self.json {
                        said(&message);
                    } else {
                        let line = self.palette.label(&message);
                        self.out(&line);
                    }
                }
            }
        }
    }

    fn progress(&mut self, done: u64, total: u64) {
        // One final line, whatever is reported after it.
        if self.complete {
            return;
        }
        let now = Instant::now();
        let (rate, quiet) = self.meter.update(now, done);
        let finished = done >= total;
        if finished {
            self.ended = Some(now);
            self.complete = true;
        }
        let due = now.duration_since(self.printed) >= PLAIN_EVERY;
        if self.json {
            // Five a second is for a screen; a program gets two.
            if finished || now.duration_since(self.printed) >= Duration::from_millis(500) {
                self.printed = now;
                let path = match self.path {
                    Some(p) => path_word(Some(p)).into(),
                    None => Value::Null,
                };
                self.json(
                    "progress",
                    vec![
                        ("done_bytes", done.into()),
                        ("total_bytes", total.into()),
                        ("path", path),
                    ],
                );
            }
            return;
        }
        // The sender holds one byte back until the receiver has confirmed.
        let waiting = self.role == Role::Send && !finished && done + 1 >= total;
        let quiet = quiet.filter(|_| !finished && !waiting);
        // At the end show the average, not the last instant.
        let rate = match self.started {
            Some(t) if finished => session_rate(done, self.resumed, t.elapsed()),
            _ => rate,
        };
        let width = if self.tty { self.width - 1 } else { self.width };
        let path = path_word(self.path);
        let state = match quiet {
            Some(q) => Some(format!("stalled {} s", q.as_secs())),
            None if waiting => Some("waiting".to_string()),
            None => None,
        };
        let line = match state {
            Some(state) => status(done, total, &state, path, width),
            None => progress(done, total, rate, path, width),
        };
        let was = self.stalled;
        self.stalled = quiet;
        if self.tty {
            let mut stdout = std::io::stdout().lock();
            let _ = write!(stdout, "\r\x1b[2K{line}");
            // The final line is finished with; nothing may draw it again.
            if finished {
                let _ = writeln!(stdout);
            }
            let _ = stdout.flush();
            self.live = !finished;
        } else if let (Some(before), None, false) = (was, quiet, finished) {
            self.printed = now;
            let state = format!("moving after {} s", before.as_secs());
            let line = status(done, total, &state, path, width);
            self.out(&line);
        } else if finished || (quiet.is_some() && was.is_none()) || (quiet.is_none() && due) {
            self.printed = now;
            self.out(&line);
        }
    }

    /// Prints the outcome and returns the exit code.
    pub fn result(&mut self, result: Result<Done, Error>) -> u8 {
        match result {
            Ok(done) => {
                self.success(&done);
                0
            }
            Err(error) => {
                let (word, code) = match &error {
                    Error::Declined | Error::Cancelled | Error::Stopped => ("CANCELLED", 3),
                    Error::Busy | Error::Released => ("REFUSED", 5),
                    Error::Verify(_) => ("FAILED", 4),
                    Error::Failed(_) | Error::Lost(_) => ("FAILED", 1),
                };
                let message = error.to_string();
                if self.json {
                    self.json(
                        "error",
                        vec![
                            ("status", word.to_lowercase().as_str().into()),
                            ("exit_code", u64::from(code).into()),
                            ("message", Value::Str(message)),
                        ],
                    );
                    return code;
                }
                self.section("Result");
                let paint = if code == 3 {
                    self.palette.warn(&format!("{word:<9}"))
                } else {
                    self.palette.bad(&format!("{word:<9}"))
                };
                self.out(&format!("{paint} {}", escape(&message, false)));
                let tip = match (&error, self.role) {
                    (Error::Lost(_), Role::Receive) => Some("Tip: run it again to resume."),
                    (Error::Stopped, _) if self.started.is_some() => {
                        Some("Tip: run it again within 5 min to resume")
                    }
                    (Error::Stopped, _) => Some("Tip: run it again while it waits."),
                    (Error::Failed(_), _) => Some("Tip: run with -v to see more."),
                    (Error::Busy, _) => {
                        Some("Tip: ask the sender to free it, or wait until it is done.")
                    }
                    (Error::Released, _) => Some("Tip: ask the sender for a new code."),
                    _ => None,
                };
                if let Some(tip) = tip {
                    let tip = self.palette.label(tip);
                    self.out(&tip);
                }
                code
            }
        }
    }

    fn success(&mut self, done: &Done) {
        let elapsed = self.started.map_or(Duration::ZERO, |t| {
            self.ended.unwrap_or_else(Instant::now).duration_since(t)
        });
        let status = match self.role {
            Role::Send => "sent",
            Role::Receive => "received",
        };
        let text = self.text.take();
        if self.json {
            self.json(
                "verified",
                vec![("files", done.files.into()), ("bytes", done.bytes.into())],
            );
            let mut fields = vec![
                ("status", status.into()),
                ("files", done.files.into()),
                ("bytes", done.bytes.into()),
                ("moved_bytes", done.moved.into()),
                (
                    "elapsed_ms",
                    u64::try_from(elapsed.as_millis())
                        .unwrap_or(u64::MAX)
                        .into(),
                ),
            ];
            if let Some(text) = text {
                fields.push(("text", Value::Str(text)));
            }
            self.json("done", fields);
            return;
        }
        if let Some(body) = text {
            self.section("Text");
            // A text from Windows ends its lines with "\r\n".
            self.out(&escape(&body.replace("\r\n", "\n"), true));
        }
        self.section("Result");
        let what = if done.files == 0 && done.bytes > 0 {
            "text".to_string()
        } else {
            count(done.files, "file")
        };
        let word = self.palette.good(&format!("{:<9}", status.to_uppercase()));
        self.out(&format!("{word} {what}, {}", size(done.bytes)));
        let seconds = elapsed.as_secs_f64();
        if seconds >= 0.1 && done.files > 0 {
            let rate = size((done.moved as f64 / seconds) as u64);
            let took = if seconds < 60.0 {
                format!("{seconds:.1} s")
            } else {
                clock(seconds as u64)
            };
            self.out(&format!("{:<9} {took}, {rate}/s", ""));
        }
        let word = self.palette.good(&format!("{:<9}", "VERIFIED"));
        let by = match self.role {
            Role::Send => "by the receiver",
            Role::Receive => "BLAKE3 matches",
        };
        self.out(&format!("{word} {by}"));
    }

    /// Asks on the terminal. Anything but yes, including end of input, is no.
    pub fn prompt(&mut self) {
        let question = "Accept? [y/N] ";
        if self.json {
            let mut stderr = std::io::stderr();
            let _ = write!(stderr, "{question}");
            let _ = stderr.flush();
        } else {
            self.out("");
            print!("{question}");
            let _ = std::io::stdout().flush();
        }
    }
}
