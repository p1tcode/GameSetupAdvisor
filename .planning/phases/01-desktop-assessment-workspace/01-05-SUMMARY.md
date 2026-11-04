---
phase: 01-desktop-assessment-workspace
plan: "05"
subsystem: desktop
tags: [rust, gtk4, continuity, outcomes, retry, tdd, checkpoint]
requires:
  - phase: 01-04
    provides: Full-key library reducer, private backend handles and serialized service
provides:
  - Task 1 implementation and validated RED preserved pending required host-Wayland verification
  - Independent latest attempt, finalized result, viewed result and bounded reading anchors
  - Typed recovery, explicit retry, immutable ownership and interrupted recommendation withholding
affects: [01-05-continuation, 01-06, 01-07, desktop-verification]
actuals:
  tokens: 24094
  tasks: 0
  commits: 2
plan_head_before: 65a4185a75b321f7e67796f5566b0b1ee0f11ef4
plan_head_after: 9720ae6b5800d5de4841bec4272db6e834f18849
tech-stack:
  added: []
  patterns: [Immutable result references, explicit same-key navigation, typed finalization, local attempt clocks]
key-files:
  created: [src/desktop/attempt_view.rs]
  modified:
    - src/workspace/session.rs
    - src/workspace/jobs.rs
    - src/workspace/mod.rs
    - src/desktop/mod.rs
    - src/desktop/library_view.rs
    - tests/workspace_contract.rs
    - scripts/check_desktop.py
    - docs/decisions.md
key-decisions:
  - "A usable envelope is successfully projected by full identity, not inferred from finding/gap counts; only Partial/Completed plus Completed monitoring with no contradictory reason can finalize."
  - "Keep one pinned reading reference and bounded per-result anchors alongside latest/finalized slots, without persistence or an attempt archive."
  - "Preserve Task 1 as checkpoint WIP, not GREEN, until its actual host-Wayland tracer passes; do not expand into Task 2."
requirements-completed: []
requirements-referenced: [UI-01, UI-03, SAFE-01, SAFE-02]
coverage:
  - id: continuity-contracts
    description: Immutable owner/token routing, finalization matrix, retained/absent payloads and explicit recovery/navigation
    verification:
      - kind: integration
        ref: "cargo test --locked --test workspace_contract"
        status: pass
    human_judgment: false
  - id: native-task1
    description: Native Task 1 wiring requires actual host-Wayland proof
    verification:
      - kind: automated_ui
        ref: "python3 scripts/check_desktop.py --suite tracer --backend x11"
        status: pass
      - kind: automated_ui
        ref: "python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host"
        status: unknown
    human_judgment: true
    rationale: "Fresh authorization for two visible host-Wayland scenarios is required; no host window was opened by this executor. X11 cannot replace that gate."
  - id: lifecycle-task2
    description: Safe close and actual worker-failure lifecycle evidence remain unimplemented
    verification: []
    human_judgment: true
    rationale: "Task 2 is not started; its precondition and new lifecycle/guard suites have not been evaluated. Quit-error backstop remains human_needed."
duration: "26m 57s to implementation checkpoint commit"
started_at: "2026-11-04T15:36:39Z"
paused_at: "2026-11-04T16:03:36Z"
completed: null
status: halted
task_progress:
  completed: 0
  total: 2
  task_1: implemented_pending_host_wayland_gate
  task_2: not_started
---

# Phase 01 Plan 05: Truthful Outcomes and Session Continuity Summary

**Task 1 now separates attempts from immutable finalized/retained results, but remains halted before required host-Wayland verification; safe-close Task 2 has not started.**

## Status and Accounting

- **0/2 tasks complete. No Task 1 GREEN commit.** `9b00eaa` preserves validated RED; `9720ae6` preserves implementation explicitly as checkpoint WIP. Passing contracts/X11 do not advance the required task gate.
- **Phase remains 4/10 complete**, current plan 5. This halted summary must not be counted by filename alone. UI-01/UI-02/UI-03/CORE-01/SAFE-01/SAFE-02 all remain pending.
- Task 2's precondition was not evaluated, implementation was not started, and no lifecycle/guard suite was added. The existing close callback is not accepted as the planned safe process-exit boundary. No 01-06 work was started.
- Recorded duration is **26m 57s**, initialization timestamp through WIP commit; initial mandatory reading and metadata closeout excluded.
- Persisted ledger `.git/gsd-plan-head-before-01-05` yields **2 commits** through the fixed `plan_head_after` above, **9 product/test/documentation paths**, and **96,376 diff characters / 4 = 24,094 tokens**. This is realized-diff scale, not harness tokens. Metadata commits are outside that fixed snapshot.

