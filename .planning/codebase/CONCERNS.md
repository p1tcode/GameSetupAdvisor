---
last_mapped_commit: 9cd31f3e025f935100b98921f4980e66073b076a
last_mapped_at: 2026-11-01
---
# Codebase Concerns

**Analysis Date:** 2026-11-01

Evidence comes from static inspection of `src/`, `tests/`, `scripts/`, `.github/workflows/ci.yml` and the embedded catalogs in `data/`. **Confirmed** means directly supported by implementation or an explicit implementation contract; **risk** means a possible failure, not a reproduced incident. Builds, tests, benchmarks and dependency-advisory checks were not run for this mapping.

Treat `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md` as a design awaiting approval, not implemented functionality. Preserve the read-only collection, provenance, privacy and human-review constraints in `CONTRIBUTING.md`; no project-local skill directories were detected at `.claude/skills/` or `.agents/skills/`.

## Tech Debt

**Parallel assessment systems and embedded domain knowledge — confirmed:**
- Issue: Settings evaluation, advice evaluation and NVAPI context each have their own catalog and validation model. Advice also hardcodes Steam application IDs and an exact runner revision in Rust, separately from catalog source metadata. Pure advice evaluation consumes the collection report type rather than a collection-independent input model.
- Files: `src/rules.rs`, `src/catalog.rs`, `src/advice/mod.rs:17`, `src/advice/mod.rs:79`, `src/advice/catalog.rs`, `src/collection/nvapi.rs`, `data/settings/catalog.toml`, `data/knowledge/advice.toml`, `data/components/dxvk-nvapi.toml`.
- Impact: Extending supported settings requires coordinated code/data changes. Source-review rules and evaluator applicability can drift between systems; adding catalog entries alone does not add evaluator semantics.
- Fix approach: Define shared, typed assessment inputs and source/review contracts. Keep settings recommendations, draft proposals and informational component context semantically distinct. Make evaluator-to-source/revision bindings explicit and test them together rather than inferring applicability from names or versions.

**Launcher adapters concentrate unrelated contracts and string-keyed facts — confirmed:**
- Issue: `src/collection/adapters.rs` combines four launcher adapters, environment precedence, runner discovery and common projection helpers in 864 lines. Declarations such as CS2 settings and wrapper exports are exchanged through string-keyed maps and reconstructed key names.
- Files: `src/collection/adapters.rs`, `src/collection/model.rs:174`, `src/collection/cs2.rs:13`, `src/advice/mod.rs:25`, `src/collection/tests.rs`, `src/collection/steam.rs`.
- Impact: An adapter change can affect unrelated launchers; a renamed declaration can silently stop matching an evaluator without a type error. The 1,606-line shared adapter test file makes ownership harder to follow.
- Fix approach: Extract launcher-specific modules following the existing `src/collection/steam.rs` boundary. Centralize declaration identifiers or introduce typed projections, preserve public serialized names, and keep all host access behind `src/collection/io.rs`.

**Registration publication lacks the crash consistency used by history — confirmed mechanism, unverified crash occurrence:**
- Issue: Registration opens the final filename with create-exclusive semantics before writing JSON. Error-return cleanup exists, but abrupt termination cannot run it; registration publication does not sync its directory. Snapshot publication uses a synced temporary file and atomic no-replace rename instead.
- Files: `src/storage.rs:51`, `src/snapshots/store.rs:290`, `tests/cli_contract.rs:179`.
- Impact: A process crash can leave an empty/partial registration that fails to load yet prevents registering the same game/profile again. Durability after a power failure is weaker than the history store's contract.
- Fix approach: Reuse a narrowly scoped, descriptor-relative atomic publication helper with no-replace semantics and directory sync. Add interruption tests that preserve create-only behavior and never modify launcher/game files.

**Networking instructions and proposed product direction are not aligned — confirmed documentation gap:**
- Issue: Contribution instructions prohibit networking in MVP code, while the pending deterministic-advisor design permits disclosed lookups and proposes knowledge retrieval/cache behavior. The implementation uses embedded catalogs and has no corresponding retrieval subsystem.
- Files: `CONTRIBUTING.md:13`, `README.md:19`, `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md:5`, `src/catalog.rs:10`, `src/advice/catalog.rs:6`, `Cargo.toml`.
- Impact: A plan can mistake proposed retrieval, update policies or general-purpose checks for existing capabilities, or implement them under conflicting project instructions.
- Fix approach: Resolve design approval and update governing contribution/architecture documentation before introducing network access. Do not document the proposed cache, remote packs or prioritization model as implemented.

