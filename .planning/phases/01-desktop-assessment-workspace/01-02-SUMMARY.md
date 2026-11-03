---
phase: 01-desktop-assessment-workspace
plan: "02"
subsystem: desktop
tags: [gtk4, libadwaita, wayland, x11, atspi, workspace, tdd]
requires:
  - phase: 01-01
    provides: Exact dependency/native-library approval
provides:
  - Actual host-Wayland discovery, explicit assessment and accepted production PE-worker evidence
  - Separately verified X11 compatibility and fail-closed strict Wayland
  - Toolkit-independent single-operation service and safe five-area report projection
affects: [01-03, 01-04, 01-06, desktop-verification]
actuals:
  tokens: 34384
  tasks: 2
  commits: 7
plan_head_before: 40598a22fb3187e209749cbdbb0f38d93cf55efd
plan_head_after: a945810cb730cb59947ce29cca7d65c5767c3599
tech-stack:
  added: ["gtk4 =0.11.5/v4_12 (optional)", "libadwaita =0.9.2/v1_5 (optional)"]
  patterns: [Early self-worker dispatch, PID-scoped private AT-SPI, native button activation, bounded owned messages, allowlisted display projection]
key-files:
  created: [scripts/check_desktop.py, src/bin/gsadvisor_desktop.rs, src/workspace/mod.rs, src/desktop/mod.rs, tests/test_workspace_projection.py]
  modified: [Cargo.toml, Cargo.lock, deny.toml, src/lib.rs, docs/decisions.md]
key-decisions:
  - "Use ListView with a visible native button and documented list.activate-item action; external driving requires button role plus click, never a title label or assumed row Action."
  - "Keep host-Wayland proof primary, with fresh private dbus-daemon/AT-SPI services and separately labeled Xvfb-X11 evidence."
  - "Keep five-group projection and captured reports outside GTK; route every gap once, withholding unknown raw labels through a visible Report-wide limits fallback."
requirements-completed: []
requirements-referenced: [UI-01, UI-02, UI-03, CORE-01, SAFE-01, SAFE-02]
coverage:
  - id: native-tracer
    description: Actual host-Wayland explicit Assess reaches accepted guarded PE evidence without selection-triggered reads
    verification:
      - kind: e2e
        ref: python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host
        status: pass
    human_judgment: false
  - id: backend-compatibility
    description: Separate X11 positives, disclosed default fallback and strict unavailable-Wayland rejection
    verification:
      - kind: e2e
        ref: python3 scripts/check_desktop.py --suite tracer --backend x11
        status: pass
    human_judgment: false
  - id: five-area-projection
    description: Five ordered areas, safe gap ownership and preserved capture bytes, with native group presence
    verification:
      - kind: unit
        ref: "cargo test --locked --lib workspace::"
        status: pass
      - kind: automated_ui
        ref: python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host
        status: pass
    human_judgment: false
  - id: compatibility-policy
    description: Existing CLI/schema/history behavior and approved dependency policy remain intact
    verification:
      - kind: integration
        ref: cargo test --locked --test cli_contract --test collection_contract --test report_contract --test history_contract
        status: pass
      - kind: other
        ref: python3 scripts/validate.py
        status: pass
    human_judgment: false
duration: 31min
started_at: "2026-11-03T17:05:40Z"
continuation_started_at: "2026-11-03T17:30:14Z"
verification_completed_at: "2026-11-03T17:47:09Z"
completed: 2026-11-03
status: complete
---

# Phase 01 Plan 02: Native Desktop Tracer and Five-Area Workspace Summary

**Real GTK installation selection and explicit Assess now reach the unchanged guarded PE worker on host Wayland, with safe five-area reports and separate X11 compatibility proof.**

## Performance and Accounting

- **Tasks:** 2/2 complete. No later plan was started.
- **Recorded active time:** 30m 43s through final verification: prior 13m 48s plus this continuation's 16m 55s. Human wait, earlier prerequisite work and closeout are excluded.
- **Files:** 10 product/test/documentation paths; 14 total paths in the measured base-to-HEAD diff, including prior planning history.
- **Actuals:** 137,536 diff characters / 4 = **34,384 tokens**, not harness tokens. Measured with `git diff --no-ext-diff --no-color <plan_head_before> <plan_head_after>` before this closeout.
- **Commits:** `git rev-list --count <plan_head_before>..<plan_head_after>` returned **7**. This includes the prior halt/correction/authorization commits, not seven completed-task commits. Closeout commits are outside the recorded snapshot; the original persisted ledger was retained.

## Accomplishments

- Optional desktop target preserves both default-feature-free CLI binaries, exact approved dependency scope and early non-Unicode-fail-closed worker dispatch.
- Native ListView/SingleSelection uses real visible buttons with GTK's standard activation semantics. The external observer distinguishes control role/action from a title label. Selection prepares the full-key workspace and performs no assessment; Assess alone submits the guarded operation.
- One bounded worker owns private Game handles. The main thread drains owned messages nonblockingly; service admission rejects additional jobs until terminal delivery. Panic/error presentation is fixed, not raw payload text.
- Five ordered setup areas distinguish findings, evidence and gaps, including truthful empty-area copy. Every original gap has one group owner or safe Report-wide limits entry; typed captures remain private and byte-preserved. The static binary row still opens accepted format/hash evidence.