## Implemented Task 1 Work (Verification Incomplete)

- `WorkspaceSession` retains independent discovery, globally serialized operation, selected installation, latest attempt, last finalized slot and viewed result. Every event checks immutable full key/token; mismatched payload identity is rejected without consuming the active operation. Duplicate/stale terminals and repeated/regressive progress are idempotent.
- `AttemptRecord` stores local assessment number, owner identity, wall/monotonic start, real stage, frozen elapsed sample, actual monotonic duration and typed outcome. Discovery tokens do not inflate assessment numbering; no timestamp or UI state enters serialized reports.
- `ReportView::finalizable` accepts only successfully projected Partial/Completed with Completed monitoring and no contradictory guard reason. Empty findings or gaps neither disqualify an otherwise usable envelope nor establish complete coverage. Original capture stays immutable behind the projected record.
- `InstallationSession` separates latest outcome, last finalized report and one pinned reading reference. A new valid result replaces the finalized slot but does not replace the old widgets/anchor while they are being read. Bounded anchors support previous/attempt-evidence navigation, not history browsing.
- `AttemptView` renders typed reason-specific recovery, separate returned/guard statuses, inconsistent-status diagnostics, exact Partial/previous/withholding/no-report/session copy and same-key navigation. Interrupted recommendation text is withheld even for inconsistent injected data; prior facts are never merged into the new payload.
- Assess/Retry/Refresh remain globally insensitive during work. Retry requires an explicit intent; time/navigation cannot submit work. Invalid/disappeared keys require rediscovery. Safely retained interrupted evidence remains reachable from Library even without any finalized report.
- Native status and report text wrap within reading scrollers; summary updates do not rebuild an unchanged report's detail widgets. A minimal native System/Light/Dark popover keeps Appearance usable during work without rebuilding report state or changing host settings. Full adaptive/theme/focus/Orca acceptance stays with the owning later plan.

## Continuity Matrix

| Incoming result / reading state | Finalized slot | Viewed result / recovery | Evidence |
|---|---|---|---|
| Usable Partial or Completed, Completed guard, no reason | Replaced under original full key | Opens directly only while following that attempt | 240-combination contract matrix; X11 Partial/guard native assertions |
| Any other status/guard/reason combination | Prior Arc retained unchanged | Typed outcome; inconsistent combinations remain diagnostic | Same matrix: exactly 2 eligible combinations, 238 rejected replacements |
| Blocked/Aborted/Failed retry, prior result exists | Prior unchanged | Previous result stays default; retained new payload is separately selectable | 36 prior/payload/status/fact-count cases |
| Interrupted payload, no prior result | No finalized report | Direct interrupted evidence when following, with withholding | Same matrix; zero/one/many diagnostics retained |
| Service failure, no payload | Prior unchanged or absent | C19/C23; previous-result sentence only for same-key prior | Public contracts and native projection wiring |
| Result arrives while reading prior / another installation / Library | Owner's finalized slot updated only | Existing selection/anchor retained; explicit View new result | Four arrival destinations tested, including explicit following |
| Wrong token/key/payload identity; repeated terminal or regressive progress | Unchanged | Active owner not consumed/relabelled | Public reducer/progress contracts |
| Installation disappears with only interrupted evidence | No finalized report invented | Retained full-key Library entry; Assess/Retry insensitive | Added regression, initially failed then passed |
| Viewing/navigating/ticking after terminal | Unchanged | No automatic retry or persistence | Fake-service request recording and synthetic HOME/XDG child with empty stores afterward |

## Commits and TDD Gate Compliance

| Work | Commit | Status |
|---|---|---|
| Task 1 RED | `9b00eaa` | Validated intended compiled assertion failures |
| Task 1 implementation checkpoint | `9720ae6` | WIP, **not GREEN**; required host-Wayland command unrun |
| Task 2 | None | Not started; no expansion past gate |

RED evidence is preserved at `target/01-05-01-RED.json`. The existing standard-library unittest adapter invoked the actual Rust `continuity_` tests and preserved their complete output. `gsd_run check tdd-red-evidence ... --raw` returned **RED_EVIDENCE_OK** before implementation. Semantic inspection: both named Rust tests compiled and executed; 238/240 combinations wrongly replaced the prior Arc, and late CheckingGame after CollectingEvidence was accepted. These were planned assertions, not fixture/build/import/zero-test failures. No new reporter package was installed.

