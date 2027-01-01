//! Every screen of the approved design, drawn onto a [`Surface`].
//!
//! Positions, words and colours follow the design file. Its sample files and
//! numbers are replaced by the real ones, and the real link is shown whole.

use std::path::Path;

use super::look::Look;
use super::many::{self, State};
use super::pixels::*;
use super::sprites;
use super::state::{App, Pick, Role, Screen, Trouble, Update};
use super::trusted::{self, Step};
use crate::format::{clock, count, shorten, size};
use crate::update::Found;

/// The window the design is drawn in, and whether the narrow layout is used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub narrow: bool,
}

impl Canvas {
    /// 80x24 when the terminal has room for it, 40x20 when not, nothing when
    /// even that does not fit.
    pub fn pick(cols: u16, rows: u16) -> Option<Self> {
        if cols >= 80 && rows >= 24 {
            Some(Self {
                w: 80,
                h: 24,
                narrow: false,
            })
        } else if cols >= 40 && rows >= 20 {
            Some(Self {
                w: 40,
                h: 20,
                narrow: true,
            })
        } else {
            None
        }
    }
}

/// The rows of the Settings screen that can be changed.
pub const SETTINGS: usize = 9;

/// The first row of the Settings list.
fn settings_top(n: bool) -> i32 {
    if n { 4 } else { 5 }
}

/// The setting drawn at row `y`.
pub fn settings_row(y: i32, n: bool) -> Option<usize> {
    let i = y - settings_top(n);
    (0..SETTINGS as i32).contains(&i).then_some(i as usize)
}

/// The first row of the three choices of the Home screen, and the rows from one to the next.
fn home_rows(n: bool, color: bool) -> (i32, i32) {
    if n {
        (4, 1)
    } else {
        (if color { 7 } else { 5 }, 2)
    }
}

/// The choice of the Home screen drawn at row `y`.
pub fn home_row(y: i32, n: bool, color: bool) -> Option<usize> {
    let (first, step) = home_rows(n, color);
    let i = y - first;
    (i >= 0 && i % step == 0 && i / step < 4).then_some((i / step) as usize)
}

/// The first row of the folder list of the Send screen, and how many rows it has.
pub fn list_rows(n: bool) -> (i32, usize) {
    (11, if n { 5 } else { 9 })
}

const KEEP: &str = "What arrived is kept for next time.";

fn dots(app: &App) -> String {
    ".".repeat(if app.calm {
        3
    } else {
        1 + (app.age_ms() / 400 % 3) as usize
    })
}

/// A string cut into rows of `width` characters.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    chars
        .chunks(width.max(1))
        .map(|c| c.iter().collect())
        .collect()
}

/// The rows of a received text, see [`words`].
pub fn text_lines(text: &str, narrow: bool) -> Vec<String> {
    words(text, if narrow { 34 } else { 74 })
}

/// The rows of a text: its own line breaks, long lines broken at a space where
/// there is one. Nothing in them can act on the terminal.
fn words(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.replace("\r\n", "\n").split('\n') {
        let safe = srsendd_proto::name::escape(&line.replace('\t', "    "), false);
        let mut row = String::new();
        let mut used = 0;
        for word in safe.split_inclusive(' ') {
            let wide = |c: char| unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
            if used > 0 && used + word.trim_end().chars().map(wide).sum::<usize>() > width {
                out.push(std::mem::take(&mut row));
                used = 0;
            }
            for c in word.chars() {
                // A word longer than a row is cut where the row ends.
                if used + wide(c) > width {
                    out.push(std::mem::take(&mut row));
                    used = 0;
                    // The space the row was broken at is not shown.
                    if c == ' ' {
                        continue;
                    }
                }
                row.push(c);
                used += wide(c);
            }
        }
        out.push(row);
    }
    out
}

/// How many rows of a text its screen shows, less with the offer of trust under it.
pub fn text_rows(narrow: bool, trust: bool) -> usize {
    match (narrow, trust) {
        (true, false) => 11,
        (false, false) => 15,
        (true, true) => 2,
        (false, true) => 8,
    }
}

/// A received text with nothing around it: read, scroll, copy, save.
fn reading(app: &App, s: &mut Surface, n: bool) {
    frame(
        s,
        "Receive",
        &[
            ("↑↓", "scroll"),
            ("c", "copy"),
            ("s", "save"),
            ("Esc", "back"),
            ("q", "quit"),
        ],
        false,
        false,
    );
    let lines = text_lines(&app.reading, n);
    let rows = text_rows(n, app.trust.is_some());
    let top = app.rtop.min(lines.len().saturating_sub(rows));
    s.put(3, 4, "✓ Received a text", GR, true, None);
    if lines.len() > rows {
        let part = format!("{}-{} of {}", top + 1, top + rows, lines.len());
        s.right(s.w - 3, 4, &part, MU, false);
    }
    for (i, line) in lines.iter().skip(top).take(rows).enumerate() {
        s.put(3, 6 + i as i32, line, TX, false, None);
    }
    asked(app, s, n);
    if let Some(note) = &app.rnote {
        let note = srsendd_proto::name::escape(note, false);
        s.put(
            3,
            s.h - 3,
            &shorten(&note, (s.w - 6) as usize),
            GR,
            false,
            None,
        );
    }
}

/// Four digits as large as the screen allows, three by five blocks each.
fn big_code(s: &mut Surface, x: i32, y: i32, code: &str) {
    const FONT: [[u8; 5]; 10] = [
        [0b111, 0b101, 0b101, 0b101, 0b111],
        [0b010, 0b110, 0b010, 0b010, 0b111],
        [0b111, 0b001, 0b111, 0b100, 0b111],
        [0b111, 0b001, 0b111, 0b001, 0b111],
        [0b101, 0b101, 0b111, 0b001, 0b001],
        [0b111, 0b100, 0b111, 0b001, 0b111],
        [0b111, 0b100, 0b111, 0b101, 0b111],
        [0b111, 0b001, 0b001, 0b001, 0b001],
        [0b111, 0b101, 0b111, 0b101, 0b111],
        [0b111, 0b101, 0b111, 0b001, 0b111],
    ];
    let digits = code.chars().filter_map(|c| c.to_digit(10));
    for (i, d) in digits.enumerate() {
        for (row, bits) in FONT[d as usize].iter().enumerate() {
            for col in 0..3 {
                if bits & (0b100 >> col) != 0 {
                    let at = x + i as i32 * 8 + col * 2;
                    s.put(at, y + row as i32, "██", GO, false, None);
                }
            }
        }
    }
}

/// The start of a name that fits in so many cells.
fn fit(name: &str, cells: usize) -> String {
    let mut used = 0;
    name.chars()
        .take_while(|c| {
            used += unicode_width::UnicodeWidthChar::width(*c).unwrap_or(0);
            used <= cells
        })
        .collect()
}

// ---- questions with keys that can be clicked too

struct Button {
    x: i32,
    y: i32,
    key: char,
    label: String,
}

/// Rows of words, a code perhaps, and the keys that answer.
struct Ask {
    x: i32,
    y: i32,
    width: usize,
    lines: Vec<(i32, String, u32, bool)>,
    code: Option<(i32, String)>,
    buttons: Vec<Button>,
}

impl Ask {
    fn at(y: i32, n: bool) -> Self {
        Self {
            x: 3,
            y,
            width: if n { 36 } else { 74 },
            lines: Vec::new(),
            code: None,
            buttons: Vec::new(),
        }
    }

    fn say(&mut self, text: &str, colour: u32, bold: bool) {
        for line in words(text, self.width) {
            self.lines.push((self.y, line, colour, bold));
            self.y += 1;
        }
    }

    /// The keys, on a new row where one has no more room.
    fn keys(&mut self, keys: &[(char, &str)]) {
        let mut x = self.x;
        for (key, label) in keys {
            let label = format!(" {}  {label} ", key.to_ascii_uppercase());
            let wide = label.chars().count() as i32;
            if x > self.x && x + wide > self.x + self.width as i32 {
                x = self.x;
                self.y += 1;
            }
            self.buttons.push(Button {
                x,
                y: self.y,
                key: *key,
                label,
            });
            x += wide + 2;
        }
        self.y += 1;
    }
}

/// The question on this screen, if there is one.
fn ask(app: &App, n: bool) -> Option<Ask> {
    match app.screen {
        Screen::Many if app.ask_stop => ask_many(app, n),
        _ if app.ask_stop => None,
        Screen::Nearby => ask_nearby(app, n),
        Screen::Trusted => ask_trusted(app, n),
        Screen::Many if app.ask_one => ask_many(app, n),
        _ => ask_trust(app, n),
    }
}

