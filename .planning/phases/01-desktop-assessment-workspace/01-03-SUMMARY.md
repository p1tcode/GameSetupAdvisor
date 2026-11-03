---
phase: 01-desktop-assessment-workspace
plan: "03"
subsystem: desktop
tags: [rust, gtk4, worker, guard, progress, wayland, tdd]
requires:
  - phase: 01-02
    provides: Native selection/Assess tracer and toolkit-independent workspace service
provides:
  - Shared fail-closed early worker dispatch for both CLIs and desktop
  - Nonserialized collector-owned stages with unchanged public no-op APIs and report schemas
  - Coalesced nonblocking progress independent of reliable terminal delivery
  - Native named stages, neutral spinner and rate-limited frozen monotonic elapsed readout
  - Crate-private unchanged ordered collection citation metadata
affects: [01-04, 01-05, 01-06, desktop-verification]
actuals:
  tokens: 15311
  tasks: 2
  commits: 4
plan_head_before: d7ec203bed3a1c3b43cb8224b796966262be1655
plan_head_after: a014e2aefb66e85de1634c47c5b670f77c894013
tech-stack:
  added: []
  patterns: [Early OS-argument dispatch, nonserialized observers, try-lock progress coalescing, independent terminal channel, monotonic session clock]
key-files:
  created: [src/collection/progress.rs, tests/desktop_worker_contract.rs, tests/test_shared_dispatch.py, tests/test_collection_progress.py]
  modified: [src/inspection/mod.rs, src/cli/mod.rs, src/bin/gsadvisor_desktop.rs, src/collection/mod.rs, src/collection/tests.rs, src/workspace/mod.rs, src/desktop/mod.rs, scripts/check_desktop.py, docs/decisions.md]
key-decisions:
  - "Keep original OS arguments and recognize worker mode in one inspection helper before any normal CLI/native initialization; never broaden desktop basename exemptions."
  - "Drop contended progress updates rather than block collection; keep full owner/token attribution and a separate bounded reliable terminal channel."
  - "Freeze the last eligible monotonic elapsed sample at terminal delivery, retaining the one-second display-rate limit even at completion; stage changes come only from work events."
requirements-completed: []
requirements-referenced: [UI-03, CORE-01, SAFE-01]
coverage:
  - id: shared-worker
    description: All three binaries accept descriptor-fed PE evidence and reject invalid worker arguments before graphical/CLI startup
    verification:
      - kind: integration
        ref: cargo test --locked --features desktop --test desktop_worker_contract --test cli_contract
        status: pass
      - kind: unit
        ref: "cargo test --locked --lib inspection::worker::"
        status: pass
    human_judgment: false
  - id: actual-boundaries
    description: Actual collection boundaries, blocked/changed exclusion, no-op semantic parity and interrupted withholding
    verification:
      - kind: unit
        ref: "cargo test --locked --lib collection::"
        status: pass
      - kind: unit
        ref: "cargo test --locked --lib guard::"
        status: pass
    human_judgment: false
  - id: nonblocking-handoff
    description: Coalesced owner/token progress cannot delay terminal delivery; clocks do not invent stages or continue after completion
    verification:
      - kind: unit
        ref: "cargo test --locked --lib workspace::"
        status: pass
    human_judgment: false
  - id: native-progress
    description: Native progress surface and frozen terminal elapsed time while navigating accepted real-worker evidence
    verification:
      - kind: automated_ui
        ref: python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host
        status: pass
      - kind: automated_ui
        ref: python3 scripts/check_desktop.py --suite tracer --backend x11
        status: pass
    human_judgment: true
    rationale: Synthetic native assertions establish wiring and frozen time, not human readability or Orca stage announcements; independent phase UI acceptance remains required.
  - id: compatibility
    description: CLI/schema/history, collection source bytes/order and dependency policies remain intact
    verification:
      - kind: integration
        ref: cargo test --locked --test cli_contract --test collection_contract --test report_contract --test history_contract
        status: pass
      - kind: other
        ref: python3 scripts/validate.py
        status: pass
    human_judgment: false
