---
phase: 01-desktop-assessment-workspace
plan: "05"
subsystem: desktop
tags: [rust, gtk4, continuity, outcomes, retry, tdd, checkpoint]
requires:
  - phase: 01-04
    provides: Full-key library reducer, private backend handles and serialized service
provides:
  - Task 1 verified after actual authorized host-Wayland default/strict tracer
  - Independent latest attempt, finalized result, viewed result and bounded reading anchors
  - Typed recovery, explicit retry, immutable ownership and interrupted recommendation withholding
affects: [01-05-continuation, 01-06, 01-07, desktop-verification]
actuals:
  tokens: 33417
  tasks: 1
  commits: 4
plan_head_before: 65a4185a75b321f7e67796f5566b0b1ee0f11ef4
plan_head_after: b034041c9671ac9e06fdb47a3b53d0ed14597e46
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
  - "Task 1 GREEN is established by the actual authorized Wayland gate, associated with unchanged implementation 9720ae6; no synthetic source commit or history rewrite."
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
    description: Native Task 1 wiring verified on actual host Wayland and separate isolated X11
    verification:
      - kind: automated_ui
        ref: "python3 scripts/check_desktop.py --suite tracer --backend x11"
        status: pass
      - kind: automated_ui
        ref: "python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host"
        status: pass
    human_judgment: false
  - id: lifecycle-task2
    description: Safe close and actual worker-failure lifecycle evidence remain unimplemented
    verification: []
    human_judgment: true
    rationale: "Task 2 not yet started at this reconciliation snapshot. Its host-Wayland batch needs separate authorization; quit-error backstop remains human_needed."
duration: "26m 57s to implementation checkpoint commit"
started_at: "2026-11-04T15:36:39Z"
paused_at: "2026-11-04T16:03:36Z"
completed: null
status: halted
task_progress:
  completed: 1
  total: 2
  task_1: verified_green
  task_2: not_started
---

# Phase 01 Plan 05: Truthful Outcomes and Session Continuity Summary

**Task 1 separates attempts from immutable finalized/retained results, verified by 19 contracts and actual Wayland/X11 tracers; Task 2 safe close remains unfinished.**

## Status and Accounting

- **1/2 tasks complete. Task 1 is verified/GREEN.** `9b00eaa` preserves validated RED; `9720ae6` remains the original checkpoint-WIP implementation commit. The actual authorized Wayland pass below validates that implementation; this evidence commit records the transition without inventing a source diff or rewriting history. Historical halted summary `577e76a` and tracking `b034041` correctly recorded 0/2 before the pass.
- **Phase remains 4/10 complete**, current plan 5. This halted summary must not be counted by filename alone. UI-01/UI-02/UI-03/CORE-01/SAFE-01/SAFE-02 all remain pending.
- At this reconciliation snapshot Task 2 has not started. Its existing close callback is not accepted as the planned safe process-exit boundary. Nonintrusive Task 2 development may follow this record; no new host-window authorization or 01-06 work is implied.
- Recorded duration is **26m 57s**, initialization timestamp through WIP commit; initial mandatory reading and metadata closeout excluded.
- Persisted original ledger `.git/gsd-plan-head-before-01-05` yields **4 commits** through the fixed `plan_head_after` above and **133,667 diff characters / 4, rounded up = 33,417 tokens**. This includes original code and intervening halted-summary/tracking commits, not four engineering tasks. Original implementation-only snapshot through `9720ae6` measured 2 commits, 9 product/test/documentation paths and 96,376 characters / 24,094 tokens. This reconciliation commit is outside the fixed snapshot.

## Verified Task 1 Work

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
| Task 1 implementation checkpoint | `9720ae6` | Committed as WIP; now validated GREEN by the actual host-Wayland pass below |
| Task 2 | None | Not started at reconciliation; mandatory gate now permits nonintrusive expansion |

RED evidence is preserved at `target/01-05-01-RED.json`. The existing standard-library unittest adapter invoked the actual Rust `continuity_` tests and preserved their complete output. `gsd_run check tdd-red-evidence ... --raw` returned **RED_EVIDENCE_OK** before implementation. Semantic inspection: both named Rust tests compiled and executed; 238/240 combinations wrongly replaced the prior Arc, and late CheckingGame after CollectingEvidence was accepted. These were planned assertions, not fixture/build/import/zero-test failures. No new reporter package was installed.

