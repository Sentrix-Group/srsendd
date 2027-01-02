//! The state of the terminal screen and what keys, pastes and transfer events
//! do to it. Drawing is in screens.rs; the loop and the terminal in mod.rs.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};
use srsendd_core::nearby::{Device, PairSecret};
use srsendd_core::{
    Content, Done, Error, Event, Network, Path, ReceiveConfig, Relay, Release, SendConfig, Summary,
};
use srsendd_proto::name::escape;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

use super::browse::Browse;
use super::history::{self, Past};
use super::look::Look;
use super::many::{Row, Which};
use super::near::{Found, Near, Say};
use super::paths;
use super::screens::SETTINGS;
use super::settings::Settings;
use super::trusted::{self, Offer, Step, Trusted};
use crate::format::Meter;

pub use crate::WEB;

/// How long after its ticket the offer of a trusted device is still accepted
/// without a question.
pub const AUTO_WITHIN: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Home,
    Send,
    Link,
    /// The sender picks a receiver on the same network.
    Nearby,
    Recv,
    Contact,
    Offer,
    Move,
    /// A sender with several receivers.
    Many,
    Done,
    Problem,
    Settings,
    /// The trusted devices, opened from Settings.
    Trusted,
    History,
    /// A text that was received, to read.
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Send,
    Recv,
}

/// Why a transfer ended badly, in the words of the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    NotFound,
    BadLink,
    Busy,
    Released,
    Declined,
    Damaged,
    Failed(String),
}

/// A running transfer: its events and the task that returns its result.
pub struct Running {
    pub events: mpsc::UnboundedReceiver<Event>,
    pub task: JoinHandle<Result<Done, Error>>,
}

/// What the terminal prints after the screen has closed.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub lines: Vec<String>,
    pub code: u8,
}

/// The update check of the Settings screen. It runs only after Enter on its row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Update {
    Idle,
    /// Asked for; the loop of the screen runs it.
    Checking,
    Said(Result<crate::update::Found, String>),
}

/// Where the sender is on the Nearby screen.
#[derive(Debug)]
pub enum Pick {
    List,
    /// The picked device is asked.
    Asking,
    /// Both screens show this code. `noted`: a trusted device has the name,
    /// and this one did not prove to be it.
    Code {
        code: String,
        noted: bool,
    },
    /// A trusted device that calls itself something else now.
    Renamed(Trusted),
    /// The ticket goes over, and the receiver answers.
    Waiting,
}

/// The Nearby screen of the sender, see [`super::near`].
pub struct Nearby {
    pub devices: Vec<Device>,
    /// The id of the marked device: the list may change under the mark.
    pub marked: String,
    pub picked: Option<Device>,
    pub step: Pick,
    /// The last try did not work.
    pub failed: bool,
    /// Why the picked device was not asked.
    pub refused: Option<String>,
    /// Set when the picked device proved to be a trusted one.
    pub pair: Option<PairSecret>,
    pub(super) turn: u64,
}

impl Default for Nearby {
    fn default() -> Self {
        Self {
            devices: Vec::new(),
            marked: String::new(),
            picked: None,
            step: Pick::List,
            failed: false,
            refused: None,
            pair: None,
            turn: 0,
        }
    }
}

impl Nearby {
    /// The row of the marked device, the first when it is gone.
    pub fn row(&self) -> usize {
        let at = self.devices.iter().position(|d| d.id == self.marked);
        at.unwrap_or(0)
    }

    pub fn name(&self) -> &str {
        self.picked.as_ref().map_or("", |d| &d.name)
    }

    /// Back to the list. An answer that still comes belongs to nothing.
    pub(super) fn back(&mut self) {
        self.turn += 1;
        self.step = Pick::List;
    }
}

pub struct App {
    pub screen: Screen,
    pub entered: Instant,
    pub now: Instant,
    /// No moving pictures: the animations stand still.
    pub calm: bool,
    /// NO_COLOR is set: colours stay off whatever the settings say.
    pub no_color: bool,
    pub settings: Settings,
    /// Where the settings are written; none in tests.
    pub config: Option<PathBuf>,
    pub role: Role,
    pub sel: usize,
    pub ssel: usize,
    pub input: String,
    /// The settings screen is typing a folder.
    pub editing_dir: bool,
    /// The settings screen is typing the name of this device.
    pub editing_name: bool,
    pub update: Update,
    /// The folder list of the Send screen, read when that screen is first shown.
    pub browse: Option<Browse>,
    /// Past transfers, newest first, read when their screen is opened.
    pub past: Vec<Past>,
    pub psel: usize,
    /// Senders on the same network see this computer, see [`super::near`].
    pub visible: bool,
    /// The code to compare with a sender nearby who asked.
    pub near_code: Option<String>,
    /// Several codes were shown and none confirmed: no new one for a while.
    pub near_quiet: bool,
    pub nearby: Nearby,
    /// What the search of the Nearby screen is told; set while it runs.
    pub orders: Option<mpsc::UnboundedSender<Say>>,
    /// The ticket was handed over on the Nearby screen: it is for that device.
    pub handed: bool,
    /// That device, and what it shares with this one when they trust each other.
    pub nearby_first: Option<Device>,
    pub pair: Option<PairSecret>,
    /// The ticket was given to a device once, also when that did not work.
    given: bool,
    /// What is sent, for the receivers that are added.
    content: Option<Content>,
    /// The receivers, once there is more than one, see [`super::many`].
    pub rows: Vec<Row>,
    pub msel: usize,
    /// The question whether to stop the marked one.
    pub ask_one: bool,
    /// Set while a receiver is added: the screen to go back to.
    pub adding: Option<Screen>,
    /// The transfer for the device that is being added.
    pub fresh: Option<Row>,
    /// Transfers that were stopped and that nothing shows any more.
    pub(super) leaving: Vec<JoinHandle<Result<Done, Error>>>,
    /// The transfer whose events were taken last.
    pub(super) served: Which,
    /// The trusted device this receive came from. Only its own proof sets it.
    pub from: Option<Trusted>,
    /// When its ticket came. An offer that comes much later is asked about.
    pub from_at: Option<Instant>,
    /// The stored name of the trusted device whose offer was accepted without
    /// a question. Not what the sender calls itself.
    pub auto_from: Option<String>,
    /// Receive screen: the trusted device that proved itself and has not sent
    /// yet, by its stored name.
    pub near_waiting: Option<String>,
    /// The code that was compared before this receive.
    pub compared: Option<String>,
    /// A trusted device has the sender's name, and this one did not prove to be it.
    pub noted: bool,
    pub trust: Option<Offer>,
    /// The Trusted devices screen: the list as it was read, the marked row,
    /// the question before one is removed, and what went wrong.
    pub trusted: Vec<Trusted>,
    pub tsel: usize,
    /// The row a click marked. Only the next click on it switches it.
    tclick: Option<usize>,
    pub removing: bool,
    pub tnote: Option<&'static str>,
    /// "Clear history" was done on this visit of Settings.
    pub cleared: bool,
    pub text_mode: bool,
    /// A line under the field about what was typed.
    pub notice: Option<String>,
    /// What the paths in the field are, on the Send screen.
    pub look: Option<Look>,
    // The sender's side.
    pub names: Vec<String>,
    pub ticket: Option<String>,
    pub copied_at: Option<Instant>,
    pub accepted: bool,
    /// Other devices that tried to take the transfer while it was held.
    pub other_tried: u32,
    // Both.
    pub summary: Summary,
    pub offer_reply: Option<oneshot::Sender<bool>>,
    /// What the other device calls itself, once it said so.
    pub peer: Option<String>,
    pub connected: bool,
    pub waiting: u32,
    pub via_relay: bool,
    pub direct: bool,
    pub peer_local: bool,
    /// The direct path is known to leave the local network.
    pub peer_far: bool,
    pub done: u64,
    pub total: u64,
    pub speed: f64,
    pub meter: Meter,
    pub lost: bool,
    pub warn: Option<String>,
    pub ask_stop: bool,
    /// This side asked the transfer to stop, so its end is not a failure.
    stopping: bool,
    /// The person declined the offer and went on: how that transfer ends
    /// changes no screen.
    declined: bool,
    pub started: Option<Instant>,
    pub finished: Option<(Done, Duration)>,
    pub received_text: Option<String>,
    /// The texts received since the program started, by the time in History. Never written.
    pub texts: Vec<(u64, String)>,
    /// The text on the Text screen, its first row shown, and what was done with it.
    pub reading: String,
    pub rtop: usize,
    pub rnote: Option<String>,
    /// Where Esc goes from the Text screen.
    rback: Screen,
    /// The narrow layout is drawn. Set before each draw.
    pub narrow: bool,
    /// The columns and rows that are drawn. Set before each draw.
    pub size: (i32, i32),
    pub trouble: Option<Trouble>,
    pub saved: PathBuf,
    /// Said on the home screen after something stopped.
    pub note: Option<String>,
    // Control of the running transfer.
    pub(super) stop: Option<watch::Sender<bool>>,
    release: Option<Release>,
    pub start: Option<Running>,
    pub quit: bool,
    /// What to print after the screen closes.
    pub outcome: Outcome,
}