/// The key of the button at this place.
pub fn click(app: &App, x: i32, y: i32, n: bool) -> Option<char> {
    if app.screen == Screen::Link {
        let (w, h) = app.size;
        let bar = bar(w, link_keys(app));
        let near = bar.into_iter().find(|(_, key, _)| *key == "n")?;
        let wide = (near.1.len() + near.2.len() + 1) as i32;
        return (y == h - 1 && (near.0..near.0 + wide).contains(&x)).then_some('n');
    }
    let buttons = ask(app, n).map(|a| a.buttons).unwrap_or_default();
    let hit = |b: &Button| y == b.y && (b.x..b.x + b.label.chars().count() as i32).contains(&x);
    if let Some(b) = buttons.iter().find(|b| hit(b)) {
        return Some(b.key);
    }
    // Adding a receiver and stopping one are in the row of keys.
    let (keys, w, h) = match app.screen {
        _ if app.ask_stop || app.ask_one => return None,
        Screen::Move => (move_keys(app), app.size.0, app.size.1),
        Screen::Done => (done_keys(app), app.size.0, app.size.1),
        Screen::Many => (many_keys(app, n), app.size.0, app.size.1),
        _ => return None,
    };
    let bar = bar(w, &keys);
    let (_, key, _) = bar.iter().find(|(at, key, label)| {
        let wide = (key.len() + label.len() + 1) as i32;
        ["a", "s"].contains(key) && y == h - 1 && (*at..at + wide).contains(&x)
    })?;
    key.chars().next()
}

fn asked(app: &App, s: &mut Surface, n: bool) {
    let Some(ask) = ask(app, n) else { return };
    for (y, line, colour, bold) in &ask.lines {
        s.put(ask.x, *y, line, *colour, *bold, None);
    }
    if let Some((y, code)) = &ask.code {
        big_code(s, ask.x, *y, code);
    }
    for (i, b) in ask.buttons.iter().enumerate() {
        let (c, bg) = if i == 0 { (BG, GO) } else { (TX, DIM) };
        s.put(b.x, b.y, &b.label, c, i == 0, Some(bg));
    }
}

const NAME_NOTE: &str = "You trust a device with this name, but this one did not prove to be it. Compare the code carefully.";
pub const NOT_STORED: &str = "This could not be saved. The storage may be full.";

/// "Trust this device" with the transfer that followed a compared code. It
/// stops nothing, and leaving it alone stores nothing.
fn ask_trust(app: &App, n: bool) -> Option<Ask> {
    let offer = app.trust_shown()?;
    let y = match (app.screen, n) {
        (Screen::Move, _) => 4,
        (Screen::Done, true) => 7,
        (_, true) => 8,
        (_, false) => 15,
    };
    let mut a = Ask::at(y, n);
    let name = app.trust_name(offer);
    let name = trusted::shown(&name);
    let full = format!(
        "You trust {} devices, and that is the most. Remove one in Settings first.",
        trusted::LIMIT
    );
    // One row for a title with a name in it.
    let title = |a: &mut Ask, text: String| a.say(&fit(&text, a.width), TX, true);
    let mut keys: &[(char, &str)] = &[('n', "Close")];
    match &offer.step {
        Step::Offer => {
            title(&mut a, format!("Trust {name}?"));
            a.say(
                "No code with it next time. Whoever holds that device, unlocked, passes as it here: trust only one you know. Choose this on both devices.",
                MU,
                false,
            );
            keys = &[('t', "Trust this device"), ('n', "Not now")];
        }
        Step::Compare => {
            title(&mut a, "Was the code the same?".into());
            let code = offer.code.as_deref().unwrap_or_default();
            a.say(
                &format!(
                    "This computer showed {code}. Did the other device show the same code?"
                ),
                MU,
                false,
            );
            keys = &[('y', "Yes, the same"), ('n', "No, or not sure")];
        }
        Step::SameName { old, full: none } => {
            title(&mut a, format!("You already trust {name}"));
            let day = super::history::day(old.added);
            a.say(
                &format!("You added a device with this name on {day}. If this is the same device, replace the old entry."),
                MU,
                false,
            );
            if *none {
                a.say(&full, MU, false);
                keys = &[('r', "Replace the old one"), ('n', "Not now")];
            } else {
                keys = &[
                    ('r', "Replace the old one"),
                    ('b', "Keep both"),
                    ('n', "Not now"),
                ];
            }
        }
        Step::Full => a.say(&full, OR, false),
        Step::Differed => a.say(
            "This device is not trusted. If the codes were different, somebody may be between the two devices: stop the transfer and do not open what you received.",
            OR,
            false,
        ),
        Step::Stored => a.say(
            &format!("{name} is trusted. You can change that in Settings."),
            GR,
            false,
        ),
        Step::NotStored => a.say(NOT_STORED, OR, false),
    }
    if !n {
        a.y += 1;
    }
    a.keys(keys);
    Some(a)
}

// ---- nearby, the sender

/// The first row of a list, and how many rows it has.
fn nearby_rows(n: bool) -> (i32, usize) {
    if n { (7, 6) } else { (9, 9) }
}

fn trusted_rows(n: bool) -> (i32, usize) {
    if n { (7, 4) } else { (8, 7) }
}

fn row_of(y: i32, (first, rows): (i32, usize)) -> Option<usize> {
    let i = y - first;
    (0..rows as i32).contains(&i).then_some(i as usize)
}

/// The row of the list at `y`, counted from the first that is shown.
pub fn nearby_row(y: i32, n: bool) -> Option<usize> {
    row_of(y, nearby_rows(n))
}

pub fn trusted_row(y: i32, n: bool) -> Option<usize> {
    row_of(y, trusted_rows(n))
}

/// The first device that is shown.
pub fn nearby_top(app: &App, n: bool) -> usize {
    let rows = nearby_rows(n).1;
    app.nearby.row() / rows * rows
}

pub fn trusted_top(app: &App, n: bool) -> usize {
    let rows = trusted_rows(n).1;
    app.tsel / rows * rows
}

fn ask_nearby(app: &App, n: bool) -> Option<Ask> {
    let mut a = Ask::at(if n { 4 } else { 5 }, n);
    let name = app.nearby.name();
    match &app.nearby.step {
        Pick::Code { code, noted } => {
            a.say(&format!("Does {name} show the same code?"), TX, true);
            a.y += 1;
            a.code = Some((a.y, code.clone()));
            a.y += 6;
            if *noted {
                a.say(NAME_NOTE, OR, false);
                a.y += 1;
            } else if app.name_runs(name) {
                a.say(
                    "You are already sending to a device with this name.",
                    OR,
                    false,
                );
                a.y += 1;
            }
            a.keys(&[('y', "Same, send"), ('n', "Different")]);
        }
        Pick::Renamed(device) => {
            a.say(
                &format!(
                    "This is {}, a device you trust. It now calls itself {name}. Send to it?",
                    device.shown()
                ),
                TX,
                true,
            );
            a.y += 1;
            a.keys(&[('y', "Send"), ('n', "Cancel")]);
        }
        _ => return None,
    }
    Some(a)
}

/// The receivers on this network, and then the code to compare.
fn nearby(app: &App, s: &mut Surface, n: bool) {
    let near = &app.nearby;
    let list = matches!(near.step, Pick::List);
    let keys: &[(&str, &str)] = if app.ask_stop {
        ASK_KEYS
    } else if list {
        &[("↑↓", "choose"), ("Enter", "pick"), ("Esc", "back")]
    } else {
        &[("Esc", "back")]
    };
    frame(s, "Send", keys, false, false);
    let t = if n { 4 } else { 5 };
    let width = (s.w - 4) as usize;
    if app.ask_stop {
        let what = if app.adding.is_some() {
            ASK_STOP_ALL
        } else {
            ASK_STOP
        };
        s.put(3, t, what, OR, true, None);
        return;
    }
    let others = app.adding.map(|_| app.lines()).unwrap_or_default();
    // The transfers that go on, where there is room.
    if !n && !list && !others.is_empty() {
        s.put(3, s.h - 4, &in_short(&others, width - 2), MU, false, None);
    }
    let wait = match near.step {
        Pick::Asking => "Getting ready",
        Pick::Waiting => "Waiting for the receiver",
        Pick::List => {
            s.put(3, t, "Who are you sending to?", TX, true, None);
            let what = format!("{} · {}", name_of(app), size(app.summary.bytes));
            s.put(3, t + 1, &shorten(&what, width - 2), MU, false, None);
            s.put(3, if n { 6 } else { 8 }, "Nearby", GO, true, None);
            let (first, rows) = nearby_rows(n);
            let top = nearby_top(app, n);
            for (i, device) in near.devices.iter().enumerate().skip(top).take(rows) {
                let y = first + (i - top) as i32;
                let on = i == near.row();
                if on {
                    s.put(3, y, "▸", GO, false, None);
                }
                let name = srsendd_proto::name::escape(&device.name, false);
                // What is known about a device with this name already.
                let of = |l: &&many::Line| l.device.id == device.id || l.device.name == device.name;
                let tag = others.iter().rev().find(of).map_or("", |l| match l.state {
                    State::Done => "has it",
                    State::Declined => "declined",
                    State::Stopped => "stopped",
                    State::Failed(_) => "failed",
                    _ => "sending now",
                });
                let room = s.w - 8 - tag.len() as i32;
                s.put(
                    5,
                    y,
                    &fit(&name, room as usize),
                    if on { TX } else { MU },
                    on,
                    None,
                );
                s.right(s.w - 3, y, tag, MU, false);
            }
            let y = first + rows as i32 + 1;
            let mut a = Ask::at(y, n);
            let adding = app.adding.is_some();
            if let Some(why) = &near.refused {
                a.say(why, OR, false);
            } else if near.failed && adding {
                a.say("That did not work. Try again.", OR, false);
            } else if near.failed {
                a.say(
                    "That did not work. Try again or show the QR code.",
                    OR,
                    false,
                );
            } else {
                a.say(&format!("Looking for devices{}", dots(app)), MU, false);
            }
            a.y = if n { y + 2 } else { y + 1 };
            if adding {
                a.say(&in_short(&others, a.width), MU, false);
            } else {
                a.say("Not on the list? Esc shows the QR and link.", MU, false);
            }
            for (y, line, colour, _) in &a.lines {
                s.put(3, *y, line, *colour, false, None);
            }
            return;
        }
        Pick::Code { .. } | Pick::Renamed(_) => return asked(app, s, n),
    };
    s.put(3, t, near.name(), TX, true, None);
    s.put(3, t + 2, &format!("{wait}{}", dots(app)), MU, false, None);
}

