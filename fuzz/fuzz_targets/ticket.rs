//! A ticket is read the same way it was written, and only as one of ours.
#![no_main]

use libfuzzer_sys::fuzz_target;
use srsendd_proto::ticket::{Parsed, encode, parse};

fuzz_target!(|text: &str| {
    match parse(text) {
        // A version 2 ticket has one text: writing what was read gives the text back.
        Ok(Parsed::Current(address)) => {
            assert_eq!(encode(&address), text.trim().to_ascii_lowercase());
        }
        Ok(Parsed::Legacy(body)) => assert!(body.starts_with("endpoint")),
        Err(_) => {}
    }
});