/// Starts a transfer: its events and its end, and the way to stop it.
pub(super) fn launch(
    run: impl FnOnce(
        mpsc::UnboundedSender<Event>,
        watch::Receiver<bool>,
    ) -> JoinHandle<Result<Done, Error>>,
) -> (Running, watch::Sender<bool>) {
    let (events, inbox) = mpsc::unbounded_channel();
    let (stop, stopped) = watch::channel(false);
    let running = Running {
        events: inbox,
        task: run(events, stopped),
    };
    (running, stop)
}

fn clean(s: &str) -> String {
    escape(s, false)
}

impl App {
    pub fn new(settings: Settings, no_color: bool) -> Self {
        let now = Instant::now();
        Self {
            screen: Screen::Home,
            entered: now,
            now,
            calm: no_color || std::env::var_os("SRSENDD_CALM").is_some(),
            no_color,
            settings,
            config: super::settings::config_dir(),
            role: Role::Send,
            sel: 0,
            ssel: 0,
            update: Update::Idle,
            browse: None,
            past: Vec::new(),
            psel: 0,
            cleared: false,
            visible: false,
            near_code: None,
            near_quiet: false,
            nearby: Nearby::default(),
            orders: None,
            handed: false,
            nearby_first: None,
            pair: None,
            given: false,
            content: None,
            rows: Vec::new(),
            msel: 0,
            ask_one: false,
            adding: None,
            fresh: None,
            leaving: Vec::new(),
            served: Which::One,
            from: None,
            from_at: None,
            auto_from: None,
            near_waiting: None,
            compared: None,
            noted: false,
            trust: None,
            trusted: Vec::new(),
            tsel: 0,
            tclick: None,
            removing: false,
            tnote: None,
            input: String::new(),
            editing_dir: false,
            editing_name: false,
            text_mode: false,
            notice: None,
            look: None,
            names: Vec::new(),
            ticket: None,
            copied_at: None,
            accepted: false,
            other_tried: 0,
            summary: Summary::default(),
            offer_reply: None,
            peer: None,
            connected: false,
            waiting: 0,
            via_relay: false,
            direct: false,
            peer_local: false,
            peer_far: false,
            done: 0,
            total: 0,
            speed: 0.0,
            meter: Meter::default(),
            lost: false,
            warn: None,
            ask_stop: false,
            stopping: false,
            declined: false,
            started: None,
            finished: None,
            received_text: None,
            texts: Vec::new(),
            reading: String::new(),
            rtop: 0,
            rnote: None,
            rback: Screen::Home,
            narrow: false,
            size: (80, 24),
            trouble: None,
            saved: PathBuf::new(),
            note: None,
            stop: None,
            release: None,
            start: None,
            quit: false,
            outcome: Outcome::default(),
        }
    }