// ---- trusted devices

fn ask_trusted(app: &App, n: bool) -> Option<Ask> {
    let device = app.trusted.get(app.tsel)?;
    let mut a = Ask::at(if n { 11 } else { 16 }, n);
    if app.removing {
        a.say(&format!("Remove {}?", device.shown()), OR, true);
        a.say(
            "Next time you compare the code again. Removing it on this computer is enough.",
            MU,
            false,
        );
    } else {
        let day = super::history::day(device.added);
        a.say(&format!("Added {day}"), MU, false);
        a.say(
            app.tnote.unwrap_or(
                "Accept automatically: while the Receive screen is open, what it sends is saved without asking. Only the free disk limits how much, and nothing checks the files.",
            ),
            if app.tnote.is_some() { OR } else { MU },
            false,
        );
    }
    a.y = if n { 16 } else { 20 };
    if app.removing {
        a.keys(&[('y', "Remove"), ('n', "Cancel")]);
    } else {
        a.keys(&[('r', "Remove")]);
    }
    Some(a)
}

fn trusted_devices(app: &App, s: &mut Surface, n: bool) {
    let keys: &[(&str, &str)] = if app.trusted.is_empty() {
        &[("Esc", "back")]
    } else if app.removing {
        &[("Y", "remove"), ("N", "cancel")]
    } else {
        &[("Enter", "on or off"), ("r", "remove"), ("Esc", "back")]
    };
    frame(s, "Trusted devices", keys, false, false);
    let mut a = Ask::at(if n { 4 } else { 5 }, n);
    if app.trusted.is_empty() {
        a.say(
            "No trusted devices yet. After you compare a code under Nearby, you can trust the other device.",
            MU,
            false,
        );
        if let Some(note) = app.tnote {
            a.say(note, OR, false);
        }
    } else {
        a.say(
            "Under Nearby you do not have to compare a code with these devices.",
            MU,
            false,
        );
    }
    for (y, line, colour, _) in &a.lines {
        s.put(3, *y, line, *colour, false, None);
    }
    if app.trusted.is_empty() {
        return;
    }
    let (first, rows) = trusted_rows(n);
    let top = trusted_top(app, n);
    s.right(s.w - 3, first - 1, "Accept automatically", MU, false);
    for (i, device) in app.trusted.iter().enumerate().skip(top).take(rows) {
        let y = first + (i - top) as i32;
        let on = i == app.tsel;
        if on {
            s.put(3, y, "▸", GO, false, None);
        }
        let name = srsendd_proto::name::escape(device.shown(), false);
        let name = fit(&name, (s.w - 5 - 8) as usize);
        s.put(5, y, &name, if on { TX } else { MU }, on, None);
        let auto = if device.auto_accept { "On" } else { "Off" };
        s.right(
            s.w - 3,
            y,
            auto,
            if device.auto_accept { GO } else { MU },
            false,
        );
    }
    asked(app, s, n);
}

/// The keys that have room in a bar this wide, and where each stands.
fn bar<'a>(w: i32, keys: &'a [(&'a str, &'a str)]) -> Vec<(i32, &'a str, &'a str)> {
    let mut out = Vec::new();
    let mut q = 1;
    for (k, l) in keys {
        let used = (k.chars().count() + l.chars().count() + 1) as i32;
        if q + used > w {
            continue;
        }
        out.push((q, *k, *l));
        q += used + if w < 60 { 3 } else { 4 };
    }
    out
}

fn frame(s: &mut Surface, crumb: &str, keys: &[(&str, &str)], bare: bool, tag: bool) {
    if !bare {
        if s.color {
            for (a, b, c) in LOGO {
                s.px(1 + a, 2 + b, c);
            }
        }
        let x = if s.color { 8 } else { 1 };
        s.put(x, 1, "srsendd", GO, true, None);
        s.put(x + 8, 1, srsendd_core::VERSION_TEXT, MU, false, None);
        s.put(x, 2, crumb, if tag { MU } else { TX }, false, None);
    }
    s.rule(1, s.h - 2, s.w - 2);
    for (x, k, l) in bar(s.w, keys) {
        s.put(x, s.h - 1, k, GO, false, None);
        let x = x + k.chars().count() as i32 + 1;
        s.put(x, s.h - 1, l, MU, false, None);
    }
}

fn field(s: &mut Surface, app: &App, y: i32) {
    let n = (s.w - 8).max(1) as usize;
    let chars: Vec<char> = app.input.chars().collect();
    let shown: String = if chars.len() > n {
        std::iter::once('…')
            .chain(chars[chars.len() + 1 - n..].iter().copied())
            .collect()
    } else {
        app.input.clone()
    };
    s.put(3, y, "›", GO, false, None);
    s.put(5, y, &shown, TX, false, None);
    if app.calm || app.age_ms() % 1000 < 600 {
        s.put(
            5 + shown.chars().count() as i32,
            y,
            " ",
            TX,
            false,
            Some(GO),
        );
    }
    s.rule(3, y + 1, s.w - 6);
}

fn name_of(app: &App) -> String {
    match (app.summary.files, app.names.first()) {
        (_, Some(first)) if app.names.len() == 1 => first.clone(),
        (n, _) if n > 0 => count(n, "file"),
        _ => app.names.join(", "),
    }
}

fn meta_of(app: &App) -> String {
    let sum = &app.summary;
    if sum.text {
        return size(sum.bytes);
    }
    let kind = if sum.files == 1 && sum.top.iter().all(|t| !t.folder) {
        "1 file".to_string()
    } else {
        count(sum.files, "file")
    };
    format!("{kind} · {}", size(sum.bytes))
}

pub fn draw(app: &App, s: &mut Surface, cv: Canvas) {
    let n = cv.narrow;
    match app.screen {
        Screen::Home => home(app, s, n),
        Screen::Send => send(app, s, n),
        Screen::Link => link(app, s, n),
        Screen::Nearby => nearby(app, s, n),
        Screen::Trusted => trusted_devices(app, s, n),
        Screen::Recv => recv(app, s),
        Screen::Contact => contact(app, s),
        Screen::Offer => offer(app, s, n),
        Screen::Move => moving(app, s, n),
        Screen::Many => receivers(app, s, n),
        Screen::Done => done(app, s, n),
        Screen::Problem => problem(app, s),
        Screen::Settings => settings(app, s, n),
        Screen::History => past(app, s, n),
        Screen::Text => reading(app, s, n),
    }
}

fn scene(app: &App, s: &mut Surface, n: bool) {
    if !s.color {
        return;
    }
    const FLY: [f64; 4] = [1.3, 2.4, 3.5, 4.6];
    let t = if app.calm {
        5.4
    } else {
        (app.age_ms() as f64 / 1000.0) % 8.0
    };
    let (bot, lx, lw, px) = if n { (35, 1, 10, 31) } else { (43, 16, 12, 56) };
    let x1 = lx + lw + 8;
    let arrived = FLY.iter().filter(|&&f| t >= f + 1.5 && t < 7.85).count() as i32;
    let mut x = x1 + 2;
    while x < px - 1 {
        s.rect(x, bot - 3, 2, 1, DIM);
        x += 5;
    }
    for f in FLY {
        let p = (t - f) / 1.05;
        if (0.0..1.0).contains(&p) {
            s.flying(f64::from(x1 - 22) + p * f64::from(px - x1 + 8), bot - 9, x1);
        }
    }
    s.laptop(lx, bot - 12, lw, 8);
    s.rect(lx + 7, bot - 7, lw - 6, 1, 0x4A4A4F);
    s.rect(
        lx + 7,
        bot - 7,
        ((lw - 6) as f64 * f64::from(arrived) / 4.0).round() as i32,
        1,
        GO,
    );
    s.phone(px, bot - 12, 8, 13, arrived == 4);
    if arrived < 4 {
        s.rect(px + 2, bot - 5, arrived, 2, GR);
    }
}

