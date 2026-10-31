#![no_main]
libfuzzer_sys::fuzz_target!(|bytes: &[u8]| {
    let _ = gamesetupadvisor::inspection::pe::parse(bytes);
});
