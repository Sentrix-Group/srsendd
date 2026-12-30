//! Ordinary transfers.

mod common;

use common::*;

#[test]
fn files_folders_and_empty_things_arrive_intact() {
    let s = Sandbox::new("tree");
    s.file("src/photos/a.bin", 9 * 1024 * 1024 + 123);
    s.file("src/photos/sub/b.bin", 4 * 1024 * 1024);
    s.file("src/photos/zero", 0);
    std::fs::create_dir_all(s.path("src/photos/empty")).unwrap();
    s.file("src/note with space.txt", 3);
    let (photos, note) = (s.path("src/photos"), s.path("src/note with space.txt"));
    let (send, ticket) = sender(&s, &[photos.as_os_str(), note.as_os_str()]);
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("RECEIVED  4 files"), "{out}");
    assert!(out.contains("VERIFIED"), "{out}");
    let (code, sent) = send.finish();
    assert_eq!(code, 0, "{sent}");
    assert!(sent.contains("SENT      4 files"), "{sent}");
    for name in [
        "photos/a.bin",
        "photos/sub/b.bin",
        "photos/zero",
        "note with space.txt",
    ] {
        let (a, b) = (s.path("src").join(name), s.path("out").join(name));
        assert_eq!(
            std::fs::read(a).unwrap(),
            std::fs::read(b).unwrap(),
            "{name}"
        );
    }
    assert!(s.path("out/photos/empty").is_dir());
    assert!(!s.part("out/photos", "a.bin").exists());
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

#[test]
fn a_transfer_works_with_discovery_and_port_mapping_off() {
    let s = Sandbox::new("quiet");
    let src = s.file("src/a.bin", 3 * 1024 * 1024 + 7);
    let (send, ticket) = sender(
        &s,
        &[
            "--no-mdns".as_ref(),
            "--no-port-mapping".as_ref(),
            src.as_os_str(),
        ],
    );
    let (code, out) = receiver(&s, &ticket, &["--no-mdns", "--no-port-mapping"])
        .tap_yes()
        .finish();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("VERIFIED"), "{out}");
    assert_eq!(send.finish().0, 0);
    assert_eq!(
        std::fs::read(s.path("out/a.bin")).unwrap(),
        std::fs::read(&src).unwrap()
    );
}

#[test]
fn an_existing_file_is_not_overwritten() {
    let s = Sandbox::new("keep");
    let src = s.file("src/a.txt", 100);
    s.file("out/a.txt", 5);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let (code, out) = receiver(&s, &ticket, &["-v"]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(std::fs::read(s.path("out/a.txt")).unwrap(), noise(5));
    assert_eq!(std::fs::read(s.path("out/a (1).txt")).unwrap(), noise(100));
    assert_eq!(send.finish().0, 0);
}

#[test]
fn more_than_ten_thousand_files_arrive() {
    let s = Sandbox::new("many");
    for i in 0..10_500 {
        s.file(&format!("src/camera/IMG_{i:05}.jpg"), 10);
    }
    let dir = s.path("src/camera");
    let (send, ticket) = sender(&s, &[dir.as_os_str()]);
    let mut recv = receiver(&s, &ticket, &[]);
    let offer = recv.wait_for("Accept? [y/N]");
    // A summary, not ten thousand names.
    assert!(
        offer.contains("10500 files") && !offer.contains("IMG_00001"),
        "{offer}"
    );
    recv.answer("y");
    let (code, out) = recv.finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(send.finish().0, 0);
    assert_eq!(
        std::fs::read_dir(s.path("out/camera")).unwrap().count(),
        10_500
    );
}

#[test]
fn text_is_printed_escaped_and_written_nowhere() {
    let s = Sandbox::new("text");
    let (send, ticket) = sender(&s, &["--text".as_ref(), "hi\x1b[2J\nsecond line".as_ref()]);
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("hi\\u{1b}[2J\nsecond line"), "{out}");
    assert!(!out.contains('\x1b'), "{out:?}");
    assert!(!s.path("out").exists());
    assert_eq!(send.finish().0, 0);
}

#[test]
fn a_text_from_windows_is_shown_without_its_line_end_bytes() {
    let s = Sandbox::new("text-crlf");
    let (send, ticket) = sender(&s, &["--text".as_ref(), "one\r\ntwo".as_ref()]);
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("one\ntwo"), "{out:?}");
    assert!(!out.contains("\\u{d}"), "{out:?}");
    assert_eq!(send.finish().0, 0);
}