fn home(app: &App, s: &mut Surface, n: bool) {
    let big = !n && s.color;
    frame(
        s,
        if n {
            "Files straight to any device"
        } else {
            "Send files straight to another device"
        },
        &[("↑↓", "choose"), ("Enter", "open"), ("q", "quit")],
        big,
        true,
    );
    let x0 = if big { 20 } else { 3 };
    scene(app, s, n);
    if big {
        for (a, b, c) in LOGO {
            s.px(16 + a, 4 + b, c);
        }
        s.word(23, 2);
        s.put(
            21,
            5,
            "Send files straight to another device.",
            MU,
            false,
            None,
        );
    }
    let items = [
        ("Send", "files, folders or text"),
        ("Receive", "paste a link or a ticket"),
        ("Settings", ""),
        ("History", ""),
    ];
    for (i, (a, b)) in items.iter().enumerate() {
        let (first, step) = home_rows(n, s.color);
        let y = first + i as i32 * step;
        let on = i == app.sel;
        if on {
            s.put(x0, y, "▸", GO, false, None);
        }
        s.put(x0 + 2, y, a, if on { GO } else { TX }, true, None);
        if !b.is_empty() && !n {
            s.put(x0 + 11, y, b, MU, false, None);
        } else if !b.is_empty() {
            s.put(
                x0 + 11,
                y,
                if i == 0 {
                    "files, folders, text"
                } else {
                    "paste a link"
                },
                MU,
                false,
                None,
            );
        }
    }
    if !s.color {
        s.put(
            3,
            if n { 9 } else { 13 },
            "No cloud. No account. End-to-end encrypted.",
            MU,
            false,
            None,
        );
    } else if !big {
        // The picture says it already in the big layout; the small one says it in words.
    }
    if let Some(note) = &app.note {
        s.put(3, s.h - 4, note, OR, false, None);
    }
}

fn send(app: &App, s: &mut Surface, n: bool) {
    frame(
        s,
        "Send",
        &[
            ("Enter", "continue"),
            (
                "Tab",
                if app.text_mode {
                    "files instead"
                } else {
                    "text instead"
                },
            ),
            ("Esc", "back"),
        ],
        false,
        false,
    );
    s.put(
        3,
        5,
        if app.text_mode {
            "Type or paste a message"
        } else {
            "Drop files here, or type a path"
        },
        TX,
        true,
        None,
    );
    field(s, app, 7);
    if !app.text_mode
        && app.input.is_empty()
        && app.notice.is_none()
        && let Some(b) = &app.browse
    {
        return folder_list(b, s, n);
    }
    // Nothing is said about a path that does not exist.
    let look = app.look.as_ref().filter(|l| !l.found.is_empty());
    if let Some(note) = &app.notice {
        s.put(3, 10, note, RD, false, None);
    } else if !app.input.trim().is_empty() && (app.text_mode || look.is_some()) {
        s.put(
            3,
            if n { 16 } else { 17 },
            "Press Enter to make the link.",
            MU,
            false,
            None,
        );
    }
    if !app.text_mode
        && app.notice.is_none()
        && let Some(look) = look
        && let Some(first) = look.found.first()
    {
        let found = &look.found;
        s.spr(sprites::PARCEL, 3, if n { 20 } else { 21 });
        let x = if s.color { 19 } else { 3 };
        let name = first.file_name().map_or_else(
            || first.display().to_string(),
            |f| f.to_string_lossy().into_owned(),
        );
        let name = srsendd_proto::name::escape(&name, false);
        let room = (s.w - x - 2).max(4) as usize;
        let extra = if found.len() > 1 {
            format!(" and {} more", found.len() - 1)
        } else {
            String::new()
        };
        s.put(
            x,
            if n { 11 } else { 12 },
            &shorten(&format!("{name}{extra}"), room),
            TX,
            true,
            None,
        );
        s.put(x, if n { 12 } else { 13 }, &sizes(look), MU, false, None);
    }
}

/// The folder list under the field: the folder, its entries, and what the keys do.
fn folder_list(b: &super::browse::Browse, s: &mut Surface, n: bool) {
    let wide = (s.w - 6).max(8) as usize;
    let dir = srsendd_proto::name::escape(&b.dir.display().to_string(), false);
    // The end of a long path says more than its start.
    let chars: Vec<char> = dir.chars().collect();
    let dir: String = if chars.len() > wide {
        std::iter::once('…')
            .chain(chars[chars.len() + 1 - wide..].iter().copied())
            .collect()
    } else {
        dir
    };
    s.put(3, 10, &dir, MU, false, None);
    let (first, rows) = list_rows(n);
    if b.entries.is_empty() {
        s.put(5, first, "Nothing to show here.", MU, false, None);
    }
    for (row, entry) in b.entries.iter().skip(b.top(rows)).take(rows).enumerate() {
        let y = first + row as i32;
        let on = b.top(rows) + row == b.sel;
        if on {
            s.put(3, y, "▸", GO, false, None);
        }
        let chosen = b.is_chosen(entry);
        s.put(5, y, if chosen { "✓" } else { " " }, GO, false, None);
        let bytes = if entry.dir {
            String::new()
        } else {
            size(entry.bytes)
        };
        let room = wide.saturating_sub(bytes.chars().count() + 5).max(4);
        let name = srsendd_proto::name::escape(&entry.name, false);
        let name = shorten(&format!("{name}{}", if entry.dir { "/" } else { "" }), room);
        s.put(7, y, &name, if on || chosen { TX } else { MU }, on, None);
        s.right(s.w - 4, y, &bytes, MU, false);
    }
    let said = if b.chosen.is_empty() {
        "Space chooses. Enter opens or sends.".to_string()
    } else {
        format!("{} chosen. Enter makes the link.", b.chosen.len())
    };
    s.put(
        3,
        first + rows as i32 + 1,
        &shorten(&said, wide),
        MU,
        false,
        None,
    );
}

/// "1 file · 60.0 MB" for what is about to be sent. With a folder it is
/// "1 folder" until what is in it is counted, then "4 files · 994 MB".
fn sizes(look: &Look) -> String {
    if let Some(all) = look.counted()
        && all.files > 0
    {
        return format!("{} · {}", count(all.files, "file"), size(all.bytes));
    }
    let (files, bytes, folders) = (look.top.files, look.top.bytes, look.folders);
    let mut parts = Vec::new();
    if files > 0 {
        parts.push(count(files, "file"));
    }
    if folders > 0 {
        parts.push(count(folders, "folder"));
    }
    let mut out = parts.join(", ");
    if files > 0 && folders == 0 {
        out = format!("{out} · {}", size(bytes));
    }
    out
}

/// The QR code of the link as pixels, the largest that has room beside the text.
fn qr_beside(s: &Surface, link: &str) -> Option<Vec<Vec<bool>>> {
    crate::qr::sizes(link).find(|grid| {
        let side = grid.len() as i32;
        // Room for the text on the left, and for the line above the keys.
        side + 36 <= s.w && (side + 1) / 2 + 3 <= s.h
    })
}

/// The first row of [`stacked`] that the link and the code share.
const STACK: i32 = 7;

/// The same for a window that is too narrow for that: the code goes below the
/// link, which keeps one row or more.
fn qr_below(s: &Surface, link: &str) -> Option<Vec<Vec<bool>>> {
    crate::qr::sizes(link).find(|grid| {
        let side = grid.len() as i32;
        side <= s.w && STACK + 1 + (side + 1) / 2 + 2 <= s.h
    })
}

fn paint(s: &mut Surface, grid: &[Vec<bool>], left: i32, top: i32) {
    for (j, row) in grid.iter().enumerate() {
        for (i, &dark) in row.iter().enumerate() {
            s.px(left + i as i32, top + j as i32, if dark { BG } else { TX });
        }
    }
}

/// The link with the code below it. The link is cut before the code is left out.
fn stacked(s: &mut Surface, link: &str, grid: &[Vec<bool>]) {
    let side = grid.len() as i32;
    let last = s.h - 2 - (side + 1) / 2;
    let rows = wrap(link, (s.w - 4).max(10) as usize);
    let room = (last - STACK).max(1) as usize;
    let mut y = STACK;
    if rows.len() > room {
        for line in rows.iter().take(room - 1) {
            s.put(2, y, line, TX, false, None);
            y += 1;
        }
        s.put(2, y, "… press c to copy the whole link", OR, false, None);
        y += 1;
    } else {
        for line in &rows {
            s.put(2, y, line, TX, false, None);
            y += 1;
        }
    }
    paint(s, grid, (s.w - side) / 2, y.min(last) * 2);
}

const ASK_STOP: &str = "Stop this transfer?";
const ASK_KEYS: &[(&str, &str)] = &[("Y", "yes, stop"), ("N", "no, go on")];

fn link_keys(app: &App) -> &'static [(&'static str, &'static str)] {
    if app.ask_stop {
        &[("c", "copy link"), ("Y", "yes, stop"), ("N", "no, go on")]
    } else if app.other_tried > 0 {
        &[
            ("c", "copy link"),
            ("f", "free it"),
            ("Esc", "cancel"),
            ("n", "nearby"),
        ]
    } else if app.ticket.is_some() {
        &[("c", "copy link"), ("n", "nearby"), ("Esc", "cancel")]
    } else {
        &[("c", "copy link"), ("Esc", "cancel")]
    }
}

