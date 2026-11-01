---
last_mapped_commit: 9cd31f3e025f935100b98921f4980e66073b076a
last_mapped_at: 2026-11-01
---
# Testing Patterns

**Analysis Date:** 2026-11-01

## Test Framework

**Runner:**
- Rust's built-in libtest through Cargo; toolchain 1.99.1 is pinned by `rust-toolchain.toml` and `Cargo.toml`. Tests use ordinary `#[test]` functions, not a third-party runner.
- Configuration lives in `Cargo.toml`, `.cargo/config.toml`, and `scripts/validate.py`; `.github/workflows/ci.yml` invokes the shared validator on Ubuntu 24.04.
- Real-CLI lifecycle checks are standalone Python scripts with assertions and subprocesses, not pytest/unittest suites: `scripts/check_unprivileged.py`, `scripts/check_settings.py`, `scripts/check_inspection.py`, and `scripts/check_collection.py`.
- `PLAN.md` proposes tools including assert_cmd, insta, and proptest; these are not application test dependencies in `Cargo.toml`. The implemented patterns use `std::process::Command`, checked-in goldens, explicit loops, and hand-written fakes.

**Assertion Library:**
- Rust standard `assert!`, `assert_eq!`, and `matches!`; representative usage is in `tests/core_contract.rs` and `src/inspection/worker/tests.rs`.
- JSON Schema validation uses `jsonschema` 0.60.2; temporary filesystem fixtures use `tempfile` 3.27.0. These are development dependencies in `Cargo.toml`, with exact resolved versions in `Cargo.lock`.
- `serde_json` 1.0.154 supplies JSON round trips/mutations and `schemars` 1.2.3 supplies generated schemas; exact versions are in `Cargo.lock`, with contract assertions in `tests/report_contract.rs`.

**Run Commands:**

Run from the repository root. Aliases are defined in `.cargo/config.toml`; focused commands select actual tests in `tests/report_contract.rs`, `tests/cli_contract.rs`, and `src/collection/tests.rs`.

```bash
cargo test-all                                  # Locked workspace/all-features tests
cargo test --locked --test report_contract       # Schema, goldens, determinism
cargo test --locked --test cli_contract          # Both compiled CLI entry points
cargo test --locked --lib guard::tests::         # Guard unit-test module
cargo test --locked --lib snapshots::tests::     # History/storage unit-test module
cargo test --locked --lib collection::tests::disabled_instances_are_never_touched -- --exact

python3 scripts/validate.py                     # Shared complete local gate
python3 scripts/validate.py --group code        # Code + binaries + Python checks
python3 scripts/validate.py --group dependencies
```

- `cargo test-all` expands to `cargo test --locked --workspace --all-features`; it does not invoke the Python lifecycle scripts or the separate fuzz workspace. See `.cargo/config.toml` and `fuzz/Cargo.toml`.
- Watch mode and line/branch-coverage commands are not configured in `.cargo/config.toml` or `scripts/validate.py`.
- **Execution status:** No builds, tests, formatters, linters, dependency audits, or fuzz campaigns were run during this mapping. Commands and test behavior are documented from `scripts/validate.py`, `.github/workflows/ci.yml`, and the cited test sources, not from passing-run results.

**Configured gate and prerequisites:**
- The `code` group checks `rust-analyzer --version`, `cargo fmt-check`, `cargo check-all`, `cargo lint`, `cargo test-all`, documentation with warnings denied, and a locked build of both binaries. It then runs the unprivileged, PE-fixture, settings, inspection, and collection checks in `scripts/validate.py`.
- The `dependencies` group requires cargo-deny 0.20.2 and checks both the application and fuzz dependency graphs against `deny.toml`; `.github/workflows/ci.yml` installs that cargo-deny version explicitly.
- Use Linux as a non-root user with zero effective capabilities for the full gate. Tests depend on Unix permissions/symlinks, `/proc`, process signals, and Linux hardening/inotify behavior; see `tests/cli_contract.rs`, `src/inspection/worker/tests.rs`, and `scripts/check_unprivileged.py`.
- Keep `python3` available for Rust worker-supervision tests. The lifecycle scripts also use a host `sleep` executable; network-namespace checks are conditional on usable `unshare`. See `src/inspection/worker/tests.rs` and `scripts/check_inspection.py`.
- The scripts target host debug binaries in the default Cargo output location; do not use a target-directory override or cross-compilation target for this gate. This limitation is explicit in `docs/development.md` and implemented in `scripts/check_settings.py` and `scripts/check_inspection.py`.

