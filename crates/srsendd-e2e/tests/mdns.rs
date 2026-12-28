//! Local network discovery (mDNS) is off unless `--mdns` is given.

mod common;

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use common::*;
use socket2::{Domain, Protocol, Socket, Type};

/// The tests listen on one port for what any program on the machine sends, so
/// they take turns.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

const GROUP: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);

/// A device on the network that listens for mDNS: a socket on port 5353 that
/// has joined the multicast group, sharing the port with whatever else is there.
fn listener() -> UdpSocket {
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).unwrap();
    socket.set_reuse_address(true).unwrap();
    #[cfg(all(unix, not(any(target_os = "solaris", target_os = "illumos"))))]
    socket.set_reuse_port(true).unwrap();
    socket
        .bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, 5353)).into())
        .unwrap();
    // The interface the system picks, and loopback: where a program started
    // by this test sends is not known, and one join is enough to hear it.
    let joined = [Ipv4Addr::UNSPECIFIED, Ipv4Addr::LOCALHOST]
        .into_iter()
        .filter(|interface| socket.join_multicast_v4(&GROUP, interface).is_ok())
        .count();
    assert!(joined > 0, "cannot listen for mDNS on this machine");
    socket
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    socket.into()
}

/// True if a packet that names srsendd arrives within `wait`.
fn hears_srsendd(socket: &UdpSocket, wait: Duration) -> bool {
    let end = Instant::now() + wait;
    let mut buf = [0u8; 9000];
    while Instant::now() < end {
        if let Ok((n, _)) = socket.recv_from(&mut buf)
            && buf[..n]
                .windows(7)
                .any(|w| w.eq_ignore_ascii_case(b"srsendd"))
        {
            return true;
        }
    }
    false
}

/// Waits until what a program that was just stopped had sent has gone by.
fn settle(socket: &UdpSocket) {
    for _ in 0..10 {
        if !hears_srsendd(socket, Duration::from_millis(1500)) {
            return;
        }
    }
}

/// What to print when nothing was heard: what the program wrote, without its
/// ticket, and what this machine answers to a packet sent to the group. Where
/// the system does not let a program reach the local network, the send fails
/// and its error says so.
fn why(program: &Running) -> String {
    let wrote: Vec<String> = program
        .output()
        .lines()
        .filter(|line| !line.contains("srs2endpoint") && !line.contains("srsendpoint"))
        .map(str::to_owned)
        .collect();
    let sent = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
        .and_then(|socket| socket.send_to(b"probe", (GROUP, 5353)))
        .map_or_else(|e| format!("fails: {e}"), |_| "works".to_owned());
    format!(
        "a send from this test to the mDNS group {sent}\nthe program wrote:\n{}",
        wrote.join("\n")
    )
}

/// Announcements come about every second; this is long enough for several.
const LISTEN: Duration = Duration::from_secs(6);

#[test]
fn a_default_sender_is_silent_and_one_with_mdns_is_heard() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let s = Sandbox::new("mdns-send");
    let src = s.file("src/a.bin", 1000);
    let ear = listener();

    // The listener works: it hears a sender that was asked to announce.
    let (loud, _ticket) = sender(&s, &["--mdns".as_ref(), src.as_os_str()]);
    assert!(
        hears_srsendd(&ear, LISTEN),
        "the listener heard nothing from a sender started with --mdns\n{}",
        why(&loud)
    );
    drop(loud);

    let (quiet, _ticket) = sender(&s, &[src.as_os_str()]);
    // Whatever the first sender sent before it stopped is out of the way.
    settle(&ear);
    assert!(
        !hears_srsendd(&ear, LISTEN),
        "a default sender was heard on the local network"
    );
    drop(quiet);
}

#[test]
fn a_default_receiver_does_not_look_and_one_with_mdns_does() {
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let s = Sandbox::new("mdns-recv");
    let src = s.file("src/a.bin", 1000);
    let ear = listener();
    // A ticket of a sender that is gone: the receiver keeps looking for it.
    let (gone, ticket) = sender(&s, &[src.as_os_str()]);
    drop(gone);
    settle(&ear);

    let quiet = receiver(&s, &ticket, &[]);
    assert!(
        !hears_srsendd(&ear, LISTEN),
        "a default receiver was heard on the local network"
    );
    drop(quiet);

    let loud = receiver(&s, &ticket, &["--mdns"]);
    assert!(
        hears_srsendd(&ear, LISTEN),
        "a receiver started with --mdns did not look on the local network\n{}",
        why(&loud)
    );
    drop(loud);
}

#[test]
fn a_transfer_works_with_mdns_on_and_with_the_old_flag() {
    // It announces itself, and the two tests above listen for silence.
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let s = Sandbox::new("mdns-flags");
    let src = s.file("src/a.bin", 3 * 1024 * 1024 + 7);
    let (send, ticket) = sender(&s, &["--mdns".as_ref(), src.as_os_str()]);
    let (code, out) = receiver(&s, &ticket, &["--mdns"]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(send.finish().0, 0);

    // `--no-mdns` from an old script is still accepted.
    let src = s.file("src2/b.bin", 100);
    let (send, ticket) = sender(&s, &["--no-mdns".as_ref(), src.as_os_str()]);
    let (code, out) = receiver(&s, &ticket, &["--no-mdns"]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(send.finish().0, 0);
}

#[test]
fn help_shows_mdns_and_hides_the_old_flag() {
    let out = std::process::Command::new(bin())
        .arg("--help")
        .output()
        .unwrap();
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(help.contains("--mdns"), "{help}");
    assert!(!help.contains("--no-mdns"), "{help}");
}

/// The full screen and the Android app have no setting: both ask for the
/// default, which the core test above holds at off.
#[test]
fn the_screen_and_the_app_take_the_default() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in [
        "crates/srsendd/src/tui/state.rs",
        "crates/srsendd-android/src/lib.rs",
    ] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(text.contains("Network::default()"), "{file}");
        assert!(!text.contains("mdns: true"), "{file}");
    }
}

trait TapYes {
    fn tap_yes(self) -> Self;
}

impl TapYes for Running {
    fn tap_yes(mut self) -> Self {
        self.wait_for("Accept? [y/N]");
        self.answer("y");
        self
    }
}