fn link(app: &App, s: &mut Surface, n: bool) {
    frame(s, "Send", link_keys(app), false, false);
    let Some(link) = app.link() else {
        s.put(
            3,
            6,
            &format!("Making the link{}", dots(app)),
            TX,
            true,
            None,
        );
        return;
    };
    let qr = qr_beside(s, &link);
    let copied = app
        .copied_at
        .is_some_and(|t| app.now.saturating_duration_since(t).as_secs() < 4);
    let status = |s: &mut Surface, y: i32, x: i32| {
        if app.ask_stop {
            s.put(x, y, ASK_STOP, OR, true, None);
            if copied {
                s.put(
                    x + ASK_STOP.len() as i32 + 1,
                    y,
                    "✓ Copied",
                    GR,
                    false,
                    None,
                );
            }
        } else if copied {
            s.put(x, y, "✓ Copied", GR, false, None);
        } else if app.other_tried > 0 {
            let text = if n || s.w < 62 {
                "Another device tried. f frees it"
            } else {
                "Another device tried. Press f to free the transfer for it."
            };
            s.put(x, y, text, OR, false, None);
        } else {
            s.put(
                x,
                y,
                &format!("Waiting for the other device{}", dots(app)),
                MU,
                false,
                None,
            );
        }
    };
    if qr.is_none()
        && let Some(grid) = qr_below(s, &link)
    {
        let room = (s.w - 4).max(8) as usize;
        s.put(2, 4, &shorten(&name_of(app), room), TX, true, None);
        status(s, 5, 2);
        s.put(2, 6, "Scan the code, or send this link:", GO, true, None);
        return stacked(s, &link, &grid);
    }
    if n && qr.is_none() {
        // A small window: everything is packed so that the whole link fits.
        s.put(2, 4, &shorten(&name_of(app), 36), TX, true, None);
        s.put(2, 5, &meta_of(app), MU, false, None);
        status(s, 6, 2);
        s.put(2, 7, "Send this link (c copies it):", GO, true, None);
        let rows = wrap(&link, 38);
        let room = (s.h - 3 - 8).max(1) as usize;
        for (i, line) in rows.iter().take(room).enumerate() {
            s.put(1, 8 + i as i32, line, TX, false, None);
        }
        if rows.len() > room {
            s.put(2, 7, "Cut short here: press c to copy", OR, true, None);
        }
        let below = 9 + rows.len() as i32;
        if below < s.h - 2 {
            s.put(
                2,
                below,
                "Enlarge the window for a QR code.",
                MU,
                false,
                None,
            );
        }
        return;
    }
    let side = qr.as_ref().map_or(0, |g| g.len() as i32);
    let text_w = if qr.is_some() {
        s.w - side - 8
    } else {
        s.w - 6
    };
    let t = 5;
    s.put(
        3,
        t,
        &shorten(&name_of(app), text_w.max(8) as usize),
        TX,
        true,
        None,
    );
    s.put(3, t + 1, &meta_of(app), MU, false, None);
    let mut y = t + 3;
    if let Some(grid) = &qr {
        paint(s, grid, s.w - side - 2, 2);
        s.put(3, y, "Scan the code", GO, true, None);
        s.put(3, y + 1, "or send this link:", MU, false, None);
        y += 3;
    } else {
        s.put(3, y, "Send this link:", GO, true, None);
        y += 2;
    }
    let rows = wrap(&link, text_w.max(10) as usize);
    let room = (s.h - 3 - y - 3).max(1) as usize;
    for line in rows.iter().take(room) {
        s.put(3, y, line, TX, false, None);
        y += 1;
    }
    if rows.len() > room {
        s.put(3, y, "… press c to copy the whole link", OR, false, None);
        y += 1;
    }
    y += 1;
    if app.ask_stop {
        // The question takes the place of the lines below the link.
        status(s, y, 3);
        return;
    }
    if copied {
        s.put(3, y, "✓ Copied", GR, false, None);
        y += 1;
    }
    if qr.is_none() && y < s.h - 4 {
        s.put(3, y, "Enlarge the window for a QR code.", MU, false, None);
        y += 1;
    }
    if y < s.h - 3 && !copied {
        s.put(
            3,
            y + 1,
            &shorten(
                &if app.other_tried > 0 {
                    "Another device tried. Press f to free the transfer for it.".to_string()
                } else {
                    format!("Waiting for the other device{}", dots(app))
                },
                text_w.max(10) as usize,
            ),
            if app.other_tried > 0 { OR } else { MU },
            false,
            None,
        );
    }
}

fn recv(app: &App, s: &mut Surface) {
    frame(
        s,
        "Receive",
        &[("Enter", "continue"), ("Esc", "back")],
        false,
        false,
    );
    s.put(3, 5, "Paste the link you were given", TX, true, None);
    field(s, app, 7);
    if let Some(note) = &app.notice {
        s.put(3, 10, note, RD, false, None);
    }
    let room = (s.w - 6) as usize;
    if let Some(code) = &app.near_code {
        s.put(3, 10, "A device nearby wants to send.", TX, false, None);
        big_code(s, 3, 11, code);
        s.put(3, 17, "Is it the same on the other device?", TX, true, None);
    } else if app.visible {
        if let Some(waiting) = &app.near_waiting {
            let line = format!("Waiting for {waiting},");
            s.put(3, 10, &shorten(&line, room), GO, false, None);
            s.put(3, 11, "a device you trust.", GO, false, None);
        }
        let name = srsendd_proto::name::escape(&app.settings.device_name(), false);
        let line = format!("Or pick \"{name}\" on a device on this network.");
        s.put(3, 12, &shorten(&line, room), MU, false, None);
        s.put(3, 13, "Keep this screen open.", MU, false, None);
        if app.near_quiet {
            let lines = [
                "No new code for about a minute:",
                "two were shown and not confirmed.",
                "Trusted devices and the link work.",
            ];
            for (row, line) in (15..).zip(lines) {
                s.put(3, row, line, OR, false, None);
            }
        }
    }
}

fn contact(app: &App, s: &mut Surface) {
    let keys: &[(&str, &str)] = if app.ask_stop {
        ASK_KEYS
    } else {
        &[("Esc", "cancel")]
    };
    frame(s, "Receive", keys, false, false);
    s.put(
        3,
        6,
        &format!("Contacting the sender{}", dots(app)),
        TX,
        true,
        None,
    );
    if app.ask_stop {
        s.put(3, 9, ASK_STOP, OR, true, None);
    }
}

fn path_text(p: &Path) -> String {
    srsendd_proto::name::escape(&p.display().to_string(), false)
}

fn offer(app: &App, s: &mut Surface, n: bool) {
    let keys: &[(&str, &str)] = if app.ask_stop {
        ASK_KEYS
    } else {
        &[("Y", "accept"), ("N", "decline")]
    };
    frame(s, "Receive", keys, false, false);
    let r = if n { s.w - 3 } else { 56 };
    let t = if n { 4 } else { 5 };
    if app.ask_stop {
        s.put(3, t, ASK_STOP, OR, true, None);
    } else {
        s.put(3, t, "Accept these files?", TX, true, None);
    }
    // On the same row: how much is known about the sender.
    if app.from.is_some() {
        s.right(r, t, "Trusted device", GO, true);
    } else if let Some(code) = &app.compared {
        s.right(r, t, &format!("Code {code}"), MU, false);
    }
    // What the sender calls itself. Anybody can claim any name. A trusted
    // device has the name that was stored.
    let known = app.from.as_ref().map(|d| d.shown().to_string());
    if let Some(peer) = known.as_ref().or(app.peer.as_ref()) {
        // The narrow screen has no room for the word before the longest name.
        let room = (r - 3).max(8) as usize;
        let from = format!("From {peer}");
        let line = if from.chars().count() <= room {
            from
        } else {
            shorten(peer, room)
        };
        s.put(3, t + 1, &line, MU, false, None);
    }
    let sum = &app.summary;
    let mut rows: Vec<(String, String)> = Vec::new();
    if sum.text {
        rows.push(("A text message".into(), size(sum.bytes)));
    } else if !sum.listing.is_empty() {
        for (name, bytes) in &sum.listing {
            rows.push((srsendd_proto::name::escape(name, false), size(*bytes)));
        }
    } else {
        for top in &sum.top {
            let name = srsendd_proto::name::escape(&top.name, false);
            if top.folder {
                let right = if n {
                    size(top.bytes)
                } else {
                    format!("{} · {}", count(top.files, "file"), size(top.bytes))
                };
                rows.push((format!("{name}/"), right));
            } else {
                rows.push((name, size(top.bytes)));
            }
        }
    }
    let room = if n { 3 } else { 4 };
    let name_w = (r - 3 - 18).max(8) as usize;
    let shown = if rows.len() > room {
        room - 1
    } else {
        rows.len()
    };
    for (i, (a, b)) in rows.iter().take(shown).enumerate() {
        s.put(3, t + 2 + i as i32, &shorten(a, name_w), TX, false, None);
        s.right(r, t + 2 + i as i32, b, MU, false);
    }
    if rows.len() > shown {
        s.put(
            3,
            t + 2 + shown as i32,
            &format!("and {} more", rows.len() - shown),
            MU,
            false,
            None,
        );
    }
    let base = t + 2 + room as i32;
    s.rule(3, base, r - 3);
    s.put(
        3,
        base + 1,
        &if sum.text {
            "Text".to_string()
        } else {
            count(sum.files, "file")
        },
        MU,
        false,
        None,
    );
    s.right(r, base + 1, &size(sum.bytes), GO, true);
    let dir = shorten(&path_text(&app.settings.dir), (s.w - 12).max(10) as usize);
    if app.noted {
        // The narrow screen gives the rows of the folder to it.
        let mut a = Ask::at(if n { base + 2 } else { base + 9 }, n);
        a.say(NAME_NOTE, OR, false);
        for (y, line, colour, _) in &a.lines {
            s.put(3, *y, line, *colour, false, None);
        }
    }
    if !(n && app.noted) {
        s.put(3, base + 3, "Save to", MU, false, None);
    }
    if n && app.noted {
        // No room.
    } else if n {
        s.put(3, base + 4, &dir, TX, false, None);
    } else {
        s.put(11, base + 3, &dir, TX, false, None);
    }
    let b = base + if n { 6 } else { 5 };
    let (acc, dec) = if app.ask_stop {
        (" Y  Stop ", " N  Go on ")
    } else {
        (" Y  Accept ", " N  Decline ")
    };
    s.put(3, b, acc, BG, true, Some(GO));
    s.put(5 + acc.chars().count() as i32, b, dec, TX, false, Some(DIM));
    s.put(
        3,
        b + 2,
        "Nothing is saved until you accept.",
        MU,
        false,
        None,
    );
    if !n {
        s.spr(sprites::PARCEL, 62, 15);
    }
}

