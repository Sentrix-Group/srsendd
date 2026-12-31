//! The full screen shown when `srsendd` starts with no command in a terminal.
//!
//! It follows the approved design (desain-tui-srsendd): a home screen with
//! send, receive and settings, a screen for each step of a transfer, and the
//! same engine and events that `send` and `recv` use. The commands themselves,
//! pipes and `--json` never come here.
//!
//! The terminal is always put back: on quit, on Ctrl+C, on an error and on a
//! panic.

mod browse;
mod clip;
mod history;
mod look;
mod near;
mod paths;
mod pixels;
mod screens;
mod settings;
mod sprites;
mod state;
#[cfg(test)]
mod tests;
mod trusted;

use std::io::{self, Write};
use std::time::{Duration, Instant};

use ratatui::Terminal;
use ratatui::backend::{Backend, CrosstermBackend};
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event as Input,
};
use ratatui::crossterm::terminal::{
    Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::crossterm::{cursor, execute};
use ratatui::layout::Rect;
use tokio::sync::mpsc;

use pixels::{Depth, Surface};
use screens::Canvas;
use state::{App, Outcome};

pub use settings::Settings;

/// Whether this terminal can show the screen: a real terminal on both sides.
pub fn available() -> bool {
    use std::io::IsTerminal;
    io::stdin().is_terminal()
        && io::stdout().is_terminal()
        && std::env::var("TERM").map_or(true, |t| t != "dumb")
}

/// Puts the terminal back as it was. Safe to call twice.
fn restore() {
    let mut out = io::stdout();
    let _ = execute!(
        out,
        DisableBracketedPaste,
        DisableMouseCapture,
        cursor::Show,
        LeaveAlternateScreen
    );
    let _ = disable_raw_mode();
    let _ = out.flush();
}

fn depth() -> Depth {
    let truecolor = std::env::var("COLORTERM").is_ok_and(|v| v == "truecolor" || v == "24bit");
    // Windows Terminal and recent consoles do truecolor without saying so.
    if truecolor || cfg!(windows) || std::env::var_os("WT_SESSION").is_some() {
        Depth::True
    } else {
        Depth::Indexed
    }
}

/// Where in a terminal of this size the screen is drawn, and how large. None
/// when the terminal is too small for it.
fn place(app: &App, area: Rect) -> Option<(Rect, Canvas)> {
    let canvas = Canvas::pick(area.width, area.height)?;
    // The link screen gets all of the terminal, for the QR code.
    let (w, h, narrow) = if app.screen == state::Screen::Link {
        (i32::from(area.width), i32::from(area.height), canvas.narrow)
    } else {
        (canvas.w, canvas.h, canvas.narrow)
    };
    let place = Rect {
        x: area.x + (area.width.saturating_sub(w as u16)) / 2,
        y: area.y + (area.height.saturating_sub(h as u16)) / 2,
        width: (w as u16).min(area.width),
        height: (h as u16).min(area.height),
    };
    Some((place, Canvas { w, h, narrow }))
}

/// The drawn frame for the current state, in a terminal of this size.
pub fn render(app: &App, area: Rect, buf: &mut ratatui::buffer::Buffer, depth: Depth) {
    let Some((place, Canvas { w, h, narrow })) = place(app, area) else {
        let msg = "Enlarge the window (at least 40 x 20).";
        if area.height > 0 {
            for (i, ch) in msg.chars().take(area.width as usize).enumerate() {
                buf[(area.x + i as u16, area.y)].set_char(ch);
            }
        }
        return;
    };
    let mut surface = Surface::new(w, h, app.settings.color && !app.no_color, depth);
    screens::draw(app, &mut surface, Canvas { w, h, narrow });
    surface.ground(buf, area);
    surface.flush(buf, place);
}

fn spawn_input() -> mpsc::UnboundedReceiver<Input> {
    let (tx, rx) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        while let Ok(ev) = event::read() {
            if tx.send(ev).is_err() {
                break;
            }
        }
    });
    rx
}

/// What a running transfer did next: reported something, or ended.
enum Act {
    Event(srsendd_core::Event),
    End(Result<srsendd_core::Done, srsendd_core::Error>),
}

async fn activity(run: &mut Option<state::Running>) -> Act {
    match run {
        Some(r) => tokio::select! {
            Some(ev) = r.events.recv() => Act::Event(ev),
            res = &mut r.task => Act::End(match res {
                Ok(result) => result,
                Err(e) => Err(srsendd_core::Error::Failed(format!("the transfer stopped unexpectedly: {e}"))),
            }),
        },
        None => std::future::pending().await,
    }
}