## Task Commits and Prior History

| Stage | Commit | Meaning |
|---|---|---|
| Task 1 RED | `dbc774f` | Required actual host-Wayland tracer fails because desktop target is absent |
| Prior halt | `a9e1128` | Honest halted summary; no task complete |
| Tracking correction | `5417560` | Restored 1/10 completion; halted summary was not completion evidence |
| Continuation authorization | `4be25b2` | User authorized another bounded native-activation repair pass |
| Task 1 GREEN | `5ab6a95` | Approved graph and real native selection/Assess/PE path verified |
| Task 2 RED | `af9d57e` | Three compiled projection assertions fail on missing groups/gap ownership |
| Task 2 GREEN | `a945810` | Extracted service/native modules and five-area projection pass |

Normal hooks and supplied-root/HEAD guards ran. No branch/worktree change, push, stash, reset/clean, additional package installation or privilege escalation. No tracked file deletion remains: the binary became a thin entry and its implementation moved to library modules.

## TDD Gate Compliance

### Task 01-02-01

The prior executor corrected an invalid preflight failure before recording valid RED. The accepted command ran two actual unittest cases, both asserting `Missing required bin target: gsadvisor-desktop`. The classifier returned `RED_EVIDENCE_OK`; this continuation rechecked the unchanged record at `target/01-02-01-RED.json`. The target assertion executed, not a syntax/import/fixture failure. GREEN was committed only after actual host-Wayland positives, separate X11 cases, both dependency audits, strict lint and full shared validation passed.

**Tracer feedback gate:** after `5ab6a95`, reran all three task-1 verification commands in order (host Wayland, X11, dependency gates). All passed. Interactive `human_verify_mode=end-of-phase` plus automated-only verification therefore permitted expansion. Task 2 was not authored before this gate passed.

### Task 01-02-02

Before extraction, added compile-only group-contract scaffolding and three inline Rust tests. `env GSA_TEST_INLINE_WORKSPACE=1 python3 tests/test_workspace_projection.py` preserved the actual Rust output in a unittest report: all three Rust tests executed and failed at the intended assertions (0 groups vs 5; 0 visible gaps vs 9; 0 safe unknown-source diagnostics vs 1). Capture-byte/redaction assertions passed before the last intended failure. The classifier returned `RED_EVIDENCE_OK` for `target/01-02-02-RED.json`; semantic assessment excludes compilation/discovery/fixture failures. The adapter now invokes the extracted library tests and still requires all three to execute. GREEN preserves and strengthens these assertions. No separate optional refactor commit was needed; extraction was task 2's planned implementation.

## Verification Actually Performed

| Command/check | Final result |
|---|---|
| Read-only prerequisite checks | PASS: ordinary user; GTK 4.24.1, Adwaita 1.10.0; host socket and approved private-bus/GI tools available; Xvfb/xauth checked only for X11 |
| `cargo lint` | PASS; introduced large-event lint corrected without suppression |
| `cargo test --locked --lib workspace::` | PASS: 3 tests, no skipped/ignored cases |
| `python3 tests/test_workspace_projection.py` | PASS: real Rust assertions and nonzero test-discovery check |
| Host-Wayland tracer | PASS: default and strict cases, 2 exercised / 0 failed / 0 unavailable |
| Separate X11 tracer | PASS: explicit X11, default X11-only fallback, strict-Wayland-unavailable rejection; 3 exercised / 0 failed / 0 unavailable |
| Focused CLI/collection/report/history contracts | PASS: 12 tests without desktop features |
| `python3 scripts/validate.py --group dependencies` | PASS: root and fuzz advisories/bans/licenses/sources; also repeated by full validation |
| `python3 scripts/validate.py` | PASS before task 1 and after extraction: final 126 library + 23 integration tests, formatting/Clippy/rustdoc, 18 setting scenarios, positive inspection/collection lifecycle and write-boundary checks |
| `cargo build --locked --no-default-features --bin gamesetupadvisor --bin gsadvisor` | PASS after both tasks |
| Protected-source/schema/golden diff against original ledger base | PASS: existing collector, worker/limits, CLI implementations, schemas and goldens unchanged |
| Stub/threat/diff scan | PASS: no goal-blocking stubs, skipped tests or unrun plan checks; no additional trust surface beyond the plan's native/collector/display boundaries |

Final native binary SHA-256: `8d9b35c5b8fe64b293fa141c411510b7e71df03c9f11c18296deab01a047b62b`.

| Final case | Scope / actual backend | Actual name + description reads (each) | Nonempty names / descriptions | PE / fixture |
|---|---|---:|---:|---|
| default-wayland | host-wayland / wayland | 1525 | 934 / 100 | accepted / unchanged |
| strict-wayland | host-wayland / wayland | 1525 | 934 / 100 | accepted / unchanged |
| default-x11-fallback | xvfb-x11 / x11 | 1492 | 955 / 100 | accepted / unchanged |
| explicit-x11 | xvfb-x11 / x11 | 1471 | 934 / 100 | accepted / unchanged |
| strict-wayland-unavailable | xvfb-x11 / unavailable as expected | not an observation case | not applicable | correctly rejected / unchanged |

