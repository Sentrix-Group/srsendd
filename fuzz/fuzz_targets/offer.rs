//! An offer assembled from arbitrary frames keeps its promises.
#![no_main]

use libfuzzer_sys::fuzz_target;
use srsendd_proto::msg::{self, Control, Item};
use srsendd_proto::state::OfferAssembler;
use srsendd_proto::{limits, name};

fuzz_target!(|data: &[u8]| {
    let Some((head, mut rest)) = data.split_first_chunk::<12>() else {
        return;
    };
    let count = u32::from_le_bytes(head[..4].try_into().unwrap());
    let total = u64::from_le_bytes(head[4..].try_into().unwrap());
    let Ok(mut offer) = OfferAssembler::new(count, total) else {
        return;
    };
    while let Some((len, tail)) = rest.split_first_chunk::<2>() {
        let len = usize::from(u16::from_le_bytes(*len)).min(tail.len());
        let (payload, next) = tail.split_at(len);
        rest = next;
        let Ok(Control::Items { items, .. }) = msg::decode(payload) else {
            return;
        };
        match offer.push(items, len) {
            Ok(false) => {}
            Ok(true) => break,
            Err(_) => return,
        }
    }
    if let Ok(offer) = offer.finish() {
        assert!(offer.items.len() <= limits::MAX_ITEMS as usize);
        for item in &offer.items {
            if let Item::File { path, .. } | Item::Folder { path, .. } = item {
                assert_eq!(name::path(path).as_ref(), Ok(path));
            }
        }
    }
});
