//! A file larger than 4 GiB, where a 32 bit size or offset would wrap.
//!
//! Slow and needs about 5 GB of disk, so it only runs when asked:
//! `cargo test -p srsendd-e2e --test large -- --ignored`.

mod common;

use std::io::{Read, Seek, SeekFrom, Write};
use std::time::Duration;

use common::*;

const SIZE: u64 = (4 << 30) + 12_345;

/// Places that sit on the 32 bit boundaries, and the last bytes.
const MARKS: [u64; 5] = [0, (1 << 32) - 4, (1 << 32) + 4, (1 << 32) + 4_000, SIZE - 8];

#[test]
#[ignore = "needs about 5 GB of disk and several minutes"]
fn a_file_over_4_gib_arrives_intact() {
    let s = Sandbox::new("large");
    let src = s.path("src/big.bin");
    std::fs::create_dir_all(src.parent().unwrap()).unwrap();
    let mut file = std::fs::File::create(&src).unwrap();
    // Zeros everywhere but at the marks, which makes a sparse file where the disk
    // allows it.
    file.set_len(SIZE).unwrap();
    for (i, at) in MARKS.iter().enumerate() {
        file.seek(SeekFrom::Start(*at)).unwrap();
        file.write_all(&[i as u8 + 1; 8]).unwrap();
    }
    drop(file);

    let (send, ticket) = sender(&s, &[src.as_os_str()]);
    let mut recv = receiver(&s, &ticket, &[]);
    recv.wait_for("Accept? [y/N]");
    recv.answer("y");
    let (code, out) = recv.finish_within(Duration::from_secs(40 * 60));
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("VERIFIED"), "{out}");
    assert_eq!(send.finish().0, 0);

    let got = s.path("out/big.bin");
    assert_eq!(std::fs::metadata(&got).unwrap().len(), SIZE);
    let mut got = std::fs::File::open(got).unwrap();
    for (i, at) in MARKS.iter().enumerate() {
        got.seek(SeekFrom::Start(*at)).unwrap();
        let mut seen = [0u8; 8];
        got.read_exact(&mut seen).unwrap();
        assert_eq!(seen, [i as u8 + 1; 8], "offset {at}");
    }
}