Global TDD/MVP modes were disabled as dispatched; task-level TDD was honored. GREEN/REFACTOR are intentionally absent while the mandatory native gate is open. Continuation must record actual gate evidence before completing Task 1, not reinterpret the WIP commit as a passed task.

## Verification Actually Performed

| Check | Result / exact scope |
|---|---|
| `cargo test --locked --test workspace_contract` | **PASS final: 19 tests**, no ignored/skipped cases |
| `cargo lint` | **PASS final**, all-feature strict lint after last narrow fix |
| `cargo fmt --all`, `git diff --check` | PASS |
| `cargo check --locked --features desktop --bin gsadvisor-desktop` | PASS; subsequent final native build also passes |
| `cargo test --locked --lib workspace::` | PASS: 7 existing projection/progress/clock/handoff tests; also passed in shared gate |
| `GSA_TEST_WORKSPACE_CASE=continuity_ python3 -B tests/test_workspace_contract.py` | PASS at 18-contract snapshot, before added final unavailable-evidence regression; final direct 19-contract command covers it |
| `/usr/bin/python3 -I -B -m unittest discover -s tests -p test_desktop_driver.py -v` | PASS: all 19 original incomplete-snapshot/privacy/deadline/diagnostic contracts |
| `nice -n 10 env CARGO_BUILD_JOBS=2 python3 -B scripts/validate.py` | **PASS before final narrow retained-navigation fix:** 136 library + 45 integration tests, strict docs/build, settings/PE/unprivileged/inspection/collection lifecycle checks, both dependency gates |
| `cargo build --locked --no-default-features --bin gamesetupadvisor --bin gsadvisor` | PASS before final pure retained-navigation fix; final default-feature workspace test rebuild also passed |
| Final isolated X11 tracer | **PASS: 3 exercised / 0 failed / 0 unavailable**, 19.388s; two positive actual X11 cases and strict unavailable-Wayland rejection |
| Required host-Wayland Task 1 tracer | **UNRUN: fresh visible-batch authorization required**; no prior plan's authorization reused |
| New Task 2 lifecycle/guard/worker acceptance | **NOT STARTED**; existing shared worker tests are regression evidence only |

The shared gate was not rerun merely to reproduce already-passing unrelated checks after the final small reducer query fix. That exact change gained its failing-then-passing regression, the entire 19-test workspace target, all-feature lint and rebuilt production X11 tracer. The earlier full-gate snapshot had 18 workspace tests; it is not silently described as a full 19-test shared-gate run. One earlier combined Cargo invocation applied the `workspace::` filter to the integration target and ran zero integration tests; it supplied **no integration evidence**. The dedicated nonzero runs above establish that coverage.

Final X11 binary SHA-256: `6f5ce3042fc8b3412deff4c98e10c560948b4bfbee4eaf11e533064057cfa28e`.

| X11 case | Accepted PE | Fixture unchanged | Name / description reads (each) | Nonempty names / descriptions |
|---|---|---|---|---|
| Default X11-only fallback | true | true | 5,208 | 3,579 / 260 |
| Explicit X11 | true | true | 5,146 | 3,524 / 260 |
| Strict Wayland unavailable | false, expected negative | true | Not applicable | Not applicable |

The negative case is an exercised backend-selection rejection, not a skipped required positive. Final tracer additionally asserts exact C09/C12, Attempt 1/start/duration, session-only notice, no false Previous result label, and Appearance presence. It preserves original button/list activation, accepted PE, frozen elapsed, refresh/read-boundary and privacy assertions. It does **not** establish Appearance interaction or host keyboard/Orca usability.

Retained logs: `target/01-05-task1-validation.log`, `target/01-05-task1-x11.log` (initial failure), `target/01-05-task1-x11-fixed.log`, `target/01-05-task1-x11-final.log`, and authoritative final `target/01-05-task1-x11-final-after-edge.log`.

## Deviations from Plan

