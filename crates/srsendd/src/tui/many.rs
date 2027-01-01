//! Sending to several devices nearby. Each one gets a transfer of its own with
//! a ticket of its own. With one receiver none of this is used: the first
//! transfer moves into the list when a second device has its ticket.

use std::task::{Context, Poll};

use ratatui::crossterm::event::{KeyCode, KeyEvent};
use srsendd_core::nearby::{Device, PairSecret};
use srsendd_core::{Done, Error, Event};
use tokio::sync::watch;
use tokio::task::JoinHandle;

use super::near::Say;
use super::state::{App, Pick, Role, Running, Screen, Trouble};
use super::trusted::Offer;
use crate::format::{Meter, count, size};

/// Receivers of one content, the ones that have it already too.
pub const MOST: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// It has the ticket and did not accept yet.
    Waiting,
    Sending,
    Lost,
    Done,
    Declined,
    Stopped,
    Failed(String),
}

impl State {
    pub fn ended(&self) -> bool {
        !matches!(self, Self::Waiting | Self::Sending | Self::Lost)
    }
}

/// A receiver, as the list shows it.
#[derive(Debug, Clone)]
pub struct Line {
    pub device: Device,
    /// What two trusted devices share: it tells for certain which device it is.
    pub pair: Option<PairSecret>,
    pub state: State,
    pub done: u64,
    pub total: u64,
}

impl Line {
    pub fn percent(&self) -> u64 {
        match self.total {
            0 if self.state == State::Done => 100,
            0 => 0,
            total => (u128::from(self.done) * 100 / u128::from(total)).min(100) as u64,
        }
    }

    fn is(&self, pair: &PairSecret) -> bool {
        self.pair
            .as_ref()
            .is_some_and(|p| p.to_bytes() == pair.to_bytes())
    }
}

/// A receiver and its transfer.
pub struct Row {
    pub line: Line,
    pub speed: f64,
    meter: Meter,
    accepted: bool,
    /// It was here: the ticket arrived, whatever Nearby says.
    connected: bool,
    pub trust: Option<Offer>,
    pub(super) stop: Option<watch::Sender<bool>>,
    pub(super) start: Option<Running>,
}

impl Row {
    fn new(line: Line) -> Self {
        Self {
            line,
            speed: 0.0,
            meter: Meter::default(),
            accepted: false,
            connected: false,
            trust: None,
            stop: None,
            start: None,
        }
    }

    fn halt(&self) {
        if let Some(stop) = &self.stop {
            let _ = stop.send(true);
        }
    }
}

/// Which transfer something is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// The only one, or the first while a second is picked.
    One,
    /// The one that is made for the picked device.
    Fresh,
    Row(usize),
}

/// What a running transfer did next: reported something, or ended.
pub enum Act {
    Event(Event),
    End(Result<Done, Error>),
}

/// Events taken from one transfer before the screen is drawn again.
const BATCH: usize = 500;

fn result(res: Result<Result<Done, Error>, tokio::task::JoinError>) -> Result<Done, Error> {
    res.unwrap_or_else(|e| {
        Err(Error::Failed(format!(
            "the transfer stopped unexpectedly: {e}"
        )))
    })
}

impl App {
    fn run_of(&mut self, which: Which) -> Option<&mut Option<Running>> {
        match which {
            Which::One => Some(&mut self.start),
            Which::Fresh => self.fresh.as_mut().map(|r| &mut r.start),
            Which::Row(i) => self.rows.get_mut(i).map(|r| &mut r.start),
        }
    }

    fn all(&self) -> Vec<Which> {
        let mut all = vec![Which::One];
        all.extend(self.fresh.as_ref().map(|_| Which::Fresh));
        all.extend((0..self.rows.len()).map(Which::Row));
        all
    }

    /// The next thing any of the transfers did. The one that was served last
    /// comes last, so that a busy one does not keep the others waiting.
    pub fn poll_act(&mut self, cx: &mut Context<'_>) -> Poll<(Which, Act)> {
        let mut all = self.all();
        let after = all.iter().position(|w| *w == self.served);
        all.rotate_left(after.map_or(0, |i| i + 1));
        for which in all {
            let Some(run) = self.run_of(which).and_then(Option::as_mut) else {
                continue;
            };
            let act = if let Poll::Ready(Some(ev)) = run.events.poll_recv(cx) {
                Act::Event(ev)
            } else if let Poll::Ready(res) = std::pin::Pin::new(&mut run.task).poll(cx) {
                Act::End(result(res))
            } else {
                continue;
            };
            self.served = which;
            return Poll::Ready((which, act));
        }
        Poll::Pending
    }