/// macOS allows a program 256 open files unless it asks for more. The test
/// runner asks for more, so the receiver is started under the small limit.
#[cfg(unix)]
#[test]
fn many_small_files_arrive_with_few_open_files_allowed() {
    let s = Sandbox::new("few-open");
    for i in 0..600 {
        s.file(&format!("src/many/f{i:03}.bin"), 10);
    }
    let dir = s.path("src/many");
    let (send, ticket) = sender(&s, &[dir.as_os_str()]);
    let mut c = std::process::Command::new("sh");
    c.args(["-c", "ulimit -Sn 256 && exec \"$@\"", "sh"])
        .arg(bin())
        .args(["--relay", "off"])
        .env("SRSENDD_DATA_DIR", s.path("data"))
        .args(["recv", &ticket, "--yes", "--out"])
        .arg(s.path("out"));
    let (code, out) = Running::start(c).finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(send.finish().0, 0);
    assert_eq!(std::fs::read_dir(s.path("out/many")).unwrap().count(), 600);
}

#[test]
fn json_output_is_one_event_per_line_without_ansi() {
    let s = Sandbox::new("json");
    let src = s.file("src/a.bin", 1000);
    let mut c = s.command();
    c.args(["--json", "--color", "always", "send"]).arg(&src);
    let send = Running::start(c);
    let out = send.wait_for("\"ticket\":\"");
    let ticket = out
        .split("\"ticket\":\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let mut c = s.command();
    c.args([
        "--json", "--color", "always", "recv", ticket, "--yes", "--out",
    ])
    .arg(s.path("out"));
    let (code, out) = Running::start(c).finish();
    assert_eq!(code, 0, "{out}");
    for line in out.lines() {
        assert!(
            line.starts_with("{\"schema_version\":1,\"event\":\""),
            "{line}"
        );
        assert!(line.ends_with('}') && !line.contains('\x1b'), "{line}");
    }
    for event in [
        "offer",
        "accepted",
        "progress",
        "file_done",
        "verified",
        "done",
    ] {
        assert!(
            out.contains(&format!("\"event\":\"{event}\"")),
            "{event}: {out}"
        );
    }
    assert_eq!(number(&out, "done", "bytes"), Some(1000));
    let (code, sent) = send.finish();
    assert_eq!(code, 0);
    // The sender's offer also has the link a phone or a browser opens.
    assert!(sent.contains(&format!("\"link\":\"https://srsendd.com/r/#{ticket}\"")));
}

#[test]
fn declining_cancels_both_sides() {
    let s = Sandbox::new("decline");
    let src = s.file("src/a.bin", 1000);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let mut recv = receiver(&s, &ticket, &[]);
    recv.wait_for("Accept? [y/N]");
    // Nothing is written while the question is open.
    std::thread::sleep(std::time::Duration::from_secs(1));
    assert!(!s.path("out").exists() && !s.path("data").exists());
    recv.answer("n");
    let (code, out) = recv.finish();
    assert_eq!(code, 3, "{out}");
    assert!(out.contains("CANCELLED"), "{out}");
    let (code, out) = send.finish();
    assert_eq!(code, 3, "{out}");
    assert!(!s.path("out").exists() && !s.path("data").exists());
}

#[test]
fn a_bad_ticket_touches_nothing() {
    let s = Sandbox::new("ticket");
    let (code, out) = receiver(&s, "srs1endpointnotaticket", &[]).finish();
    assert_eq!(code, 1, "{out}");
    assert!(!s.path("out").exists());
}

#[test]
fn no_subcommand_prints_help() {
    let s = Sandbox::new("help");
    let (code, out) = Running::start(s.command()).finish();
    assert_eq!(code, 0);
    assert!(out.contains("Usage:"), "{out}");
}

#[cfg(unix)]
#[test]
fn symlinks_are_not_sent() {
    let s = Sandbox::new("symlink");
    s.file("src/dir/real", 10);
    s.file("secret", 10);
    std::os::unix::fs::symlink(s.path("secret"), s.path("src/dir/link")).unwrap();
    let dir = s.path("src/dir");
    let (send, ticket) = sender(&s, &[dir.as_os_str()]);
    assert!(
        send.output().contains("symlink skipped"),
        "{}",
        send.output()
    );
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert!(!s.path("out/dir/link").exists());
}

#[cfg(unix)]
fn ctrl_c(running: &Running) {
    let pid = running.child.id().to_string();
    let kill = std::process::Command::new("kill")
        .args(["-INT", &pid])
        .status();
    assert!(kill.unwrap().success());
}

/// Starts a receiver, accepts, and presses Ctrl+C once data is on disk.
#[cfg(unix)]
fn stop_mid_transfer(s: &Sandbox, ticket: &str) -> String {
    let mut c = s.command();
    c.env("SRSENDD_CHECKPOINT_BYTES", "4194304")
        .args(["recv", ticket, "--yes", "--out"])
        .arg(s.path("out"));
    let recv = Running::start(c);
    let start = std::time::Instant::now();
    while !s
        .part("out", "a.bin")
        .metadata()
        .is_ok_and(|m| m.len() >= 16 << 20)
    {
        assert!(start.elapsed().as_secs() < 60, "{}", recv.output());
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    ctrl_c(&recv);
    let (code, out) = recv.finish();
    assert_eq!(code, 3, "finished before Ctrl+C landed?\n{out}");
    assert!(s.part("out", "a.bin").exists(), "{out}");
    out
}

#[cfg(unix)]
#[test]
fn ctrl_c_on_the_receiver_keeps_the_transfer_for_a_resume() {
    let s = Sandbox::new("ctrlc-recv");
    let src = s.file("src/a.bin", 96 << 20);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let out = stop_mid_transfer(&s, &ticket);
    assert!(out.contains("within 5 min"), "{out}");
    // A receiver that stopped on purpose is not a lost connection.
    let seen = send.wait_for("The receiver stopped.");
    assert!(
        seen.contains("The receiver stopped. Waiting up to 5 minutes for it to come back."),
        "{seen}"
    );
    assert!(!seen.contains("connection lost"), "{seen}");

    let (code, out) = receiver(&s, &ticket, &["-v"]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Resumed"), "{out}");
    assert!(std::fs::read(s.path("out/a.bin")).unwrap() == std::fs::read(&src).unwrap());
    assert!(!s.path("out/a (1).bin").exists());
    // Ten percent steps aside, the last line is printed once.
    assert_eq!(out.matches("100%").count(), 1, "{out}");
    let (code, out) = send.finish();
    assert_eq!(code, 0, "{out}");
}

#[cfg(unix)]
#[test]
fn a_sender_stops_waiting_for_a_receiver_that_does_not_return() {
    let s = Sandbox::new("noreturn");
    let src = s.file("src/a.bin", 96 << 20);
    let mut c = s.command();
    c.env("SRSENDD_RESUME_WAIT_SECS", "2").arg("send").arg(&src);
    let send = Running::start(c);
    let out = send.wait_for("Waiting for a receiver.");
    let ticket = out.lines().find(|l| l.starts_with("srs2endpoint")).unwrap();
    stop_mid_transfer(&s, ticket);
    let (code, out) = send.finish();
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("did not come back"), "{out}");
}

#[cfg(unix)]
#[test]
fn ctrl_c_on_the_sender_cancels_the_receiver() {
    let s = Sandbox::new("ctrlc-send");
    let src = s.file("src/a.bin", 1000);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let recv = receiver(&s, &ticket, &[]);
    recv.wait_for("Accept? [y/N]");
    ctrl_c(&send);
    let (code, out) = send.finish();
    assert_eq!(code, 3, "{out}");
    let (code, out) = recv.finish();
    assert_eq!(code, 3, "{out}");
    assert!(!s.path("out").exists());
}

#[test]
fn a_fixed_port_is_used_and_a_taken_one_is_reported() {
    let s = Sandbox::new("port");
    let src = s.file("src/a.bin", 1000);
    let free = || {
        let socket = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
        socket.local_addr().unwrap().port()
    };

    let taken = std::net::UdpSocket::bind("0.0.0.0:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let mut c = s.command();
    c.args(["send", "--port", &port]).arg(&src);
    let (code, out) = Running::start(c).finish();
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains(&format!("cannot use UDP port {port}")),
        "{out}"
    );

    let port = free();
    let args = [
        "--port".into(),
        port.to_string().into(),
        src.into_os_string(),
    ];
    let args: Vec<&std::ffi::OsStr> = args.iter().map(std::ffi::OsString::as_os_str).collect();
    let (send, ticket) = sender(&s, &args);
    assert!(std::net::UdpSocket::bind(("0.0.0.0", port)).is_err());
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    assert_eq!(send.finish().0, 0);
}

#[test]
fn a_received_file_has_the_date_it_was_received() {
    let s = Sandbox::new("date");
    let src = s.file("src/old.bin", 10);
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    let file = std::fs::File::options().write(true).open(&src).unwrap();
    file.set_modified(old).unwrap();
    drop(file);
    // Some file systems keep whole seconds or two of them.
    let before = std::time::SystemTime::now() - std::time::Duration::from_secs(3);
    let (_send, ticket) = sender(&s, &[src.as_os_str()]);
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    let got = std::fs::metadata(s.path("out/old.bin"))
        .unwrap()
        .modified()
        .unwrap();
    assert!(got >= before, "{got:?}");
    // The file on the sending side is left alone.
    let source = std::fs::metadata(&src).unwrap().modified().unwrap();
    assert_eq!(source, old);
}

#[cfg(any(windows, target_os = "macos"))]
#[test]
fn received_files_are_marked_as_downloaded() {
    let s = Sandbox::new("mark");
    let src = s.file("src/tool.exe", 10);
    let (_send, ticket) = sender(&s, &[src.as_os_str()]);
    let (code, out) = receiver(&s, &ticket, &[]).tap_yes().finish();
    assert_eq!(code, 0, "{out}");
    let file = s.path("out/tool.exe");
    #[cfg(windows)]
    {
        let mut stream = file.into_os_string();
        stream.push(":Zone.Identifier");
        assert!(
            std::fs::read_to_string(stream)
                .unwrap()
                .contains("ZoneId=3")
        );
    }
    #[cfg(target_os = "macos")]
    {
        let xattr = std::process::Command::new("xattr")
            .args(["-p", "com.apple.quarantine"])
            .arg(file)
            .output()
            .unwrap();
        assert!(String::from_utf8_lossy(&xattr.stdout).contains("srsendd"));
    }
}

#[test]
fn output_fits_40_columns() {
    let s = Sandbox::new("narrow");
    let src = s.file(
        "src/a-rather-long-holiday-photo-name-from-a-phone.jpg",
        5000,
    );
    let mut c = s.command();
    c.env("COLUMNS", "40").arg("send").arg(&src);
    let send = Running::start(c);
    let out = send.wait_for("Waiting for a receiver.");
    let ticket = out.lines().find(|l| l.starts_with("srs2endpoint")).unwrap();
    let mut c = s.command();
    c.env("COLUMNS", "40")
        .args(["recv", ticket, "--yes", "--out"])
        .arg(s.path("out"));
    let (code, received) = Running::start(c).finish();
    assert_eq!(code, 0, "{received}");
    let (code, sent) = send.finish();
    assert_eq!(code, 0, "{sent}");
    for line in sent.lines().chain(received.lines()) {
        // The ticket is copied whole, so it is the one exception.
        assert!(
            line.starts_with("srs2endpoint") || line.chars().count() <= 40,
            "{line}"
        );
    }
}

#[test]
fn no_qr_code_is_drawn_when_output_is_not_a_terminal() {
    let s = Sandbox::new("noqr");
    let src = s.file("src/a.bin", 1024);
    for flag in [None, Some("--no-qr")] {
        let mut c = s.command();
        c.arg("send");
        c.args(flag);
        c.arg(&src);
        let out = Running::start(c).wait_for("Waiting for a receiver.");
        assert!(
            !out.contains('\u{2580}') && !out.contains('\u{2588}'),
            "{out}"
        );
    }
}

/// A build that was given no other text shows the workspace version. A nightly
/// build is given its own text in `SRSENDD_VERSION`; its workflow checks that.
#[test]
fn version_is_the_workspace_version_when_no_other_text_was_given() {
    if option_env!("SRSENDD_VERSION").is_some_and(|v| !v.is_empty()) {
        return;
    }
    let out = std::process::Command::new(bin())
        .arg("--version")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        concat!("srsendd ", env!("CARGO_PKG_VERSION"))
    );
}