1. **[Rule 2 — Critical wiring/documentation] Supporting paths and basic Appearance.** Shared projection/progress APIs and exports in `src/workspace/mod.rs`, native regression assertions in `scripts/check_desktop.py`, and contributor-required `docs/decisions.md` are necessary beyond the narrow Task 1 file list. The prior controller had no Appearance control despite Task 1's busy-navigation requirement; add the minimal approved app-only popover, leaving full 01-07 acceptance unclaimed. Contracts/build/lint and native presence pass. WINDOWS 24 fixed; commit `9720ae6`.
2. **[Rule 1 — Bug] Introduced native startup panic.** Initial isolated X11 run had 3 exercised / 2 failed / 0 unavailable (43.053s); both positives failed before the Library row. A bounded owned-X11 GDB replay localized `DesktopController::new`'s content-Box `expect`: ScrolledWindow inserted a Viewport. Retain the explicit LibraryView content reference and prepend through its narrow method instead of assuming the scroller's direct child type. No production panic-hook change or test flag. Final X11 3/3 passes. WINDOWS 25 fixed; files `src/desktop/{mod,library_view}.rs`, commit `9720ae6`.
3. **[Rule 1 — Bug] Interrupted-only unavailable navigation.** Review found the new finalized-only map hid a vanished installation's safely retained interrupted payload from Library. A dedicated public regression actually failed (`[]` vs original key); retaining latest payload identity when no finalized slot exists fixes it. Final 19 contracts, lint and rebuilt X11 pass. WINDOWS 26 fixed; file `src/workspace/session.rs`, commit `9720ae6`.

Two task-local bug fixes were needed; no unrelated existing warning/error was repaired. Existing dependency duplication/unused fuzz-exception warnings are unchanged. No authentication gate occurred.

## Remaining Gate and Lifecycle Evidence

**Blocking-human checkpoint, Task 01-05-01:** coordinate a fresh batch through the orchestrator, then run:

`nice -n 10 env CARGO_BUILD_JOBS=2 python3 -B scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host`

- Exactly **2 scenarios / 2 brief synthetic application windows**: default Wayland and strict Wayland. Each does Library → explicit Assess → accepted PE/Partial + independent monitoring semantics → retained result after refresh. No automatic retry, clipboard I/O or external link activation.
- Uses the existing private D-Bus/AT-SPI and synthetic HOME/XDG/PID-only observer; no desktop activation request or compositor/settings change. Normal mapping may nevertheless cause compositor focus, hence fresh scheduling/authorization is required.
- Require both actual `GdkWaylandDisplay`-derived diagnostics, positive accepted PE, immutable fixtures, all native assertions and zero failed/unavailable cases. Authorization alone is not a pass. Do not start Task 2 until the actual command passes.

Task 2 lifecycle/guard counts are **not measured**: 0 scenarios attempted, not a zero-case pass. No newly implemented active-worker-close, confirmed quit, failure-race or no-later-open evidence exists. Its four backend/suite commands and added worker contracts remain future blocked work. The structured **UI-quit-confirmation-error backstop remains human_needed**. Ordinary existing worker tests or happy tracer cleanup cannot discharge it. Never claim Rust Drop/reaping occurs inside `process::exit`.

WINDOWS **22 and 23 remain open** for the required native gate and blocked Task 2 work; 24–26 are verified fixed. No goal-blocking Task 1 placeholder or skipped test was found. Empty widget strings are intentional hidden states wired by the reducer, not fake data. Task 2 is unfinished work, not an implemented cancellation stub.

## Safety and Next-Step Boundary

No new dependency, serialized field, collection read path, guard exception, worker budget/environment change, network endpoint or auth surface was introduced. Protected collector/guard/inspection/CLI/schema/golden/manifests are unchanged against the ledger base; prior observer and incomplete-snapshot fixes remain intact. All native runs used isolated Xvfb-X11, owned private buses, launched-process observation and synthetic stores. Debugger replay was owned-X11-only and established no acceptance verdict. No host window, host clipboard, host accessibility tree, external link, compositor setting, package install or privileged action was used.

Continue **Task 1 verification**, not Task 2 implementation or 01-06. Preserve RED/WIP commits, this halted summary and explicit 4/10 completed-plan count. Native-human/adaptive/appearance/installed/Orca and whole-phase requirements remain pending with their owners.

## Self-Check: PASSED

- All nine created/modified key paths exist; RED `9b00eaa` and WIP `9720ae6` are ancestors of HEAD.
- Parsed YAML confirms `status: halted`, zero completed tasks/requirements, Task 2 not started, and string-valued verification references (including quoted `::` references where used).
- Persisted ledger and fixed snapshot reproduce 2 commits, 96,376 diff characters and 24,094 tokens. RED record retains its real nonzero report and semantic assessment.
- WINDOWS has 2 open / 24 fixed / 0 waived entries. Protected-surface diff and stub/skipped-test scans are clean; no unearned host-Wayland/lifecycle acceptance is recorded.
- This self-check validates checkpoint artifacts and accounting, **not plan completion**.