    pub fn on_act(&mut self, which: Which, act: Act) {
        match act {
            Act::Event(ev) => {
                self.event_of(which, ev);
                for _ in 1..BATCH {
                    let run = self.run_of(which).and_then(Option::as_mut);
                    let Some(Ok(ev)) = run.map(|r| r.events.try_recv()) else {
                        break;
                    };
                    self.event_of(which, ev);
                }
            }
            Act::End(result) => {
                // What the transfer said last comes before how it ended.
                if let Some(mut run) = self.run_of(which).and_then(Option::take) {
                    while let Ok(ev) = run.events.try_recv() {
                        self.event_of(which, ev);
                    }
                }
                self.end_of(which, result);
            }
        }
    }

    pub fn event_of(&mut self, which: Which, ev: Event) {
        let now = self.now;
        let row = match which {
            Which::One => return self.on_event(ev),
            Which::Fresh => self.fresh.as_mut(),
            Which::Row(i) => self.rows.get_mut(i),
        };
        let Some(row) = row else { return };
        match ev {
            Event::Ticket { ticket, summary } => {
                row.line.total = summary.bytes;
                if which == Which::Fresh {
                    self.tell(Say::Same(self.nearby.turn, ticket));
                }
            }
            Event::Connected => {
                row.connected = true;
                if row.line.state == State::Lost && !row.accepted {
                    row.line.state = State::Waiting;
                }
            }
            Event::Accepted { resumed } => {
                row.accepted = true;
                row.line.state = State::Sending;
                row.line.done = resumed;
                row.meter = Meter::default();
            }
            Event::Progress { done, total } => {
                row.line.state = State::Sending;
                row.line.done = done;
                row.line.total = total;
                row.speed = row.meter.update(now, done).0;
            }
            Event::Left => {
                row.line.state = State::Lost;
                row.speed = 0.0;
            }
            _ => {}
        }
    }

    pub fn end_of(&mut self, which: Which, result: Result<Done, Error>) {
        let row = match which {
            Which::One => return self.finished(result),
            Which::Fresh => self.fresh.as_mut(),
            Which::Row(i) => self.rows.get_mut(i),
        };
        let Some(row) = row else { return };
        if which == Which::Fresh && !row.connected {
            // It ended before the device had it: there is nothing to list.
            self.drop_fresh();
            self.nearby.back();
            self.nearby.failed = true;
            self.tell(Say::Drop);
            return;
        }
        let stopping = row.stop.as_ref().is_some_and(|s| *s.borrow());
        row.start = None;
        row.stop = None;
        row.speed = 0.0;
        row.line.state = match result {
            Ok(_) => State::Done,
            Err(_) if stopping => State::Stopped,
            Err(Error::Declined) => State::Declined,
            Err(Error::Cancelled) => State::Failed("The other device stopped the transfer.".into()),
            Err(e) => State::Failed(srsendd_proto::name::escape(&e.to_string(), false)),
        };
        if row.line.state == State::Done {
            row.line.done = row.line.total;
        }
        let how = match row.line.state {
            State::Done => "done",
            State::Declined => "declined",
            State::Stopped => "stopped",
            _ => "failed",
        };
        self.remember(how, super::history::now());
        self.sum_up();
    }

    /// Once all have ended: what is printed after the screen closes.
    fn sum_up(&mut self) {
        if self.rows.is_empty() || self.busy() {
            return;
        }
        let missing = self.without();
        self.outcome.lines = vec![format!(
            "Sent to {} of {}: {}, {}",
            self.rows.len() - missing.len(),
            count(self.rows.len() as u64, "device"),
            self.what_sent(&self.names.first().cloned().unwrap_or_default()),
            size(self.summary.bytes)
        )];
        if missing.is_empty() {
            if let Some(b) = self.browse.as_mut() {
                b.chosen.clear();
            }
        } else {
            let line = format!("Not sent to: {}", missing.join(", "));
            self.outcome.lines.push(line);
        }
        self.outcome.code = u8::from(!missing.is_empty());
    }

    /// The names of the receivers that do not have it.
    pub fn without(&self) -> Vec<String> {
        let rows = self.rows.iter().map(|r| &r.line);
        rows.filter(|l| l.state != State::Done)
            .map(|l| srsendd_proto::name::escape(&l.device.name, false))
            .collect()
    }

