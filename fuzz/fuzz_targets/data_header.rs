//! The header in front of each file on the data stream.
#![no_main]

use libfuzzer_sys::fuzz_target;
use srsendd_proto::msg::DataHeader;

fuzz_target!(|data: [u8; DataHeader::LEN]| {
    assert_eq!(DataHeader::decode(data).encode(), data);
});