fn route(app: &App) -> &'static str {
    if app.via_relay {
        "relay"
    } else if app.direct && app.peer_local {
        "direct · same network"
    } else if app.direct {
        "direct · internet"
    } else {
        "Connecting"
    }
}

/// The two devices are not on one network: through a relay, or direct over
/// the internet. Never on the same network, and not while the path is unknown.
fn far_apart(app: &App) -> bool {
    app.via_relay || (app.direct && app.peer_far)
}

/// What to tell two people who may sit next to each other (issue #112).
/// It must fit in the 71 cells of a screen 80 wide.
const NEARBY: &str = "Close by? Use the app on both devices and the same Wi-Fi, much faster.";
/// A narrow screen has one row for the route and this, 36 cells wide.
const NEARBY_RELAY: &str = "Relay. Close by? Use the same Wi-Fi.";
const NEARBY_DIRECT: &str = "Close by? Use the same Wi-Fi.";

const ASK_STOP_ALL: &str = "Stop all transfers?";
const ADD: (&str, &str) = ("a", "Add a receiver");

fn move_keys(app: &App) -> Vec<(&'static str, &'static str)> {
    if app.ask_stop {
        ASK_KEYS.to_vec()
    } else if app.can_add() {
        vec![("Esc", "stop"), ADD]
    } else if app.role == Role::Send {
        vec![("f", "free it"), ("Esc", "stop")]
    } else {
        vec![("Esc", "stop")]
    }
}

fn done_keys(app: &App) -> Vec<(&'static str, &'static str)> {
    let more = if app.role == Role::Send {
        "send more"
    } else {
        "home"
    };
    let mut keys = vec![("Enter", more), ("Esc", "home"), ("q", "quit")];
    if app.can_add() {
        keys.insert(1, ADD);
    }
    keys
}

// ---- several receivers

fn many_keys(app: &App, n: bool) -> Vec<(&'static str, &'static str)> {
    if app.ask_stop || app.ask_one {
        return ASK_KEYS.to_vec();
    }
    let mut keys = if !app.busy() {
        vec![("Enter", "send more"), ("Esc", "home"), ("q", "quit")]
    } else if n {
        vec![("s", "stop"), ("Esc", "end all")]
    } else {
        vec![
            ("↑↓", "choose"),
            ("s", "stop this one"),
            ("Esc", "stop all"),
        ]
    };
    if !app.full() {
        keys.insert(usize::from(!n || !app.busy()), ADD);
    }
    keys
}

/// The first row of the list and how many there are. On a narrow screen an
/// offer of trust needs most of the room.
fn many_rows(app: &App, n: bool) -> (i32, usize) {
    if n && app.trust_shown().is_some() {
        (6, 2)
    } else {
        (if n { 6 } else { 7 }, many::MOST)
    }
}

fn many_top(app: &App, n: bool) -> usize {
    let rows = many_rows(app, n).1;
    app.msel / rows * rows
}

/// The receiver drawn at row `y`.
pub fn many_row(app: &App, y: i32, n: bool) -> Option<usize> {
    let i = row_of(y, many_rows(app, n))? + many_top(app, n);
    (i < app.rows.len()).then_some(i)
}

/// The receivers in one line: "Mac 45%, Desk done".
fn in_short(lines: &[many::Line], width: usize) -> String {
    let all: Vec<String> = lines
        .iter()
        .map(|l| {
            let name = srsendd_proto::name::escape(&l.device.name, false);
            format!("{name} {}", state_short(l))
        })
        .collect();
    let all = all.join(", ");
    let short = fit(&all, width);
    if short == all {
        all
    } else {
        format!("{}…", fit(&all, width.saturating_sub(1)))
    }
}

fn state_short(l: &many::Line) -> String {
    match l.state {
        State::Waiting => "waiting".into(),
        State::Sending => format!("{}%", l.percent()),
        State::Lost => format!("lost {}%", l.percent()),
        State::Done => "done".into(),
        State::Declined => "declined".into(),
        State::Stopped => "stopped".into(),
        State::Failed(_) => "failed".into(),
    }
}

fn state_words(state: &State) -> &'static str {
    match state {
        State::Waiting => "waiting for the answer",
        State::Sending => "sending",
        State::Lost => "lost connection",
        State::Done => "done",
        State::Declined => "declined",
        State::Stopped => "stopped",
        State::Failed(_) => "failed",
    }
}

fn ask_many(app: &App, n: bool) -> Option<Ask> {
    let mut a = Ask::at(if n { 14 } else { 16 }, n);
    if app.ask_stop {
        a.say(ASK_STOP_ALL, OR, true);
    } else {
        let name = &app.rows.get(app.msel)?.line.device.name;
        a.say(&format!("Stop sending to {name}?"), OR, true);
    }
    if !n {
        a.say(KEEP, MU, false);
        a.y += 1;
    }
    a.keys(&[('y', "Yes, stop"), ('n', "No, go on")]);
    Some(a)
}

/// A row for each receiver, and at the end who has it.
fn receivers(app: &App, s: &mut Surface, n: bool) {
    frame(s, "Send", &many_keys(app, n), false, false);
    let width = (s.w - 6) as usize;
    let all = app.rows.len();
    let missing = app.without();
    let have = all - missing.len();
    let ended = !app.busy();
    if !ended {
        let what = format!("{} · {}", name_of(app), size(app.summary.bytes));
        s.put(3, 4, &shorten(&what, width), TX, true, None);
        let speed: f64 = app.rows.iter().map(|r| r.speed).sum();
        let mut line = format!("{have} of {all} done");
        if speed > 1.0 {
            line.push_str(&format!(" · {}/s", size(speed as u64)));
        }
        s.put(3, 5, &line, MU, false, None);
    } else if missing.is_empty() {
        s.put(3, 4, &format!("✓ Sent to all {all}"), GR, true, None);
    } else {
        s.put(3, 4, &format!("Sent to {have} of {all}"), OR, true, None);
        let line = format!("Not sent to: {}", missing.join(", "));
        s.put(3, 5, &shorten(&line, width), TX, false, None);
    }
    let (first, rows) = many_rows(app, n);
    let top = many_top(app, n);
    for (i, row) in app.rows.iter().enumerate().skip(top).take(rows) {
        let y = first + (i - top) as i32;
        let l = &row.line;
        let on = i == app.msel;
        if on {
            s.put(3, y, "▸", GO, false, None);
        }
        let colour = match l.state {
            State::Done => GR,
            State::Sending => GO,
            State::Waiting => MU,
            _ => OR,
        };
        let name = srsendd_proto::name::escape(&l.device.name, false);
        let c = if on { TX } else { MU };
        if n {
            let short = state_short(l);
            let room = s.w - 5 - 4 - short.len() as i32;
            s.put(5, y, &fit(&name, room as usize), c, on, None);
            s.right(s.w - 3, y, &short, colour, false);
            continue;
        }
        s.put(5, y, &fit(&name, 25), c, on, None);
        const BAR: i32 = 16;
        let d = (l.percent() as i32 * BAR) / 100;
        for x in 0..BAR {
            let on = x < d;
            if s.color {
                s.put(32 + x, y, "━", if on { colour } else { DIM }, false, None);
            } else {
                s.put(32 + x, y, if on { "#" } else { "-" }, TX, false, None);
            }
        }
        s.right(53, y, &format!("{}%", l.percent()), c, false);
        s.put(55, y, state_words(&l.state), colour, false, None);
    }
    if ask(app, n).is_some() {
        return asked(app, s, n);
    }
    let mut a = Ask::at(if n { 14 } else { 16 }, n);
    if let Some(State::Failed(why)) = app.rows.get(app.msel).map(|r| &r.line.state) {
        a.say(why, OR, false);
    }
    if app.full() {
        let most = format!(
            "{} receivers is the most. No more can be added.",
            many::MOST
        );
        a.say(&most, MU, false);
    }
    // A long reason is cut before the rule above the keys.
    let end = s.h - 2;
    for (y, line, colour, _) in a.lines.iter().filter(|(y, ..)| *y < end) {
        s.put(3, *y, line, *colour, false, None);
    }
}

