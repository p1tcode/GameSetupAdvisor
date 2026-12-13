#![no_main]
libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let _ = gamesetupadvisor::collection::formats::binary_vdf(bytes);
    let _ = gamesetupadvisor::collection::formats::vdf(bytes);
});