async fn run_loop<B: Backend>(
    terminal: &mut Terminal<B>,
    app: &mut App,
    depth: Depth,
) -> io::Result<()>
where
    B::Error: Into<io::Error>,
{
    let mut input = spawn_input();
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut interrupt = std::pin::pin!(tokio::signal::ctrl_c());
    let mut interrupted = false;
    // The update check, only after the person asked for it in Settings.
    let mut check = None;
    // Whether the terminal sends clicks here. It follows the setting, also when that changes.
    let mut mouse = false;
    // This computer is shown to senders nearby only while the Receive screen is open.
    let mut near = None;
    // Receivers nearby are looked for only while the Nearby screen is open.
    let mut finding: Option<mpsc::UnboundedReceiver<near::Found>> = None;
    while !app.quit {
        if (app.screen == state::Screen::Recv) != near.is_some() {
            if let Some((_, task)) = near.take() {
                let task: tokio::task::JoinHandle<()> = task;
                task.abort();
                app.visible = false;
                app.near_code = None;
            } else {
                near = Some(near::show(app.settings.device_name(), app.config.clone()));
            }
        }
        if (app.screen == state::Screen::Nearby) != finding.is_some() {
            // Without its orders the search ends.
            app.orders = None;
            finding = if finding.is_some() {
                None
            } else {
                let (found, orders) = near::find(app.config.clone());
                app.orders = Some(orders);
                Some(found)
            };
        }
        if mouse != app.settings.mouse {
            mouse = app.settings.mouse;
            let mut out = io::stdout();
            let _ = if mouse {
                execute!(out, EnableMouseCapture)
            } else {
                execute!(out, DisableMouseCapture)
            };
        }
        if app.update == state::Update::Checking && check.is_none() {
            check = Some(tokio::spawn(crate::update::check()));
        }
        app.look();
        let size = terminal.size().map_err(Into::into)?;
        app.narrow = Canvas::pick(size.width, size.height).is_some_and(|c| c.narrow);
        if let Some((_, canvas)) = place(app, Rect::new(0, 0, size.width, size.height)) {
            app.size = (canvas.w, canvas.h);
        }
        terminal
            .draw(|f| render(app, f.area(), f.buffer_mut(), depth))
            .map_err(Into::into)?;
        tokio::select! {
            Some(ev) = input.recv() => match ev {
                Input::Key(k) => app.on_key(k),
                Input::Paste(text) => app.on_paste(&text),
                Input::Mouse(m) => {
                    let size = terminal.size().map_err(Into::into)?;
                    if let Some((at, canvas)) = place(app, Rect::new(0, 0, size.width, size.height)) {
                        let (x, y) = (i32::from(m.column) - i32::from(at.x), i32::from(m.row) - i32::from(at.y));
                        app.on_mouse(m.kind, x, y, canvas.narrow);
                    }
                }
                Input::Resize(..) => {}
                _ => {}
            },
            act = activity(&mut app.start) => match act {
                Act::Event(ev) => app.on_event(ev),
                Act::End(result) => {
                    // What the transfer said last comes before how it ended.
                    if let Some(mut r) = app.start.take() {
                        while let Ok(ev) = r.events.try_recv() {
                            app.on_event(ev);
                        }
                    }
                    app.finished(result);
                }
            },
            said = async { check.as_mut().expect("checked").await }, if check.is_some() => {
                check = None;
                app.update = state::Update::Said(said.unwrap_or_else(|_| Err("the check stopped.".into())));
            }
            Some(said) = async { near.as_mut().expect("shown").0.recv().await }, if near.is_some() => {
                app.on_near(said);
            }
            Some(said) = async { finding.as_mut().expect("finding").recv().await }, if finding.is_some() => {
                app.on_found(said);
            }
            _ = tick.tick() => app.now = Instant::now(),
            res = &mut interrupt, if !interrupted => {
                interrupted = res.is_ok();
                app.on_key(ratatui::crossterm::event::KeyEvent::new(
                    ratatui::crossterm::event::KeyCode::Char('c'),
                    ratatui::crossterm::event::KeyModifiers::CONTROL,
                ));
            }
        }
        app.now = Instant::now();
    }
    Ok(())
}

/// Opens the screen and runs it. Returns what to print after it has closed, or
/// an error if the terminal could not be set up (the caller then falls back to
/// the plain menu).
pub async fn run() -> io::Result<Outcome> {
    let mut settings = Settings::load();
    let no_color = std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty());
    if no_color {
        settings.color = false;
    }
    enable_raw_mode()?;
    let mut out = io::stdout();
    // No cursor query (Terminal::clear asks the terminal where the cursor is, which some do not answer).
    if let Err(e) = execute!(
        out,
        EnterAlternateScreen,
        EnableBracketedPaste,
        cursor::Hide,
        Clear(ClearType::All)
    ) {
        restore();
        return Err(e);
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        previous(info);
    }));
    let depth = depth();
    let result = async {
        let mut terminal = Terminal::new(CrosstermBackend::new(io::stdout()))?;
        let mut app = App::new(settings, no_color);
        let ran = run_loop(&mut terminal, &mut app, depth).await;
        app.shutdown();
        // Give a stopped transfer a moment to save what it has before the process ends.
        if let Some(r) = app.start.take() {
            let _ = tokio::time::timeout(Duration::from_secs(3), r.task).await;
        }
        ran.map(|()| app.outcome)
    }
    .await;
    restore();
    let _ = std::panic::take_hook();
    result
}