fn moving(app: &App, s: &mut Surface, n: bool) {
    let send = app.role == Role::Send;
    let keys = move_keys(app);
    frame(
        s,
        if send { "Send" } else { "Receive" },
        &keys,
        false,
        false,
    );
    let lost = app.lost;
    let back = !send;
    let via = app.via_relay;
    let (t, lw, pw, ph) = if n { (8, 18, 8, 13) } else { (7, 28, 12, 19) };
    let (l0, r0) = if n { (2, s.w - 2) } else { (4, s.w - 4) };
    let y0 = t + 4;
    let lx = if back { r0 - lw } else { l0 };
    let px0 = if back { l0 } else { r0 - pw };
    let (x1, x2) = if back { (px0 + pw, lx) } else { (lx + lw, px0) };
    let prog = if app.total == 0 {
        0.0
    } else {
        (app.done as f64 / app.total as f64).clamp(0.0, 1.0)
    };
    // The offer of trust takes the place of the pictures, not of the numbers.
    let trust = app.trust_shown().is_some();
    asked(app, s, n);
    // Nobody was asked about this one: say so, with the stored name.
    if let Some(from) = app.auto_from.as_ref().filter(|_| !trust && !app.ask_stop) {
        let line = format!("Accepted automatically from {from}");
        s.put(3, 4, &shorten(&line, (s.w - 6) as usize), GO, false, None);
    }
    if s.color && !trust {
        let mut x = x1 + 2;
        while x < x2 - 1 {
            s.rect(x, y0 + 6, 2, 1, DIM);
            x += 5;
        }
        if !lost {
            let span = (x2 - x1 + if n { 14 } else { 8 }) as f64;
            let q = if app.calm {
                span * 0.6
            } else {
                (app.age_ms() as f64 / 1000.0 * if n { 14.0 } else { 24.0 }) % span
            };
            s.flying(f64::from(x1 - 22) + q, y0, x1);
            if via && !n {
                s.relay((x1 + x2) / 2 - 7, t, 14, 19);
            }
        }
        s.laptop(lx, t, if n { 10 } else { 20 }, if n { 8 } else { 14 });
        s.phone(px0, t, pw, ph, !lost);
        if lost {
            let m = (x1 + x2) / 2 - 2;
            for (a, b) in [
                (0, 0),
                (1, 1),
                (2, 2),
                (3, 3),
                (4, 4),
                (4, 0),
                (3, 1),
                (1, 3),
                (0, 4),
            ] {
                s.px(m + a, y0 + b, OR);
            }
        }
    }
    if !n {
        s.put(
            if back { r0 - 14 } else { 9 },
            13,
            "This device",
            MU,
            false,
            None,
        );
        // The name the other device gave itself, once it said one. Accepted
        // without a question: the stored name, which it cannot choose.
        let known = app.auto_from.as_deref().or(app.peer.as_deref());
        let other = shorten(known.unwrap_or("Other device"), 20);
        if back {
            s.put(3, 13, &other, MU, false, None);
        } else {
            s.right(r0, 13, &other, MU, false);
        }
    }
    let y = if n { 13 } else { 15 };
    let bw = s.w - 6;
    let d = (prog * f64::from(bw)).round() as i32;
    let pc = format!("{}%", (prog * 100.0).floor() as u32);
    let size_text = size(app.total);
    s.put(
        3,
        y,
        &shorten(
            &name_of(app),
            (bw as usize).saturating_sub(size_text.len() + 2).max(6),
        ),
        TX,
        true,
        None,
    );
    s.right(s.w - 3, y, &size_text, MU, false);
    for i in 0..bw {
        let on = i < d;
        if s.color {
            // A bar of half-height cells, like the design's.
            s.put(
                3 + i,
                y + 1,
                "━",
                if on { if lost { OR } else { GO } } else { DIM },
                false,
                None,
            );
        } else {
            s.put(3 + i, y + 1, if on { "#" } else { "-" }, TX, false, None);
        }
    }
    if app.ask_stop {
        s.put(3, y + 3, "Stop this transfer?", OR, true, None);
        s.put(
            3,
            y + 4,
            &shorten(KEEP, (s.w - 4) as usize),
            MU,
            false,
            None,
        );
    } else if lost {
        s.put(
            3,
            y + 3,
            &format!("Connection lost. Trying again{}", dots(app)),
            OR,
            true,
            None,
        );
        s.put(
            3,
            y + 4,
            &shorten(
                &format!("{pc} is safe. It continues from here."),
                (s.w - 4) as usize,
            ),
            MU,
            false,
            None,
        );
    } else {
        s.put(3, y + 3, &pc, GO, true, None);
        let left = if app.speed > 1.0 && app.total > app.done {
            Some(((app.total - app.done) as f64 / app.speed).ceil() as u64)
        } else {
            None
        };
        let mut line = format!("·  {}/s", size(app.speed as u64));
        if let Some(l) = left {
            line.push_str(&format!("  ·  {} left", clock(l)));
        }
        if !n {
            line.push_str(&format!("  ·  {}", route(app)));
        }
        s.put(8, y + 3, &line, MU, false, None);
        let far = far_apart(app);
        if n {
            let words = match (far, via) {
                (false, _) => route(app),
                (true, true) => NEARBY_RELAY,
                (true, false) => NEARBY_DIRECT,
            };
            s.put(3, y + 4, words, MU, false, None);
        } else if via {
            s.put(
                8,
                y + 4,
                "No direct path. The relay cannot read files.",
                MU,
                false,
                None,
            );
        }
        if let Some(w) = &app.warn {
            s.put(3, y + 5, &shorten(w, (s.w - 4) as usize), OR, false, None);
        }
        // Wide: the row below the numbers, or below the relay's line. A warning
        // in that row comes first.
        let row = if via { y + 5 } else { y + 4 };
        if far && !n && !(app.warn.is_some() && row == y + 5) {
            s.put(
                8,
                row,
                &shorten(NEARBY, (s.w - 9) as usize),
                MU,
                false,
                None,
            );
        }
    }
}

fn done(app: &App, s: &mut Surface, n: bool) {
    let send = app.role == Role::Send;
    frame(
        s,
        if send { "Send" } else { "Receive" },
        &done_keys(app),
        false,
        false,
    );
    let (x, y) = if n { (3, 4) } else { (32, 6) };
    let trust = app.trust_shown().is_some();
    asked(app, s, n);
    if !n && !trust {
        s.spr(sprites::BOX_OPEN, 7, 19);
        s.spr(sprites::CHECK, 13, 11);
    }
    s.put(
        x,
        y,
        if send { "✓ Sent" } else { "✓ Received" },
        GR,
        true,
        None,
    );
    s.put(
        x,
        y + 1,
        if app.received_text.is_some() {
            "The message arrived intact."
        } else {
            "Every file arrived intact."
        },
        TX,
        false,
        None,
    );
    if n && trust {
        // Both have no room there.
        return;
    }
    let (stats, took) = app.finished.clone().unwrap_or_default();
    let room = (s.w - x - 12).max(8) as usize;
    let what = if app.received_text.is_some() {
        "A text message".to_string()
    } else {
        shorten(&name_of(app), room)
    };
    let secs = took.as_secs().max(1);
    let rate = if stats.moved > 0 {
        format!(" · {}/s", size(stats.moved / secs))
    } else {
        String::new()
    };
    let mut rows = vec![
        ("File", what),
        ("Size", size(app.total.max(stats.bytes))),
        ("Time", format!("{}{rate}", clock(took.as_secs()))),
        ("Route", route(app).to_string()),
    ];
    if !send && app.received_text.is_none() {
        rows.push(("Saved", shorten(&path_text(&app.saved), room)));
    }
    if let Some(from) = &app.auto_from {
        rows.push(("From", shorten(from, room)));
        rows.push(("Accepted", "automatically".to_string()));
    }
    for (i, (a, b)) in rows.iter().enumerate() {
        s.put(x, y + 3 + i as i32, a, MU, false, None);
        s.put(x + 10, y + 3 + i as i32, b, TX, false, None);
    }
}

