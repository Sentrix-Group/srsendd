//! Resume across receiver crashes. Cases 1 and 3 of `docs/testing.md` live
//! here and in `transfer.rs`.

mod common;

use std::io::{Read, Seek, SeekFrom, Write};
use std::time::{Duration, Instant};

use common::*;

const LEN: usize = 96 * 1024 * 1024;
const CHECKPOINT: u64 = 8 * 1024 * 1024;

/// Starts a receiver and kills it once the partial file reaches `at` bytes.
/// False if the transfer had already finished.
fn kill_at(s: &Sandbox, ticket: &str, at: u64) -> bool {
    let mut c = s.command();
    c.env("SRSENDD_CHECKPOINT_BYTES", CHECKPOINT.to_string())
        .args(["recv", ticket, "--yes", "--out"])
        .arg(s.path("out"));
    let mut recv = Running::start(c);
    let start = Instant::now();
    loop {
        if s.part("out", "a.bin")
            .metadata()
            .is_ok_and(|m| m.len() >= at)
        {
            break;
        }
        if recv.child.try_wait().unwrap().is_some() {
            return false;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "{}",
            recv.output()
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(recv);
    s.part("out", "a.bin").exists()
}

fn resume(s: &Sandbox, ticket: &str) -> u64 {
    let (code, out) = receiver(s, ticket, &["--json"]).yes_json().finish();
    assert_eq!(code, 0, "{out}");
    number(&out, "accepted", "resumed_bytes").unwrap()
}

trait YesJson {
    fn yes_json(self) -> Self;
}

impl YesJson for Running {
    fn yes_json(mut self) -> Self {
        // In JSON mode the question goes to stderr.
        self.wait_for("Accept? [y/N]");
        self.answer("y");
        self
    }
}

#[test]
fn twenty_kills_all_resume_to_an_identical_file() {
    let s = Sandbox::new("kill20");
    let src = s.file("src/a.bin", LEN);
    let (mut kills, mut resumed, mut tries) = (0, 0, 0);
    let mut x = 0x2545_F491_4F6C_DD1D_u64;
    while kills < 20 {
        tries += 1;
        assert!(tries < 60, "only {kills} kills landed mid-transfer");
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        // Anywhere from 9 MiB to 80 MiB: past the first checkpoint.
        let at = (9 + x % 72) * 1024 * 1024;
        let (send, ticket) = sender(&s, &[src.as_os_str()]);
        if kill_at(&s, &ticket, at) && !s.path("out/a.bin").exists() {
            kills += 1;
            resumed += u32::from(resume(&s, &ticket) > 0);
            assert!(
                std::fs::read(s.path("out/a.bin")).unwrap() == std::fs::read(&src).unwrap(),
                "kill {kills} at {at}: files differ"
            );
            assert!(!s.path("out/a (1).bin").exists());
        }
        drop(send);
        let _ = std::fs::remove_dir_all(s.path("out"));
        let _ = std::fs::remove_dir_all(s.path("data"));
    }
    // A kill can land before the first record; most must really resume.
    assert!(resumed >= 15, "{resumed} of 20 resumed");
}

/// Case 3, and a restarted sender with a new ticket.
#[test]
fn a_damaged_partial_file_is_caught_on_resume() {
    let s = Sandbox::new("corrupt");
    let src = s.file("src/a.bin", LEN);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    assert!(kill_at(&s, &ticket, 48 * 1024 * 1024), "finished too fast");
    drop(send);
    let part = s.part("out", "a.bin");
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(&part)
        .unwrap();
    // One byte in the second chunk.
    let at = SeekFrom::Start(4 * 1024 * 1024 + 7);
    let mut byte = [0];
    file.seek(at).unwrap();
    file.read_exact(&mut byte).unwrap();
    file.seek(at).unwrap();
    file.write_all(&[byte[0] ^ 1]).unwrap();
    drop(file);
    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    assert_eq!(
        resume(&s, &ticket),
        4 * 1024 * 1024,
        "only the first chunk is good"
    );
    assert!(std::fs::read(s.path("out/a.bin")).unwrap() == std::fs::read(&src).unwrap());
    assert_eq!(send.finish().0, 0);
}