To run individual Python checks, build the binaries first; the paths/sequence below follow `scripts/validate.py`:

```bash
cargo build --locked --workspace --all-features --bins
python3 scripts/check_unprivileged.py
python3 scripts/generate_pe_fixtures.py --check
python3 scripts/check_settings.py
python3 scripts/check_inspection.py
python3 scripts/check_collection.py
```

## Test File Organization

**Location:**
- Internal tests live alongside implementation, usually as a `tests.rs` child module gated by `#[cfg(test)]`; examples are `src/advice/mod.rs`, `src/snapshots/mod.rs`, and `src/guard/mod.rs`.
- Large suites split into named files with `#[path = "..."]`: `src/rules/tests.rs` includes resolution/saved-frame-generation suites, and `src/collection/tests.rs` includes CS2/native/recommendation suites.
- Reader, file-boundary, and worker tests use nested directories: `src/inspection/reader/tests.rs`, `src/inspection/files/tests.rs`, and `src/inspection/worker/tests.rs`.
- A few small tests are inline, including `src/collection/selection.rs` and `src/guard/procfs.rs`. Public integration contracts live separately in `tests/`.

**Naming:**
- Use `*_contract.rs` for public behavior/serialization/CLI integration files, as in `tests/report_contract.rs`.
- Use behavior-revealing snake_case test functions, as in `src/guard/tests.rs::both_collection_levels_fail_closed_without_opening_anything`.
- Reuse shared integration factories through `mod support;`, as in `tests/report_contract.rs` and `tests/cli_contract.rs`; the implementation is `tests/support/mod.rs`.

**Structure:**

```text
src/
  advice/tests.rs
  collection/tests.rs, *_tests.rs
  guard/tests.rs
  inspection/{reader,files,worker}/tests.rs
  rules/tests.rs, resolution_tests.rs, saved_frame_generation_tests.rs
  snapshots/tests.rs
tests/
  core_contract.rs, cli_contract.rs, report_contract.rs, pe_contract.rs
  collection_contract.rs, inspection_contract.rs, history_contract.rs
  support/mod.rs
  fixtures/{phase1,pe,steam,faugus,lutris,heroic}/
  golden/
scripts/
  validate.py, check_*.py, generate_pe_fixtures.py
fuzz/
  Cargo.toml, fuzz_targets/pe.rs
```

The directories above correspond to the registered modules in `src/lib.rs`, contract files in `tests/`, shared checks in `scripts/validate.py`, and the standalone target in `fuzz/Cargo.toml`.

## Test Structure

**Suite Organization:**

Use ordinary functions and local setup; there is no fixture-hook framework. The following is the actual no-I/O invariant test in `src/collection/tests.rs`, whose module imports `super::*` and defines a private `Memory` host:

```rust
#[test]
fn disabled_instances_are_never_touched() {
    let host = Memory::default();
    let policies = INSTANCE_IDS
        .into_iter()
        .map(|s| (s.into(), IntegrationPolicy::Disabled))
        .collect();
    let (games, report) = discovery::discover(&host, &paths(), &policies);
    assert!(games.is_empty());
    assert_eq!(report.instances.len(), 8);
    assert!(host.opened.borrow().is_empty());
}
```