## Known Bugs

**Manual registration validation accepts collection-only evidence — confirmed code-path defect:**
- Symptoms: A structurally valid edited registration can claim collected provenance in its exported manual report. `validate_profile` checks environment facts and selected feature fields, but does not validate `runner`/`vkd3d` origins or reject `runner_script`, `bundled_low_latency` and `saved_frame_generation_enabled`.
- Files: `src/storage.rs:204`, `src/model.rs:220`, `src/model.rs:243`, `src/model.rs:267`, `src/cli/mod.rs:344`, `src/rules.rs:15`, `tests/cli_contract.rs`.
- Trigger: Add a valid `saved_frame_generation_enabled` fact with `game_config` origin, or a collection-only component identity, to a saved manual registration. The accepted fields are cloned into `Report.facts` by `check` without collection. This follows from the load/validation path; a CLI reproduction was not executed.
- Impact: Violates the storage comment's manual-only provenance contract and can mislead consumers about how evidence was obtained. Production settings rules remain draft, so this finding does not establish an actionable recommendation bypass.
- Workaround: Use unmodified CLI-created registrations; do not treat editable local records as proof of collection.
- Fix approach: Explicitly forbid collection-only optional fields in manual storage and validate component origins. Cover both registration and load paths with negative provenance tests whenever `LaunchProfile` grows.

**Interrupted integration updates leave a permanent update lock — confirmed, documented operational limitation:**
- Symptoms: Subsequent `integrations INSTANCE POLICY` commands fail with an active-or-stale-lock error; there is no recovery command.
- Files: `src/collection/policy.rs:76`, `src/collection/policy.rs:124`, `docs/phase3.md:59`, `scripts/check_collection.py:65`.
- Trigger: Terminate the updating process after `.integrations.lock` is created and before normal cleanup, or encounter a lock left by an interrupted update. The file carries no owner-process identity and remains until explicitly removed.
- Workaround: Verify that no integration update is active, then remove only the stale application-owned lock. Do not delete locks speculatively while another updater may be running.
- Fix approach: Use an OS-managed advisory lock with automatic release, or implement an explicit, identity-checked recovery workflow. Preserve atomic rename and lost-update protection; test concurrent writers and killed writers.

## Security Considerations

**Private registration permissions are not enforced on existing storage — confirmed missing checks, exposure conditional:**
- Risk: Existing permissive registration directories/files are accepted. Registrations contain the raw installation path; group/world-readable files can expose it, and writable shared directories permit record replacement. No actual exposure is established by this inspection.
- Files: `src/storage.rs:19`, `src/storage.rs:149`, `src/storage.rs:186`, `src/snapshots/store.rs:210`, `src/snapshots/store.rs:245`, `tests/cli_contract.rs:84`.
- Current mitigation: New directories/files request 0700/0600, application descendants use no-follow opens, reads require regular files and are bounded, and report paths are redacted by `src/privacy.rs`. Unlike history, registration reads do not enforce owner, private mode or single-link checks.
- Recommendations: Apply consistent owner/mode/link validation to application-owned registration storage, with explicit errors rather than silently chmod-ing unrelated paths. Test pre-existing permissive directories, readable records and hard links, not only fresh-file modes and symlinks.

**Process visibility is a heuristic, not proof of target inactivity — confirmed limit; missed real launches remain an unverified risk:**
- Risk: Polling can miss short-lived startup activity or unsupported launcher/Wine path forms. Denied `exe`/`cwd` links produce partial insight rather than blocking all collection. Basename exclusions and path matching are not authenticated launcher identity.
- Files: `src/guard/mod.rs:348`, `src/guard/procfs.rs:34`, `src/guard/procfs.rs:113`, `src/collection/mod.rs:191`, `src/inspection/mod.rs:40`, `docs/process-guard.md`.
- Current mitigation: Two preflight scans, PID/start-time identity, bounded same-user metadata scanning, 100 ms polling, 250 ms staleness rejection, serialized admission and worker cancellation. Reports explicitly declare unverified launcher chains and partial process insight.
- Recommendations: Keep the limitation visible and validate actual early-start chains before expanding detection claims. Add fixtures for aliases, unsupported Wine drive mappings, partial visibility and executable-name exclusions. Do not claim anti-cheat compatibility or eliminate conservative blocking to improve apparent success rates.