Each positive checks the actual GDK-type diagnostic, full installation identity, exact Assess description, inotify absence of selection-triggered content opens, explicit content reads, independent Partial/completed-monitoring statuses, accepted PE32+/fixture SHA-256, unknown runtime use and unchanged bytes/modes/mtime/ctime/tree. The post-extraction driver also requires all five groups and Report-wide limits. Generated final logs are in ignored `target/01-02-final-{wayland,x11}.log`.

Observation stayed on each launched synthetic PID and fresh private accessibility bus. The host compositor was only the explicit display connection: no host clipboard, external URL, user accessibility service or unrelated application inspection. Production worker environment clearing and resource limits were unchanged and accepted real evidence, not a hidden-mode-only substitute.

## Deviations from Plan and Repair History

1. **[Rule 3 — Blocking, prior task 1] Registry service directory.** Corrected preflight to the actual `accessibility-services` directory before valid RED (`scripts/check_desktop.py`, `dbc774f`).
2. **[Rule 1/3 — Bug/blocker, prior task 1] CSS and empty-PATH startup.** Replaced deprecated CSS loading and supplied the resolved dbus-daemon path; builds, strict lint and native runs now pass (`src/bin/gsadvisor_desktop.rs`, `scripts/check_desktop.py`, `5ab6a95`).
3. **[Rule 3 — Blocking, prior task 1] Private AT-SPI activation.** Retained documented `ATSPI_DBUS_IMPLEMENTATION=dbus-daemon` and the owned service directory limited to `org.a11y.Bus`. No host-bus fallback (`scripts/check_desktop.py`, `5ab6a95`).
4. **[Rule 1 — Bug, authorized continuation task 1] Genuine native activation.** Owned-tree inspection found LIST_ITEM had no Action, its parent had Selection, and labels exposed unrelated text actions. Official GTK/AT-SPI docs confirmed the distinction. Used approved ListView plus visible native buttons and exact `click` discovery, including the evidence row (`src/bin/gsadvisor_desktop.rs`, `scripts/check_desktop.py`, `5ab6a95`; subsequently extracted). First repair passed both Wayland positives; no fabricated action/test hook.
5. **[Rule 3 — Blocking, task 2] RED report format.** Added the small unittest adapter because the canonical classifier has no Rust-console adapter. It preserves actual compiled test output and fails on missing test discovery (`tests/test_workspace_projection.py`, `af9d57e`, updated in `a945810`).
6. **[Rule 1 — Bug, task 2] Introduced strict large-enum lint.** Boxed the owned terminal ReportView after adding groups; no lint allowance or weakened gate (`src/workspace/mod.rs`, `src/desktop/mod.rs`, `a945810`).

Contributor-required decisions are recorded in `docs/decisions.md`; the tracer gained stronger native group-presence assertions. These small supporting paths exceed the task-2 file list but do not expand product scope. No architectural or dependency substitution occurred.

The earlier executor stopped after three cumulative repairs with **0/2** tasks complete and WIP uncommitted; that halt was valid. This explicitly authorized continuation preserved that WIP and the original RED/ledger, then resolved the native-action blocker. The prior halt is historical, not retroactively recast as a pass. WINDOWS entries 1–5 are now fixed only because their actual checks passed; entries 6–11 record the verified resolved deviations. No authentication gate occurred in this continuation.

## Issues and Remaining Scope

Dependency audits retain policy warnings for approved `system-deps` 7/9 duplication and the root target-lexicon exception being unused by fuzz. Both policies pass; no unrelated dependency change was attempted.

No plan verification remains unrun. Native key bindings are supported by GTK; no injected host keyboard input, human keyboard/Orca usability or installed-menu acceptance is claimed. Full progress/session continuity, complete semantic drill-down, adaptive layout/appearance, packaging, headless CI floor/clipboard coverage and all held-out human backstops remain owned by 01-03 through 01-10. The honest unknown/empty/scope copy is not fabricated data or a stub for this plan's goal.

**All six whole-phase requirements remain Pending.** This completes the bounded tracer/five-area slice only, not whole-setup assessment, source review, useful recommendations, real launcher-chain or gameplay acceptance. Ready for the orchestrator to dispatch 01-03; no later work was started.

## Self-Check: PASSED

- All five created product/test paths and this summary exist; all seven recorded commits are ancestors of HEAD.
- SDK evaluation scope resolves this plan's commits on the current branch; the persisted base and measured seven-commit snapshot match frontmatter.
- Final task commands and shared validation passed, unchanged collector/worker/schema/golden checks passed, and no product WIP remains.
- WINDOWS has zero open entries after verified fixes; all six owning phase requirements are still unchecked. This summary now records completed plan evidence, replacing the prior correctly halted record.