**Patterns:**
- Arrange a typed baseline with local factories, mutate one input, call the real implementation, and assert both output and safety invariants. See `src/advice/tests.rs`, `src/rules/tests.rs`, and `src/snapshots/tests.rs`.
- Table-drive related cases with arrays/loops and diagnostic assertion messages rather than parameterization macros; examples are `tests/core_contract.rs` and `src/inspection/worker/tests.rs`.
- Unwrap setup and success-path values in tests; assert `is_err`, `unwrap_err`, or exact typed error variants on negative paths. See `src/inspection/files/tests.rs`.
- Use `TempDir`/`tempdir` lifetime cleanup for Rust filesystem fixtures. Python uses `TemporaryDirectory` plus `try/finally` to close descriptors and terminate/reap child processes; see `tests/cli_contract.rs` and `scripts/check_inspection.py`.
- Isolate environment changes in child commands, not the test process: `tests/cli_contract.rs::run` uses `env_clear`, temporary HOME/XDG configuration, empty PATH, and a sandbox working directory.

## Mocking

**Framework:** No mocking library is declared in `Cargo.toml`; use hand-written trait implementations and observable fakes.

**Patterns:**

The exact scanner fake in `src/guard/tests.rs` supplies an ordered sequence of scans, then repeats the final result:

```rust
struct FakeScanner {
    scans: Vec<Result<Snapshot, GuardReason>>,
}
impl Scanner for FakeScanner {
    fn scan(&mut self) -> Result<Snapshot, GuardReason> {
        if self.scans.len() > 1 {
            self.scans.remove(0)
        } else {
            self.scans[0].clone()
        }
    }
}
```

- `src/collection/tests.rs::Memory` implements `Host` from `src/collection/io.rs` with `BTreeMap` files/aliases and `RefCell<Vec<PathBuf>>` access tracking. Reads enforce size bounds and compute real SHA-256 hashes.
- `src/inspection/reader/tests.rs::VirtualFile` implements `Read`/`Seek` and records bytes read through `Cell`, allowing allocation/read-budget checks without allocating a huge input.
- `src/guard/mod.rs::test_guard` supplies optional timed cancellation; `src/snapshots/store.rs::Store::testing` injects data/state roots. Both are gated by `#[cfg(test)]`.

**What to Mock:**
- Substitute host files, aliases, process-scan outcomes, and read counts through the existing narrow seams; use `src/collection/tests.rs`, `src/guard/tests.rs`, and `src/inspection/reader/tests.rs` as models.
- Fabricate reviewed catalogs only inside tests that exercise review/publication semantics. Factories in `src/rules/tests.rs` and `src/advice/tests.rs` explicitly label their approval records synthetic.

**What NOT to Mock:**
- Exercise real parsers, evaluators, serialization, schema generation, hashing, and comparison logic; see `tests/pe_contract.rs`, `tests/report_contract.rs`, and `src/snapshots/tests.rs`.
- For filesystem/process security checks, use real temporary files, descriptors, permissions, symlinks, subprocesses, and signals. Do not replace the boundary under test with a fake; see `tests/cli_contract.rs`, `src/inspection/worker/tests.rs`, and `scripts/check_inspection.py`.
- Never use real user launcher data or proprietary game binaries as automated fixtures; `CONTRIBUTING.md` and `tests/fixtures/README.md` require invented data.

## Fixtures and Factories

**Test Data:**

The shared factory in `tests/support/mod.rs` embeds a checked-in synthetic registration input:

```rust
pub fn input() -> ManualInput {
    serde_json::from_str(include_str!("../fixtures/phase1/manual.json")).unwrap()
}
```

