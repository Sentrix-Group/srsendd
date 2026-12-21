//! No accepted name can leave the output directory or steer a terminal.
#![no_main]

use libfuzzer_sys::fuzz_target;
use srsendd_proto::name;

fuzz_target!(|text: &str| {
    assert!(!name::escape(text, false).chars().any(char::is_control));
    if let Ok(path) = name::path(text) {
        assert!(!path.starts_with('/') && !path.contains(['\\', ':', '\0']));
        assert!(
            path.split('/')
                .all(|p| !p.is_empty() && p != "." && p != "..")
        );
        assert!(!path.chars().any(char::is_control));
        assert_eq!(name::path(&path).as_ref(), Ok(&path));
    }
});