duration: 18min
started_at: "2026-11-03T17:57:58Z"
verification_completed_at: "2026-11-03T18:16:11Z"
completed: 2026-11-03
status: complete
---

# Phase 01 Plan 03: Shared Worker Dispatch and Real Collection Progress Summary

**Three executable entries now share fail-closed worker dispatch; collector-owned stages reach a nonblocking desktop progress surface without changing report schemas or guard authority.**

## Performance and Accounting

- **Tasks:** 2/2 complete; no later plan started.
- **Duration:** 18m 13s from recorded execution start through final verification; closeout excluded.
- **Files:** 13 product/test/documentation paths in the recorded diff.
- **Actuals:** 61,244 characters / 4 = **15,311 tokens**, measured using `git diff --no-ext-diff --no-color <plan_head_before> <plan_head_after>`, not harness usage.
- **Commits:** persisted `.git/gsd-plan-head-before-01-03` retained; `git rev-list --count <before>..<after>` returned **4**. Summary/state/ledger closeout commits are outside that explicit snapshot.

## Accomplishments

- `inspection::dispatch_worker(&[OsString]) -> Option<i32>` owns recognition and lossless/fail-closed conversion. Both CLI wrappers still call shared `cli::run`; desktop exits worker mode before `desktop::run`, hence before backend selection, GDK/GTK/GIO and application registration. Ordinary arguments keep their existing parsers.
- All three Cargo-resolved binaries accept an unlinked read-only synthetic PE descriptor with **no environment** and an unrelated cwd. Tests require protocol v1, exact SHA-256, nonempty accepted PE32+ evidence and unknown configured/runtime use. Malformed, extra, stale-parent, non-Unicode and writable-descriptor cases reject without normal-entry diagnostics. Two real synthetic desktop-name lookalikes block the guard; no basename exclusion was added.
- `AnalysisStage` and observer wrappers are nonserialized. Discovery emits on entry; analysis emits before root resolution and guard start, at admitted evidence work, and after `finish(false)` before evaluation. Changed identity and blocked preflight omit evidence collection. Existing public functions and private test callers delegate without observation.
- Workspace progress retains full owner/token identity in a coalesced try-lock slot. Publication/drain never wait on that slot; terminal events have a separate bounded reliable channel, are handled first, and suppress stale progress. Tests hold the progress lock while terminal delivery proceeds.
- The native surface shows exact stage labels, one neutral spinner, and monotonic `Elapsed mm:ss` / `hh:mm:ss`. No event means Starting assessment; no timer advances a stage. Display sampling is at most once per second, including completion: the last eligible sample freezes at terminal delivery. A separate ordinary elapsed label avoids putting ticks in the status-role node. No percentage, ETA or new announcement API.
- `collection_sources` is now `pub(crate)` only. All 14 entries retain exact order and serialized-byte digest `17874ffaf572efcfdf220a56d8f3815a5b5824f1c89e7c7ea72053612d544da2`, computed from the pre-plan source. Later trusted-citation matching can reuse it without raw-host access.

## Task Commits

| Task / gate | Commit | Result |
|---|---|---|
| 01-03-01 RED | `96d74d8` | Compiled shared-dispatch assertion fails on None instead of Some(1) |
| 01-03-01 GREEN | `1ba0efb` | Shared dispatcher and positive/negative three-binary contracts pass |
| 01-03-02 RED | `c934653` | Four compiled stage/handoff/clock assertions fail at their intended behavior |
| 01-03-02 GREEN | `a014e2a` | Observer, native progress, frozen clock and all verification pass |

Normal commits/hooks and supplied-root/protected-HEAD guards were used. No branch/worktree change, push, stash/reset/clean, host package installation, dependency change or tracked deletion occurred.

## TDD Gate Compliance