- `tests/support/mod.rs::report` parses that input, sets manual runner provenance, validates IDs/path, and calls the real rule engine. Reuse it for manual report and CLI consistency tests.
- `src/rules/tests.rs` supplies `hypothetical_catalog` and `combination`; `src/advice/tests.rs` supplies `report`, `cs2`, and `approved`; `src/snapshots/tests.rs` supplies `report`, `snapshot`, and `binary`.
- Use fixed timestamps and explicit IDs in snapshot fixtures, as in `src/snapshots/tests.rs::snapshot`, instead of requiring wall-clock-dependent output.
- Include deliberate private-data sentinels and assert absence in exported bytes, debug text, and persisted public reports; see `tests/core_contract.rs`, `src/collection/tests.rs`, and `scripts/check_collection.py`.

**Location:**
- `tests/fixtures/phase1/manual.json` and `tests/fixtures/phase1/combinations.json`: manual inputs and rule scenario rows.
- `tests/fixtures/steam/`, `tests/fixtures/faugus/2.5.4/`, `tests/fixtures/faugus/2.5.5/`, `tests/fixtures/lutris/0.5.22/`, and `tests/fixtures/heroic/2.22.4/`: version/scenario-specific invented launcher data; provenance and limits are in `tests/fixtures/README.md`.
- `tests/fixtures/pe/pe32.bin` and `tests/fixtures/pe/pe64.bin`: deterministic non-executed PE fixtures generated by `scripts/generate_pe_fixtures.py`; `--check` compares committed bytes with regenerated bytes.
- `tests/golden/manual.json`, `tests/golden/manual.txt`, `tests/golden/inspection-blocked.txt`, and `tests/golden/snapshot-comparison.txt`: literal expected outputs consumed with `include_str!`.
- `schemas/`: checked-in versioned contracts compared to generated schemas in `tests/report_contract.rs`, `tests/inspection_contract.rs`, `tests/collection_contract.rs`, and `tests/history_contract.rs`.
- SQLite fixtures are created locally in memory or temporary directories, not taken from user databases; see `src/collection/tests.rs` and `scripts/check_collection.py`.

**Intentional regeneration only:**
- Tests must not rewrite expected contracts; `CONTRIBUTING.md` requires deliberate regeneration and review.
- `examples/update_contracts.rs` regenerates the manual report schema and manual JSON/text goldens, not every golden.
- `scripts/generate_schemas.py` regenerates seven current schemas through a freshly built `gsadvisor` CLI; the automatic contract selected by `tests/collection_contract.rs` is `schemas/automatic-v2.json`.

```bash
cargo run --locked --example update_contracts
cargo build --locked --bins
python3 scripts/generate_schemas.py
python3 scripts/generate_pe_fixtures.py
```

These commands modify tracked fixtures/contracts; their implementations are `examples/update_contracts.rs`, `scripts/generate_schemas.py`, and `scripts/generate_pe_fixtures.py`. Do not run them just to make failing tests pass.

## Coverage

**Requirements:** No numerical line/branch coverage threshold or coverage reporter is configured in `Cargo.toml`, `.cargo/config.toml`, `scripts/validate.py`, or `.github/workflows/ci.yml`.

**View Coverage:** Not configured; no repository coverage-report command is present in `.cargo/config.toml` or `scripts/validate.py`. `docs/coverage.md` is a functional coverage/inventory document, not an instrumented code-coverage report.

- Safety boundaries are asserted directly: no host access when disabled, no post-cancellation opens, no source-file writes, redaction, and immutable history; see `src/collection/tests.rs`, `src/guard/tests.rs`, `tests/cli_contract.rs`, and `scripts/check_collection.py`.
- CI covers one Linux toolchain/OS combination in `.github/workflows/ci.yml`; there is no OS/toolchain matrix in that workflow.
- A successful namespace-limited lifecycle run does not prove every live-host scenario executed. `scripts/check_inspection.py` and `scripts/check_collection.py` return early after validating a `host_visibility` fail-closed result; network-namespace cases are optional in `scripts/check_inspection.py`.
- Collection/evaluator assertions do not establish real game compatibility, performance benefit, or real launcher startup-chain detection; these limits are explicit in `PLAN.md`, `docs/coverage.md`, and `scripts/check_inspection.py`.
- Acceptance goals in `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md` are design requirements, not additional implemented or executed tests.