**Parser containment is bounded but not a complete OS sandbox — confirmed boundary, no exploit detected:**
- Risk: PE workers retain same-user filesystem/system-call capabilities; `no_new_privs` and resource limits do not revoke those capabilities. Lutris SQLite decoding runs inside the main process rather than the supervised PE worker. A dependency flaw or unbounded native operation would cross a different boundary from ordinary parse rejection.
- Files: `src/inspection/worker.rs:69`, `src/inspection/worker.rs:157`, `src/collection/lutris_library.rs:106`, `Cargo.toml:20`, `fuzz/fuzz_targets/pe.rs`.
- Current mitigation: No game code is executed; the worker receives an already-open read-only descriptor, a cleared environment, parent-death protection and strict CPU/memory/time/output limits. SQLite receives a bounded in-memory copy, defensive/query-only settings, restricted schema shapes and a progress budget. The crate forbids unsafe Rust, but that does not cover dependency internals.
- Recommendations: Expand adversarial parser testing first. If hostile local files are in the threat model, evaluate syscall/filesystem confinement for PE workers and supervised SQLite decoding. Do not describe the existing worker as a capability sandbox or report a dependency vulnerability without evidence.

## Performance Bottlenecks

**Serial inspection performs two full-file hashes — confirmed work pattern; latency unmeasured:**
- Problem: Every successful file inspection hashes the entire file twice around PE parsing and starts a separate worker. Large files can exhaust CPU/wall limits even when the bounded PE metadata parser needs relatively little data.
- Files: `src/inspection/worker.rs:108`, `src/inspection/worker.rs:133`, `src/inspection/mod.rs:33`, `src/collection/selection.rs:249`, `Cargo.toml:42`.
- Cause: Integrity checks are deliberately content-based and sequential. Each worker has a 2-second CPU limit and a 5-second wall limit; automatic selection also checks a 60-second collection deadline. The SHA-256 dependency is optimized even for development builds.
- Improvement path: Measure synthetic cold-cache/slow-storage workloads and report timeout causes distinctly. Preserve change detection; do not remove the second hash or add parallel file reads without reviewing guard cancellation and aggregate resource limits.

**Repeated launcher/index reads consume shared budgets — confirmed:**
- Problem: `analyze` performs discovery again, and collection rereads relevant settings under the guard. Each host read performs two content reads; Lutris library projection invokes that read boundary twice, yielding four full database passes.
- Files: `src/cli/mod.rs:232`, `src/collection/mod.rs:40`, `src/collection/io.rs:155`, `src/collection/lutris_library.rs:81`, `src/collection/steam.rs:96`.
- Cause: Consistency/provenance checks are conservative, but all discovery adapters share one `ReadOnly` operation/byte budget. Large indexes or an early integration can consume capacity needed by later integrations. A per-file size limit is not a guarantee that a complete discovery fits the aggregate budget.
- Improvement path: Profile read counts with synthetic large libraries. Consider bounded, request-local immutable projections and explicit per-integration budget accounting, without substituting discovery-time configuration for guarded collection or opening launcher databases through SQLite.

## Fragile Areas

**Guard admission holds a mutex across blocking host operations:**
- Files: `src/guard/mod.rs:195`, `src/guard/mod.rs:176`, `src/collection/io.rs:66`, `src/collection/io.rs:217`, `src/guard/tests.rs`, `docs/process-guard.md:46`.
- Why fragile: The same mutex serializes admission and abort publication, but the admitted closure performs operations such as `openat`, `read` and `canonicalize`. A slow filesystem call can delay monitor publication and subsequent staleness checks; elapsed-time checks do not preempt an in-flight system call.
- Safe modification: Preserve the no-new-work-after-abort invariant. Test delayed I/O before changing lock scope; use bounded worker isolation where appropriate rather than assuming `O_NONBLOCK` makes regular-file I/O cancellable. The documented timings are operational targets, not real-time guarantees.
- Test coverage: `src/guard/tests.rs` covers synthetic scanner failure/staleness/admission, and `src/inspection/worker/tests.rs` covers worker hangs. Neither is a slow-filesystem test of guarded configuration reads.