Both tasks used compile-only scaffolding to reach assertion failures rather than missing-symbol errors. The standard-library unittest adapters preserve complete real Cargo output and require the named Rust test to execute. Both records received **RED_EVIDENCE_OK**, followed by semantic inspection, before implementation:

- `target/01-03-01-RED.json`: the named dispatcher test executed and rejected recognized worker fallthrough (`None` versus `Some(1)`). Ordinary invocation behavior already existed; the new shared helper contract did not. Existing three-entry positive behavior was preserved, not falsely claimed as a new RED failure.
- `target/01-03-02-RED.json`: actual guarded and blocked event arrays were empty rather than the required stages; coalesced delivery returned None; the one-second clock update returned None. All four Rust tests compiled/executed. No fixture/import/zero-discovery failure authorized GREEN.

The temporary no-op scaffolds were replaced; no implementation stub remains. Each GREEN descends from its task's RED. Optional separate refactor commits were unnecessary. Global TDD/MVP gates were disabled as dispatched; task-level TDD was still performed.

## Verification Actually Performed

| Check | Final result |
|---|---|
| Three-binary worker + CLI command from task 1 | PASS: 4 worker contracts and 7 CLI tests; accepted evidence on every binary |
| `cargo test --locked --lib inspection::worker::` | PASS: 6 tests, including hang/crash/flood/cancel, hardening and descendant cleanup |
| `cargo test --locked --lib collection::` | PASS: 64 tests; actual entry order, blocked/changed exclusion, no-op serialization parity, source-order/hash and interruption withholding |
| `cargo test --locked --lib guard::` | PASS: 7 tests; admission/abort contracts unchanged |
| `cargo test --locked --lib workspace::` | PASS: 7 tests; 4 new progress/clock/handoff tests plus 3 existing projection tests |
| All three unittest adapters | PASS: shared dispatcher, four progress assertions and existing three-test projection target |
| Host-Wayland tracer | PASS: default and strict positives, 2 exercised / 0 failed / 0 unavailable |
| Separate Xvfb-X11 tracer | PASS: explicit X11, disclosed default fallback and strict unavailable-Wayland rejection; 3 exercised / 0 failed / 0 unavailable |
| Focused CLI/collection/report/history command | PASS: 12 tests without desktop features |
| `cargo lint`, formatting and strict rustdoc | PASS after correcting an introduced Rustdoc link |
| `python3 scripts/validate.py` | PASS: 136 library + 27 integration tests, 18 settings scenarios, positive inspection/collection lifecycle and write-boundary checks, both dependency policy gates |
| CLI-only no-default-features build | PASS for both existing binaries |
| Protected-surface diff against ledger base | PASS: guard, worker supervision/limits, host I/O, selection, serialized models, manifests/lockfile/policy, schemas and goldens unchanged |
| Stub/threat scan | No goal-blocking stubs, skipped tests, unrun plan verifications or additional unmodeled trust surface |

Final native binary SHA-256: `4b4b1d053ccc25cf1dfe5e4be1b042b43da59f190165c804d415068f7a00e2a2`.

Final native name/description reads (each): default Wayland **2,890**, strict Wayland **2,890**, default X11 **2,850**, explicit X11 **2,822**; each positive had 135 nonempty descriptions and accepted PE evidence. Tracers retain real button/click selection, exact Assess description, no selection-triggered content opens, actual GDK-type proof and unchanged fixture bytes/modes/mtime/ctime/tree. The new check observes the frozen elapsed readout for at least 1.2 seconds after terminal delivery while safe evidence navigation remains available.

Final logs: ignored `target/01-03-{wayland,x11,validation}.log`. Shared lifecycle checks positively exercised worker parent death, guarded network-less inspection, and automatic cancellation/no later opens; no host-visibility early-return pass was substituted. Existing polling/visibility/kernel-I/O limitations remain, not a zero-overlap guarantee.

## Decisions Made