    pub fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.entered = self.now;
        self.ask_stop = false;
        self.ask_one = false;
        self.notice = None;
        // The offer of trust belongs to a transfer and the screen after it.
        if matches!(
            screen,
            Screen::Home
                | Screen::Send
                | Screen::Recv
                | Screen::Problem
                | Screen::Settings
                | Screen::History
        ) {
            self.trust = None;
        }
    }

    /// Moves on because of the other side. A question that is open stays open, so
    /// that Y keeps its meaning.
    pub(super) fn follow(&mut self, screen: Screen) {
        let ask = self.ask_stop;
        self.go(screen);
        self.ask_stop = ask;
    }

    /// Reads the paths in the field again if the line changed. Called before a
    /// draw, so that drawing never reads the disk.
    pub fn look(&mut self) {
        if self.screen == Screen::Send && self.browse.is_none() {
            let here = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            self.browse = Some(Browse::at(here));
        }
        let line = self.input.trim();
        if self.screen != Screen::Send || self.text_mode || line.is_empty() {
            self.look = None;
        } else if !self.look.as_ref().is_some_and(|l| l.is_at(line)) {
            self.look = Some(Look::at(line));
        }
    }

    /// Seconds on this screen, for the animations.
    pub fn age_ms(&self) -> u128 {
        self.now.saturating_duration_since(self.entered).as_millis()
    }

    pub fn link(&self) -> Option<String> {
        self.ticket.as_ref().map(|t| format!("{WEB}{t}"))
    }

    fn relay(&self) -> Relay {
        if self.settings.same_network {
            Relay::Off
        } else {
            Relay::Default
        }
    }

    fn running(&self) -> bool {
        self.stop.is_some()
    }

    fn reset_transfer(&mut self) {
        self.names.clear();
        self.ticket = None;
        self.handed = false;
        self.nearby_first = None;
        self.pair = None;
        self.given = false;
        self.content = None;
        self.rows.clear();
        self.adding = None;
        self.drop_fresh();
        self.from = None;
        self.from_at = None;
        self.auto_from = None;
        self.compared = None;
        self.noted = false;
        self.trust = None;
        self.copied_at = None;
        self.accepted = false;
        self.other_tried = 0;
        self.summary = Summary::default();
        self.offer_reply = None;
        self.peer = None;
        self.connected = false;
        self.waiting = 0;
        self.via_relay = false;
        self.direct = false;
        self.peer_local = false;
        self.peer_far = false;
        self.done = 0;
        self.total = 0;
        self.speed = 0.0;
        self.meter = Meter::default();
        self.lost = false;
        self.warn = None;
        self.ask_stop = false;
        self.stopping = false;
        self.declined = false;
        self.started = None;
        self.finished = None;
        self.received_text = None;
        self.trouble = None;
        self.saved = PathBuf::new();
    }

    // ---- starting and stopping

    pub fn start_send(&mut self, content: Content, names: Vec<String>) {
        self.reset_transfer();
        self.role = Role::Send;
        self.names = names;
        self.content = Some(content);
        self.launch_send();
        self.go(Screen::Link);
    }

    fn launch_send(&mut self) {
        let Some(config) = self.send_config() else {
            return;
        };
        self.release = Some(config.release.clone());
        let (run, stop) =
            launch(|events, stopped| tokio::spawn(srsendd_core::send(config, events, stopped)));
        self.start = Some(run);
        self.stop = Some(stop);
    }

    /// A transfer of what was chosen. Each has an endpoint, and so a ticket, of its own.
    pub(super) fn send_config(&self) -> Option<SendConfig> {
        Some(SendConfig {
            release: Release::new(),
            hold: Default::default(),
            content: self.content.clone()?,
            relay: self.relay(),
            port: None,
            network: Network::default(),
            changes: None,
            name: Some(self.settings.device_name()),
        })
    }

    pub fn start_receive(&mut self, ticket: String) {
        self.reset_transfer();
        self.role = Role::Recv;
        let data = match srsendd_core::data_dir() {
            Ok(d) => d,
            Err(e) => {
                self.notice = Some(clean(&e.to_string()));
                return;
            }
        };
        self.saved = self.settings.dir.clone();
        let config = ReceiveConfig {
            ticket,
            out: self.settings.dir.clone(),
            data,
            relay: self.relay(),
            network: Network::default(),
            changes: None,
            name: Some(self.settings.device_name()),
        };
        let (run, stop) =
            launch(|events, stopped| tokio::spawn(srsendd_core::receive(config, events, stopped)));
        self.start = Some(run);
        self.stop = Some(stop);
        self.go(Screen::Contact);
    }

    /// Asks the running transfer to stop; its end arrives as a result.
    pub(super) fn stop_transfer(&mut self) {
        self.stopping = true;
        self.stop_rows();
        if let Some(stop) = &self.stop {
            let _ = stop.send(true);
        }
        if let Some(reply) = self.offer_reply.take() {
            let _ = reply.send(false);
        }
    }

    /// Whether leaving needs a question: something is moving or waiting.
    pub(super) fn busy(&self) -> bool {
        self.running() || self.fresh.is_some() || self.rows.iter().any(|r| r.stop.is_some())
    }

    /// Makes the app hold a transfer that runs, and gives the flag that transfer
    /// would watch: true once it was asked to stop.
    #[cfg(test)]
    pub fn hold_a_transfer(&mut self) -> watch::Receiver<bool> {
        let (stop, stopped) = watch::channel(false);
        self.stop = Some(stop);
        stopped
    }

    // ---- what transfers report

    pub fn on_event(&mut self, event: Event) {
        match event {
            Event::Ticket { ticket, summary } => {
                self.ticket = Some(ticket);
                self.summary = summary;
                self.total = self.summary.bytes;
                // The picked device waits for it.
                if self.handing() && self.adding.is_none() && !self.given {
                    self.give();
                }
            }
            Event::Connected => {
                self.connected = true;
                self.waiting = 0;
            }
            // Cleaned by the engine already; once more costs nothing.
            Event::Peer { name } => {
                self.peer = srsendd_proto::name::device(&name);
                self.noted = self.compared.is_some() && self.trusts_name(&self.peer_name());
            }
            Event::Offer { summary, reply } => {
                self.total = summary.bytes;
                self.summary = summary;
                if let Some(name) = self.accepts_alone() {
                    self.auto_from = Some(name);
                    let _ = reply.send(true);
                } else {
                    self.offer_reply = Some(reply);
                    self.follow(Screen::Offer);
                }
            }
            Event::Accepted { resumed } => {
                self.accepted = true;
                self.lost = false;
                self.started = Some(self.now);
                self.done = resumed;
                self.meter = Meter::default();
                if self.screen != Screen::Move && self.adding.is_none() {
                    self.follow(Screen::Move);
                }
            }
            Event::Path(p) => {
                self.direct = p == Path::Direct;
                self.via_relay = p == Path::Relay;
                // Where a new path goes is not known until the core says so.
                self.peer_far = false;
            }
            Event::PeerNetwork { local } => {
                self.peer_local = local;
                self.peer_far = !local;
            }
            Event::Progress { done, total } => {
                self.done = done;
                self.total = total.max(self.total);
                self.lost = false;
                self.warn = None;
                self.speed = self.meter.update(self.now, done).0;
            }
            Event::Waiting { attempt } => self.waiting = attempt,
            // Only a hint that the relay is tried; the route is told by Path.
            Event::ViaRelay => {}
            Event::Reconnecting { .. } => {
                self.lost = true;
                self.speed = 0.0;
            }
            Event::FileDone { .. } => {}
            Event::Text(body) => self.received_text = Some(body),
            Event::Warning(_, message) => self.warn = Some(clean(&message)),
            Event::OtherDeviceTried => self.other_tried += 1,
            // Nobody is there any more: leaving needs no question again.
            Event::Left => self.connected = false,
            Event::Released => {
                // The sender took the transfer back: it waits for a device again.
                self.other_tried = 0;
                self.accepted = false;
                self.connected = false;
                self.done = 0;
                self.lost = false;
                self.go(Screen::Link);
            }
            Event::Debug(_) => {}
        }
        if !self.direct && self.accepted {
            // The route is told once a path exists; until then relay is a guess.
        }
    }

    /// The transfer's task ended with this result.
    /// Writes the transfer that just ended to the history, if that is on. A
    /// receive that never saw an offer has nothing to write.
    pub(super) fn remember(&self, result: &str, when: u64) {
        let Some(dir) = self.config.as_ref().filter(|_| self.settings.history) else {
            return;
        };
        let names: Vec<String> = if self.role == Role::Send {
            self.names.clone()
        } else if self.summary.text {
            vec!["Text message".to_string()]
        } else {
            self.summary.top.iter().map(|e| clean(&e.name)).collect()
        };
        let Some(name) = names.first().cloned() else {
            return;
        };
        history::add(
            dir,
            Past {
                when,
                sent: self.role == Role::Send,
                // Nobody said yes to this one: who it was, by the stored name.
                result: match &self.auto_from {
                    Some(name) => format!("{result}, automatic from {name}"),
                    None => result.to_string(),
                },
                bytes: self.summary.bytes,
                name,
                more: names.len() as u64 - 1,
            },
        );
    }

    pub fn finished(&mut self, result: Result<Done, Error>) {
        // While a receiver is added the list stays, and what happened is
        // shown after it.
        let ask = self.ask_stop;
        let adding = self.adding.is_some();
        self.ended(result);
        if adding && matches!(self.screen, Screen::Done | Screen::Problem) {
            self.adding = Some(self.screen);
            self.screen = Screen::Nearby;
            self.ask_stop = ask && self.busy();
        } else if adding {
            self.adding = None;
        }
    }

    fn ended(&mut self, result: Result<Done, Error>) {
        self.stop = None;
        self.release = None;
        self.start = None;
        self.offer_reply = None;
        let when = history::now();
        let how = match &result {
            _ if self.declined => "declined",
            Ok(_) => "done",
            Err(Error::Declined) => "declined",
            Err(Error::Cancelled | Error::Stopped) => "stopped",
            Err(_) => "failed",
        };
        self.remember(how, when);
        if self.declined {
            return;
        }
        let name = self.names.first().cloned().unwrap_or_default();
        match result {
            Ok(done) => {
                let took = self
                    .started
                    .map_or(Duration::ZERO, |s| self.now.saturating_duration_since(s));
                self.finished = Some((done.clone(), took));
                self.done = self.total;
                let what = if self.role == Role::Send {
                    format!(
                        "Sent: {}, {}",
                        self.what_sent(&name),
                        crate::format::size(done.bytes)
                    )
                } else if let Some(text) = &self.received_text {
                    format!("Received a text of {} bytes", text.len())
                } else {
                    format!(
                        "Received: {}, {}",
                        crate::format::count(done.files, "file"),
                        crate::format::size(done.bytes)
                    )
                };
                self.outcome.lines = vec![what];
                if self.role == Role::Recv && self.received_text.is_none() {
                    self.outcome
                        .lines
                        .push(format!("Saved in: {}", self.saved.display()));
                }
                self.outcome.code = 0;
                if self.role == Role::Send {
                    // Sent: the next visit of Send starts with nothing ticked.
                    if let Some(b) = self.browse.as_mut() {
                        b.chosen.clear();
                    }
                    self.go(Screen::Done);
                } else if let Some(text) = self.received_text.clone() {
                    self.texts.push((when, text.clone()));
                    self.read(text, Screen::Home);
                } else {
                    self.go(Screen::Done);
                }
            }
            Err(Error::Declined) if self.role == Role::Send && !self.stopping => {
                self.trouble(Trouble::Declined)
            }
            Err(Error::Cancelled) if self.role == Role::Send && !self.stopping => {
                self.trouble(Trouble::Failed(
                    "The other device stopped the transfer.".into(),
                ));
            }
            Err(Error::Declined | Error::Cancelled | Error::Stopped)
                if self.stopping || self.role == Role::Recv || self.screen != Screen::Problem =>
            {
                // Declining already went home with its own words.
                if self.screen != Screen::Home {
                    let kept = self.accepted && self.role == Role::Recv;
                    self.note = Some(if kept {
                        "Stopped. What arrived is kept for next time.".into()
                    } else {
                        "Stopped.".into()
                    });
                    self.go(Screen::Home);
                }
            }
            Err(Error::Busy) => self.trouble(Trouble::Busy),
            Err(Error::Released) => self.trouble(Trouble::Released),
            Err(Error::Verify(_)) => self.trouble(Trouble::Damaged),
            Err(Error::Lost(_)) if !self.connected && self.role == Role::Recv => {
                self.trouble(Trouble::NotFound)
            }
            // Only what is no ticket at all. A ticket of another version
            // keeps the words of the engine: they say what to update.
            Err(Error::Failed(why))
                if self.role == Role::Recv
                    && !self.connected
                    && why == "that is not a srsendd ticket" =>
            {
                self.trouble(Trouble::BadLink)
            }
            Err(e) => self.trouble(Trouble::Failed(clean(&e.to_string()))),
        }
    }

    pub(super) fn what_sent(&self, first: &str) -> String {
        match self.summary.files {
            0 | 1 => first.to_string(),
            n => crate::format::count(n, "file"),
        }
    }

    fn trouble(&mut self, t: Trouble) {
        self.outcome.lines = vec![format!(
            "Failed: {}",
            match &t {
                Trouble::NotFound => "device not found".to_string(),
                Trouble::BadLink => "that is not a complete srsendd link".to_string(),
                Trouble::Busy => "the sender is sending to another device".to_string(),
                Trouble::Released => "the sender gave this transfer to another device".to_string(),
                Trouble::Declined => "declined".to_string(),
                Trouble::Damaged => "the data did not check out".to_string(),
                Trouble::Failed(m) => m.clone(),
            }
        )];
        self.outcome.code = 1;
        self.trouble = Some(t);
        self.go(Screen::Problem);
    }

    // ---- keys

    pub fn on_paste(&mut self, text: &str) {
        if self.editing_dir || matches!(self.screen, Screen::Send | Screen::Recv) {
            // One line: a paste with line breaks is taken as one line of words.
            let one: String = text
                .chars()
                .map(|c| if c == '\n' || c == '\r' { ' ' } else { c })
                .filter(|c| !c.is_control())
                .collect();
            self.input.push_str(one.trim_end());
            self.notice = None;
        }
    }

    pub fn on_key(&mut self, key: KeyEvent) {
        // Windows reports presses and releases; a held key repeats.
        if key.kind == KeyEventKind::Release {
            return;
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        if ctrl && matches!(key.code, KeyCode::Char('c' | 'C')) {
            return self.interrupt();
        }
        if self.ask_stop {
            return match key.code {
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => {
                    self.ask_stop = false;
                    if self.adding.is_some() || self.screen == Screen::Many {
                        return self.stop_many();
                    }
                    self.stop_transfer();
                    if !self.running() {
                        self.go(Screen::Home);
                    }
                }
                KeyCode::Char('n' | 'N') | KeyCode::Esc => self.ask_stop = false,
                // The link can be copied while the question is open.
                KeyCode::Char('c' | 'C') if self.screen == Screen::Link => self.copy_link(),
                _ => {}
            };
        }
        if self.key_trust(key) {
            return;
        }
        match self.screen {
            Screen::Home => self.key_home(key),
            Screen::Send | Screen::Recv => self.key_field(key),
            Screen::Link => self.key_link(key),
            Screen::Nearby => self.key_nearby(key),
            Screen::Trusted => self.key_trusted(key),
            Screen::Contact => {
                if key.code == KeyCode::Esc {
                    self.leave_or_ask();
                }
            }
            Screen::Offer => match key.code {
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => {
                    if let Some(reply) = self.offer_reply.take() {
                        let _ = reply.send(true);
                    }
                    // The next event, Accepted, moves the screen on.
                }
                KeyCode::Char('n' | 'N') | KeyCode::Esc => {
                    if let Some(reply) = self.offer_reply.take() {
                        let _ = reply.send(false);
                    }
                    self.declined = true;
                    self.note = Some("Declined. Nothing was saved.".into());
                    self.go(Screen::Home);
                }
                _ => {}
            },
            Screen::Move => {
                if key.code == KeyCode::Esc {
                    self.ask_stop = true;
                } else if key.code == KeyCode::Char('f') && self.role == Role::Send && !self.handed
                {
                    self.free();
                } else if matches!(key.code, KeyCode::Char('a' | 'A')) {
                    self.add_receiver();
                }
            }
            Screen::Many => self.key_many(key),
            Screen::Done => match key.code {
                KeyCode::Char('a' | 'A') => self.add_receiver(),
                KeyCode::Enter => {
                    let again = self.role == Role::Send;
                    self.go(if again { Screen::Send } else { Screen::Home });
                    self.input.clear();
                }
                KeyCode::Esc => self.go(Screen::Home),
                KeyCode::Char('q' | 'Q') => self.quit = true,
                _ => {}
            },
            Screen::Problem => match key.code {
                KeyCode::Enter => {
                    let back = if self.role == Role::Recv {
                        Screen::Recv
                    } else {
                        Screen::Send
                    };
                    self.input.clear();
                    self.go(back);
                }
                KeyCode::Esc => self.go(Screen::Home),
                KeyCode::Char('q' | 'Q') => self.quit = true,
                _ => {}
            },
            Screen::Settings => self.key_settings(key),
            Screen::Text => self.key_text(key),
            Screen::History => {
                let last = self.past.len().saturating_sub(1);
                match key.code {
                    KeyCode::Enter => {
                        if let Some(text) = self.past_text().map(str::to_string) {
                            self.read(text, Screen::History);
                        }
                    }
                    KeyCode::Up => self.psel = self.psel.saturating_sub(1),
                    KeyCode::Down => self.psel = (self.psel + 1).min(last),
                    KeyCode::PageUp => self.psel = self.psel.saturating_sub(10),
                    KeyCode::PageDown => self.psel = (self.psel + 10).min(last),
                    KeyCode::Esc | KeyCode::Char('q' | 'Q') => self.go(Screen::Home),
                    _ => {}
                }
            }
        }
    }

    /// The text of the marked row of History, while this program still has it.
    pub fn past_text(&self) -> Option<&str> {
        let p = self.past.get(self.psel).filter(|p| !p.sent)?;
        let found = self.texts.iter().find(|(when, _)| *when == p.when)?;
        Some(&found.1)
    }

    /// Opens the Text screen with `text`. Esc goes to `back`.
    fn read(&mut self, text: String, back: Screen) {
        self.reading = text;
        self.rtop = 0;
        self.rnote = None;
        self.rback = back;
        self.go(Screen::Text);
    }

    fn key_text(&mut self, key: KeyEvent) {
        let rows = super::screens::text_rows(self.narrow, self.trust.is_some());
        let last = super::screens::text_lines(&self.reading, self.narrow)
            .len()
            .saturating_sub(rows);
        match key.code {
            KeyCode::Up => self.rtop = self.rtop.saturating_sub(1),
            KeyCode::Down => self.rtop = (self.rtop + 1).min(last),
            KeyCode::PageUp => self.rtop = self.rtop.saturating_sub(rows),
            KeyCode::PageDown => self.rtop = (self.rtop + rows).min(last),
            KeyCode::Char('c' | 'C') => {
                super::clip::copy(&self.reading);
                self.rnote = Some("Copied".into());
            }
            KeyCode::Char('s' | 'S') => {
                self.rnote = Some(match save_text(&self.settings.dir, &self.reading) {
                    Ok(path) => format!("Saved: {}", path.display()),
                    Err(e) => format!("Not saved: {e}"),
                });
            }
            KeyCode::Enter | KeyCode::Esc => self.go(self.rback),
            KeyCode::Char('q' | 'Q') => self.quit = true,
            _ => {}
        }
    }

    /// Ctrl+C: stop what runs, after asking when something is moving; at rest, leave.
    fn interrupt(&mut self) {
        if matches!(self.screen, Screen::Link | Screen::Nearby)
            && !self.connected
            && self.adding.is_none()
        {
            // Nobody is connected: there is nothing to ask about.
            self.ask_stop = false;
            self.stop_transfer();
            self.quit = true;
        } else if self.busy()
            && matches!(
                self.screen,
                Screen::Move
                    | Screen::Many
                    | Screen::Link
                    | Screen::Nearby
                    | Screen::Contact
                    | Screen::Offer
            )
            && !self.ask_stop
        {
            self.ask_one = false;
            self.ask_stop = true;
        } else if self.ask_stop {
            self.ask_stop = false;
            self.stop_transfer();
            self.quit = true;
        } else {
            self.quit = true;
        }
    }

    fn leave_or_ask(&mut self) {
        if self.busy() {
            // Nothing has moved yet on these screens, but the other side is
            // already waiting: ask.
            self.ask_stop = true;
        } else {
            self.go(Screen::Home);
        }
    }

    /// Esc on the link screen. With no device connected the link is cancelled at
    /// once; with one, leaving is asked first. The core says when the last
    /// device left again without accepting, and then nothing is asked either.
    fn leave_link(&mut self) {
        if !self.running() {
            self.go(Screen::Home);
        } else if self.connected {
            self.ask_stop = true;
        } else {
            // The end of the transfer arrives as a result and goes home.
            self.stop_transfer();
        }
    }

    fn copy_link(&mut self) {
        if let Some(link) = self.link() {
            super::clip::copy(&link);
            self.copied_at = Some(self.now);
        }
    }

    /// The sender takes the transfer back from the device that holds it.
    fn free(&mut self) {
        if let Some(release) = &self.release {
            release.now();
        }
    }

    fn key_home(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up => self.sel = (self.sel + 3) % 4,
            KeyCode::Down | KeyCode::Tab => self.sel = (self.sel + 1) % 4,
            KeyCode::Char('q' | 'Q') | KeyCode::Esc => self.quit = true,
            KeyCode::Enter => self.open(self.sel),
            KeyCode::Char('1' | 's' | 'S') => self.open(0),
            KeyCode::Char('2' | 'r' | 'R') => self.open(1),
            KeyCode::Char('3') => self.open(2),
            KeyCode::Char('4' | 'h' | 'H') => self.open(3),
            _ => {}
        }
    }

    pub fn open(&mut self, i: usize) {
        self.sel = i;
        self.note = None;
        self.input.clear();
        self.text_mode = false;
        match i {
            0 => self.go(Screen::Send),
            1 => self.go(Screen::Recv),
            2 => {
                self.ssel = 0;
                self.cleared = false;
                self.trusted = self.list();
                self.go(Screen::Settings);
            }
            _ => {
                self.past = self
                    .config
                    .as_deref()
                    .map(history::load)
                    .unwrap_or_default();
                self.past.reverse();
                self.psel = 0;
                self.go(Screen::History);
            }
        }
    }

    /// The folder list has the keys while nothing is typed in the field.
    fn browsing(&self) -> bool {
        self.screen == Screen::Send && !self.text_mode && self.input.is_empty()
    }

    /// Enter in the folder list: sends what was chosen; with nothing chosen it
    /// opens the marked folder or sends the marked file.
    fn browse_enter(&mut self) {
        let Some(b) = self.browse.as_mut() else {
            return;
        };
        if !b.chosen.is_empty() {
            let chosen = b.chosen.clone();
            self.send_paths(chosen);
        } else if !b.open()
            && let Some(file) = b.marked().map(|e| b.path_of(e))
        {
            self.send_paths(vec![file]);
        }
    }

    /// A key for the folder list. False: the key is not one of its keys.
    fn key_browse(&mut self, key: KeyEvent) -> bool {
        let Some(b) = self.browse.as_mut() else {
            return false;
        };
        match key.code {
            KeyCode::Up => b.step(-1),
            KeyCode::Down => b.step(1),
            KeyCode::PageUp => b.step(-10),
            KeyCode::PageDown => b.step(10),
            KeyCode::Right => {
                b.open();
            }
            KeyCode::Left | KeyCode::Backspace => b.parent(),
            KeyCode::Char(' ') => b.toggle(),
            KeyCode::Enter => self.browse_enter(),
            _ => return false,
        }
        self.notice = None;
        true
    }

    /// A click or a turn of the wheel at column `x`, row `y` of the drawn screen.
    pub fn on_mouse(&mut self, kind: MouseEventKind, x: i32, y: i32, narrow: bool) {
        // The list of receivers has buttons for its questions.
        let asks = self.ask_stop && self.screen != Screen::Many;
        if !self.settings.mouse || asks || self.editing_dir || self.editing_name {
            return;
        }
        let turn = match kind {
            MouseEventKind::ScrollUp => -1,
            MouseEventKind::ScrollDown => 1,
            MouseEventKind::Down(MouseButton::Left) => 0,
            _ => return,
        };
        if turn == 0
            && let Some(key) = super::screens::click(self, x, y, narrow)
        {
            return self.on_key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE));
        }
        match self.screen {
            Screen::Many if self.ask_stop || self.ask_one => {}
            Screen::Nearby | Screen::Trusted | Screen::Many if turn != 0 => {
                self.on_key(KeyEvent::new(
                    if turn < 0 { KeyCode::Up } else { KeyCode::Down },
                    KeyModifiers::NONE,
                ))
            }
            Screen::Nearby if matches!(self.nearby.step, Pick::List) => {
                let top = super::screens::nearby_top(self, narrow);
                let Some(i) = super::screens::nearby_row(y, narrow).map(|i| i + top) else {
                    return;
                };
                let Some(id) = self.nearby.devices.get(i).map(|d| d.id.clone()) else {
                    return;
                };
                // The first click marks the row, the next one picks it.
                if self.nearby.row() == i {
                    self.pick();
                } else {
                    self.nearby.marked = id;
                }
            }
            Screen::Many => {
                if let Some(i) = super::screens::many_row(self, y, narrow) {
                    self.msel = i;
                }
            }
            Screen::Trusted if !self.removing => {
                let top = super::screens::trusted_top(self, narrow);
                match super::screens::trusted_row(y, narrow).map(|i| i + top) {
                    // The first click on a row only marks it, also on the
                    // row that had the mark when the screen opened.
                    Some(i) if self.tclick == Some(i) => self.switch_auto_accept(),
                    Some(i) if i < self.trusted.len() => {
                        self.tsel = i;
                        self.tclick = Some(i);
                    }
                    _ => {}
                }
            }
            Screen::Home if turn != 0 => self.sel = (self.sel as i32 + turn).clamp(0, 3) as usize,
            Screen::History if turn != 0 => {
                let last = self.past.len().saturating_sub(1) as i32;
                self.psel = (self.psel as i32 + turn).clamp(0, last) as usize;
            }
            Screen::Text if turn != 0 => self.key_text(KeyEvent::new(
                if turn < 0 { KeyCode::Up } else { KeyCode::Down },
                KeyModifiers::NONE,
            )),
            Screen::Home => {
                if let Some(i) =
                    super::screens::home_row(y, narrow, self.settings.color && !self.no_color)
                {
                    self.open(i);
                }
            }
            Screen::Settings if turn != 0 => {
                self.ssel = (self.ssel as i32 + turn).clamp(0, super::screens::SETTINGS as i32 - 1)
                    as usize;
            }
            Screen::Settings => {
                if let Some(i) = super::screens::settings_row(y, narrow) {
                    // The first click marks the row, the next one changes it.
                    if i == self.ssel {
                        self.change_setting();
                    } else {
                        self.ssel = i;
                    }
                }
            }
            Screen::Send if self.browsing() => {
                let (first, rows) = super::screens::list_rows(narrow);
                let Some(b) = self.browse.as_mut() else {
                    return;
                };
                if turn != 0 {
                    b.step(turn);
                } else if y >= first && y < first + rows as i32 {
                    let i = b.top(rows) + (y - first) as usize;
                    if i >= b.entries.len() {
                        return;
                    }
                    // The first click marks the row. The next one opens a folder or chooses a file.
                    if i != b.sel {
                        b.sel = i;
                    } else if !b.open() {
                        b.toggle();
                    }
                }
            }
            _ => {}
        }
    }

    fn key_field(&mut self, key: KeyEvent) {
        if self.browsing() && self.key_browse(key) {
            return;
        }
        match key.code {
            KeyCode::Esc => {
                self.go(Screen::Home);
            }
            KeyCode::Enter => self.submit(),
            KeyCode::Tab if self.screen == Screen::Send => {
                self.text_mode = !self.text_mode;
                self.input.clear();
                self.notice = None;
            }
            KeyCode::Backspace => {
                self.input.pop();
                self.notice = None;
            }
            KeyCode::Char(c)
                if !c.is_control() && !key.modifiers.contains(KeyModifiers::CONTROL) =>
            {
                self.input.push(c);
                self.notice = None;
            }
            _ => {}
        }
    }

    fn submit(&mut self) {
        let line = self.input.trim().to_string();
        if line.is_empty() {
            return;
        }
        match self.screen {
            Screen::Send if self.text_mode => {
                let names = vec!["Text message".to_string()];
                self.start_send(Content::Text(line), names);
            }
            Screen::Send => {
                let found = paths::parse(&line, |p| p.exists());
                if let Some(missing) = found.iter().find(|p| !p.exists()) {
                    let name = missing.file_name().map_or_else(
                        || missing.display().to_string(),
                        |n| n.to_string_lossy().into_owned(),
                    );
                    self.notice = Some(format!("Not found: {}", clean(&name)));
                    return;
                }
                self.send_paths(found);
            }
            Screen::Recv => {
                // A link carries the ticket after the #; a ticket alone is used as it is.
                let ticket = line
                    .rsplit_once('#')
                    .map_or(line.as_str(), |(_, t)| t)
                    .trim()
                    .to_string();
                self.start_receive(ticket);
            }
            _ => {}
        }
    }

    /// What the announcement on the Receive screen said.
    pub fn on_near(&mut self, said: Near) {
        if self.screen != Screen::Recv {
            return;
        }
        if !matches!(said, Near::Known(_)) {
            self.near_waiting = None;
        }
        match said {
            Near::Visible => {
                self.visible = true;
                self.near_quiet = false;
            }
            Near::Code(code) => {
                self.near_code = Some(code);
                self.near_quiet = false;
                self.notice = None;
            }
            Near::Known(name) => {
                self.near_waiting = Some(name);
                self.notice = None;
            }
            // The sender compared the code first, or proved who it is, so this
            // is the ticket it meant to give.
            Near::Ticket {
                ticket,
                from,
                secret,
            } => {
                let code = self.near_code.take();
                self.start_receive(ticket);
                if !self.running() {
                    return;
                }
                self.from_at = from.as_ref().map(|_| self.now);
                self.from = from;
                if self.from.is_none() {
                    self.compared = code.clone();
                    self.trust = secret.zip(code).map(|(secret, code)| Offer {
                        secret: Some(secret),
                        picked: None,
                        code: Some(code),
                        step: Step::Offer,
                    });
                }
            }
            Near::Quiet => self.near_quiet = true,
            Near::Ended(quiet) => {
                self.near_code = None;
                self.near_quiet = quiet;
                self.notice = Some("The sender did not go on.".into());
            }
        }
    }

    fn send_paths(&mut self, found: Vec<PathBuf>) {
        if found.is_empty() {
            return;
        }
        let names = found
            .iter()
            .map(|p| {
                clean(&p.file_name().map_or_else(
                    || p.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                ))
            })
            .collect();
        self.start_send(Content::Paths(found), names);
    }

    fn key_link(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => self.leave_link(),
            KeyCode::Char('f' | 'F') => self.free(),
            KeyCode::Char('c' | 'C') => self.copy_link(),
            KeyCode::Char('n' | 'N') if self.ticket.is_some() => {
                self.nearby = Nearby::default();
                self.go(Screen::Nearby);
            }
            _ => {}
        }
    }

    // ---- nearby, the sender

    /// What the search on the Nearby screen said.
    pub fn on_found(&mut self, said: Found) {
        if self.screen != Screen::Nearby {
            return;
        }
        let turn = self.nearby.turn;
        match said {
            Found::List(list) => self.nearby.devices = list,
            Found::Closed => {
                self.drop_fresh();
                self.nearby.devices.clear();
                self.nearby.back();
                self.nearby.failed = true;
            }
            Found::Code(of, code) if of == turn => {
                let noted = self.trusts_name(self.nearby.name());
                self.nearby.step = Pick::Code { code, noted };
            }
            // The person picked a name. If that is not the name they trusted, they say so.
            Found::Known(of, device) if of == turn => {
                let picked = self.nearby.picked.clone();
                if let Some(why) = picked.and_then(|p| self.sending_to(&device.secret, &p)) {
                    return self.refuse(why);
                }
                self.nearby.pair = Some(device.secret.clone());
                if self.nearby.name() == device.name {
                    self.hand_over();
                } else {
                    self.nearby.step = Pick::Renamed(device);
                }
            }
            Found::Sent(of, secret) if of == turn && self.adding.is_some() => self.join(secret),
            Found::Sent(of, secret) if of == turn => {
                self.pair = secret.clone().or(self.pair.take());
                self.trust = secret.map(|s| Offer::to_receiver(s, self.nearby.name()));
            }
            // The ticket arrived, and only the answer was lost.
            Found::Ended(of) if of == turn && self.fresh_arrived() => self.join(None),
            Found::Ended(of) if of == turn => {
                self.drop_fresh();
                self.nearby.back();
                self.nearby.failed = true;
            }
            // About a request that was left.
            _ => {}
        }
    }

    pub(super) fn tell(&self, order: Say) {
        if let Some(orders) = &self.orders {
            let _ = orders.send(order);
        }
    }

    /// Asks the marked device.
    fn pick(&mut self) {
        let near = &mut self.nearby;
        let Some(device) = near.devices.get(near.row()).cloned() else {
            return;
        };
        near.failed = false;
        near.refused = None;
        if let Some(why) = self.refuses(&device) {
            self.nearby.refused = Some(why);
            return;
        }
        let near = &mut self.nearby;
        near.turn += 1;
        near.pair = None;
        near.step = Pick::Asking;
        near.marked = device.id.clone();
        let ask = Say::Ask(near.turn, device.id.clone());
        near.picked = Some(device);
        self.tell(ask);
    }

    fn hand_over(&mut self) {
        if self.adding.is_some() {
            self.nearby.step = Pick::Waiting;
            return self.start_fresh();
        }
        self.nearby.step = Pick::Waiting;
        self.handed = true;
        self.nearby_first = self.nearby.picked.clone();
        self.pair = self.nearby.pair.take();
        if self.given {
            self.renew();
        } else {
            self.give();
        }
    }

    fn give(&mut self) {
        if let Some(ticket) = self.ticket.clone() {
            self.given = true;
            self.tell(Say::Same(self.nearby.turn, ticket));
        }
    }

    /// A device may have the ticket already, so the next one gets another. The
    /// old transfer ends, and the new ticket goes over once it exists.
    fn renew(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(true);
        }
        self.leaving.extend(self.start.take().map(|r| r.task));
        self.given = false;
        self.ticket = None;
        self.trust = None;
        self.peer = None;
        self.connected = false;
        self.other_tried = 0;
        self.launch_send();
    }

    fn key_nearby(&mut self, key: KeyEvent) {
        let last = self.nearby.devices.len().saturating_sub(1);
        let row = self.nearby.row();
        match (&self.nearby.step, key.code) {
            (Pick::List, KeyCode::Esc) if self.adding.is_some() => {
                let under = self.adding.take();
                self.go(under.unwrap_or(Screen::Move));
            }
            (Pick::List, KeyCode::Esc) => {
                // From here on the link is for whoever gets it.
                self.handed = false;
                self.go(Screen::Link);
            }
            (Pick::List, KeyCode::Up | KeyCode::Down) => {
                let to = if key.code == KeyCode::Up {
                    row.saturating_sub(1)
                } else {
                    (row + 1).min(last)
                };
                if let Some(device) = self.nearby.devices.get(to) {
                    self.nearby.marked = device.id.clone();
                }
            }
            (Pick::List, KeyCode::Enter) => self.pick(),
            // Not Enter: it was just pressed to pick the device.
            (Pick::Code { .. }, KeyCode::Char('y' | 'Y')) => self.hand_over(),
            (Pick::Renamed(device), KeyCode::Char('y' | 'Y')) => {
                // It may have been removed while the question was open.
                let dir = self.config.as_deref();
                if let Some(dir) = dir
                    && trusted::again(Some(dir), device).is_some()
                {
                    let _ = trusted::rename(dir, device, self.nearby.name());
                    self.hand_over();
                } else {
                    self.nearby.back();
                    self.nearby.failed = true;
                    self.tell(Say::Drop);
                }
            }
            (Pick::Code { .. } | Pick::Renamed(_), KeyCode::Char('n' | 'N'))
            | (_, KeyCode::Esc) => {
                self.drop_fresh();
                self.nearby.back();
                self.tell(Say::Drop);
            }
            _ => {}
        }
    }

    // ---- trusted devices

    fn list(&self) -> Vec<Trusted> {
        self.config
            .as_deref()
            .map(trusted::load)
            .unwrap_or_default()
    }

    fn trusts_name(&self, name: &str) -> bool {
        trusted::named(&self.list(), name).is_some()
    }

    fn peer_name(&self) -> String {
        self.peer.clone().unwrap_or_default()
    }

    /// Whether this offer is accepted without a question: it came from a
    /// trusted device under Nearby, its switch is on, and the offer came soon
    /// after the ticket, so that a sender cannot hold it back for later. The
    /// list is read now, as the device may have been removed since. Gives the
    /// stored name of that device.
    fn accepts_alone(&self) -> Option<String> {
        let soon = self
            .from_at
            .is_some_and(|at| self.now.saturating_duration_since(at) <= AUTO_WITHIN);
        if self.ask_stop || !soon {
            return None;
        }
        self.from
            .as_ref()
            .and_then(|d| trusted::again(self.config.as_deref(), d))
            .filter(|d| d.auto_accept)
            .map(|d| d.shown().to_string())
    }

    /// The offer of trust, where it is shown.
    pub fn trust_shown(&self) -> Option<&Offer> {
        if self.ask_stop || self.ask_one {
            return None;
        }
        match self.screen {
            Screen::Move | Screen::Done | Screen::Text => self.trust.as_ref(),
            Screen::Many => self.rows.get(self.msel)?.trust.as_ref(),
            _ => None,
        }
    }

    /// The offer that is on the screen: with several receivers it is the one
    /// of the marked row.
    fn offer(&mut self) -> &mut Option<Offer> {
        match self.rows.get_mut(self.msel) {
            Some(row) if self.screen == Screen::Many => &mut row.trust,
            _ => &mut self.trust,
        }
    }

    /// The name of the device that is offered: what was picked, or what the
    /// sender of this transfer calls itself.
    pub fn trust_name(&self, offer: &Offer) -> String {
        offer.picked.clone().unwrap_or_else(|| self.peer_name())
    }

    /// A key for the offer of trust. False: it is not one of its keys.
    fn key_trust(&mut self, key: KeyEvent) -> bool {
        let KeyCode::Char(c) = key.code else {
            return false;
        };
        let Some(offer) = self.trust_shown() else {
            return false;
        };
        let c = c.to_ascii_lowercase();
        match (&offer.step, c) {
            (Step::Offer, 't') if offer.code.is_some() => self.trust_step(Step::Compare),
            (Step::Offer, 't') | (Step::Compare, 'y') => {
                let list = self.list();
                let full = list.len() >= trusted::LIMIT;
                match trusted::named(&list, &self.trust_name(offer)).cloned() {
                    Some(old) => self.trust_step(Step::SameName { old, full }),
                    None => self.store(None),
                }
            }
            // Not the same, or not sure: the secret goes.
            (Step::Compare, 'n') => self.trust_step(Step::Differed),
            (Step::SameName { old, .. }, 'r') => {
                let old = old.clone();
                self.store(Some(&old));
            }
            (Step::SameName { full: false, .. }, 'b') => self.store(None),
            (_, 'n') => *self.offer() = None,
            _ => return false,
        }
        true
    }

    fn trust_step(&mut self, step: Step) {
        if let Some(offer) = self.offer() {
            if matches!(step, Step::Differed) {
                offer.secret = None;
            }
            offer.step = step;
        }
    }

    fn store(&mut self, replace: Option<&Trusted>) {
        let peer = self.peer.clone();
        let Some(offer) = self.offer() else {
            return;
        };
        let secret = offer.secret.take();
        let name = offer.picked.clone().or(peer);
        let stored = match (&self.config, secret) {
            (Some(dir), Some(secret)) => {
                trusted::add(dir, &name.unwrap_or_default(), secret, replace)
            }
            _ => Err(trusted::No::Failed),
        };
        self.trust_step(match stored {
            Ok(()) => Step::Stored,
            Err(trusted::No::Full) => Step::Full,
            Err(trusted::No::Failed) => Step::NotStored,
        });
    }

    fn key_trusted(&mut self, key: KeyEvent) {
        let last = self.trusted.len().saturating_sub(1);
        self.tclick = None;
        if self.removing {
            match key.code {
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => {
                    self.removing = false;
                    self.change_trusted(trusted::remove);
                }
                KeyCode::Char('n' | 'N') | KeyCode::Esc => self.removing = false,
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Up => self.tsel = self.tsel.saturating_sub(1),
            KeyCode::Down => self.tsel = (self.tsel + 1).min(last),
            KeyCode::PageUp => self.tsel = self.tsel.saturating_sub(10),
            KeyCode::PageDown => self.tsel = (self.tsel + 10).min(last),
            KeyCode::Enter | KeyCode::Char(' ') => self.switch_auto_accept(),
            KeyCode::Char('r' | 'R') | KeyCode::Delete => {
                self.removing = !self.trusted.is_empty();
                self.tnote = None;
            }
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => self.go(Screen::Settings),
            _ => {}
        }
    }

    fn switch_auto_accept(&mut self) {
        self.change_trusted(|dir, d| trusted::auto_accept(dir, d, !d.auto_accept));
    }

    /// Changes the marked device in the file and reads the list again.
    fn change_trusted(
        &mut self,
        to: impl FnOnce(&std::path::Path, &Trusted) -> std::io::Result<()>,
    ) {
        let (Some(dir), Some(device)) = (&self.config, self.trusted.get(self.tsel)) else {
            return;
        };
        self.tnote = to(dir, device).err().map(|_| super::screens::NOT_STORED);
        self.trusted = self.list();
        self.tsel = self.tsel.min(self.trusted.len().saturating_sub(1));
    }

    fn key_settings(&mut self, key: KeyEvent) {
        if self.editing_dir {
            match key.code {
                KeyCode::Esc => {
                    self.editing_dir = false;
                    self.input.clear();
                    self.notice = None;
                }
                KeyCode::Enter => {
                    let path = paths::parse(self.input.trim(), |p| p.exists())
                        .into_iter()
                        .next()
                        .map(|p| paths::whole(p, super::settings::home()));
                    match path {
                        Some(p) if p.is_dir() || !p.exists() => {
                            self.settings.dir = p;
                            self.save_settings();
                            self.editing_dir = false;
                            self.input.clear();
                        }
                        Some(_) => self.notice = Some("That is a file, not a folder.".into()),
                        None => {}
                    }
                }
                KeyCode::Backspace => {
                    self.input.pop();
                }
                KeyCode::Char(c) if !c.is_control() => self.input.push(c),
                _ => {}
            }
            return;
        }
        if self.editing_name {
            match key.code {
                KeyCode::Esc => {
                    self.editing_name = false;
                    self.input.clear();
                }
                // An empty name is the kind of computer again.
                KeyCode::Enter => {
                    self.settings.name = srsendd_proto::name::device(&self.input);
                    self.save_settings();
                    self.editing_name = false;
                    self.input.clear();
                }
                KeyCode::Backspace => {
                    self.input.pop();
                }
                KeyCode::Char(c)
                    if !c.is_control()
                        && self.input.chars().count() < srsendd_proto::limits::MAX_DEVICE_NAME =>
                {
                    self.input.push(c);
                }
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Up => self.ssel = (self.ssel + SETTINGS - 1) % SETTINGS,
            KeyCode::Down | KeyCode::Tab => self.ssel = (self.ssel + 1) % SETTINGS,
            KeyCode::Esc | KeyCode::Char('q' | 'Q') => self.go(Screen::Home),
            KeyCode::Enter | KeyCode::Char(' ') => self.change_setting(),
            _ => {}
        }
    }

    fn save_settings(&self) {
        if let Some(dir) = &self.config {
            self.settings.save_in(dir);
        }
    }

    pub fn change_setting(&mut self) {
        match self.ssel {
            0 => {
                self.editing_dir = true;
                self.input = self.settings.dir.display().to_string();
            }
            1 => {
                self.editing_name = true;
                self.input = self.settings.name.clone().unwrap_or_default();
            }
            2 => {
                self.settings.same_network = !self.settings.same_network;
                self.save_settings();
            }
            3 => {
                self.settings.color = !self.settings.color;
                self.save_settings();
            }
            4 => {
                self.settings.mouse = !self.settings.mouse;
                self.save_settings();
            }
            5 => self.update = Update::Checking,
            6 => {
                self.settings.history = !self.settings.history;
                self.save_settings();
            }
            7 => {
                if let Some(dir) = &self.config {
                    history::clear(dir);
                }
                self.cleared = true;
            }
            _ => {
                self.trusted = self.list();
                self.tsel = 0;
                self.tclick = None;
                self.removing = false;
                self.tnote = None;
                self.go(Screen::Trusted);
            }
        }
    }

    /// On the way out: stops what runs.
    pub fn shutdown(&mut self) {
        self.stop_transfer();
    }
}

/// Writes a received text into `dir` as a new .txt file. A file that is
/// there is never written over: the name gets a number.
fn save_text(dir: &std::path::Path, text: &str) -> std::io::Result<PathBuf> {
    use std::io::Write;
    std::fs::create_dir_all(dir)?;
    for n in 0..1000 {
        let name = if n == 0 {
            "srsendd-text.txt".to_string()
        } else {
            format!("srsendd-text ({n}).txt")
        };
        let path = dir.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                file.write_all(text.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("too many saved texts"))
}