**Snapshot compatibility depends on exact serialization and projection choices:**
- Files: `src/snapshots/mod.rs:22`, `src/snapshots/store.rs:200`, `src/snapshots/compare.rs:20`, `src/collection/model.rs:174`, `src/model.rs:267`, `src/snapshots/tests.rs`, `src/advice/tests.rs:439`.
- Why fragile: Content IDs hash canonical serialized captures, loads demand exact canonical bytes, and many structs reject unknown fields. Adding a serialized default or changing enum/map encodings can invalidate captures. Comparison projects selected fields explicitly, so new evidence can be omitted from semantic diffs unless the projection changes too.
- Safe modification: Preserve omission semantics with compatible optional fields; keep existing bytes/IDs stable. Update schemas, compare/reassess behavior and fixtures together. If compatibility cannot be preserved, introduce an explicit version/migration policy rather than rewriting immutable history implicitly.
- Test coverage: Round-trip, optional-field compatibility, withdrawn-advice reassessment, schema and concurrent-save tests exist. Keep regression captures for each public envelope extension; generated schema equality alone does not establish stored-data compatibility.

**Steam precedence and wrapper parsing depend on absence-versus-failure semantics:**
- Files: `src/collection/steam.rs:64`, `src/collection/steam.rs:176`, `src/collection/adapters.rs:211`, `src/collection/chain.rs:19`, `src/collection/native_tests.rs`, `src/collection/tests.rs`.
- Why fragile: Per-game, Deck, app, global, legacy and stable choices interact with native-runtime declarations, wrapper overrides and installation discovery. Treating malformed/unreadable higher-priority data as absent can select an incorrect fallback. Literal wrapper recognition is not proof of runtime effects.
- Safe modification: Keep missing, malformed, ambiguous, changed and unsupported values distinct. Extend precedence and native/Windows matrix tests before changing resolution; do not make unknown wrappers execute or probe arbitrary commands.
- Test coverage: Extensive synthetic precedence, alias, ambiguity and wrapper tests exist. They validate the supported model, not every installed Steam build or real wrapper implementation.

## Scaling Limits

**History listing has global hard stops and no retention command:**
- Current capacity: `src/snapshots/store.rs:18` and `src/snapshots/store.rs:106` cap individual snapshots at 4 MiB, listings at 1,024 snapshots, 4,096 directory entries and 64 MiB of total snapshot bytes. These are configured bounds, not measured production capacity.
- Limit: Game filtering happens after reading and decoding snapshots. One corrupt record or a limit reached by unrelated games prevents the whole listing; saving does not enforce a matching retention budget. `docs/history.md:24` documents that no command deletes snapshots.
- Scaling path: Add bounded pagination/indexing and an explicit user-controlled archive/retention workflow. Keep checksum validation, immutable capture files and separate marks; do not silently discard history to satisfy the cap.

**Collection budgets apply to accumulated work, not just file sizes:**
- Current capacity: `src/collection/io.rs:18` caps ordinary configuration at 2 MiB, individual directory results at 4,096 entries, and each host session at 8,192 checks/operations, 64 MiB read bytes and a 60-second elapsed-time admission limit. `src/collection/appinfo.rs:15` and `src/collection/lutris_library.rs:14` allow indexes up to 16 MiB.
- Limit: Double reads and repeated projections count against aggregate limits. Discovery shares its host across native/Flatpak instances. `src/storage.rs:121` enumerates all manual registration entries before `src/collection/mod.rs:66` limits imported registrations to 4,096, so that import limit does not bound enumeration memory/work.
- Scaling path: Bound manual registration enumeration at the storage boundary. Exercise combined near-limit inputs, expose which budget is exhausted, and allocate work fairly across integrations rather than merely raising constants.

**Binary evidence is intentionally a selected subset:**
- Current capacity: `src/collection/selection.rs` selects at most 20 game candidates, six prefix candidates, six runner candidates and four gated alternate-component reference files. Game-tree search uses depth four, a 256-directory limit and an 8,192-entry stop check between directory batches. `src/inspection/mod.rs:19` allows 32 explicit selections.
- Limit: Deep/large layouts and numerous executables/components can omit relevant copies. Files above 1 GiB are refused; `src/inspection/reader.rs:11` permits 64 MiB of PE-cache payload and 4,096 read requests, so some smaller complex files also exceed parser bounds.
- Scaling path: Preserve selection-limit coverage and deterministic prioritization. Add versioned layout-specific candidate rules or explicit user selection before considering larger budgets; never infer absence or effective runtime use from a truncated inventory.