See frontmatter and `docs/decisions.md`. The progress observer is a trusted synchronous callback with a prompt-return contract; the production workspace observer uses nonblocking publication. It is not an untrusted plugin sandbox or collection permit. The native status role and busy updates stay within the declared API floor; current Context7 and pinned binding APIs were checked without new packages or copied third-party implementation.

## Deviations from Plan

1. **[Rule 3 — Blocking] RED report adapters (both tasks).** The canonical classifier lacks Rust-console support. Added `tests/test_shared_dispatch.py` and `tests/test_collection_progress.py`, preserving original compiled assertion output. Both classified RED records and final adapters pass. Commits: `96d74d8`, `c934653`.
2. **[Rule 1 — Bug] Test process isolation (task 1).** The first concurrent real-guard run failed with details masked by a process-global worker panic hook. The isolated guard case passed; serialized these procfs cases against their short-lived workers and tested ASCII worker-entry failures only in children. Repeated focused/full validation passes without weakening the production guard. File: `tests/desktop_worker_contract.rs`; commit `1ba0efb`.
3. **[Rule 2 — Verification/documentation] Supporting paths.** Extended the existing native driver with terminal-clock assertions and recorded contributor-required decisions. This exceeds the narrow file lists but adds no future-plan product behavior. Files: `scripts/check_desktop.py`, `docs/decisions.md`; commits `1ba0efb`, `a014e2a`.
4. **[Rule 1 — Bug] New denied-permit test typing (task 2).** Strict compilation caught an unconstrained panic closure; added explicit `permit::<()>`. File: `src/collection/tests.rs`; subsequent strict lint and all collector tests pass; commit `a014e2a`.
5. **[Rule 1 — Bug] Dispatcher Rustdoc (found in task 2 shared validation).** Plain `argv[0]` was interpreted as an intra-doc link. Backticked it; strict rustdoc and the complete shared gate pass. File: `src/inspection/mod.rs`; commit `a014e2a`.

WINDOWS entries 12–16 record these verified resolved deviations and are fixed. No open defect was silently waived. No authentication gate occurred.

## Issues and Remaining Scope

- Existing dependency-policy warnings remain: approved system-deps version duplication and the root target-lexicon exception not used by fuzz. Both gates pass; no unrelated graph change was made.
- No new network endpoint, raw-host capability, schema or auth boundary was introduced. Inspected PE content is never executed; synthetic sleep helpers model hostile process names only.
- Native tests stay on the launched synthetic PID and fresh private D-Bus/AT-SPI services. Host Wayland supplies only the explicit display connection; no user accessibility enumeration, clipboard, external links or desktop-setting changes occurred.
- The generic UI hook's degraded Rust source scope is **not** UI acceptance. Native synthetic evidence here does not establish human keyboard/Orca usability, installed-menu delivery, adaptive/appearance acceptance, CI floor/headless clipboard coverage or the remaining phase truths. Those remain with their owning later plans.
- Whole-phase UI-01/UI-02/UI-03/CORE-01/SAFE-01/SAFE-02 remain unchecked. `requirements.ready-ids` returned no ready IDs for this plan, so no requirement-completion mutation was applied.

## User Setup Required

None for this completed plan. Future native-human acceptance remains separately scheduled.

## Next Phase Readiness

01-04 can use full-key/token progress and the existing single-operation service. 01-06 can reuse unchanged crate-private source metadata. No later plan was implemented; no source/recommendation, whole-setup or gameplay acceptance is implied.

## Self-Check: PASSED

- Summary and all four created source/test paths exist; all four task commits are ancestors of HEAD.
- SDK evaluation scope resolves this plan on the current branch. The persisted ledger, four-commit snapshot and 61,244-character diff match frontmatter.
- All task verifications and final shared/native checks passed; protected serialized/trust-boundary files are unchanged. No product WIP, goal-blocking stub, ignored test or unrun plan verification remains.
- WINDOWS has zero open entries after verified fixes. Requirement ownership gates still hold all three referenced IDs; the six whole-phase requirements remain unchecked.
