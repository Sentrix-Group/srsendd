//! Control messages, and the frame length in front of them.
#![no_main]

use libfuzzer_sys::fuzz_target;
use srsendd_proto::msg;

fuzz_target!(|data: &[u8]| {
    if let Some(header) = data.first_chunk() {
        let _ = msg::frame_len(*header);
    }
    if let Ok(message) = msg::decode(data) {
        // What decodes must encode to the same bytes.
        let frame = msg::encode_frame(&message).expect("decoded, so encodable");
        assert_eq!(msg::decode(&frame[4..]), Ok(message));
    }
});
