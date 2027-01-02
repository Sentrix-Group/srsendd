//! The screens in a test terminal of every size the design covers, and the
//! keys and pastes that move between them.

use std::time::Duration;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::style::Color;
use srsendd_core::nearby::{Device, PairSecret};
use srsendd_core::{Done, Event, Path, Summary, TopEntry};

use super::many::{Act, MOST, State, Which};
use super::near::{Found, Near, Say};
use super::pixels::Depth;
use super::render;
use super::settings::Settings;
use super::state::{App, Pick, Role, Screen, Trouble};
use super::trusted::{self, Offer, Step, Trusted};

const SIZES: [(u16, u16); 3] = [(40, 20), (80, 24), (120, 40)];
const TICKET: &str = "srs2endpointaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

fn app(color: bool) -> App {
    let mut a = App::new(
        Settings {
            dir: "/home/me/Downloads".into(),
            same_network: false,
            color,
            name: None,
            mouse: true,
            history: true,
        },
        !color,
    );
    a.calm = true;
    a.config = None;
    a
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn draw(a: &App, w: u16, h: u16) -> Terminal<TestBackend> {
    let mut t = Terminal::new(TestBackend::new(w, h)).unwrap();
    t.draw(|f| render(a, f.area(), f.buffer_mut(), Depth::True))
        .unwrap();
    t
}

/// The text of the screen, one string per row.
fn rows(t: &Terminal<TestBackend>) -> Vec<String> {
    let buf = t.backend().buffer();
    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect()
}

fn text(a: &App, w: u16, h: u16) -> String {
    rows(&draw(a, w, h)).join("\n")
}

fn device(n: u8, name: &str) -> Device {
    Device {
        id: format!("id{n}"),
        name: name.into(),
    }
}

fn trusted(name: &str, n: u8) -> Trusted {
    Trusted {
        name: name.into(),
        added: 1_798_416_000,
        auto_accept: false,
        secret: PairSecret::from_bytes([n; 32]),
    }
}

fn summary() -> Summary {
    Summary {
        files: 14,
        bytes: 68_400_000,
        text: false,
        top: vec![
            TopEntry {
                name: "holiday.zip".into(),
                folder: false,
                files: 1,
                bytes: 60_000_000,
            },
            TopEntry {
                name: "notes".into(),
                folder: true,
                files: 12,
                bytes: 8_400_000,
            },
            TopEntry {
                name: "readme.txt".into(),
                folder: false,
                files: 1,
                bytes: 2_100,
            },
        ],
        listing: Vec::new(),
    }
}

fn at(screen: Screen) -> App {
    let mut a = app(true);
    a.summary = summary();
    a.total = a.summary.bytes;
    a.names = vec!["holiday.zip".into()];
    match screen {
        Screen::Link => {
            a.role = Role::Send;
            a.ticket = Some(TICKET.into());
        }
        Screen::Nearby => {
            a.role = Role::Send;
            a.ticket = Some(TICKET.into());
            a.nearby.devices = vec![device(1, "Google Pixel 8"), device(2, "Mac")];
        }
        Screen::Trusted => a.trusted = vec![trusted("Google Pixel 8", 1), trusted("", 2)],
        Screen::Move => {
            a.role = Role::Send;
            a.accepted = true;
            a.direct = true;
            a.done = a.total / 2;
            a.speed = 23_000_000.0;
        }
        Screen::Done => {
            a.role = Role::Recv;
            a.saved = "/home/me/Downloads".into();
            a.finished = Some((
                Done {
                    files: 14,
                    bytes: a.total,
                    moved: a.total,
                },
                Duration::from_secs(3),
            ));
            a.direct = true;
        }
        Screen::Problem => {
            // Not found, a bad link, busy and released all happen to a receiver.
            a.role = Role::Recv;
            a.trouble = Some(Trouble::NotFound);
        }
        Screen::Send | Screen::Recv => a.input = "/tmp/holiday.zip".into(),
        _ => {}
    }
    a.screen = screen;
    a
}

const ALL: [Screen; 15] = [
    Screen::Home,
    Screen::Send,
    Screen::Link,
    Screen::Nearby,
    Screen::Recv,
    Screen::Contact,
    Screen::Offer,
    Screen::Move,
    Screen::Many,
    Screen::Done,
    Screen::Problem,
    Screen::Settings,
    Screen::Trusted,
    Screen::History,
    Screen::Text,
];

#[test]
fn every_screen_draws_at_every_size_with_and_without_colour() {
    for screen in ALL {
        for (w, h) in SIZES {
            for color in [true, false] {
                let mut a = at(screen);
                a.settings.color = color;
                let shown = text(&a, w, h);
                assert!(
                    shown.contains("srsendd") || screen == Screen::Home,
                    "{screen:?} {w}x{h}\n{shown}"
                );
                // The key bar is under a rule, and the next screens' keys are named in it.
                let bar = rows(&draw(&a, w, h))
                    .into_iter()
                    .rev()
                    .find(|r| !r.trim().is_empty())
                    .unwrap();
                assert!(
                    bar.contains("Esc")
                        || bar.contains("quit")
                        || bar.contains("Enter")
                        || bar.contains("Y "),
                    "{screen:?} {w}x{h}: no keys\n{shown}"
                );
            }
        }
    }
}

#[test]
fn a_terminal_that_is_too_small_is_asked_to_grow() {
    let shown = text(&at(Screen::Home), 30, 10);
    assert!(shown.contains("Enlarge the window"), "{shown}");
}

#[test]
fn the_home_screen_says_what_it_does() {
    let shown = text(&at(Screen::Home), 80, 24);
    for word in ["Send", "Receive", "Settings", "choose", "open", "quit"] {
        assert!(shown.contains(word), "{word}\n{shown}");
    }
    assert!(text(&at(Screen::Home), 40, 20).contains("Files straight to any device"));
}

#[test]
fn the_whole_link_is_on_the_send_screen_in_every_size() {
    for (w, h) in SIZES {
        let a = at(Screen::Link);
        let link = a.link().unwrap();
        let shown = rows(&draw(&a, w, h));
        // The link is wrapped over rows; put the rows back together.
        let joined: String = shown
            .iter()
            .map(|r| r.replace('▀', "").trim().to_string())
            .collect::<Vec<_>>()
            .join("");
        let pos = joined.find("https://srsendd.com/r/#");
        assert!(pos.is_some(), "{w}x{h}\n{}", shown.join("\n"));
        // The ticket of this test is 244 characters: the whole link is on every size, also 40x20.
        assert!(joined.contains(&link), "{w}x{h}\n{}", shown.join("\n"));
    }
}

/// What a scanner reads from the cells of a drawn screen: the upper and lower
/// half of each cell are pixels.
fn scan(t: &Terminal<TestBackend>) -> Option<String> {
    let buf = t.backend().buffer();
    let light = |c: Color| match c {
        Color::Rgb(r, g, b) => u32::from(r) + u32::from(g) + u32::from(b) > 3 * 128,
        _ => false,
    };
    let (width, height) = (
        usize::from(buf.area.width),
        usize::from(buf.area.height) * 2,
    );
    // What is not code is the dark ground of the terminal, so the code has only its own quiet zone.
    let mut px = vec![0u8; width * height];
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            let cell = &buf[(x, y)];
            if cell.symbol() == "▀" {
                let at = usize::from(y) * 2 * width + usize::from(x);
                px[at] = if light(cell.fg) { 255 } else { 0 };
                px[at + width] = if light(cell.bg) { 255 } else { 0 };
            }
        }
    }
    // A scanner wants more than one pixel a module.
    let k = 4;
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(width * k, height * k, |x, y| {
        px[(y / k) * width + x / k]
    });
    let grids = img.detect_grids();
    (grids.len() == 1).then(|| grids[0].decode().unwrap().1)
}

/// The Send screen of a sender with our relays and these addresses. All made up.
fn link_from(addrs: &[&str]) -> App {
    let mut a = at(Screen::Link);
    a.ticket = Some(srsendd_proto::ticket::encode(
        &srsendd_proto::ticket::Address {
            id: core::array::from_fn(|i| (i * 37 + 11) as u8),
            addrs: addrs.iter().map(|a| a.parse().unwrap()).collect(),
            relays: srsendd_proto::ticket::DEFAULT_RELAYS
                .iter()
                .map(|r| r.to_string())
                .collect(),
        },
    ));
    a
}

#[test]
fn the_qr_code_scans_in_small_windows_too() {
    let two = ["192.0.2.10:51000", "198.51.100.7:51000"];
    let four = [&two[..], &["203.0.113.9:51000", "[2001:db8::7]:51000"]].concat();
    // The first size of Windows Terminal, the classic 80 by 24, and a narrow one.
    for (addrs, w, h) in [
        (&two[..], 120, 40),
        (&two[..], 120, 30),
        (&two[..], 100, 28),
        (&two[..], 80, 24),
        (&two[..], 60, 34),
        (&two[..], 45, 32),
        (&four[..], 120, 30),
    ] {
        let a = link_from(addrs);
        let link = a.link().unwrap();
        let t = draw(&a, w, h);
        let shown = rows(&t).join("\n");
        let read = scan(&t).unwrap_or_else(|| panic!("no code at {w}x{h}\n{shown}"));
        // Perhaps in capitals, which is the same ticket to every version.
        let ticket = |l: &str| match srsendd_proto::ticket::parse(l.split_once('#').unwrap().1) {
            Ok(srsendd_proto::ticket::Parsed::Current(address)) => address,
            other => panic!("{other:?}"),
        };
        assert_eq!(ticket(&read), ticket(&link), "{w}x{h}");
        assert!(read.starts_with("https://srsendd.com/r/#srs2endpoint"));
        assert!(shown.contains("Scan the code"), "{shown}");
        assert!(shown.contains("copy link"), "{shown}");
        assert!(shown.contains("Waiting for the other device"), "{shown}");
        // The link is whole, or it says how to get it.
        let whole: String = rows(&t)
            .iter()
            .map(|r| r.replace('▀', "").trim().to_string())
            .collect();
        assert!(
            whole.contains(&link) || shown.contains("press c to copy"),
            "{w}x{h}\n{shown}"
        );
    }
    // Too small for any code.
    assert!(scan(&draw(&link_from(&two), 80, 20)).is_none());
    assert!(text(&link_from(&two), 80, 20).contains("Enlarge the window for a QR code."));
}

#[test]
fn a_large_window_keeps_the_easiest_code() {
    let a = at(Screen::Link);
    let link = a.link().unwrap();
    let side = crate::qr::columns(&link).unwrap() as u16;
    let t = draw(&a, side + 50, side / 2 + 8);
    assert_eq!(scan(&t).as_deref(), Some(link.as_str()));
}

#[test]
fn names_and_text_from_the_other_side_cannot_act_on_the_terminal() {
    let mut a = at(Screen::Offer);
    a.summary.top[0].name = "evil\x1b[2J\x1b]0;x\x07\r\nname".into();
    a.summary.listing = vec![("a\u{202e}b\x1b[31m".into(), 5)];
    let t = draw(&a, 80, 24);
    for row in rows(&t) {
        assert!(!row.chars().any(|c| c.is_control()), "{row:?}");
    }
    let mut a = at(Screen::Text);
    a.reading = "hello\x1b[2J\x07\r\nnext\u{202e}line".into();
    for row in rows(&draw(&a, 80, 24)) {
        assert!(!row.chars().any(|c| c.is_control()), "{row:?}");
        assert!(!row.contains('\u{202e}'), "{row:?}");
    }
}

#[test]
fn with_colour_off_the_screen_has_no_colours_at_all() {
    for screen in ALL {
        let mut a = at(screen);
        a.settings.color = false;
        let t = draw(&a, 80, 24);
        let buf = t.backend().buffer();
        for y in 0..24 {
            for x in 0..80 {
                let c = &buf[(x, y)];
                assert!(
                    c.fg == Color::Reset && c.bg == Color::Reset,
                    "{screen:?} {x},{y} {:?}",
                    c
                );
            }
        }
    }
}

#[test]
fn indexed_colours_are_used_when_the_terminal_has_no_truecolor() {
    let a = at(Screen::Home);
    let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
    t.draw(|f| render(&a, f.area(), f.buffer_mut(), Depth::Indexed))
        .unwrap();
    let buf = t.backend().buffer();
    assert!(
        buf.content
            .iter()
            .all(|c| !matches!(c.fg, Color::Rgb(..)) && !matches!(c.bg, Color::Rgb(..)))
    );
}

#[test]
fn keys_walk_through_the_home_screen_and_the_settings() {
    let mut a = app(true);
    a.on_key(key(KeyCode::Down));
    assert_eq!(a.sel, 1);
    a.on_key(key(KeyCode::Enter));
    assert_eq!(a.screen, Screen::Recv);
    a.on_key(key(KeyCode::Esc));
    assert_eq!(a.screen, Screen::Home);
    a.on_key(key(KeyCode::Char('3')));
    assert_eq!(a.screen, Screen::Settings);
    a.on_key(key(KeyCode::Down));
    a.on_key(key(KeyCode::Down));
    a.on_key(key(KeyCode::Enter));
    assert!(a.settings.same_network);
    a.on_key(key(KeyCode::Esc));
    a.on_key(key(KeyCode::Char('q')));
    assert!(a.quit);
}