## Test Types

**Unit Tests:**
- Pure parser/domain/rule tests cover conservative unknowns, declaration precedence, source-review gating, conflicts, and deterministic evaluation in `src/rules/tests.rs`, `src/rules/resolution_tests.rs`, `src/rules/saved_frame_generation_tests.rs`, and `src/advice/tests.rs`.
- Collection tests exercise bounded formats, launcher identities, policies, metadata provenance, native scope, NVAPI matching, and CS2 inputs using the memory host in `src/collection/tests.rs` and companion `src/collection/*_tests.rs` files.
- Guard/inspection tests exercise admission, PID reuse, stale monitoring, reader budgets, descriptor validation, packet validation, worker cleanup, and hardening in `src/guard/tests.rs` and `src/inspection/worker/tests.rs`. Some co-located tests perform real OS integration despite using the unit-test harness.
- History tests exercise immutable storage, schema/hash rejection, comparison projections, reassessment, permissions, and eight-thread concurrent publication in `src/snapshots/tests.rs`.

**Integration Tests:**

| File | Contract exercised |
| --- | --- |
| `tests/core_contract.rs` | Public launch parsing, version ordering, identity validation, privacy |
| `tests/report_contract.rs` | Manual schema equality, JSON validation/round trip, JSON/text goldens, input-order determinism |
| `tests/cli_contract.rs` | Both actual binaries, registration-to-report workflow, exit codes, permissions, corruption/symlink rejection, non-execution |
| `tests/pe_contract.rs` | PE32/PE32+ byte parsing, versions/imports/exports, malformed structures, bounded mutation corpus |
| `tests/inspection_contract.rs` | Blocked inspection envelope, schema/unknown-field rejection, redaction, text golden |
| `tests/collection_contract.rs` | Automatic v2 and discovery schema equality/compilability |
| `tests/history_contract.rs` | Snapshot, comparison, and reassessment schema equality/compilability |

**E2E Tests:**
- CLI end-to-end tests are implemented; browser/UI E2E tooling is not present in `Cargo.toml` or `.github/workflows/ci.yml`.
- `tests/cli_contract.rs` launches `env!("CARGO_BIN_EXE_gamesetupadvisor")` and `env!("CARGO_BIN_EXE_gsadvisor")`, rather than finding an arbitrary binary on PATH.
- `scripts/check_unprivileged.py` checks both command names, elevation-command traps, XDG write boundaries, registration, and history operations.
- `scripts/check_settings.py` table-drives real registration/check commands and asserts configured values, redaction/non-execution, draft withholding, and unknown runtime use.
- `scripts/check_inspection.py` covers real workers, large sparse files/full hashes, resource bounds, target-running guards, cancellation, changing/replaced files, and supervisor death.
- `scripts/check_collection.py` covers synthetic discover/analyze, Steam/Lutris metadata, integration policies, binary selection, snapshots, cancellation, native scoping, and protected-file fingerprints.

**Fuzz/robustness tests:**
- `tests/pe_contract.rs` tries every truncation of both synthetic 2,560-byte fixtures and 4,096 deterministic eight-byte mutations per fixture: 13,312 inputs in the configured regression test. It checks panic-free parsing and bounded/redacted successful output; it is not a measured coverage-guided campaign.
- `fuzz/fuzz_targets/pe.rs` exposes a libFuzzer byte-parser target in a separate workspace with libfuzzer-sys 0.4.13 (`fuzz/Cargo.toml`). The shared validator audits its dependencies but does not run fuzzing.
- The optional campaign command in `fuzz/README.md` requires cargo-fuzz and nightly Rust:

```bash
mkdir -p fuzz/corpus/pe
cp tests/fixtures/pe/*.bin fuzz/corpus/pe/
cargo +nightly fuzz run pe fuzz/corpus/pe -- -max_len=67108864 -max_total_time=60 -rss_limit_mb=512 -timeout=5
```

