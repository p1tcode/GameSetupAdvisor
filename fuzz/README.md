# PE fuzzing

The regular test suite runs every truncation of the two synthetic fixtures and
8,192 deterministic eight-byte mutations (13,312 inputs total). This is a bounded
regression corpus, not a proof that malformed PE input is safe.

For coverage-guided libFuzzer runs, install `cargo-fuzz` and a nightly Rust
toolchain, then run from the repository root:

```sh
mkdir -p fuzz/corpus/pe
cp tests/fixtures/pe/*.bin fuzz/corpus/pe/
cargo +nightly fuzz run pe fuzz/corpus/pe -- -max_len=67108864 -max_total_time=60 -rss_limit_mb=512 -timeout=5
```

The separate fuzz workspace does not add a dependency to the application. Use
synthetic corpus files only. Production parsing always runs in the bounded worker;
the public byte-parser entry point exists for this harness and direct fixture tests.

The pinned libfuzzer-sys 0.4.13 runtime additionally uses the permissive NCSA license.
`deny.exceptions.toml` scopes that license to this development-only crate. The shared
dependency gate checks both workspaces; it also checks test dependencies. The target
was compile-checked with `cargo check --locked --manifest-path fuzz/Cargo.toml`;
the recorded Phase 2 fuzz run is the deterministic regression corpus, not an
instrumented coverage-guided campaign.
