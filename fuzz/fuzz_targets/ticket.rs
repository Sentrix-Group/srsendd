//! A ticket is read the same way it was written, and only as one of ours.
#![no_main]

use libfuzzer_sys::fuzz_target;
use srsendd_proto::ticket::{unwrap, wrap};

fuzz_target!(|text: &str| {
    if let Ok(body) = unwrap(text) {
        assert!(body.starts_with("endpoint"));
        assert_eq!(wrap(body), text.trim());
    }
    assert_eq!(unwrap(&wrap(text)).is_ok(), text.starts_with("endpoint"));
});