fn problem(app: &App, s: &mut Surface) {
    let t = app
        .trouble
        .clone()
        .unwrap_or(Trouble::Failed(String::new()));
    let (title, lines): (&str, Vec<String>) = match &t {
        Trouble::NotFound => (
            "Device not found",
            vec![
                "Keep srsendd open on the sender,".into(),
                "and check that the link is complete.".into(),
            ],
        ),
        Trouble::BadLink => (
            "That link is not complete",
            vec![
                "Copy the whole link again,".into(),
                "from the first letter to the last.".into(),
            ],
        ),
        Trouble::Busy => (
            "The sender is busy",
            vec![
                "It is sending to another device.".into(),
                "Ask them to free it, then try again.".into(),
            ],
        ),
        Trouble::Released => (
            "The transfer went to another device",
            vec![
                "The sender gave it to someone else.".into(),
                "Ask for a new link if you still need it.".into(),
            ],
        ),
        Trouble::Declined => (
            "The other device declined",
            vec!["Nothing was sent.".into()],
        ),
        Trouble::Damaged => (
            "The files did not check out",
            vec!["Nothing damaged was kept.".into(), "Try again.".into()],
        ),
        Trouble::Failed(m) => ("Something went wrong", wrap(m, (s.w - 6) as usize)),
    };
    let role = if app.role == Role::Recv {
        "Receive"
    } else {
        "Send"
    };
    frame(
        s,
        role,
        &[("Enter", "try again"), ("Esc", "back")],
        false,
        false,
    );
    s.put(3, 6, title, RD, true, None);
    for (i, l) in lines.iter().take(6).enumerate() {
        s.put(3, 8 + i as i32, l, TX, false, None);
    }
}

/// Past transfers, newest first: the day, which way, the name, the size and how it ended.
fn past(app: &App, s: &mut Surface, n: bool) {
    let mut keys = vec![("↑↓", "move"), ("Esc", "back")];
    if app.past_text().is_some() {
        keys.insert(1, ("Enter", "read"));
    }
    frame(s, "History", &keys, false, false);
    if app.past.is_empty() {
        s.put(3, 5, "No transfers yet.", MU, false, None);
        return;
    }
    let rows = (s.h - 8).max(1) as usize;
    let top = app.psel / rows * rows;
    for (row, p) in app.past.iter().skip(top).take(rows).enumerate() {
        let y = 5 + row as i32;
        let on = top + row == app.psel;
        if on {
            s.put(1, y, "▸", GO, false, None);
        }
        let day = super::history::day(p.when);
        // The narrow screen has no room for the year.
        s.put(3, y, if n { &day[5..] } else { &day }, MU, false, None);
        let x = if n { 9 } else { 14 };
        s.put(x, y, if p.sent { "↑" } else { "↓" }, GO, false, None);
        // "done, automatic from <name>": the narrow screen has room for the mark only.
        let result = match p.result.split_once(", automatic") {
            Some((how, _)) if n => format!("{how}, auto"),
            _ => shorten(&p.result, 48),
        };
        let end = format!("{}  {}", size(p.bytes), result);
        let more = if p.more > 0 {
            format!(" +{}", p.more)
        } else {
            String::new()
        };
        let room = (s.w - x - 5 - end.chars().count() as i32).max(4) as usize;
        let name = srsendd_proto::name::escape(&p.name, false);
        s.put(
            x + 2,
            y,
            &shorten(&format!("{name}{more}"), room),
            if on { TX } else { MU },
            on,
            None,
        );
        s.right(s.w - 2, y, &end, MU, false);
    }
}

fn settings(app: &App, s: &mut Surface, n: bool) {
    frame(
        s,
        "Settings",
        &[("↑↓", "choose"), ("Enter", "change"), ("Esc", "back")],
        false,
        false,
    );
    let st = 1;
    let y0 = settings_top(n);
    let dir = if n {
        super::settings::leaf(&app.settings.dir)
    } else {
        path_text(&app.settings.dir)
    };
    let items = [
        ("Save files to", dir),
        ("Device name", app.settings.device_name()),
        (
            "Connection",
            if app.settings.same_network {
                "Same network"
            } else {
                "Automatic"
            }
            .to_string(),
        ),
        (
            "Colours",
            if app.settings.color { "On" } else { "Off" }.to_string(),
        ),
        (
            "Mouse",
            if app.settings.mouse { "On" } else { "Off" }.to_string(),
        ),
        (
            "Updates",
            match &app.update {
                Update::Idle => "Check now".to_string(),
                Update::Checking => "Checking".to_string(),
                Update::Said(Ok(Found::Current)) => "Up to date".to_string(),
                Update::Said(Ok(Found::Newer(v))) => format!("{v} is out"),
                Update::Said(Err(_)) => "No answer".to_string(),
            },
        ),
        (
            "History",
            if app.settings.history { "On" } else { "Off" }.to_string(),
        ),
        (
            "Clear history",
            if app.cleared { "Done" } else { "" }.to_string(),
        ),
        (
            "Trusted devices",
            match app.trusted.len() {
                0 => "None".to_string(),
                n => n.to_string(),
            },
        ),
    ];
    for (i, (a, b)) in items.iter().enumerate() {
        let on = i == app.ssel;
        let y = y0 + i as i32 * st;
        // While a row is typed in, the field takes the place of the rows under it.
        if (app.editing_dir || app.editing_name) && !on {
            continue;
        }
        if on {
            s.put(3, y, "▸", GO, false, None);
        }
        s.put(5, y, a, if on { GO } else { TX }, true, None);
        if (i == 0 && app.editing_dir) || (i == 1 && app.editing_name) {
            continue;
        }
        let b = shorten(b, (s.w - 5 - 5 - a.len() as i32 - 2).max(6) as usize);
        s.right(s.w - 5, y, &b, if on { TX } else { MU }, false);
        s.put(s.w - 4, y, "›", if on { GO } else { DIM }, false, None);
    }
    // The narrow screen has no empty rows to give away.
    let gap = if n { 0 } else { 1 };
    let q = y0 + SETTINGS as i32 + gap;
    if app.editing_dir {
        field(s, app, y0 + 1);
        s.put(
            5,
            q,
            "Type or paste a folder, then press Enter.",
            MU,
            false,
            None,
        );
        if let Some(note) = &app.notice {
            s.put(5, q + 1, note, RD, false, None);
        }
    } else if app.editing_name {
        field(s, app, y0 + st + 1);
        s.put(
            5,
            q,
            &shorten(
                "Type a name, then press Enter. Empty: the default.",
                (s.w - 5) as usize,
            ),
            MU,
            false,
            None,
        );
    } else {
        // What the update check said, and under the line what to do about it.
        let (said, more) = match &app.update {
            Update::Idle => ("Asks GitHub once. Installs nothing.".to_string(), None),
            Update::Checking => ("Asking github.com.".to_string(), None),
            Update::Said(Ok(Found::Current)) => (
                format!("srsendd {} is the newest version.", crate::update::MINE),
                None,
            ),
            Update::Said(Ok(Found::Newer(v))) => (
                format!("Version {v} is out. To install it, run:"),
                Some(format!(
                    "{}\n{}",
                    crate::update::INSTALL,
                    crate::update::notes(v)
                )),
            ),
            Update::Said(Err(why)) => ("No answer.".to_string(), Some(why.clone())),
        };
        let hint = [
            "Where received files go.",
            "What the other device sees. Not your own name.",
            "Automatic, or same network only.",
            "Turn off for a plain screen.",
            "Off: select text as usual.",
            said.as_str(),
            "Past transfers: names and sizes, never a ticket.",
            "Deletes the list of past transfers.",
            "No code to compare under Nearby.",
        ][app.ssel];
        s.put(5, q, &shorten(hint, (s.w - 5) as usize), MU, false, None);
        // The rows under it. The narrow screen has no room for a line above them.
        let under = q + 1 + 2 * gap;
        if !n {
            s.rule(3, q + 1 + gap, s.w - 6);
        }
        if let Some(more) = more.filter(|_| app.ssel == 5) {
            let width = (s.w - 8).max(8) as usize;
            for (i, line) in more
                .lines()
                .flat_map(|l| wrap(l, width))
                .take(6)
                .enumerate()
            {
                s.put(3, under + i as i32, &line, TX, false, None);
            }
            return;
        }
        let rows = [
            ("Website", "srsendd.com"),
            (
                "Source",
                if n {
                    "Sentrix-Group/srsendd"
                } else {
                    "github.com/Sentrix-Group/srsendd"
                },
            ),
            ("Made by", "Sentrix Group"),
            ("Licence", "MIT or Apache-2.0"),
        ];
        for (i, (a, b)) in rows.iter().enumerate() {
            let y = under + i as i32;
            s.put(3, y, a, MU, false, None);
            s.put(
                if n { 15 } else { 17 },
                y,
                b,
                if *a == "Made by" { GO } else { TX },
                false,
                None,
            );
        }
    }
}