/// The name the other side sees: the kind of computer until one is typed,
/// at most 32 characters on one line, and the default again when emptied.
#[test]
fn the_device_name_is_set_in_the_settings() {
    let mut a = app(true);
    a.on_key(key(KeyCode::Char('3')));
    assert!(text(&a, 80, 24).contains(srsendd_core::device_name()));
    a.on_key(key(KeyCode::Down));
    a.on_key(key(KeyCode::Enter));
    assert!(a.editing_name);
    for c in "The  desk".chars().chain("x".repeat(40).chars()) {
        a.on_key(key(KeyCode::Char(c)));
    }
    assert_eq!(a.input.chars().count(), 32);
    a.on_key(key(KeyCode::Enter));
    assert!(!a.editing_name);
    let kept = format!("The desk{}", "x".repeat(23));
    assert_eq!(a.settings.name.as_deref(), Some(kept.as_str()));
    assert_eq!(a.settings.device_name(), kept);
    assert!(text(&a, 80, 24).contains(&kept));
    // Esc leaves the name as it was.
    a.on_key(key(KeyCode::Enter));
    a.on_key(key(KeyCode::Backspace));
    a.on_key(key(KeyCode::Esc));
    assert_eq!(a.screen, Screen::Settings);
    assert_eq!(a.settings.name.as_deref(), Some(kept.as_str()));
    // Emptied: the kind of computer again.
    a.on_key(key(KeyCode::Enter));
    for _ in 0..40 {
        a.on_key(key(KeyCode::Backspace));
    }
    a.on_key(key(KeyCode::Enter));
    assert_eq!(a.settings.name, None);
    assert_eq!(a.settings.device_name(), srsendd_core::device_name());
}

/// The name of the other device is on the question and under its picture,
/// whole when it is the longest there can be, and it cannot act on the terminal.
#[test]
fn the_other_device_is_named_on_the_offer_and_while_it_moves() {
    let longest = "W".repeat(32);
    for (w, h, shown) in [
        (80, 24, format!("From {longest}")),
        (60, 20, longest.clone()),
    ] {
        let mut a = at(Screen::Offer);
        assert!(!text(&a, w, h).contains("From "), "{w}x{h}");
        a.on_event(Event::Peer {
            name: longest.clone(),
        });
        assert!(
            text(&a, w, h).contains(&shown),
            "{w}x{h}: {}",
            text(&a, w, h)
        );
        a.on_event(Event::Peer { name: "Mac".into() });
        assert!(text(&a, w, h).contains("From Mac"), "{w}x{h}");
    }
    let mut a = at(Screen::Move);
    assert!(text(&a, 80, 24).contains("Other device"));
    a.on_event(Event::Peer {
        name: "Google Pixel 8".into(),
    });
    let t = text(&a, 80, 24);
    assert!(
        t.contains("Google Pixel 8") && !t.contains("Other device"),
        "{t}"
    );
    let mut a = at(Screen::Offer);
    a.on_event(Event::Peer {
        name: "evil\x1b[2J\u{202e}\r\nname".into(),
    });
    assert_eq!(a.peer.as_deref(), Some("evil[2J name"));
    for row in rows(&draw(&a, 80, 24)) {
        assert!(
            !row.chars().any(|c| c.is_control() || c == '\u{202e}'),
            "{row:?}"
        );
    }
}

#[test]
fn a_release_event_does_nothing_and_ctrl_c_leaves_from_the_home_screen() {
    let mut a = app(true);
    let mut release = key(KeyCode::Char('q'));
    release.kind = KeyEventKind::Release;
    a.on_key(release);
    assert!(!a.quit);
    a.on_key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(a.quit);
}

#[test]
fn a_paste_goes_into_the_field_as_one_line() {
    let mut a = app(true);
    a.on_key(key(KeyCode::Enter));
    assert_eq!(a.screen, Screen::Send);
    a.on_paste("\"/tmp/a b.txt\" /tmp/c.txt\r\n");
    assert_eq!(a.input, "\"/tmp/a b.txt\" /tmp/c.txt");
    a.on_key(key(KeyCode::Tab));
    assert!(a.text_mode && a.input.is_empty());
}

#[test]
fn a_file_that_does_not_exist_is_said_so_and_nothing_starts() {
    let mut a = app(true);
    a.on_key(key(KeyCode::Enter));
    a.on_paste("/no/such/file-xyz.bin");
    a.on_key(key(KeyCode::Enter));
    assert_eq!(a.screen, Screen::Send);
    assert!(a.notice.as_deref().is_some_and(|n| n.contains("Not found")));
    assert!(a.start.is_none());
}

#[test]
fn offers_are_answered_and_asking_to_stop_needs_a_yes() {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut a = app(true);
    a.on_event(srsendd_core::Event::Offer {
        summary: summary(),
        reply: tx,
    });
    assert_eq!(a.screen, Screen::Offer);
    a.on_key(key(KeyCode::Char('n')));
    assert_eq!(a.screen, Screen::Home);
    assert_eq!(rx.blocking_recv(), Ok(false));
    // On the move screen Esc asks first.
    let mut a = at(Screen::Move);
    a.on_key(key(KeyCode::Esc));
    assert!(a.ask_stop);
    assert!(text(&a, 80, 24).contains("Stop this transfer?"));
    a.on_key(key(KeyCode::Char('n')));
    assert!(!a.ask_stop && a.screen == Screen::Move);
}

#[test]
fn lost_connection_and_relay_routes_are_shown() {
    let mut a = at(Screen::Move);
    a.lost = true;
    assert!(text(&a, 80, 24).contains("Connection lost. Trying again"));
    let mut a = at(Screen::Move);
    a.direct = false;
    a.via_relay = true;
    let shown = text(&a, 80, 24);
    assert!(
        shown.contains("  ·  relay") && shown.contains("The relay cannot read files"),
        "{shown}"
    );
    a.via_relay = false;
    a.direct = true;
    for (local, name) in [
        (true, "direct · same network"),
        (false, "direct · internet"),
    ] {
        a.peer_local = local;
        for (w, h) in [(80, 24), (40, 24)] {
            let shown = text(&a, w, h);
            assert!(shown.contains(name), "{shown}");
        }
    }
}

/// Issue #112: two people next to each other on different networks are told
/// that there is a faster way. On one network they are not.
#[test]
fn a_path_that_leaves_the_network_suggests_the_same_wifi() {
    const HINT: &str = "the same Wi-Fi";
    let moving = || {
        let mut a = at(Screen::Move);
        a.direct = false;
        a
    };
    // Nothing is known about the path yet.
    let a = moving();
    assert!(!text(&a, 80, 24).contains(HINT));
    // Through a relay, next to the relay's own line.
    let mut a = moving();
    a.on_event(Event::Path(Path::Relay));
    let shown = text(&a, 80, 24);
    assert!(
        shown.contains("and the same Wi-Fi, much faster.")
            && shown.contains("The relay cannot read files"),
        "{shown}"
    );
    // A narrow screen has one row for it, in fewer words.
    let small = text(&a, 40, 20);
    assert!(
        small.contains("Relay. Close by? Use the same Wi-Fi."),
        "{small}"
    );
    // Direct, and where the other device is has not been told yet.
    let mut a = moving();
    a.on_event(Event::Path(Path::Direct));
    assert!(!text(&a, 80, 24).contains(HINT));
    // Direct over the internet.
    a.on_event(Event::PeerNetwork { local: false });
    let shown = text(&a, 80, 24);
    assert!(
        shown.contains("and the same Wi-Fi, much faster."),
        "{shown}"
    );
    let small = text(&a, 40, 20);
    assert!(
        small.contains("Close by? Use the same Wi-Fi.") && !small.contains("Relay."),
        "{small}"
    );
    // Direct on the same network: never.
    let mut a = moving();
    a.on_event(Event::Path(Path::Direct));
    a.on_event(Event::PeerNetwork { local: true });
    assert!(!text(&a, 80, 24).contains(HINT));
    assert!(!text(&a, 40, 20).contains(HINT));
    // A path that changes forgets where the old one went.
    a.on_event(Event::PeerNetwork { local: false });
    a.on_event(Event::Path(Path::Direct));
    assert!(!text(&a, 80, 24).contains(HINT));
    // A warning has the row first.
    let mut a = moving();
    a.on_event(Event::Path(Path::Relay));
    a.warn = Some("a warning".into());
    let shown = text(&a, 80, 24);
    assert!(
        shown.contains("a warning") && !shown.contains(HINT),
        "{shown}"
    );
}

#[test]
fn problems_have_their_own_words() {
    for (t, word) in [
        (Trouble::NotFound, "Device not found"),
        (Trouble::BadLink, "not complete"),
        (Trouble::Busy, "sending to another device"),
        (Trouble::Released, "gave it to someone else"),
        (Trouble::Declined, "declined"),
        (Trouble::Damaged, "did not check out"),
        (Trouble::Failed("boom".into()), "boom"),
    ] {
        let mut a = at(Screen::Problem);
        a.trouble = Some(t);
        let shown = text(&a, 80, 24);
        assert!(shown.contains(word), "{word}\n{shown}");
    }
}

#[test]
fn a_problem_is_titled_by_who_has_it() {
    let crumb = |a: &App| {
        text(a, 80, 24)
            .lines()
            .nth(2)
            .unwrap_or_default()
            .replace('▀', "")
            .trim()
            .to_string()
    };
    for t in [
        Trouble::NotFound,
        Trouble::BadLink,
        Trouble::Busy,
        Trouble::Released,
    ] {
        let mut a = at(Screen::Problem);
        a.trouble = Some(t);
        assert_eq!(crumb(&a), "Receive");
    }
    let mut a = at(Screen::Problem);
    a.role = Role::Send;
    a.trouble = Some(Trouble::Declined);
    assert_eq!(crumb(&a), "Send");
}

#[test]
fn a_big_terminal_is_all_the_background_colour() {
    let mut a = at(Screen::Home);
    a.settings.color = true;
    let t = draw(&a, 200, 60);
    let buf = t.backend().buffer();
    let ground = ratatui::style::Color::Rgb(0x0B, 0x0B, 0x0B);
    for (x, y) in [
        (0, 0),
        (199, 0),
        (0, 59),
        (199, 59),
        (3, 30),
        (196, 30),
        (100, 2),
        (100, 57),
    ] {
        assert_eq!(buf[(x, y)].bg, ground, "cell {x},{y}");
    }
    // Without colour the terminal keeps its own background.
    a.settings.color = false;
    let t = draw(&a, 200, 60);
    assert_eq!(
        t.backend().buffer()[(0, 0)].bg,
        ratatui::style::Color::Reset
    );
}

