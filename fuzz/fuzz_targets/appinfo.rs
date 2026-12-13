#![no_main]
use std::collections::BTreeSet;

libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let ids = BTreeSet::from([0u32, 730, 1091500, 2183900]);
    let _ = gamesetupadvisor::collection::appinfo::decode(bytes, &ids);
});