Global TDD/MVP modes were disabled as dispatched; task-level TDD was honored. A conventionally named `feat` GREEN commit is absent because implementation was already preserved as WIP before the native gate. The later actual pass, not its old commit label, establishes Task 1 GREEN; this documentary transition records the exception explicitly. No refactor or duplicate source commit was needed.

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
| Required host-Wayland Task 1 tracer | **PASS: 2 exercised / 0 failed / 0 unavailable**, 8.801s, exit 0; orchestrator's actual authorized run below |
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

## Actual Task 1 Host-Wayland Gate — 2026-11-04

After the user authorized this specific two-case batch with **Run it now**, the orchestrator actually ran:

`nice -n 10 env CARGO_BUILD_JOBS=2 python3 -B scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host`

| Case | Requested / actual | Scope | Accepted PE / unchanged fixture | Exercised / failed / unavailable | Name / description reads | Nonempty names / descriptions |
|---|---|---|---|---|---|---|
| test_default_wayland | wayland / wayland | host-wayland | true / true | 1 / 0 / 0 | 5142 / 5142 | 3502 / 255 |
| test_strict_wayland | wayland / wayland | host-wayland | true / true | 1 / 0 / 0 | 5189 / 5189 | 3518 / 260 |

Both tests **OK**, 2 tests in **8.801s**, overall **2 / 0 / 0**, **exit 0**, clean checkout afterward. Both binaries have SHA-256 `6f5ce3042fc8b3412deff4c98e10c560948b4bfbee4eaf11e533064057cfa28e`, matching the final isolated X11 binary. This is supplied actual orchestrator evidence, not a rerun by this continuation. The command exercises private synthetic Library → explicit Assess → accepted PE/Partial with independent monitoring → retained result after refresh. No keyboard/Orca/visual acceptance is inferred. **Authorization is consumed and does not authorize Task 2 host windows.**

## Remaining Task 2 Lifecycle Evidence

At reconciliation Task 2 lifecycle/guard counts are **not measured**: 0 scenarios attempted, not a zero-case pass. Its four backend/suite commands and new worker contracts remain unfinished. The structured **UI-quit-confirmation-error backstop remains human_needed**. Ordinary existing worker tests or happy tracer cleanup cannot discharge it. Never claim Rust Drop/reaping occurs inside `process::exit`.

WINDOWS **22 is fixed** from the actual Wayland pass; **23 remains open** for unfinished Task 2; 24–26 remain verified fixed. No goal-blocking Task 1 placeholder or skipped test was found. Empty widget strings are intentional hidden states wired by the reducer, not fake data.

## Safety and Next-Step Boundary

No new dependency, serialized field, collection read path, guard exception, worker budget/environment change, network endpoint or auth surface was introduced. Protected collector/guard/inspection/CLI/schema/golden/manifests remain unchanged against the ledger base. Original implementation runs used isolated X11; the separately authorized orchestrator batch now adds actual host-Wayland evidence. Every run used owned private buses, launched-PID observation and synthetic stores. No host clipboard, unrelated accessibility tree, external link, compositor setting, package install or privileged action was used.

Continue **Task 2 only**, using non-GUI checks and explicit isolated X11. Stop for separate coordinated host-Wayland lifecycle/guard authorization. Preserve history, the original ledger and **4/10 completed-plan count**. No 01-06. Native-human/adaptive/appearance/installed/Orca and all six whole-phase requirements remain pending.

## Self-Check: PASSED

- All nine created/modified key paths exist; RED `9b00eaa` and WIP `9720ae6` are ancestors of HEAD.
- Parsed YAML confirms `status: halted`, one completed task, no completed requirements, Task 2 not started, and string-valued verification references.
- Persisted original ledger and fixed snapshot reproduce 4 commits, 133,667 diff characters and 33,417 tokens. Original RED record and history remain intact.
- WINDOWS has 1 open / 25 fixed / 0 waived entries. Task 1 Wayland evidence is actual; Task 2 acceptance is unclaimed. Reconciliation changes planning metadata only.
- This self-check validates checkpoint artifacts and accounting, **not plan completion**.