## Dependencies at Risk

No confirmed vulnerable, abandoned or incompatible package was established from `Cargo.toml`, `Cargo.lock` and `deny.toml`. The advisory/license gates in `scripts/validate.py:62` and `.github/workflows/ci.yml:22` are configured, but were not executed for this analysis; this is not a clean advisory attestation.

**SQLite and PE-parser upgrades affect safety-critical boundaries — maintenance risk:**
- Risk: `rusqlite` is pinned exactly to 0.40.2 with bundled SQLite, while `object` supplies PE parsing/cache interfaces. Correctness depends on their decoding, allocation and read semantics; the application-level unsafe-code prohibition does not inspect those dependencies.
- Files: `Cargo.toml:20`, `Cargo.lock`, `src/collection/lutris_library.rs:126`, `src/inspection/reader.rs`, `src/inspection/pe.rs`, `deny.toml`.
- Impact: An upgrade can alter parser rejection, resource accounting or in-memory database behavior. No specific advisory or incompatible upgrade is demonstrated.
- Migration plan: Keep lockfiles and run both dependency gates. Review release changes against the bounded-reader/SQLite contracts and run malicious-input/resource/privacy regressions before advancing versions; replacement is not justified solely by version numbers.

**External launcher formats and exact artifact catalogs are tightly scoped — confirmed compatibility dependency:**
- Risk: Steam appinfo accepts only v28/v29; launcher adapters target specific researched shapes; CS2 saved video requires version 16. Component identity recognizes the exact hashes in embedded catalogs, not arbitrary custom or newer builds.
- Files: `src/collection/appinfo.rs:104`, `src/collection/adapters.rs:723`, `src/collection/formats.rs:171`, `src/collection/cs2.rs:19`, `data/components/dxvk-nvapi.toml`, `data/settings/catalog.toml`, `docs/phase3.md:68`.
- Impact: Unsupported formats, WAL/busy Lutris databases and nonmatching component builds reduce coverage rather than producing equivalent advice. Upstream format changes are a risk, not an observed breakage in this map.
- Migration plan: Add pinned source evidence and synthetic fixtures for each supported format/release. Retain unknown-version/hash behavior and independently review applicability; do not relax validation merely to make a new installation appear supported.

## Missing Critical Features

**Published actionable recommendations are unavailable in the embedded catalogs — confirmed product gap:**
- Problem: All four settings rules and all four advice candidates lack publication review records. Normal assessments withhold settings recommendations and advice actions; `--preview-advice` exposes proposed actions for review, not approved guidance.
- Files: `data/settings/catalog.toml`, `data/knowledge/advice.toml`, `src/rules.rs:169`, `src/advice/mod.rs:381`, `src/cli/mod.rs:242`, `src/advice/tests.rs`.
- Blocks: The normal workflow collects substantial evidence but cannot provide reviewed setup changes from these catalogs. Complete source/applicability and exact-output review rather than bypassing draft gates or treating passing tests as evidence of performance benefit.

**Whole-setup coverage and impact prioritization are design-only:**
- Problem: The implementation evaluates a small fixed set of settings/advice evaluators, with advice gated to Steam captures and several explicit game IDs. It has no general setting inventory, coverage manifest, impact-ranking system or knowledge retrieval/cache implementation described by the pending design.
- Files: `src/advice/mod.rs:79`, `src/advice/mod.rs:381`, `src/rules.rs:70`, `src/advice/catalog.rs:10`, `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md:64`, `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md:84`.
- Blocks: Broad recommendations across installed component versions and a summary that accounts for all relevant settings. This is a product-scope gap, not a broken implementation of the proposed architecture.

**Native binary and effective-runtime evidence remain unsupported by design:**
- Problem: Native-Linux selection returns an explicit ELF/script-inspection gap. Delayed/dynamic PE imports, effective component selection and actual runtime feature use are not established. Non-Steam adapters also have explicit unsupported stores/defaults/runner choices.
- Files: `src/collection/selection.rs:55`, `src/collection/mod.rs:176`, `src/inspection/mod.rs:40`, `src/collection/adapters.rs:609`, `src/collection/adapters.rs:714`, `src/collection/adapters.rs:817`, `docs/native-linux.md`, `docs/phase3.md:101`.
- Blocks: Confident native component inventory and recommendations requiring actual runtime capability/integration evidence. Preserve unknowns; adding runtime inspection or executing inspected code is not an acceptable shortcut under `CONTRIBUTING.md`.