## Common Patterns

**Async Testing:**
- No async runtime/test attribute is used in `Cargo.toml`, `src/guard/tests.rs`, or `src/inspection/worker/tests.rs`. Concurrency uses threads, subprocesses, bounded polling, and explicit cleanup.
- Actual timed cancellation pattern from `src/guard/tests.rs`:

```rust
#[test]
fn target_on_later_poll_aborts_and_denies_both_levels() {
    let guard = test_guard(Some(Duration::from_millis(100)));
    let start = Instant::now();
    while guard.reason().is_none() && start.elapsed() < Duration::from_secs(1) {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(guard.summary().state, GuardState::Aborted);
    assert_eq!(guard.reason(), Some(GuardReason::TargetRunning));
    for level in [CollectionLevel::Configuration, CollectionLevel::Files] {
        assert!(guard.permit::<()>(level, || panic!("aborted")).is_err());
    }
}
```

- Isolate irreversible resource-limit installation in a child test executable. `src/inspection/worker/tests.rs::resource_limits_are_installed_in_an_isolated_child` re-executes the exact test with a marker environment variable and inspects resource limits/NoNewPrivs inside the child.
- Synchronize concurrent publication with `Arc<Barrier>` and join every worker, as in `src/snapshots/tests.rs::concurrent_saves_share_one_instance_id_and_publish_only_complete_snapshots`.

**Error Testing:**

Assert typed failures, not just any failure. Actual excerpt from `src/inspection/files/tests.rs`:

```rust
let large = File::create(temp.path().join("large.exe")).unwrap();
large.set_len(MAX_FILE_BYTES + 1).unwrap();
assert!(matches!(
    open_selected(&guard, temp.path(), Path::new("large.exe")),
    Err(FileIssue::TooLarge)
));
```

- Mutate valid JSON to introduce unknown fields, future versions, or raw paths, then assert both JSON Schema and serde rejection; follow `tests/report_contract.rs` and `tests/inspection_contract.rs`.
- For CLI failures, assert exit code, stdout/stderr separation, and no sensitive-data leakage; for writes, assert unchanged originals and permissions. See `tests/cli_contract.rs`.
- Use closures that panic if invoked to prove a blocked guard cannot admit I/O, as in `src/guard/tests.rs`, and explicit access logs/inotify to prove excluded paths stay unopened, as in `src/collection/tests.rs` and `scripts/check_collection.py`.

**Golden/schema/determinism testing:**
- Compare committed expectations literally, compare generated schema values structurally, validate a real report, and round-trip typed JSON. The core pattern in `tests/report_contract.rs` is:

```rust
let report = support::report();
let json = reports::json(&report).unwrap();
assert_eq!(json, include_str!("golden/manual.json"));
assert_eq!(reports::text(&report), include_str!("golden/manual.txt"));
let schema: Value = serde_json::from_str(include_str!("../schemas/report-v1.json")).unwrap();
assert_eq!(serde_json::to_value(reports::schema()).unwrap(), schema);
let validator = jsonschema::validator_for(&schema).unwrap();
let instance: Value = serde_json::from_str(&json).unwrap();
assert!(validator.is_valid(&instance));
let decoded: Report = serde_json::from_str(&json).unwrap();
assert_eq!(reports::json(&decoded).unwrap(), json);
```

- Reverse environment/source/rule order and compare serialized bytes to test deterministic output; see `tests/report_contract.rs` and `src/rules/resolution_tests.rs`.
- Keep schema-document comparison separate from representative-instance validation: the former is in `tests/collection_contract.rs` and `tests/history_contract.rs`, while instance checks also live in `src/collection/tests.rs`, `src/advice/tests.rs`, and `src/snapshots/tests.rs`.

---

*Testing analysis: 2026-11-01*