/// Writes every screen as a file of cells, for the pictures in the pull request:
/// `SRSENDD_TUI_DUMP=dir cargo test -p srsendd dump_screens -- --ignored`.
#[test]
#[ignore]
fn dump_screens() {
    let Some(dir) = std::env::var_os("SRSENDD_TUI_DUMP") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let link = at(Screen::Link).link().unwrap();
    let side = crate::qr::columns(&link).unwrap() as u16;
    let mut sizes = SIZES.to_vec();
    sizes.push((side + 50, side / 2 + 8));
    for screen in ALL {
        for &(w, h) in &sizes {
            for color in [true, false] {
                let mut a = at(screen);
                a.settings.color = color;
                a.calm = true;
                if screen == Screen::Move && w == 80 {
                    a.via_relay = true;
                    a.direct = false;
                }
                let t = draw(&a, w, h);
                let buf = t.backend().buffer();
                let mut out = format!("{w} {h}\n");
                for y in 0..h {
                    for x in 0..w {
                        let c = &buf[(x, y)];
                        let col = |c: Color| match c {
                            Color::Rgb(r, g, b) => format!("{r:02x}{g:02x}{b:02x}"),
                            _ => "-".to_string(),
                        };
                        let bold = c.modifier.contains(ratatui::style::Modifier::BOLD) as u8;
                        let rev = c.modifier.contains(ratatui::style::Modifier::REVERSED) as u8;
                        out.push_str(&format!(
                            "{}\t{}\t{}\t{bold}{rev}\n",
                            c.symbol().replace('\n', " "),
                            col(c.fg),
                            col(c.bg)
                        ));
                    }
                }
                std::fs::write(
                    dir.join(format!(
                        "{screen:?}-{w}x{h}-{}.cells",
                        if color { "color" } else { "plain" }
                    )),
                    out,
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn wide_characters_keep_the_columns_in_place() {
    let mut a = at(Screen::Offer);
    a.summary.top[0].name = "日本語のファイル.txt".into();
    let shown = rows(&draw(&a, 80, 24));
    let line = shown
        .iter()
        .find(|r| r.replace(' ', "").contains("日本語"))
        .unwrap_or_else(|| panic!("the name\n{}", shown.join("\n")));
    // The size on the right of the same row is still at its column (56 is the right edge).
    // Skipped cells show as spaces in the test terminal, so only the end is compared.
    let at = line.chars().position(|c| c == '6').unwrap();
    assert_eq!(
        &line.chars().skip(at).take(7).collect::<String>(),
        "60.0 MB",
        "{line}"
    );
}

#[test]
fn a_sender_that_was_tried_by_another_device_can_free_the_transfer() {
    let mut a = at(Screen::Link);
    assert!(!text(&a, 80, 24).contains("Another device tried"));
    a.on_event(srsendd_core::Event::OtherDeviceTried);
    let shown = text(&a, 80, 24);
    assert!(
        shown.contains("Another device tried") && shown.contains("free it"),
        "{shown}"
    );
    let small = text(&a, 40, 20);
    assert!(small.contains("Another device tried"), "{small}");
}

fn ctrl_c() -> KeyEvent {
    KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)
}

#[test]
fn esc_on_the_link_screen_with_no_receiver_stops_at_once_and_goes_home() {
    let mut a = at(Screen::Link);
    let stopped = a.hold_a_transfer();
    a.on_key(key(KeyCode::Esc));
    assert!(!a.ask_stop, "nobody is connected: no question");
    assert!(*stopped.borrow(), "the transfer was asked to stop");
    assert!(!text(&a, 80, 24).contains("Stop this transfer?"));
    // The transfer ends, and with it the link.
    a.finished(Err(srsendd_core::Error::Cancelled));
    assert_eq!(a.screen, Screen::Home);
}

#[test]
fn esc_on_the_link_screen_with_a_receiver_asks_and_shows_the_question() {
    let mut a = at(Screen::Link);
    let stopped = a.hold_a_transfer();
    a.on_event(srsendd_core::Event::Connected);
    a.on_key(key(KeyCode::Esc));
    assert!(a.ask_stop && !*stopped.borrow());
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(shown.contains("Stop this transfer?"), "{w}x{h}: {shown}");
        assert!(
            shown.contains("yes, stop") && shown.contains("no, go on"),
            "{w}x{h}: {shown}"
        );
    }
    // N goes back to the link.
    a.on_key(key(KeyCode::Char('n')));
    assert!(!a.ask_stop && a.screen == Screen::Link && !*stopped.borrow());
    let shown = text(&a, 80, 24);
    assert!(!shown.contains("Stop this transfer?") && shown.contains("copy link"));
    // Esc on the question goes back as well.
    a.on_key(key(KeyCode::Esc));
    a.on_key(key(KeyCode::Esc));
    assert!(!a.ask_stop && a.screen == Screen::Link && !*stopped.borrow());
    // Y stops.
    a.on_key(key(KeyCode::Esc));
    a.on_key(key(KeyCode::Char('y')));
    assert!(!a.ask_stop && *stopped.borrow());
    a.finished(Err(srsendd_core::Error::Cancelled));
    assert_eq!(a.screen, Screen::Home);
}

#[test]
fn an_offer_does_not_change_what_y_means_while_the_stop_question_is_open() {
    let mut a = at(Screen::Contact);
    let stopped = a.hold_a_transfer();
    a.on_key(key(KeyCode::Esc));
    assert!(a.ask_stop);
    let (reply, mut answer) = tokio::sync::oneshot::channel();
    a.on_event(srsendd_core::Event::Offer {
        summary: srsendd_core::Summary::default(),
        reply,
    });
    assert!(a.ask_stop && a.screen == Screen::Offer);
    a.on_key(key(KeyCode::Char('y')));
    assert!(*stopped.borrow(), "the transfer was asked to stop");
    assert!(!matches!(answer.try_recv(), Ok(true)), "nothing accepted");
}

#[test]
fn ctrl_c_on_the_offer_screen_shows_the_question() {
    let mut a = at(Screen::Offer);
    let stopped = a.hold_a_transfer();
    let (reply, mut answer) = tokio::sync::oneshot::channel();
    a.offer_reply = Some(reply);
    a.on_key(ctrl_c());
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(shown.contains("Stop this transfer?"), "{w}x{h}: {shown}");
        assert!(shown.contains("yes, stop"), "{w}x{h}: {shown}");
        assert!(
            !shown.to_lowercase().contains("accept these")
                && !shown.contains("Y  Accept")
                && !shown.contains("decline"),
            "{w}x{h}: {shown}"
        );
    }
    // N goes back to the offer, and Y accepts it then.
    a.on_key(key(KeyCode::Char('n')));
    assert!(text(&a, 80, 24).contains("Accept these files?"));
    a.on_key(key(KeyCode::Char('y')));
    assert!(matches!(answer.try_recv(), Ok(true)) && !*stopped.borrow());
}

#[test]
fn the_stop_question_stays_when_the_receiver_accepts() {
    let mut a = at(Screen::Link);
    let stopped = a.hold_a_transfer();
    a.on_event(srsendd_core::Event::Connected);
    a.on_key(key(KeyCode::Esc));
    a.on_event(srsendd_core::Event::Accepted { resumed: 0 });
    assert!(a.ask_stop && a.screen == Screen::Move);
    a.on_key(key(KeyCode::Char('y')));
    assert!(*stopped.borrow());
}

#[test]
fn esc_on_the_link_screen_after_the_receiver_left_stops_at_once() {
    let mut a = at(Screen::Link);
    let stopped = a.hold_a_transfer();
    a.on_event(srsendd_core::Event::Connected);
    a.on_event(srsendd_core::Event::Left);
    a.on_key(key(KeyCode::Esc));
    assert!(!a.ask_stop, "nobody is connected any more: no question");
    assert!(*stopped.borrow(), "the transfer was asked to stop");
    assert!(!text(&a, 80, 24).contains("Stop this transfer?"));
    // A device that comes back is asked about again.
    let mut a = at(Screen::Link);
    let stopped = a.hold_a_transfer();
    a.on_event(srsendd_core::Event::Connected);
    a.on_event(srsendd_core::Event::Left);
    a.on_event(srsendd_core::Event::Connected);
    a.on_key(key(KeyCode::Esc));
    assert!(a.ask_stop && !*stopped.borrow());
}

#[test]
fn c_copies_the_link_every_time_on_the_link_screen() {
    let mut a = at(Screen::Link);
    let _stopped = a.hold_a_transfer();
    a.on_event(srsendd_core::Event::Connected);
    a.on_key(key(KeyCode::Char('c')));
    assert!(a.copied_at.is_some(), "before Esc");
    a.copied_at = None;
    a.on_key(key(KeyCode::Esc));
    assert!(a.ask_stop);
    a.on_key(key(KeyCode::Char('c')));
    assert!(a.copied_at.is_some(), "while the question is shown");
    assert!(a.ask_stop, "copying does not answer the question");
    a.copied_at = None;
    a.on_key(key(KeyCode::Char('n')));
    a.on_key(key(KeyCode::Char('c')));
    assert!(a.copied_at.is_some(), "after Esc and N");
}

#[test]
fn ctrl_c_on_the_link_screen_with_no_receiver_stops_and_quits() {
    let mut a = at(Screen::Link);
    let stopped = a.hold_a_transfer();
    a.on_key(ctrl_c());
    assert!(a.quit && !a.ask_stop);
    assert!(*stopped.borrow(), "the transfer was asked to stop");
}

/// A folder of its own for one test, empty.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("srsendd-look-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The Send screen with this line in the field, looked at as before a draw.
fn sending(line: &str) -> App {
    let mut a = app(true);
    a.screen = Screen::Send;
    a.input = line.to_string();
    a.look();
    a
}

/// Waits for the count of the folders on the Send screen.
fn counted(a: &App) -> super::look::Tally {
    for _ in 0..2000 {
        if let Some(all) = a.look.as_ref().and_then(|l| l.counted()) {
            return all;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the folder was not counted in 20 s");
}

/// Issue #120: nothing is drawn for a path that does not exist, and Enter is
/// not offered for it.
#[test]
fn a_path_that_does_not_exist_shows_nothing_on_the_send_screen() {
    let dir = scratch("missing");
    let a = sending(&dir.join("not-here.zip").display().to_string());
    let shown = text(&a, 80, 24);
    assert_eq!(shown.matches("not-here.zip").count(), 1, "{shown}");
    assert!(!shown.contains("Press Enter to make the link."), "{shown}");
    assert!(!shown.contains(" · "), "{shown}");

    std::fs::write(dir.join("here.zip"), [0; 1500]).unwrap();
    let a = sending(&dir.join("here.zip").display().to_string());
    let shown = text(&a, 80, 24);
    assert!(shown.contains("Press Enter to make the link."), "{shown}");
    assert!(shown.contains("1 file · 1.5 kB"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Issue #120: a folder says "1 folder" at once and what is in it when that is
/// counted, by the rules of a real send: hidden files count, links do not.
#[test]
fn a_folder_on_the_send_screen_is_counted_with_what_is_in_it() {
    let dir = scratch("folder");
    let folder = dir.join("trip");
    std::fs::create_dir_all(folder.join("day one").join("raw")).unwrap();
    std::fs::create_dir_all(folder.join("empty")).unwrap();
    std::fs::write(folder.join("a.jpg"), [0; 1000]).unwrap();
    std::fs::write(folder.join(".hidden"), [0; 500]).unwrap();
    std::fs::write(folder.join("day one").join("b.jpg"), [0; 2000]).unwrap();
    std::fs::write(folder.join("day one").join("raw").join("c.raw"), [0; 4000]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(folder.join("a.jpg"), folder.join("link.jpg")).unwrap();

    let a = sending(&folder.display().to_string());
    assert_eq!(a.look.as_ref().unwrap().folders, 1);
    let all = counted(&a);
    assert_eq!((all.files, all.bytes), (4, 7500));
    let shown = text(&a, 80, 24);
    assert!(shown.contains("4 files · 7.5 kB"), "{shown}");
    assert!(!shown.contains("1 folder"), "{shown}");

    // Drawing reads no disk: with the folder gone the screen says the same.
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(text(&a, 80, 24), shown);
}

/// Until the count is there the screen says "1 folder", and a stopped count
/// gives nothing.
#[test]
fn a_count_that_is_not_done_shows_the_folder_and_a_dropped_one_stops() {
    use std::sync::atomic::AtomicBool;
    let dir = scratch("stopped");
    std::fs::write(dir.join("a.txt"), b"a").unwrap();
    assert_eq!(
        super::look::tally(std::slice::from_ref(&dir), &AtomicBool::new(true)),
        None
    );

    // An empty folder has no files to name: the line stays.
    let empty = dir.join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let a = sending(&empty.display().to_string());
    assert_eq!(counted(&a).files, 0);
    assert!(text(&a, 80, 24).contains("1 folder"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A new line drops the old look, and leaving the Send screen drops it too.
#[test]
fn a_new_line_on_the_send_screen_is_looked_at_again() {
    let dir = scratch("again");
    std::fs::write(dir.join("one.txt"), b"1").unwrap();
    std::fs::write(dir.join("two.txt"), b"22").unwrap();
    let mut a = sending(&dir.join("one.txt").display().to_string());
    assert!(text(&a, 80, 24).contains("1 file · 1 B"));
    a.input = dir.join("two.txt").display().to_string();
    a.look();
    assert!(text(&a, 80, 24).contains("1 file · 2 B"));
    a.text_mode = true;
    a.look();
    assert!(a.look.is_none());
    a.text_mode = false;
    a.screen = Screen::Home;
    a.look();
    assert!(a.look.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A folder of 10,000 files is counted, and a folder that cannot be read does
/// not stop the count of the rest.
#[test]
fn ten_thousand_files_and_a_folder_that_cannot_be_read() {
    let dir = scratch("many").join("all");
    let many = dir.join("many");
    std::fs::create_dir_all(&many).unwrap();
    for i in 0..10_000 {
        std::fs::write(many.join(format!("{i}.txt")), b"x").unwrap();
    }
    let closed = dir.join("closed");
    std::fs::create_dir_all(&closed).unwrap();
    std::fs::write(closed.join("inside.txt"), b"x").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o000)).unwrap();
    }
    let a = sending(&dir.display().to_string());
    assert_eq!(a.look.as_ref().unwrap().folders, 1);
    let all = counted(&a);
    // The administrator reads a closed folder too, and Windows has no such mode.
    assert!(all.files == 10_000 || all.files == 10_001, "{}", all.files);
    assert!(text(&a, 80, 24).contains(&format!("{} files · 10", all.files)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&closed, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let _ = std::fs::remove_dir_all(dir.parent().unwrap());
}

#[test]
fn the_update_row_checks_only_after_enter_and_says_what_it_found() {
    use super::state::Update;
    use crate::update::Found;
    let mut a = at(Screen::Settings);
    a.ssel = 5;
    assert_eq!(a.update, Update::Idle);
    assert!(text(&a, 80, 24).contains("Asks GitHub once. Installs nothing."));
    a.on_key(key(KeyCode::Enter));
    assert_eq!(a.update, Update::Checking);
    for (said, row, lines) in [
        (
            Ok(Found::Current),
            "Up to date",
            vec!["is the newest version."],
        ),
        (
            Ok(Found::Newer("9.9.9".into())),
            "9.9.9 is out",
            vec![
                "Version 9.9.9 is out. To install it, run:",
                "https://github.com/Sentrix-Group/srsendd/releases/latest",
                "What is new: https://github.com/Sentrix-Group/srsendd/releases/tag/",
            ],
        ),
        (
            Err("could not reach github.com. Check the internet connection.".to_string()),
            "No answer",
            vec!["could not reach github.com."],
        ),
    ] {
        a.update = Update::Said(said);
        for (w, h) in SIZES {
            let shown = text(&a, w, h);
            if std::env::var_os("SRSENDD_SHOW").is_some() {
                println!("{shown}");
            }
            assert!(shown.contains(row), "{w}x{h}\n{shown}");
            // Wide enough for the whole sentence; the narrow screen wraps it.
            if w >= 80 {
                for line in &lines {
                    assert!(shown.contains(line), "{w}x{h}: {line}\n{shown}");
                }
            }
            // The key bar is still there, under everything.
            assert!(
                shown
                    .lines()
                    .rev()
                    .find(|r| !r.trim().is_empty())
                    .unwrap()
                    .contains("Esc"),
                "{shown}"
            );
        }
    }
    // The other rows are as they were.
    a.ssel = 4;
    a.on_key(key(KeyCode::Down));
    assert_eq!(a.ssel, 5);
    a.ssel = 8;
    a.on_key(key(KeyCode::Down));
    assert_eq!(a.ssel, 0);
    a.on_key(key(KeyCode::Up));
    assert_eq!(a.ssel, 8);
}

#[test]
fn the_folder_list_moves_chooses_and_sends_with_keys_and_mouse() {
    use super::browse::Browse;
    use ratatui::crossterm::event::{MouseButton, MouseEventKind};
    let root = std::env::temp_dir().join(format!("srsendd-tui-browse-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("album")).unwrap();
    std::fs::write(root.join("album/one.jpg"), b"1").unwrap();
    std::fs::write(root.join("note.txt"), b"12").unwrap();
    let mut a = at(Screen::Send);
    a.input.clear();
    a.browse = Some(Browse::at(root.clone()));
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("album/") && shown.contains("note.txt"),
            "{shown}"
        );
    }
    // Keys: into the folder and back, then a typed letter goes to the field as before.
    a.on_key(key(KeyCode::Enter));
    assert_eq!(a.browse.as_ref().unwrap().dir, root.join("album"));
    a.on_key(key(KeyCode::Backspace));
    assert_eq!(a.browse.as_ref().unwrap().dir, root);
    a.on_key(key(KeyCode::Char('x')));
    assert_eq!(a.input, "x");
    a.on_key(key(KeyCode::Backspace));
    assert_eq!((a.input.as_str(), a.screen), ("", Screen::Send));
    // Mouse: the wheel moves the mark, a click on the marked file chooses it.
    let (first, _) = super::screens::list_rows(false);
    a.on_mouse(MouseEventKind::ScrollDown, 10, 0, false);
    assert_eq!(a.browse.as_ref().unwrap().sel, 1);
    a.on_mouse(
        MouseEventKind::Down(MouseButton::Left),
        10,
        first + 1,
        false,
    );
    assert_eq!(a.browse.as_ref().unwrap().chosen, [root.join("note.txt")]);
    assert!(text(&a, 80, 24).contains("1 chosen"));
    // A click on another row marks it; a click outside the list does nothing.
    a.on_mouse(MouseEventKind::Down(MouseButton::Left), 10, first, false);
    a.on_mouse(
        MouseEventKind::Down(MouseButton::Left),
        10,
        first + 7,
        false,
    );
    assert_eq!(a.browse.as_ref().unwrap().sel, 0);
    // Switched off in Settings, the mouse does nothing.
    a.settings.mouse = false;
    a.on_mouse(MouseEventKind::ScrollDown, 10, 0, false);
    assert_eq!(a.browse.as_ref().unwrap().sel, 0);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn the_mouse_opens_home_rows_and_changes_settings() {
    use ratatui::crossterm::event::{MouseButton, MouseEventKind};
    let click = MouseEventKind::Down(MouseButton::Left);
    // The Settings row of Home, in the plain wide layout: rows 5, 7 and 9.
    let mut a = app(false);
    a.on_mouse(click, 5, 9, false);
    assert_eq!(a.screen, Screen::Settings);
    // The first click marks "Colours", the second changes it. The wheel moves the mark.
    a.on_mouse(click, 5, 5 + 3, false);
    assert!((a.ssel, a.settings.color) == (3, false));
    a.on_mouse(click, 5, 5 + 3, false);
    assert!(a.settings.color);
    a.on_mouse(MouseEventKind::ScrollDown, 0, 0, false);
    assert_eq!(a.ssel, 4);
    a.on_key(key(KeyCode::Enter));
    assert!(!a.settings.mouse);
}

#[test]
fn no_window_size_panics() {
    for screen in ALL {
        let mut a = at(screen);
        a.look();
        for w in (0..=130).step_by(3) {
            for h in 0..=45 {
                let _ = draw(&a, w, h);
            }
        }
    }
}

#[test]
fn past_transfers_are_written_shown_switched_off_and_cleared() {
    let dir = std::env::temp_dir().join(format!("srsendd-tui-past-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut a = at(Screen::Move);
    a.config = Some(dir.clone());
    a.ticket = Some(TICKET.into());
    a.finished(Err(srsendd_core::Error::Failed("the disk is full".into())));
    // A text that was received: its content is never written.
    let mut b = at(Screen::Move);
    b.config = Some(dir.clone());
    b.role = Role::Recv;
    b.summary.text = true;
    b.received_text = Some("a secret word".into());
    b.finished(Ok(Done {
        files: 0,
        bytes: 13,
        moved: 13,
    }));
    let file = std::fs::read_to_string(dir.join("history")).unwrap();
    assert_eq!(file.lines().count(), 2);
    assert!(
        file.contains("holiday.zip") && file.contains("\tfailed\t"),
        "{file}"
    );
    assert!(
        file.contains("received\tdone") && file.contains("Text message"),
        "{file}"
    );
    assert!(
        !file.contains("secret") && !file.contains("endpoint"),
        "{file}"
    );
    // The screen: newest first, at every size.
    let mut h = app(true);
    h.config = Some(dir.clone());
    h.on_key(key(KeyCode::Char('4')));
    assert_eq!(h.screen, Screen::History);
    assert_eq!(h.past[0].name, "Text message");
    for (w, hh) in SIZES {
        let shown = text(&h, w, hh);
        assert!(
            shown.contains("Text message") && shown.contains("holiday.zip"),
            "{shown}"
        );
    }
    h.on_key(key(KeyCode::Down));
    h.on_key(key(KeyCode::Down));
    assert_eq!(h.psel, 1);
    h.on_key(key(KeyCode::Esc));
    assert_eq!(h.screen, Screen::Home);
    // Off: nothing more is written. Clear: the file is gone.
    h.on_key(key(KeyCode::Char('3')));
    h.ssel = 6;
    h.on_key(key(KeyCode::Enter));
    assert!(!h.settings.history);
    let mut c = at(Screen::Move);
    c.config = Some(dir.clone());
    c.settings.history = false;
    c.finished(Err(srsendd_core::Error::Failed("again".into())));
    assert_eq!(
        std::fs::read_to_string(dir.join("history"))
            .unwrap()
            .lines()
            .count(),
        2
    );
    h.ssel = 7;
    h.on_key(key(KeyCode::Enter));
    assert!(h.cleared && !dir.join("history").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_receive_screen_shows_the_code_and_takes_the_ticket_of_a_sender_nearby() {
    let mut a = at(Screen::Recv);
    // Not announced, for example without a network: nothing about it, the field works.
    assert!(!text(&a, 80, 24).contains("on this network"));
    a.on_near(Near::Visible);
    a.on_near(Near::Code("0427".into()));
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        // Large: the top row of 0, 4, 2 and 7 in blocks.
        assert!(shown.contains("██████  ██  ██  ██████  ██████"), "{shown}");
        assert!(
            shown.contains("Is it the same on the other device?"),
            "{shown}"
        );
    }
    a.on_near(Near::Ended(false));
    let shown = text(&a, 40, 20);
    assert!(
        !shown.contains("0427") && shown.contains("did not go on"),
        "{shown}"
    );
    assert!(shown.contains("Keep this screen open"), "{shown}");
    assert!(!shown.contains("No new code"), "{shown}");
    // One code too many: the screen says why the next sender gets none.
    a.on_near(Near::Code("1188".into()));
    a.on_near(Near::Ended(true));
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("No new code for about a minute")
                && shown.contains("Trusted devices and the link work."),
            "{shown}"
        );
    }
    // Devices that asked and left with nothing shown: the same note, and
    // no word about a sender that nobody saw.
    a.on_near(Near::Code("0002".into()));
    a.on_near(Near::Ended(false));
    a.notice = None;
    a.on_near(Near::Quiet);
    let shown = text(&a, 40, 20);
    assert!(
        shown.contains("a device asked twice and left.") && !shown.contains("did not go on"),
        "{shown}"
    );
    // The next code takes the note away.
    a.on_near(Near::Code("0001".into()));
    assert!(!text(&a, 40, 20).contains("No new code"));
    a.on_near(Near::Ended(false));
    assert_eq!(a.screen, Screen::Recv);
    // Away from the screen nothing is taken.
    let mut home = app(true);
    home.on_near(Near::Code("1111".into()));
    assert_eq!(home.near_code, None);
}

#[tokio::test]
async fn a_ticket_from_a_sender_nearby_starts_the_receive() {
    let mut a = at(Screen::Recv);
    a.on_near(Near::Code("0427".into()));
    a.on_near(Near::Ticket {
        ticket: TICKET.into(),
        from: None,
        secret: None,
    });
    assert_eq!((a.screen, a.near_code.clone()), (Screen::Contact, None));
}

/// A text of three long lines and forty short ones, with bytes a terminal acts on.
fn long_text() -> String {
    let mut text = String::from("First line of the note.\r\n\r\n");
    text.push_str(&"word ".repeat(40));
    text.push_str("\n\x1b[2Jred\tend\n");
    for i in 1..=40 {
        text.push_str(&format!("row {i}\n"));
    }
    text
}

fn received(text: &str, dir: &std::path::Path) -> App {
    let mut a = at(Screen::Move);
    a.role = Role::Recv;
    a.summary.text = true;
    a.settings.dir = dir.to_path_buf();
    a.config = Some(dir.join("config"));
    a.on_event(Event::Text(text.to_string()));
    a.finished(Ok(Done {
        files: 0,
        bytes: text.len() as u64,
        moved: text.len() as u64,
    }));
    a
}

#[test]
fn a_received_text_is_read_whole_with_its_lines_and_scrolls() {
    let dir = scratch("text-read");
    for (w, h) in SIZES {
        let mut a = received(&long_text(), &dir);
        a.narrow = w < 80;
        assert_eq!(a.screen, Screen::Text);
        let shown = rows(&draw(&a, w, h));
        let all = shown.join("\n");
        // Its own lines, each from the left edge of the text, and no box over them.
        let first = shown
            .iter()
            .position(|r| r.contains("First line of the note."))
            .unwrap();
        assert!(shown[first + 1].trim().is_empty(), "{all}");
        assert!(
            shown[first + 2].trim_start().starts_with("word word"),
            "{all}"
        );
        // A broken line goes on at the left edge, without the space it was broken at.
        let edge = |r: &String| r.find("word");
        assert_eq!(edge(&shown[first + 3]), edge(&shown[first + 2]), "{all}");
        assert!(!all.contains("Route") && !all.contains("row 40"), "{all}");
        for row in &shown {
            assert!(!row.chars().any(|c| c.is_control()), "{row:?}");
        }
        // Down to the end and no further, then back up.
        for _ in 0..200 {
            a.on_key(key(KeyCode::Down));
        }
        let end = text(&a, w, h);
        assert!(
            end.contains("row 40") && !end.contains("First line"),
            "{end}"
        );
        a.on_key(key(KeyCode::PageUp));
        a.on_key(key(KeyCode::Up));
        assert!(!text(&a, w, h).contains("row 40"));
        a.on_key(key(KeyCode::Esc));
        assert_eq!(a.screen, Screen::Home);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_received_text_is_copied_and_saved_as_it_was_sent() {
    let dir = scratch("text-save");
    let sent = long_text();
    let mut a = received(&sent, &dir);
    a.on_key(key(KeyCode::Char('c')));
    for (w, h) in SIZES {
        assert!(text(&a, w, h).contains("Copied"));
    }
    assert_eq!(a.reading, sent);
    // Saved twice: two files, both the text as it was sent, nothing written over.
    std::fs::write(dir.join("srsendd-text.txt"), "mine").unwrap();
    a.on_key(key(KeyCode::Char('s')));
    a.on_key(key(KeyCode::Char('s')));
    assert_eq!(
        std::fs::read_to_string(dir.join("srsendd-text.txt")).unwrap(),
        "mine"
    );
    for n in 1..=2 {
        let saved = std::fs::read_to_string(dir.join(format!("srsendd-text ({n}).txt")));
        assert_eq!(saved.unwrap(), sent);
    }
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("Saved: ") && !shown.contains("Copied"),
            "{shown}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_received_text_opens_again_from_history_until_the_program_ends() {
    let dir = scratch("text-again");
    let mut a = received("see you at 7", &dir);
    a.on_key(key(KeyCode::Esc));
    a.on_key(key(KeyCode::Char('4')));
    for (w, h) in SIZES {
        assert!(text(&a, w, h).contains("Enter read"), "{}", text(&a, w, h));
    }
    a.on_key(key(KeyCode::Enter));
    assert_eq!(
        (a.screen, a.reading.as_str()),
        (Screen::Text, "see you at 7")
    );
    a.on_key(key(KeyCode::Esc));
    assert_eq!(a.screen, Screen::History);
    // The text was never written, so a new start has the row and not the text.
    let file = std::fs::read_to_string(dir.join("config/history")).unwrap();
    assert!(!file.contains("see you"), "{file}");
    let mut b = app(true);
    b.config = a.config.clone();
    b.on_key(key(KeyCode::Char('4')));
    assert_eq!(b.past.len(), 1);
    assert!(!text(&b, 80, 24).contains("Enter read"));
    b.on_key(key(KeyCode::Enter));
    assert_eq!(b.screen, Screen::History);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_was_ticked_is_cleared_after_a_send_and_kept_after_a_failure() {
    let dir = scratch("ticked");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    let ticked = |a: &App| a.browse.as_ref().unwrap().chosen.len();
    let start = || {
        let mut a = at(Screen::Move);
        let mut b = super::browse::Browse::at(dir.clone());
        b.toggle();
        a.browse = Some(b);
        assert_eq!(ticked(&a), 1);
        a
    };
    let done = Done {
        files: 1,
        bytes: 1,
        moved: 1,
    };
    let mut a = start();
    a.finished(Ok(done));
    assert_eq!((a.screen, ticked(&a)), (Screen::Done, 0));
    a.on_key(key(KeyCode::Enter));
    assert_eq!((a.screen, ticked(&a)), (Screen::Send, 0));
    for (w, h) in SIZES {
        assert!(!text(&a, w, h).contains("chosen"), "{}", text(&a, w, h));
    }
    let mut a = start();
    a.finished(Err(srsendd_core::Error::Failed("the disk is full".into())));
    assert_eq!(ticked(&a), 1);
    let mut a = start();
    a.finished(Err(srsendd_core::Error::Cancelled));
    assert_eq!(ticked(&a), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- Nearby from this computer, and trusted devices. Nothing here uses the network.

/// The Nearby screen of a sender with a running transfer, and what the search is told.
fn picking(dir: &std::path::Path) -> (App, tokio::sync::mpsc::UnboundedReceiver<Say>) {
    let mut a = at(Screen::Link);
    a.config = Some(dir.to_path_buf());
    let _ = a.hold_a_transfer();
    a.on_key(key(KeyCode::Char('n')));
    assert_eq!(a.screen, Screen::Nearby);
    let (orders, told) = tokio::sync::mpsc::unbounded_channel();
    a.orders = Some(orders);
    a.on_found(Found::List(vec![
        device(1, "Google Pixel 8"),
        device(2, "Mac"),
    ]));
    (a, told)
}

/// The number of the request for the device with this id.
fn asked(told: &mut tokio::sync::mpsc::UnboundedReceiver<Say>, id: &str) -> u64 {
    match told.try_recv() {
        Ok(Say::Ask(turn, to)) if to == id => turn,
        _ => panic!("{id} was not asked"),
    }
}

/// Whether the ticket was handed over, and nothing else said.
fn handed(told: &mut tokio::sync::mpsc::UnboundedReceiver<Say>) -> bool {
    matches!(told.try_recv(), Ok(Say::Same(_, t)) if t == TICKET)
}

fn press(a: &mut App, keys: &str) {
    for c in keys.chars() {
        a.on_key(key(KeyCode::Char(c)));
    }
}

#[test]
fn a_receiver_is_picked_and_gets_the_ticket_only_after_same() {
    let dir = scratch("pick");
    let (mut a, mut told) = picking(&dir);
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        for word in [
            "Who are you sending to?",
            "Google Pixel 8",
            "Mac",
            "Looking for devices",
        ] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    a.on_key(key(KeyCode::Down));
    // The list changes, and the mark stays on the device.
    a.on_found(Found::List(vec![
        device(3, "Another"),
        device(1, "Google Pixel 8"),
        device(2, "Mac"),
    ]));
    a.on_key(key(KeyCode::Enter));
    let turn = asked(&mut told, "id2");
    assert!(text(&a, 80, 24).contains("Getting ready"));
    a.on_found(Found::Code(turn, "0427".into()));
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(shown.contains("██████  ██  ██  ██████  ██████"), "{shown}");
        assert!(shown.contains("Does Mac show the same code?"), "{shown}");
        assert!(
            shown.contains("Same, send") && shown.contains("Different"),
            "{shown}"
        );
        assert!(!shown.contains("did not prove"), "{shown}");
    }
    // Enter, which picked the device, is no answer.
    a.on_key(key(KeyCode::Enter));
    assert!(
        told.try_recv().is_err(),
        "something was sent before the answer"
    );
    press(&mut a, "y");
    assert!(handed(&mut told), "the ticket did not go");
    assert!(text(&a, 80, 24).contains("Waiting for the receiver"));
    // The transfer is for that device: it is not freed for others.
    a.on_event(Event::Accepted { resumed: 0 });
    assert_eq!(a.screen, Screen::Move);
    assert!(!text(&a, 80, 24).contains("free it"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn different_and_a_step_back_send_nothing_and_the_link_is_still_there() {
    let dir = scratch("differ");
    for no in [KeyCode::Char('n'), KeyCode::Esc] {
        let (mut a, mut told) = picking(&dir);
        a.on_key(key(KeyCode::Enter));
        let turn = asked(&mut told, "id1");
        a.on_found(Found::Code(turn, "0427".into()));
        a.on_key(key(no));
        assert!(matches!(told.try_recv(), Ok(Say::Drop)), "not told");
        assert!(matches!(a.nearby.step, Pick::List) && !a.nearby.failed);
        // Answers to a request that was left do nothing.
        a.on_found(Found::Code(turn, "1111".into()));
        a.on_found(Found::Known(turn, trusted("Google Pixel 8", 1)));
        a.on_found(Found::Sent(turn, Some(PairSecret::from_bytes([1; 32]))));
        a.on_found(Found::Ended(turn));
        assert!(matches!(a.nearby.step, Pick::List) && !a.nearby.failed);
        assert!(told.try_recv().is_err() && a.trust.is_none());
        a.on_key(key(KeyCode::Esc));
        assert_eq!(a.screen, Screen::Link);
        let shown = text(&a, 80, 24);
        assert!(
            shown.contains("copy link") && shown.contains("https://"),
            "{shown}"
        );
    }
    // One that did not work is said so, and the list stays.
    let (mut a, mut told) = picking(&dir);
    a.on_key(key(KeyCode::Enter));
    let turn = asked(&mut told, "id1");
    a.on_found(Found::Ended(turn));
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("That did not work.") && shown.contains("Mac"),
            "{shown}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_known_device_gets_the_ticket_without_a_code_but_not_under_a_new_name() {
    let dir = scratch("known");
    trusted::add(&dir, "Mac", PairSecret::from_bytes([7; 32]), None).unwrap();
    let mac = || trusted::load(&dir).remove(0);
    let (mut a, mut told) = picking(&dir);
    a.on_key(key(KeyCode::Down));
    a.on_key(key(KeyCode::Enter));
    let turn = asked(&mut told, "id2");
    a.on_found(Found::Known(turn, mac()));
    assert!(handed(&mut told), "the ticket did not go");
    a.on_found(Found::Sent(turn, None));
    assert!(a.trust.is_none(), "a known device is not offered again");

    // The same device, now with another name.
    let renamed = || {
        let (mut a, mut told) = picking(&dir);
        a.on_key(key(KeyCode::Enter));
        let turn = asked(&mut told, "id1");
        a.on_found(Found::Known(turn, mac()));
        assert!(told.try_recv().is_err(), "sent without asking");
        (a, told)
    };
    let (mut a, mut told) = renamed();
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("This is Mac, a device you trust."),
            "{shown}"
        );
        assert!(
            shown.contains("Google Pixel 8") && shown.contains("Cancel"),
            "{shown}"
        );
    }
    press(&mut a, "n");
    assert!(matches!(told.try_recv(), Ok(Say::Drop)), "not told");
    assert_eq!(mac().name, "Mac");
    let (mut a, mut told) = renamed();
    press(&mut a, "y");
    assert!(handed(&mut told), "the ticket did not go");
    assert_eq!(mac().name, "Google Pixel 8");
    // Removed while the question is open: nothing goes.
    trusted::rename(&dir, &mac(), "Mac").unwrap();
    let (mut a, mut told) = renamed();
    trusted::remove(&dir, &mac()).unwrap();
    press(&mut a, "y");
    assert!(
        matches!(told.try_recv(), Ok(Say::Drop)),
        "sent to a removed device"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_code_from_the_name_of_a_trusted_device_has_a_note() {
    let dir = scratch("note");
    trusted::add(
        &dir,
        "google pixel 8",
        PairSecret::from_bytes([7; 32]),
        None,
    )
    .unwrap();
    let (mut a, mut told) = picking(&dir);
    a.on_key(key(KeyCode::Enter));
    let turn = asked(&mut told, "id1");
    a.on_found(Found::Code(turn, "0427".into()));
    // The longest name there can be, so nothing is pushed off the screen.
    a.nearby.picked = Some(device(1, &"W".repeat(32)));
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        for word in [
            "did not prove",
            "Compare the",
            "carefully.",
            "Same, send",
            "Different",
        ] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    // The receiver has it on the question to accept, with the code.
    let mut a = at(Screen::Offer);
    a.config = Some(dir.clone());
    a.compared = Some("0427".into());
    a.on_event(Event::Peer {
        name: "Google Pixel 8".into(),
    });
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        for word in ["Code 0427", "did not prove", "carefully.", "Y  Accept"] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The end of a hand over at the sender, with a transfer that moves.
fn sent(dir: &std::path::Path) -> App {
    let (mut a, mut told) = picking(dir);
    a.on_key(key(KeyCode::Enter));
    let turn = asked(&mut told, "id1");
    a.on_found(Found::Code(turn, "0427".into()));
    press(&mut a, "y");
    a.on_found(Found::Sent(turn, Some(PairSecret::from_bytes([9; 32]))));
    a.on_event(Event::Accepted { resumed: 0 });
    a.done = a.total / 2;
    a
}

#[test]
fn the_sender_is_offered_trust_and_the_transfer_goes_on() {
    let dir = scratch("offer");
    let mut a = sent(&dir);
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        for word in [
            "Trust Google Pixel 8?",
            "T  Trust this device",
            "50%",
            "Esc stop",
        ] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    // Left alone, or closed: nothing is stored.
    a.finished(Ok(Done::default()));
    assert!(text(&a, 80, 24).contains("Trust Google Pixel 8?"));
    a.on_key(key(KeyCode::Esc));
    assert!(a.trust.is_none() && trusted::load(&dir).is_empty());
    let mut a = sent(&dir);
    press(&mut a, "n");
    assert!(a.trust.is_none() && trusted::load(&dir).is_empty());
    assert_eq!(a.screen, Screen::Move);
    // Y means stop while that question is open, and the offer waits.
    let mut a = sent(&dir);
    a.on_key(key(KeyCode::Esc));
    assert!(!text(&a, 80, 24).contains("Trust Google"));
    press(&mut a, "n");
    assert!(a.trust.is_some());
    press(&mut a, "t");
    let list = trusted::load(&dir);
    assert_eq!((list.len(), list[0].name.as_str()), (1, "Google Pixel 8"));
    assert!(!list[0].auto_accept);
    assert!(
        text(&a, 80, 24).contains("Google Pixel 8 is trusted. You can change that in Settings.")
    );
    // No secret, for example from version 1: no offer.
    let (mut a, mut told) = picking(&dir);
    a.on_key(key(KeyCode::Down));
    a.on_key(key(KeyCode::Enter));
    let turn = asked(&mut told, "id2");
    a.on_found(Found::Code(turn, "0427".into()));
    press(&mut a, "y");
    a.on_found(Found::Sent(turn, None));
    assert!(a.trust.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_stored_name_is_replaced_or_kept_and_a_full_list_says_so() {
    let dir = scratch("same-name");
    trusted::add(
        &dir,
        "Google Pixel 8",
        PairSecret::from_bytes([1; 32]),
        None,
    )
    .unwrap();
    let mut a = sent(&dir);
    press(&mut a, "t");
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        for word in [
            "You already trust Google Pixel 8",
            "Replace the old one",
            "Keep both",
            "Not now",
        ] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    press(&mut a, "b");
    assert_eq!(trusted::load(&dir).len(), 2);
    let old = trusted::load(&dir).remove(0);
    let mut a = sent(&dir);
    press(&mut a, "tr");
    let list = trusted::load(&dir);
    assert!(list.len() == 1 && trusted::again(Some(&dir), &old).is_none());
    for n in 100..131 {
        trusted::add(
            &dir,
            &format!("Phone {n}"),
            PairSecret::from_bytes([n; 32]),
            None,
        )
        .unwrap();
    }
    // With the name: only in place of the old one.
    let mut a = sent(&dir);
    press(&mut a, "tb");
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("You trust 32 devices") && !shown.contains("Keep both"),
            "{shown}"
        );
    }
    assert!(matches!(
        a.trust.as_ref().unwrap().step,
        Step::SameName { .. }
    ));
    // Without it: no place.
    let first = trusted::load(&dir).remove(0);
    trusted::add(
        &dir,
        "Other",
        PairSecret::from_bytes([50; 32]),
        Some(&first),
    )
    .unwrap();
    let mut a = sent(&dir);
    press(&mut a, "t");
    let shown = text(&a, 80, 24);
    assert!(
        shown.contains("You trust 32 devices, and that is the most."),
        "{shown}"
    );
    assert_eq!(trusted::load(&dir).len(), 32);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A receive that began under Nearby and has not ended.
fn from_nearby(dir: &std::path::Path, code: bool, from: Option<Trusted>) -> App {
    let mut a = at(Screen::Recv);
    a.config = Some(dir.to_path_buf());
    if code {
        a.on_near(Near::Code("0427".into()));
    }
    a.on_near(Near::Ticket {
        ticket: TICKET.into(),
        secret: from.is_none().then(|| PairSecret::from_bytes([9; 32])),
        from,
    });
    assert_eq!(a.screen, Screen::Contact);
    // The made-up ticket leads nowhere.
    a.start.take().unwrap().task.abort();
    a.on_event(Event::Peer { name: "Mac".into() });
    a
}

/// What the offer of a transfer gets as an answer, if any.
fn offer_to(a: &mut App) -> Option<bool> {
    let (reply, mut answer) = tokio::sync::oneshot::channel();
    a.on_event(Event::Offer {
        summary: summary(),
        reply,
    });
    answer.try_recv().ok()
}

#[tokio::test]
async fn the_receiver_is_asked_about_the_code_before_it_trusts() {
    let dir = scratch("compare");
    let start = || {
        let mut a = from_nearby(&dir, true, None);
        assert_eq!(offer_to(&mut a), None);
        assert!(text(&a, 80, 24).contains("Code 0427"));
        press(&mut a, "y");
        a.on_event(Event::Accepted { resumed: 0 });
        press(&mut a, "t");
        a
    };
    let mut a = start();
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        for word in [
            "Was the code the same?",
            "showed 0427",
            "Yes, the same",
            "No, or not sure",
        ] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    // T alone stores nothing, however often.
    press(&mut a, "tt");
    assert!(trusted::load(&dir).is_empty());
    press(&mut a, "n");
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("This device is not trusted.") && shown.contains("Close"),
            "{shown}"
        );
    }
    assert!(a.trust.as_ref().unwrap().secret.is_none());
    press(&mut a, "ty");
    assert!(trusted::load(&dir).is_empty());
    let mut a = start();
    press(&mut a, "y");
    assert_eq!(trusted::load(&dir)[0].name, "Mac");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_receive_screen_says_which_trusted_device_it_waits_for() {
    let mut a = at(Screen::Recv);
    a.on_near(Near::Visible);
    a.on_near(Near::Known("Mac".into()));
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("Waiting for Mac,") && shown.contains("a device you trust."),
            "{shown}"
        );
    }
    // Whatever comes next takes the note away: here the code of another device.
    a.on_near(Near::Code("0427".into()));
    assert!(a.near_waiting.is_none());
    assert!(!text(&a, 80, 24).contains("Waiting for Mac"));
}

#[tokio::test]
async fn only_a_trusted_device_with_its_switch_on_is_accepted_without_asking() {
    let dir = scratch("auto");
    trusted::add(&dir, "Mac", PairSecret::from_bytes([7; 32]), None).unwrap();
    let mac = trusted::load(&dir).remove(0);
    // The switch is off at first: it is asked, with the word that it is trusted.
    let mut a = from_nearby(&dir, false, Some(mac.clone()));
    assert_eq!(offer_to(&mut a), None);
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("Trusted device") && shown.contains("From Mac"),
            "{shown}"
        );
    }
    assert!(a.trust.is_none() && a.screen == Screen::Offer);

    trusted::auto_accept(&dir, &mac, true).unwrap();
    // The entry from before the switch: the file is what counts.
    let mut a = from_nearby(&dir, false, Some(mac.clone()));
    // Half a minute after the ticket is still soon.
    a.now += super::state::AUTO_WITHIN;
    assert_eq!(offer_to(&mut a), Some(true));
    assert_eq!(a.screen, Screen::Contact);
    // Nobody was asked: the screens say so, with the stored name and not the
    // one the sender gives itself.
    a.on_event(Event::Peer {
        name: "Somebody".into(),
    });
    a.on_event(Event::Accepted { resumed: 0 });
    assert_eq!(a.screen, Screen::Move);
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(shown.contains("Accepted automatically from Mac"), "{shown}");
    }
    a.settings.history = true;
    a.remember("done", 1_798_416_000);
    let past = super::history::load(&dir);
    assert_eq!(past.last().unwrap().result, "done, automatic from Mac");
    a.past = past;
    a.screen = Screen::Done;
    let shown = text(&a, 80, 24);
    assert!(
        shown.contains("From") && shown.contains("Mac") && shown.contains("automatically"),
        "{shown}"
    );
    a.screen = Screen::History;
    assert!(text(&a, 80, 24).contains("done, automatic from Mac"));
    assert!(text(&a, 40, 20).contains("done, auto"));
    super::history::clear(&dir);
    // An offer that comes later than that is asked about: a sender cannot
    // hold it back until nobody looks.
    let mut a = from_nearby(&dir, false, Some(mac.clone()));
    a.now += super::state::AUTO_WITHIN + Duration::from_secs(1);
    assert_eq!(offer_to(&mut a), None);
    assert!(a.screen == Screen::Offer && a.auto_from.is_none());
    assert!(text(&a, 80, 24).contains("Trusted device"));
    // Not while the question to stop is open.
    let mut a = from_nearby(&dir, false, Some(mac.clone()));
    a.on_key(key(KeyCode::Esc));
    assert!(a.ask_stop && offer_to(&mut a).is_none());
    // The same name with a code, which is what a stranger can bring about.
    let mut a = from_nearby(&dir, true, None);
    assert_eq!(offer_to(&mut a), None);
    assert!(a.noted);
    // A link that is pasted after a trusted device was here.
    let mut a = from_nearby(&dir, false, Some(mac.clone()));
    a.start_receive(TICKET.into());
    a.start.take().unwrap().task.abort();
    a.on_event(Event::Peer { name: "Mac".into() });
    assert_eq!(offer_to(&mut a), None);
    assert!(!text(&a, 80, 24).contains("Trusted device"));
    // Removed between the ticket and the offer.
    let mut a = from_nearby(&dir, false, Some(mac.clone()));
    trusted::remove(&dir, &mac).unwrap();
    assert_eq!(offer_to(&mut a), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_offer_of_trust_leaves_room_for_the_text_it_came_with() {
    let dir = scratch("trust-text");
    let mut a = at(Screen::Move);
    a.config = Some(dir.clone());
    a.role = Role::Recv;
    a.summary.text = true;
    a.peer = Some("Mac".into());
    a.trust = Some(Offer {
        secret: Some(PairSecret::from_bytes([9; 32])),
        picked: None,
        code: Some("0427".into()),
        step: Step::Offer,
    });
    a.on_event(Event::Text(long_text()));
    a.finished(Ok(Done::default()));
    assert_eq!(a.screen, Screen::Text);
    for (w, h) in SIZES {
        a.narrow = w < 80;
        a.rtop = 0;
        assert!(text(&a, w, h).contains("First line") && text(&a, w, h).contains("Trust Mac?"));
        for _ in 0..200 {
            a.on_key(key(KeyCode::Down));
        }
        let end = text(&a, w, h);
        assert!(
            end.contains("row 40") && end.contains("T  Trust this device"),
            "{end}"
        );
    }
    // The keys of the text still work.
    press(&mut a, "c");
    assert_eq!(a.rnote.as_deref(), Some("Copied"));
    a.on_key(key(KeyCode::Esc));
    assert!(a.screen == Screen::Home && a.trust.is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn trusted_devices_are_switched_and_removed_in_the_settings() {
    use ratatui::crossterm::event::{MouseButton, MouseEventKind};
    let dir = scratch("settings");
    let mut a = app(true);
    a.config = Some(dir.clone());
    press(&mut a, "3");
    a.on_key(key(KeyCode::Up));
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("Trusted devices") && shown.contains("None"),
            "{shown}"
        );
        assert!(
            shown.contains("Licence") && shown.contains("MIT or Apache-2.0"),
            "{shown}"
        );
    }
    a.on_key(key(KeyCode::Enter));
    assert_eq!(a.screen, Screen::Trusted);
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(shown.contains("No trusted devices yet."), "{shown}");
    }
    a.on_key(key(KeyCode::Enter));
    press(&mut a, "ry");
    a.on_key(key(KeyCode::Esc));
    assert_eq!(a.screen, Screen::Settings);

    for n in 1..=12 {
        trusted::add(
            &dir,
            &format!("Phone {n}"),
            PairSecret::from_bytes([n; 32]),
            None,
        )
        .unwrap();
    }
    a.on_key(key(KeyCode::Enter));
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        for word in [
            "Phone 1 ",
            "Off",
            "Accept automatically",
            "Added 20",
            "without asking",
            "R  Remove",
        ] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    let click = MouseEventKind::Down(MouseButton::Left);
    // The first click marks the second row, the next one switches it.
    a.on_mouse(click, 5, 9, false);
    assert!(a.tsel == 1 && !trusted::load(&dir)[1].auto_accept);
    a.on_mouse(click, 5, 9, false);
    let on: Vec<bool> = trusted::load(&dir).iter().map(|d| d.auto_accept).collect();
    assert!(on[1] && on.iter().filter(|on| **on).count() == 1);
    a.on_key(key(KeyCode::Enter));
    assert!(!trusted::load(&dir)[1].auto_accept);
    // The button asks first, and N keeps the device.
    a.on_mouse(click, 5, 20, false);
    assert!(a.removing);
    for (w, h) in SIZES {
        let shown = text(&a, w, h);
        assert!(
            shown.contains("Remove Phone 2?") && shown.contains("Next time you compare"),
            "{shown}"
        );
    }
    press(&mut a, "n");
    assert_eq!(trusted::load(&dir).len(), 12);
    press(&mut a, "ry");
    assert!(trusted::load(&dir).iter().all(|d| d.name != "Phone 2"));
    // The end of the list is reached.
    for _ in 0..20 {
        a.on_key(key(KeyCode::Down));
    }
    assert!(text(&a, 80, 24).contains("Phone 12") && text(&a, 40, 20).contains("Phone 12"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn nearby_works_with_the_mouse() {
    use ratatui::crossterm::event::{MouseButton, MouseEventKind};
    let click = MouseEventKind::Down(MouseButton::Left);
    let dir = scratch("mouse");
    let (mut a, mut told) = picking(&dir);
    a.on_mouse(click, 6, 10, false);
    assert!(told.try_recv().is_err());
    a.on_mouse(click, 6, 10, false);
    let turn = asked(&mut told, "id2");
    a.on_found(Found::Code(turn, "0427".into()));
    // The words on the buttons are where a click answers.
    let shown = rows(&draw(&a, 80, 24));
    let place = |word: &str| {
        let y = shown.iter().position(|r| r.contains(word)).unwrap();
        let x = shown[y].find(word).unwrap();
        (shown[y][..x].chars().count() as i32, y as i32)
    };
    let (x, y) = place("Same, send");
    a.on_mouse(click, x, y - 1, false);
    assert!(told.try_recv().is_err());
    a.on_mouse(click, x, y, false);
    assert!(handed(&mut told), "the ticket did not go");
    // The key bar of the link screen opens it.
    let mut a = at(Screen::Link);
    a.size = (120, 40);
    let bar = rows(&draw(&a, 120, 40)).pop().unwrap();
    let x = bar.find("nearby").unwrap() as i32;
    a.on_mouse(click, x + 20, 39, false);
    assert_eq!(a.screen, Screen::Link);
    a.on_mouse(click, x, 39, false);
    assert_eq!(a.screen, Screen::Nearby);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn names_on_the_new_screens_cannot_act_on_the_terminal() {
    let bad = "evil\x1b[2J\x07\u{202e}\r\nname";
    let mut a = at(Screen::Nearby);
    a.nearby.devices = vec![device(1, bad)];
    a.nearby.picked = Some(device(1, bad));
    let mut screens = vec![rows(&draw(&a, 80, 24))];
    a.nearby.step = Pick::Code {
        code: "0427".into(),
        noted: true,
    };
    screens.push(rows(&draw(&a, 80, 24)));
    a.nearby.step = Pick::Renamed(trusted(bad, 1));
    screens.push(rows(&draw(&a, 80, 24)));
    a.nearby.step = Pick::Waiting;
    screens.push(rows(&draw(&a, 80, 24)));
    let mut a = at(Screen::Trusted);
    a.trusted = vec![trusted(bad, 1)];
    screens.push(rows(&draw(&a, 80, 24)));
    for row in screens.iter().flatten() {
        assert!(
            !row.chars().any(|c| c.is_control() || c == '\u{202e}'),
            "{row:?}"
        );
    }
}

#[test]
fn no_window_size_panics_with_a_question_open() {
    let mut all = Vec::new();
    for noted in [true, false] {
        let mut a = at(Screen::Nearby);
        a.nearby.picked = Some(device(1, &"W".repeat(32)));
        a.nearby.step = Pick::Code {
            code: "0427".into(),
            noted,
        };
        all.push(a);
    }
    for screen in [Screen::Move, Screen::Done, Screen::Text] {
        for step in [Step::Offer, Step::Compare, Step::Full, Step::Differed] {
            let mut a = at(screen);
            a.trust = Some(Offer {
                secret: None,
                picked: Some("日本語のデバイス".into()),
                code: None,
                step,
            });
            all.push(a);
        }
    }
    for a in &all {
        for w in (0..=130).step_by(7) {
            for h in 0..=45 {
                let _ = draw(a, w, h);
            }
        }
    }
}

// ---- Several receivers. Nothing here uses the network: the transfers are
// started in a runtime that never runs, and the tests say what they report.

/// A ticket nobody has, a new one for each number.
fn made_up(n: usize) -> String {
    format!("srs2endpoint{}", "abcdefghij".repeat(n + 2))
}

struct Group {
    a: App,
    told: tokio::sync::mpsc::UnboundedReceiver<Say>,
    /// Every ticket that was handed over.
    tickets: Vec<String>,
    dir: std::path::PathBuf,
    /// The transfers of this test never get to run in it.
    _runtime: tokio::runtime::Runtime,
}

impl Group {
    /// The first receiver has its ticket and accepted.
    fn start(name: &str) -> Self {
        let dir = scratch(name);
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut a = app(true);
        a.config = Some(dir.clone());
        {
            let _in = runtime.enter();
            let nothing = srsendd_core::Content::Text("made up".into());
            a.start_send(nothing, vec!["holiday.zip".into()]);
        }
        let (orders, told) = tokio::sync::mpsc::unbounded_channel();
        a.on_event(Event::Ticket {
            ticket: made_up(0),
            summary: summary(),
        });
        a.on_key(key(KeyCode::Char('n')));
        a.orders = Some(orders);
        let mut g = Self {
            a,
            told,
            tickets: Vec::new(),
            dir,
            _runtime: runtime,
        };
        g.pick(1, "Phone 1");
        press(&mut g.a, "y");
        g.arrived();
        g.a.on_event(Event::Connected);
        g.a.on_event(Event::Accepted { resumed: 0 });
        assert_eq!(g.a.screen, Screen::Move);
        g
    }

    /// Picks a device, up to the code.
    fn pick(&mut self, n: u8, name: &str) {
        self.a.on_found(Found::List(vec![device(n, name)]));
        self.a.on_key(key(KeyCode::Enter));
        let turn = asked(&mut self.told, &format!("id{n}"));
        self.a.on_found(Found::Code(turn, "0427".into()));
    }

    /// The ticket was told to the search, and it arrived. Gives the turn.
    fn ticket(&mut self) -> u64 {
        match self.told.try_recv() {
            Ok(Say::Same(turn, ticket)) => {
                assert!(!self.tickets.contains(&ticket), "a ticket was used again");
                self.tickets.push(ticket);
                turn
            }
            _ => panic!("no ticket was handed over"),
        }
    }

    fn arrived(&mut self) {
        let turn = self.ticket();
        let n = self.tickets.len() as u8;
        let secret = PairSecret::from_bytes([n; 32]);
        self.a.on_found(Found::Sent(turn, Some(secret)));
    }

    fn yes(&mut self) {
        let _in = self._runtime.enter();
        press(&mut self.a, "y");
    }

    /// The transfer of the picked device has its ticket.
    fn made(&mut self) {
        let ticket = Event::Ticket {
            ticket: made_up(self.tickets.len()),
            summary: summary(),
        };
        self.a.event_of(Which::Fresh, ticket);
    }

    fn add(&mut self, n: u8, name: &str) {
        press(&mut self.a, "a");
        assert_eq!(self.a.screen, Screen::Nearby);
        self.pick(n, name);
        self.yes();
        assert!(
            self.told.try_recv().is_err(),
            "something went before there was a ticket"
        );
        self.made();
        self.arrived();
        assert_eq!(self.a.screen, Screen::Many);
    }

    fn half(&mut self, i: usize) {
        self.a.event_of(Which::Row(i), Event::Connected);
        self.a
            .event_of(Which::Row(i), Event::Accepted { resumed: 0 });
        let total = summary().bytes;
        let done = total / 2;
        self.a
            .event_of(Which::Row(i), Event::Progress { done, total });
    }

    fn end(&mut self, i: usize, result: Result<Done, srsendd_core::Error>) {
        self.a.on_act(Which::Row(i), Act::End(result));
    }

    fn states(&self) -> Vec<State> {
        self.a.lines().into_iter().map(|l| l.state).collect()
    }

    /// Whether each transfer was asked to stop.
    fn stopped(&self) -> Vec<bool> {
        let stop = |r: &super::many::Row| r.stop.as_ref().is_some_and(|s| *s.borrow());
        self.a.rows.iter().map(stop).collect()
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn adding_is_offered_only_for_a_transfer_that_was_handed_over_nearby() {
    let mut a = at(Screen::Move);
    assert!(!text(&a, 80, 24).contains("Add a receiver"));
    press(&mut a, "a");
    assert_eq!(a.screen, Screen::Move);
    let mut g = Group::start("many-offer");
    for (w, h) in SIZES {
        let shown = text(&g.a, w, h);
        assert!(shown.contains("a Add a receiver"), "{shown}");
    }
    // Going back without one: the screen of one transfer again.
    press(&mut g.a, "a");
    let shown = text(&g.a, 80, 24);
    assert!(
        shown.contains("Phone 1 0%") && !shown.contains("QR"),
        "{shown}"
    );
    g.a.on_key(key(KeyCode::Esc));
    assert!(g.a.screen == Screen::Move && g.a.rows.is_empty() && g.a.adding.is_none());
}

#[test]
fn every_receiver_gets_a_ticket_of_its_own() {
    let mut g = Group::start("many-tickets");
    g.add(2, "Phone 2");
    // One that does not work, and one that is left while its ticket is made.
    press(&mut g.a, "a");
    g.pick(3, "Phone 3");
    g.yes();
    g.made();
    let turn = g.ticket();
    g.a.on_found(Found::Ended(turn));
    assert!(g.a.fresh.is_none() && g.a.rows.len() == 2);
    assert!(text(&g.a, 80, 24).contains("That did not work. Try again."));
    g.pick(3, "Phone 3");
    g.yes();
    g.a.on_key(key(KeyCode::Esc));
    assert!(g.a.fresh.is_none());
    assert!(matches!(g.told.try_recv(), Ok(Say::Drop)), "not told");
    g.pick(3, "Phone 3");
    g.yes();
    g.made();
    g.arrived();
    assert_eq!((g.a.rows.len(), g.tickets.len()), (3, 4));
}

#[test]
fn the_first_ticket_is_not_given_to_a_second_device() {
    let mut g = Group::start("many-first");
    // The same from the start, but the first device does not take it.
    g.a.on_event(Event::Left);
    g.a.go(Screen::Nearby);
    g.a.nearby = Default::default();
    g.pick(2, "Phone 2");
    g.yes();
    assert!(
        g.told.try_recv().is_err(),
        "the ticket of another device went"
    );
    g.a.on_event(Event::Ticket {
        ticket: made_up(1),
        summary: summary(),
    });
    g.arrived();
    assert_eq!(g.tickets.len(), 2);
    assert_eq!(g.a.lines()[0].device.name, "Phone 2");
}

#[test]
fn eight_receivers_are_the_most_and_a_failed_one_can_be_tried_again() {
    let mut g = Group::start("many-limit");
    for n in 2..=8 {
        g.add(n, &format!("Phone {n}"));
    }
    assert_eq!(g.a.rows.len(), MOST);
    // The offer of trust is in the place of the note until it is answered.
    press(&mut g.a, "n");
    for (w, h) in SIZES {
        let shown = text(&g.a, w, h);
        assert!(shown.contains("8 receivers is the most."), "{shown}");
        assert!(!shown.contains("Add a receiver"), "{shown}");
        for n in 1..=8 {
            assert!(shown.contains(&format!("Phone {n}")), "{shown}");
        }
    }
    press(&mut g.a, "a");
    assert_eq!(g.a.screen, Screen::Many);
    g.end(3, Err(srsendd_core::Error::Declined));
    press(&mut g.a, "a");
    g.a.on_found(Found::List(vec![device(20, "Another")]));
    g.a.on_key(key(KeyCode::Enter));
    assert!(g.told.try_recv().is_err(), "a ninth was asked");
    for (w, h) in SIZES {
        let shown = text(&g.a, w, h);
        assert!(shown.contains("8 receivers is the most."), "{shown}");
    }
    g.pick(21, "Phone 4");
    g.yes();
    g.made();
    g.arrived();
    assert_eq!((g.a.rows.len(), g.a.msel), (MOST, 3));
    assert_eq!(g.a.rows[3].line.state, State::Waiting);
}

#[test]
fn one_that_fails_declines_or_leaves_does_not_disturb_the_others() {
    let mut g = Group::start("many-fail");
    for n in 2..=4 {
        g.add(n, &format!("Phone {n}"));
    }
    for i in 0..4 {
        g.half(i);
    }
    g.end(
        1,
        Err(srsendd_core::Error::Failed("the disk is full".into())),
    );
    g.end(2, Err(srsendd_core::Error::Declined));
    g.a.event_of(Which::Row(3), Event::Left);
    let failed = State::Failed("the disk is full".into());
    assert_eq!(
        g.states(),
        [State::Sending, failed, State::Declined, State::Lost]
    );
    assert_eq!(g.stopped(), [false; 4]);
    assert_eq!(g.a.screen, Screen::Many);
    let shown = text(&g.a, 80, 24);
    for word in ["sending", "failed", "declined", "lost connection", "50%"] {
        assert!(shown.contains(word), "{word}\n{shown}");
    }
    g.a.msel = 1;
    press(&mut g.a, "n");
    assert!(text(&g.a, 80, 24).contains("the disk is full"));
    // The one that was lost comes back.
    g.a.event_of(Which::Row(3), Event::Accepted { resumed: 9 });
    let done = || Ok(Done::default());
    g.end(0, done());
    g.end(3, done());
    for (w, h) in SIZES {
        let shown = text(&g.a, w, h);
        assert!(shown.contains("Sent to 2 of 4"), "{shown}");
        assert!(shown.contains("Not sent to: Phone 2"), "{shown}");
    }
    assert_eq!(g.a.outcome.code, 1);
    assert_eq!(g.a.outcome.lines[1], "Not sent to: Phone 2, Phone 3");
    // One entry for each, with its own end and no ticket.
    let past = super::history::load(&g.dir);
    let ends: Vec<&str> = past.iter().map(|p| p.result.as_str()).collect();
    assert_eq!(ends, ["failed", "declined", "done", "done"]);
    let file = std::fs::read_to_string(g.dir.join("history")).unwrap();
    assert!(!file.contains("endpoint"), "a ticket is in the history");
    // After all have ended, Enter begins again.
    g.a.on_key(key(KeyCode::Enter));
    assert!(g.a.screen == Screen::Send && g.a.rows.is_empty());
}

#[test]
fn a_first_transfer_that_ends_while_a_device_is_picked_is_in_the_list() {
    let mut g = Group::start("many-ended");
    press(&mut g.a, "a");
    g.pick(2, "Phone 2");
    g.a.on_act(Which::One, Act::End(Ok(Done::default())));
    assert_eq!(g.a.screen, Screen::Nearby);
    // The question about the code is still there.
    assert!(text(&g.a, 80, 24).contains("Does Phone 2 show the same code?"));
    g.yes();
    g.made();
    g.arrived();
    assert_eq!(g.states(), [State::Done, State::Waiting]);
    assert_eq!(super::history::load(&g.dir).len(), 1);
    // Going back instead shows how it ended, and one can still be added.
    let mut g = Group::start("many-ended-2");
    press(&mut g.a, "a");
    g.a.on_act(Which::One, Act::End(Ok(Done::default())));
    g.a.on_key(key(KeyCode::Esc));
    assert_eq!(g.a.screen, Screen::Done);
    assert!(text(&g.a, 80, 24).contains("Add a receiver"));
    g.add(2, "Phone 2");
    assert_eq!(g.states(), [State::Done, State::Waiting]);
}

#[test]
fn an_offer_of_trust_belongs_to_its_own_receiver() {
    let mut g = Group::start("many-trust");
    g.add(2, "Phone 2");
    for (w, h) in SIZES {
        let shown = text(&g.a, w, h);
        for word in ["Trust Phone 2?", "Trust this device", "Not now"] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    g.a.on_key(key(KeyCode::Up));
    assert!(text(&g.a, 80, 24).contains("Trust Phone 1?"));
    press(&mut g.a, "n");
    assert!(g.a.rows[0].trust.is_none() && g.a.rows[1].trust.is_some());
    g.a.on_key(key(KeyCode::Down));
    press(&mut g.a, "t");
    let list = trusted::load(&g.dir);
    assert!(list.len() == 1 && list[0].name == "Phone 2");
    assert!(
        list[0].secret.to_bytes() == [2; 32],
        "the secret of another device was stored"
    );
}

#[test]
fn one_can_be_stopped_and_all_of_them() {
    let mut g = Group::start("many-stop");
    g.add(2, "Phone 2");
    g.add(3, "Phone 3");
    for i in 0..3 {
        g.half(i);
    }
    g.a.msel = 1;
    press(&mut g.a, "s");
    for (w, h) in SIZES {
        assert!(text(&g.a, w, h).contains("Stop sending to Phone 2?"));
    }
    press(&mut g.a, "n");
    assert_eq!(g.stopped(), [false; 3]);
    press(&mut g.a, "sy");
    assert_eq!(g.stopped(), [false, true, false]);
    g.end(1, Err(srsendd_core::Error::Cancelled));
    assert_eq!(g.states()[1], State::Stopped);
    // Nothing is left to stop there.
    press(&mut g.a, "s");
    assert!(!g.a.ask_one);
    // Esc and Ctrl+C ask before they stop all.
    for k in [key(KeyCode::Esc), ctrl_c()] {
        g.a.on_key(k);
        for (w, h) in SIZES {
            assert!(text(&g.a, w, h).contains("Stop all transfers?"));
        }
        assert!(!g.a.quit);
        press(&mut g.a, "n");
        assert_eq!(g.stopped(), [false; 3]);
    }
    // Also while another one is picked.
    press(&mut g.a, "a");
    g.a.on_key(ctrl_c());
    assert!(!g.a.quit && text(&g.a, 80, 24).contains("Stop all transfers?"));
    press(&mut g.a, "y");
    assert_eq!(g.stopped(), [true, false, true]);
    g.end(0, Err(srsendd_core::Error::Cancelled));
    g.end(2, Ok(Done::default()));
    assert_eq!(g.a.screen, Screen::Many);
    assert!(text(&g.a, 80, 24).contains("Sent to 1 of 3"));
    let past = super::history::load(&g.dir);
    let ends: Vec<&str> = past.iter().map(|p| p.result.as_str()).collect();
    assert_eq!(ends, ["stopped", "stopped", "done"]);
}

#[test]
fn a_device_is_not_sent_to_twice_at_once() {
    let mut g = Group::start("many-twice");
    g.add(2, "Phone 2");
    press(&mut g.a, "a");
    g.a.on_found(Found::List(vec![device(2, "Phone 2")]));
    g.a.on_key(key(KeyCode::Enter));
    assert!(g.told.try_recv().is_err(), "it was asked again");
    for (w, h) in SIZES {
        let shown = text(&g.a, w, h);
        for word in ["You are already sending to", "sending now"] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    // Another id with the name may be another device: it is said, and allowed.
    g.pick(9, "Phone 2");
    for (w, h) in SIZES {
        let shown = text(&g.a, w, h);
        for word in ["already sending to a device", "Same, send", "Different"] {
            assert!(shown.contains(word), "{w}x{h} {word}\n{shown}");
        }
    }
    press(&mut g.a, "n");
    assert!(matches!(g.told.try_recv(), Ok(Say::Drop)), "not told");
    // A trusted one proves that it is the same, whatever its name.
    g.a.on_found(Found::List(vec![device(10, "New name")]));
    g.a.on_key(key(KeyCode::Enter));
    let turn = asked(&mut g.told, "id10");
    g.a.on_found(Found::Known(turn, trusted("Phone 2", 2)));
    assert!(matches!(g.told.try_recv(), Ok(Say::Drop)), "not told");
    assert!(g.a.fresh.is_none() && matches!(g.a.nearby.step, Pick::List));
    assert!(text(&g.a, 80, 24).contains("You are already sending to New name."));
}

#[test]
fn a_known_device_and_a_new_name_work_when_one_is_added() {
    let mut g = Group::start("many-known");
    trusted::add(&g.dir, "Mac", PairSecret::from_bytes([7; 32]), None).unwrap();
    press(&mut g.a, "a");
    g.a.on_found(Found::List(vec![device(2, "Desk")]));
    g.a.on_key(key(KeyCode::Enter));
    let turn = asked(&mut g.told, "id2");
    let mac = trusted::load(&g.dir).remove(0);
    g.a.on_found(Found::Known(turn, mac));
    assert!(g.a.fresh.is_none() && text(&g.a, 80, 24).contains("This is Mac"));
    g.yes();
    g.made();
    let turn = g.ticket();
    g.a.on_found(Found::Sent(turn, None));
    assert_eq!(g.a.rows.len(), 2);
    // Known already: no offer, and its new name is stored.
    assert!(g.a.rows[1].trust.is_none());
    assert_eq!(trusted::load(&g.dir)[0].name, "Desk");
}

#[test]
fn a_transfer_that_breaks_before_its_ticket_adds_nobody() {
    let mut g = Group::start("many-early");
    press(&mut g.a, "a");
    g.pick(2, "Phone 2");
    g.yes();
    let gone = srsendd_core::Error::Failed("no network".into());
    g.a.on_act(Which::Fresh, Act::End(Err(gone)));
    assert!(g.a.fresh.is_none() && g.a.rows.is_empty() && g.a.nearby.failed);
    assert_eq!(g.a.screen, Screen::Nearby);
    // One that was so quick that it ended before Nearby had the answer.
    let _ = g.told.try_recv();
    g.pick(2, "Phone 2");
    g.yes();
    g.made();
    g.a.event_of(Which::Fresh, Event::Connected);
    g.a.on_act(Which::Fresh, Act::End(Ok(Done::default())));
    g.arrived();
    assert_eq!(g.states(), [State::Sending, State::Done]);
    assert!(g.a.rows[1].trust.is_some());
}

#[test]
fn the_list_of_receivers_works_with_the_mouse() {
    use ratatui::crossterm::event::{MouseButton, MouseEventKind};
    let click = MouseEventKind::Down(MouseButton::Left);
    for (w, h, narrow) in [(80, 24, false), (40, 20, true)] {
        let mut g = Group::start(&format!("many-mouse-{w}"));
        g.a.size = (w.into(), h.into());
        g.a.narrow = narrow;
        g.add(2, "Phone 2");
        press(&mut g.a, "n");
        let place = |a: &App, word: &str| {
            let shown = rows(&draw(a, w, h));
            let y = shown.iter().position(|r| r.contains(word)).unwrap();
            let x = shown[y].find(word).unwrap();
            (shown[y][..x].chars().count() as i32, y as i32)
        };
        let hit = |g: &mut Group, word: &str| {
            let (x, y) = place(&g.a, word);
            g.a.on_mouse(click, x, y, narrow);
        };
        hit(&mut g, "Phone 1");
        assert_eq!(g.a.msel, 0);
        hit(&mut g, "Not now");
        assert!(g.a.rows[0].trust.is_none());
        hit(&mut g, "s stop");
        assert!(g.a.ask_one);
        hit(&mut g, "Yes, stop");
        assert_eq!(g.stopped(), [true, false]);
        g.a.on_mouse(MouseEventKind::ScrollDown, 5, 7, narrow);
        assert_eq!(g.a.msel, 1);
        g.a.on_key(key(KeyCode::Esc));
        hit(&mut g, "No, go on");
        assert!(!g.a.ask_stop);
        hit(&mut g, "Add a receiver");
        assert_eq!(g.a.screen, Screen::Nearby);
    }
}

#[test]
fn a_busy_transfer_does_not_keep_the_others_waiting() {
    use std::task::{Context, Poll, Waker};
    let mut g = Group::start("many-fair");
    g.add(2, "Phone 2");
    // Both have more to say all the time.
    let mut say = Vec::new();
    for row in &mut g.a.rows {
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        row.start.as_mut().unwrap().events = rx;
        say.push(tx);
    }
    let mut served = Vec::new();
    for _ in 0..4 {
        for tx in &say {
            let _ = tx.send(Event::Debug(String::new()));
        }
        let mut cx = Context::from_waker(Waker::noop());
        let Poll::Ready((which, act)) = g.a.poll_act(&mut cx) else {
            panic!("nothing came");
        };
        served.push(which);
        g.a.on_act(which, act);
    }
    let (a, b) = (Which::Row(0), Which::Row(1));
    assert!(served == [a, b, a, b] || served == [b, a, b, a]);
}

#[test]
fn no_size_or_name_breaks_the_list_of_receivers() {
    let bad = "evil\x1b[2J\x07\u{202e}\r\nname";
    let mut g = Group::start("many-sizes");
    for (n, name) in ["日本語のデバイス日本語のデバイス", bad, &"W".repeat(32)]
        .into_iter()
        .enumerate()
    {
        g.add(n as u8 + 2, name);
    }
    let why = "a reason ".repeat(60);
    g.end(1, Err(srsendd_core::Error::Failed(why)));
    for ask in 0..4 {
        (g.a.ask_one, g.a.ask_stop) = (ask == 1, ask == 2);
        for i in 0..4 {
            g.a.msel = i;
            if ask == 3 {
                g.a.rows[i].trust = None;
            }
            for w in (0..=130).step_by(13) {
                for h in 0..=45 {
                    for row in rows(&draw(&g.a, w, h)) {
                        assert!(!row.chars().any(|c| c.is_control() || c == '\u{202e}'));
                    }
                }
            }
            // The rule and the keys are never written over.
            for (w, h) in [(80, 24), (40, 20)] {
                let shown = rows(&draw(&g.a, w, h));
                assert!(shown[usize::from(h) - 2].contains("────────"), "{shown:#?}");
            }
        }
    }
}

#[test]
fn the_first_click_on_a_trusted_device_only_marks_it() {
    use ratatui::crossterm::event::{MouseButton, MouseEventKind};
    let dir = scratch("first-click");
    trusted::add(&dir, "Phone", PairSecret::from_bytes([1; 32]), None).unwrap();
    let mut a = app(true);
    a.config = Some(dir.clone());
    press(&mut a, "3");
    a.on_key(key(KeyCode::Up));
    a.on_key(key(KeyCode::Enter));
    assert_eq!(a.screen, Screen::Trusted);
    // The screen opens with the mark on this row: that is not a first click.
    let click = MouseEventKind::Down(MouseButton::Left);
    a.on_mouse(click, 5, 8, false);
    assert!(
        !trusted::load(&dir)[0].auto_accept,
        "one click turned automatic accept on"
    );
    a.on_mouse(click, 5, 8, false);
    assert!(trusted::load(&dir)[0].auto_accept);
    // A key in between: the next click is a first one again.
    a.on_key(key(KeyCode::Down));
    a.on_mouse(click, 5, 8, false);
    assert!(trusted::load(&dir)[0].auto_accept);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_ticket_of_a_newer_version_says_to_update() {
    let dir = scratch("newer-ticket");
    // What the engine says to this ticket, on the screen.
    let problem = async |ticket: &str| {
        let (events, _inbox) = tokio::sync::mpsc::unbounded_channel();
        let (_stop, stopped) = tokio::sync::watch::channel(false);
        let config = srsendd_core::ReceiveConfig {
            ticket: ticket.into(),
            out: dir.join("out"),
            data: dir.join("data"),
            relay: srsendd_core::Relay::Off,
            network: srsendd_core::Network::default(),
            changes: None,
            name: None,
        };
        let mut a = app(true);
        a.role = Role::Recv;
        a.screen = Screen::Contact;
        a.finished(srsendd_core::receive(config, events, stopped).await);
        (a.trouble.clone(), text(&a, 80, 24))
    };
    // Made up: the ticket version after the newest one.
    let (_, shown) = problem("srs3endpointabc").await;
    assert!(shown.contains("update srsendd"), "{shown}");
    assert!(!shown.contains("not complete"), "{shown}");
    // What is no ticket at all is still a link that is not complete.
    let (trouble, shown) = problem("half a li").await;
    assert_eq!(trouble, Some(Trouble::BadLink), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_panic_on_another_thread_leaves_the_terminal_alone() {
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    static RESTORED: AtomicUsize = AtomicUsize::new(0);
    fn restore() {
        RESTORED.fetch_add(1, SeqCst);
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(super::screen_hook(restore, Box::new(|_| {})));
    // A transfer that panics is caught, and the screen goes on.
    let _ = std::thread::spawn(|| panic!("elsewhere")).join();
    let elsewhere = RESTORED.load(SeqCst);
    let _ = std::panic::catch_unwind(|| panic!("the screen"));
    let here = RESTORED.load(SeqCst);
    std::panic::set_hook(previous);
    assert_eq!(
        elsewhere, 0,
        "the terminal was put back under a running screen"
    );
    assert_eq!(here, 1);
}

#[test]
fn a_save_folder_is_stored_as_a_whole_path() {
    let mut a = app(true);
    let type_folder = |a: &mut App, folder: &str| {
        a.screen = Screen::Home;
        press(a, "3");
        a.on_key(key(KeyCode::Enter));
        assert!(a.editing_dir);
        a.input.clear();
        press(a, folder);
        a.on_key(key(KeyCode::Enter));
        a.settings.dir.clone()
    };
    // The home folder, not a folder called "~" where the program was started.
    let home = super::settings::home().unwrap();
    assert_eq!(
        type_folder(&mut a, "~/srsendd-not-there"),
        home.join("srsendd-not-there")
    );
    assert_eq!(type_folder(&mut a, "~"), home);
    // A folder without its start is below the folder of now, and stays there.
    let here = std::env::current_dir().unwrap();
    assert_eq!(
        type_folder(&mut a, "srsendd-not-there"),
        here.join("srsendd-not-there")
    );
}

#[test]
fn the_end_of_a_declined_transfer_leaves_the_next_screen_alone() {
    let (tx, _rx) = tokio::sync::oneshot::channel();
    let mut a = app(true);
    a.role = Role::Recv;
    let _stopped = a.hold_a_transfer();
    a.on_event(srsendd_core::Event::Offer {
        summary: summary(),
        reply: tx,
    });
    press(&mut a, "n");
    assert_eq!(a.screen, Screen::Home);
    // The sender has not closed yet, and the person goes on.
    press(&mut a, "3");
    a.on_key(key(KeyCode::Enter));
    assert!(a.screen == Screen::Settings && a.editing_dir);
    a.finished(Err(srsendd_core::Error::Declined));
    assert_eq!(a.screen, Screen::Settings, "thrown out of Settings");
}

#[tokio::test]
async fn a_transfer_that_is_stopped_by_quitting_is_in_the_history() {
    let dir = scratch("quit");
    let mut a = at(Screen::Move);
    a.config = Some(dir.clone());
    let (_events, inbox) = tokio::sync::mpsc::unbounded_channel();
    let mut stopped = a.hold_a_transfer();
    a.start = Some(super::state::Running {
        events: inbox,
        task: tokio::spawn(async move {
            let _ = stopped.wait_for(|s| *s).await;
            Err(srsendd_core::Error::Stopped)
        }),
    });
    a.close().await;
    let file = std::fs::read_to_string(dir.join("history")).unwrap_or_default();
    assert!(
        file.contains("\tstopped\t") && file.contains("holiday.zip"),
        "the history has {file:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