    /// The first transfer as a row of the list.
    fn first(&self) -> Option<Line> {
        let device = self.nearby_first.clone().filter(|_| self.handed)?;
        let state = if self.finished.is_some() {
            State::Done
        } else if let Some(trouble) = &self.trouble {
            match trouble {
                Trouble::Declined => State::Declined,
                Trouble::Failed(why) => State::Failed(why.clone()),
                _ => State::Failed(String::new()),
            }
        } else if !self.connected && (self.accepted || self.peer.is_some()) {
            State::Lost
        } else if self.accepted {
            State::Sending
        } else {
            State::Waiting
        };
        Some(Line {
            device,
            pair: self.pair.clone(),
            state,
            done: self.done,
            total: self.total,
        })
    }

    /// Every receiver so far, also when there is only one.
    pub fn lines(&self) -> Vec<Line> {
        if self.rows.is_empty() {
            self.first().into_iter().collect()
        } else {
            self.rows.iter().map(|r| r.line.clone()).collect()
        }
    }

    /// Whether another receiver can be added to this transfer.
    pub fn can_add(&self) -> bool {
        self.role == Role::Send && (self.handed || !self.rows.is_empty())
    }

    /// Whether all places are taken by receivers that have it or are getting it.
    pub fn full(&self) -> bool {
        let lines = self.lines();
        lines.len() >= MOST && lines.iter().all(|l| !again(l))
    }

    pub(super) fn add_receiver(&mut self) {
        if !self.can_add() || self.full() {
            return;
        }
        let under = self.screen;
        self.nearby = Default::default();
        self.go(Screen::Nearby);
        self.adding = Some(under);
    }

    /// Why the marked device cannot be picked now, if it cannot.
    pub(super) fn refuses(&self, device: &Device) -> Option<String> {
        self.adding?;
        let lines = self.lines();
        if lines
            .iter()
            .any(|l| l.device.id == device.id && !l.state.ended())
        {
            return Some(already(device));
        }
        let place = lines.iter().any(|l| again(l) && same(l, device, None));
        (lines.len() >= MOST && !place)
            .then(|| format!("{MOST} receivers is the most. Only one that failed can be picked."))
    }

    /// As [`Self::refuses`], once the device proved who it is.
    pub(super) fn sending_to(&self, pair: &PairSecret, device: &Device) -> Option<String> {
        let runs = |l: &Line| l.is(pair) && !l.state.ended();
        (self.adding.is_some() && self.lines().iter().any(runs)).then(|| already(device))
    }

    /// Whether a transfer to a device with this name runs. It may be another one.
    pub fn name_runs(&self, name: &str) -> bool {
        let runs = |l: &Line| l.device.name == name && !l.state.ended();
        self.adding.is_some() && self.lines().iter().any(runs)
    }

    /// A transfer for the picked device. Its ticket goes over once it exists.
    pub(super) fn start_fresh(&mut self) {
        let (Some(config), Some(device)) = (self.send_config(), self.nearby.picked.clone()) else {
            return;
        };
        self.drop_fresh();
        let mut row = Row::new(Line {
            device,
            pair: self.nearby.pair.take(),
            state: State::Waiting,
            done: 0,
            total: 0,
        });
        let (run, stop) = super::state::launch(|events, stopped| {
            tokio::spawn(srsendd_core::send(config, events, stopped))
        });
        row.start = Some(run);
        row.stop = Some(stop);
        self.fresh = Some(row);
    }

    /// Ends the transfer that was made for a device that did not get it. Its
    /// ticket is never used again.
    pub(super) fn drop_fresh(&mut self) {
        if let Some(row) = self.fresh.take() {
            row.halt();
            self.leaving.extend(row.start.map(|r| r.task));
        }
    }

    /// The device has its ticket: it joins the list.
    pub(super) fn join(&mut self, secret: Option<PairSecret>) {
        let Some(mut row) = self.fresh.take() else {
            return;
        };
        if let Some(secret) = secret {
            row.line.pair = Some(secret.clone());
            row.trust = Some(Offer::to_receiver(secret, &row.line.device.name));
        }
        if self.rows.is_empty()
            && let Some(line) = self.first()
        {
            let mut first = Row::new(line);
            first.accepted = self.accepted;
            first.connected = self.connected;
            first.trust = self.trust.take();
            first.stop = self.stop.take();
            first.start = self.start.take();
            self.rows.push(first);
            self.outcome = Default::default();
        }
        // One that did not get it and is tried again keeps its row.
        let place = self.rows.iter().position(|r| {
            again(&r.line) && same(&r.line, &row.line.device, row.line.pair.as_ref())
        });
        self.msel = match place {
            Some(i) => {
                self.rows[i] = row;
                i
            }
            None => {
                self.rows.push(row);
                self.rows.len() - 1
            }
        };
        self.adding = None;
        self.follow(Screen::Many);
        self.sum_up();
    }