## Test Coverage Gaps

**Manual-storage provenance, permission and interruption regressions:**
- What's not tested: Rejection of collection-only optional profile fields, nonmanual component origins, permissive pre-existing registration storage, registration interruption, and policy-lock crash recovery. Existing CLI tests cover fresh modes, create-only records, corruption, schemas, profiles and symlinks.
- Files: `tests/cli_contract.rs`, `src/storage.rs`, `src/collection/policy.rs`, `scripts/check_collection.py:65`.
- Risk: Evidence provenance/privacy regressions and unrecoverable update failures can pass the existing storage smoke paths.
- Priority: High. Add isolated temporary-XDG tests, including killed-writer/concurrent-writer cases; never use personal registrations.

**Real launcher early-start coverage:**
- What's not tested: Verified Steam/Faugus/Lutris/Heroic startup chains and their aliases, namespace visibility and launch timing. Existing tests use fake scanners or synthetic native/Wine-style targets.
- Files: `src/guard/tests.rs`, `src/guard/procfs.rs`, `scripts/check_inspection.py`, `scripts/check_collection.py`, `docs/coverage.md:38`.
- Risk: A passing synthetic suite can be mistaken for proof that every launcher target is detected before configuration/binary reads.
- Priority: High. Maintain a separately authorized launcher-validation matrix and keep unverified coverage in reports; synthetic fixtures remain the default automated inputs.

**A successful validation run can omit live-host scenarios:**
- What's not tested: When host visibility is rejected, both CLI lifecycle scripts print a pass for fail-closed behavior and return before their live scenarios. Network-namespace checks are conditional. CI does not require a machine-readable count of exercised versus unavailable cases.
- Files: `scripts/check_inspection.py:101`, `scripts/check_inspection.py:284`, `scripts/check_collection.py:126`, `scripts/validate.py:56`, `.github/workflows/ci.yml`.
- Risk: A green gate on a restricted host proves blocking behavior but not worker cancellation, live automatic collection or offline namespace execution. This is a conditional coverage hole, not evidence that the configured CI host actually skips them.
- Priority: High. Emit explicit skip/execution summaries and require a separate suitable-host job to exercise mandatory lifecycle scenarios.

**Coverage-guided fuzzing and non-PE parser campaigns:**
- What's not tested: The standard gate does not run a coverage-guided fuzz campaign. The fuzz workspace contains only a PE target; JSON/VDF/YAML, Steam appinfo and SQLite projection have fixture/adversarial tests but no corresponding fuzz targets.
- Files: `fuzz/Cargo.toml`, `fuzz/fuzz_targets/pe.rs`, `fuzz/README.md`, `tests/pe_contract.rs:39`, `src/collection/appinfo_tests.rs`, `src/collection/tests.rs:149`, `src/collection/tests.rs:1500`, `scripts/validate.py`.
- Risk: Deterministic truncation/mutation tests do not explore every malformed structure or resource-amplification path. No fuzz-discovered vulnerability is asserted.
- Priority: Medium. Add bounded scheduled campaigns and retain minimized synthetic regressions; enforce privacy and resource assertions in each harness.

**Combined budget exhaustion and slow-storage behavior:**
- What's not tested: End-to-end fairness across large native/Flatpak indexes, interaction between four-pass database reads and shared limits, listing at total-byte/snapshot caps, and delayed filesystem calls inside guard permits. Existing tests exercise many individual limits, not these combined operational workloads.
- Files: `src/collection/tests.rs:419`, `src/collection/lutris_library.rs:81`, `src/collection/io.rs`, `src/snapshots/tests.rs:439`, `src/snapshots/store.rs:106`, `src/guard/mod.rs:195`.
- Risk: Valid large setups can unexpectedly lose coverage or listings, and cancellation latency can differ from synthetic process tests. No throughput or coverage-percentage measurement is available from this map.
- Priority: Medium. Add deterministic budget-accounting tests and controlled delayed-I/O tests before changing caps or scheduling.

---

*Concerns audit: 2026-11-01*