    /// Stops all of them. Their ends arrive as results.
    pub(super) fn stop_rows(&mut self) {
        self.drop_fresh();
        for row in &self.rows {
            row.halt();
        }
    }

    /// Stops all, and goes back to the transfers when a receiver was being added.
    pub(super) fn stop_many(&mut self) {
        self.stop_transfer();
        if let Some(under) = self.adding.take() {
            self.go(if self.rows.is_empty() {
                under
            } else {
                Screen::Many
            });
        }
    }

    pub(super) fn key_many(&mut self, key: KeyEvent) {
        if self.ask_one {
            match key.code {
                KeyCode::Char('y' | 'Y') | KeyCode::Enter => {
                    self.ask_one = false;
                    if let Some(row) = self.rows.get(self.msel) {
                        row.halt();
                    }
                }
                KeyCode::Char('n' | 'N') | KeyCode::Esc => self.ask_one = false,
                _ => {}
            }
            return;
        }
        let ended = !self.busy();
        match key.code {
            KeyCode::Up => self.msel = self.msel.saturating_sub(1),
            KeyCode::Down => self.msel = (self.msel + 1).min(self.rows.len().saturating_sub(1)),
            KeyCode::Char('a' | 'A') => self.add_receiver(),
            KeyCode::Char('s' | 'S') => {
                let row = self.rows.get(self.msel);
                self.ask_one = row.is_some_and(|r| !r.line.state.ended());
            }
            KeyCode::Esc if !ended => self.ask_stop = true,
            KeyCode::Esc => self.leave_many(Screen::Home),
            KeyCode::Enter if ended => {
                self.input.clear();
                self.leave_many(Screen::Send);
            }
            KeyCode::Char('q' | 'Q') if ended => self.quit = true,
            _ => {}
        }
    }

    fn leave_many(&mut self, to: Screen) {
        self.rows.clear();
        self.handed = false;
        self.go(to);
    }

    /// On the way out: stops what runs and gives it a moment to save what it
    /// has before the process ends.
    pub async fn close(&mut self) {
        self.shutdown();
        let leaving = std::mem::take(&mut self.leaving);
        let _ = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            self.close_rows().await;
            for task in leaving {
                let _ = task.await;
            }
        })
        .await;
    }

    /// Waits until the stopped transfers have ended, and writes that down.
    async fn close_rows(&mut self) {
        if let Some(run) = self.start.take() {
            let result = result(run.task.await);
            // Stopped to leave: how it ended is no failure to print.
            let printed = result.is_err().then(|| std::mem::take(&mut self.outcome));
            self.end_of(Which::One, result);
            if let Some(printed) = printed {
                self.outcome = printed;
            }
        }
        for i in 0..self.rows.len() {
            if let Some(run) = self.rows[i].start.take() {
                let result = result(run.task.await);
                self.end_of(Which::Row(i), result);
            }
        }
    }

    /// Answers the picking of a device that cannot be sent to now.
    pub(super) fn refuse(&mut self, why: String) {
        self.nearby.back();
        self.nearby.refused = Some(why);
        self.tell(Say::Drop);
    }

    /// Whether the ticket is being made or handed over.
    pub(super) fn handing(&self) -> bool {
        self.screen == Screen::Nearby && matches!(self.nearby.step, Pick::Waiting)
    }

    /// Whether the new device was there already when Nearby said it did not work.
    pub(super) fn fresh_arrived(&self) -> bool {
        self.fresh.as_ref().is_some_and(|r| r.connected)
    }
}

fn already(device: &Device) -> String {
    let name = srsendd_proto::name::escape(&device.name, false);
    format!("You are already sending to {name}.")
}

/// Whether this one can be tried again in its own row.
fn again(line: &Line) -> bool {
    line.state.ended() && line.state != State::Done
}

/// Whether this is most likely the device of that row. A device has a new id
/// each time it opens its Receive screen, so the name has to do.
fn same(line: &Line, device: &Device, pair: Option<&PairSecret>) -> bool {
    line.device.id == device.id
        || line.device.name == device.name
        || pair.is_some_and(|p| line.is(p))
}
