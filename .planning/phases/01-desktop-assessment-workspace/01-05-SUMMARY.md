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
  - Safe-close implementation WIP and actual isolated X11 guard/lifecycle evidence with remaining defects explicit
affects: [01-05-continuation, 01-06, 01-07, desktop-verification]
actuals:
  tokens: 45297
  tasks: 1
  commits: 7
plan_head_before: 65a4185a75b321f7e67796f5566b0b1ee0f11ef4
plan_head_after: fd2b648fab70d58c9b588f5a743a0422c9891ee1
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
    - tests/desktop_worker_contract.rs
    - tests/test_desktop_driver.py
    - scripts/check_desktop.py
    - docs/decisions.md
key-decisions:
  - "A usable envelope is successfully projected by full identity, not inferred from finding/gap counts; only Partial/Completed plus Completed monitoring with no contradictory reason can finalize."
  - "Keep one pinned reading reference and bounded per-result anchors alongside latest/finalized slots, without persistence or an attempt archive."
  - "Task 1 GREEN is established by the actual authorized Wayland gate, associated with unchanged implementation 9720ae6; no synthetic source commit or history rewrite."
  - "Confirmed active quit exits the process after source removal; idle service joining happens only after the native main loop. No Drop/reaping claim for process::exit."
  - "Task 2 remains WIP: stop at the repair-attempt limit with unstable discovery observation; do not open host windows or equate narrower X11 evidence with full acceptance."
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
    description: Safe-close WIP with real worker boundaries; latest X11 lifecycle is not a full pass
    verification:
      - kind: automated_ui
        ref: "python3 -B scripts/check_desktop.py --suite lifecycle --backend x11"
        status: fail
      - kind: automated_ui
        ref: "python3 -B scripts/check_desktop.py --suite guard --backend x11 --binary target/debug/gsadvisor-desktop"
        status: pass
      - kind: integration
        ref: "cargo test --locked --features desktop --test desktop_worker_contract"
        status: pass
      - kind: automated_ui
        ref: "python3 -B scripts/check_desktop.py --suite lifecycle --backend wayland --wayland-display host"
        status: unknown
      - kind: automated_ui
        ref: "python3 -B scripts/check_desktop.py --suite guard --backend wayland --wayland-display host"
        status: unknown
    human_judgment: true
    rationale: "Discovery dismissal failed in the latest isolated X11 run. Repair locally before separate host authorization. Keyboard/default/Escape/focus/overflow and quit-error backstop remain human_needed."
duration: "46m 01s recorded implementation across two episodes; waits/reading/metadata excluded"
started_at: "2026-11-04T15:36:39Z"
paused_at: "2026-11-04T18:03:40Z"
completed: null
status: halted
task_progress:
  completed: 1
  total: 2
  task_1: verified_green
  task_2: wip_blocked_local_lifecycle_and_host_wayland
---

# Phase 01 Plan 05: Truthful Outcomes and Session Continuity Summary

**Verified installation-keyed continuity plus safe-close WIP: real X11 guard 7/7 passes, but lifecycle 5/6 and unrun host Wayland leave Task 2 incomplete.**

## Status and Accounting

- **1/2 tasks complete. Task 1 is verified/GREEN.** `9b00eaa` preserves validated RED; `9720ae6` remains the original checkpoint-WIP implementation commit. The actual authorized Wayland pass below validates that implementation; this evidence commit records the transition without inventing a source diff or rewriting history. Historical halted summary `577e76a` and tracking `b034041` correctly recorded 0/2 before the pass.
- **Phase remains 4/10 complete**, current plan 5. This halted summary must not be counted by filename alone. UI-01/UI-02/UI-03/CORE-01/SAFE-01/SAFE-02 all remain pending.
- Task 1's documentary GREEN transition was committed as `27419ec` **before Task 2 began**. Task 2 implementation is preserved as WIP `fd2b648` after RED `a164bd1`. It is not GREEN: latest isolated X11 discovery lifecycle fails, local repair limit is reached, and mandatory host-Wayland commands are unrun. No 01-06 work.
- Recorded implementation episodes: prior **26m 57s**, plus continuation **19m 04s** (17:44:36Z–18:03:40Z), totaling **46m 01s**. Mandatory initial reading, waits and metadata closeout are excluded; no total wall-time claim.
- Original ledger `.git/gsd-plan-head-before-01-05` remains `65a4185a75b321f7e67796f5566b0b1ee0f11ef4`. Through fixed `plan_head_after` above: **7 measured commits**, **181,186 diff characters / 4, rounded up = 45,297 tokens**, **15 paths (11 product/test/documentation, 4 planning)**. This counts intervening tracking, not seven tasks. Initial implementation-only snapshot through `9720ae6` remains historical: 2 commits, 9 product/test/documentation paths, 96,376 characters / 24,094 tokens. This final checkpoint summary/tracking is outside the fixed snapshot.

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
| Task 1 verified transition | `27419ec` | Actual authorized Wayland evidence, unchanged implementation association; metadata only |
| Task 2 RED | `a164bd1` | Real X11 discovery close failed planned C31 heading assertion; RED_EVIDENCE_OK |
| Task 2 implementation checkpoint | `fd2b648` | WIP, **not GREEN**; local lifecycle defect and mandatory host evidence pending |

RED evidence is preserved at `target/01-05-01-RED.json`. The existing standard-library unittest adapter invoked the actual Rust `continuity_` tests and preserved their complete output. `gsd_run check tdd-red-evidence ... --raw` returned **RED_EVIDENCE_OK** before implementation. Semantic inspection: both named Rust tests compiled and executed; 238/240 combinations wrongly replaced the prior Arc, and late CheckingGame after CollectingEvidence was accepted. These were planned assertions, not fixture/build/import/zero-test failures. No new reporter package was installed.

Global TDD/MVP modes were disabled as dispatched; task-level TDD was honored. A conventionally named `feat` GREEN commit is absent because implementation was already preserved as WIP before the native gate. The later actual pass, not its old commit label, establishes Task 1 GREEN; this documentary transition records the exception explicitly. No refactor or duplicate source commit was needed.

Task 2 RED: `target/01-05-02-RED.json` preserves the unchanged real unittest report (1 test, exit 1) for `--suite lifecycle --backend x11 --case discovery-keep-quit`. The existing production code opened **Quit during assessment?** during actual discovery; `confirm:597` rejected that heading. Classifier returned **RED_EVIDENCE_OK** before production edits. The first fixture run instead exhausted the tree bound; it is separately preserved in `target/01-05-02-fixture-failure.json` and is **not RED**. Semantic inspection separates this setup fault from the later intended assertion. Subsequent first full run passed discovery but later full run failed traversal; neither a historical pass nor source configuration satisfies the final task gate. Task 2 has no GREEN/refactor commit.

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
| Task 2 local and host acceptance | See separate exact results below; incomplete, never inferred from Task 1 |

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

## Task 2 Implementation WIP and Actual Verification

- `quit_confirmation` uses approved AdwAlertDialog 1.5 with exact C30/C31 operation-specific heading/body/actions. Keep is default, close/Escape and initial logical focus; Quit application alone is destructive. No Cancel. One stored dialog prevents repeated close stacking; Ctrl+Q routes to the same window-close path. Dismissal preserves service/receiver/guard and restores an eligible initiating widget. **These API settings do not prove real keyboard/focus/overflow usability.**
- Explicit Quit removes the native polling source and invokes process exit even if a terminal arrives with the dialog open. Existing worker env_clear, limits, early dispatch and parent-death/identity protections remain unchanged. `process::exit` runs neither Rust Drop nor parent-side child reaping. Idle close retains controller ownership through main-loop return, then `finish_idle` closes channels and joins outside widget callbacks. Busy `finish_idle` returns the intact service instead of detaching it.
- New real-production `lifecycle` (6 cases) and `guard` (7 cases) suites inherit strict backend selection/private sessions. Worker observation reads only the launched app's task children, verifies PID/start, parent, process group, executable and NoNewPrivs, then uses pidfd signals. A test-only observer subreaper reaps an adopted dead worker; normal live parent cleanup remains independently observed. No worker executable override or product fault/delay flag.
- Synthetic fixtures include a bounded sparse 96 MiB PE, later selected DLL, inert owned sleep helpers, a single over-limit-argv helper for real MissingInsight, and a 4096-registration discovery workload sharing 64 KiB by hardlinks. Fingerprints cover protected bytes, mode, size, mtime, ctime and tree. Inotify watches measure the named synthetic selections; no claim of instantaneous cancellation of admitted kernel I/O, exhaustive host visibility or real launcher coverage.

| Check | Actual result |
|---|---|
| `cargo test --locked --features desktop --test desktop_worker_contract` | PASS **6 tests**: original descriptor/three-entry/argument/hostile-name contracts plus busy ownership/idle destruction and actual hardened suspended desktop-child parent death |
| `/usr/bin/python3 -I -B -m unittest discover -s tests -p test_desktop_driver.py -v` | PASS **23 tests**; all 19 previous incomplete-snapshot/privacy/deadline contracts retained, plus actual production target resolution, inotify overflow, PID reuse/signals and native sensitivity ordering |
| Latest isolated X11 lifecycle | **6 exercised / 1 failed / 0 unavailable**, **28.241s**; five passes below, discovery fails. Exit 1, not a passing suite |
| Isolated X11 guard with `--binary target/debug/gsadvisor-desktop` | **7 exercised / 0 failed / 0 unavailable**, **37.172s**, exit 0; no rebuild/substitution |
| `nice -n 10 env CARGO_BUILD_JOBS=2 python3 -B scripts/validate.py` | PASS **all**: 136 library + 48 integration tests (including 19 workspace/6 desktop-worker); strict fmt/check/lint/rustdoc/build, fixture/settings/unprivileged/real inspection/collection lifecycle, both dependency graphs |
| `cargo build --locked --no-default-features --bin gamesetupadvisor --bin gsadvisor` | PASS independently after the full gate |
| Task 2 host-Wayland lifecycle / guard | **UNRUN**; no additional host launch authorization used, no Wayland substitution |

The shared gate was reviewed before use: it currently invokes no native desktop windows. It was run once after the source changes; it does not call the new lifecycle/guard suites and cannot erase their failure. Existing dependency-duplication/unused fuzz-exception warnings remain unchanged. Task 2 native binary SHA-256 for all recorded X11 cases: `ebabec90bcf0311efc1b576fe7b16ca992ec755c9ea30ee16fb1578b929f4c96`.

### Latest X11 Lifecycle Matrix

| Case | Result | Evidence / limits |
|---|---|---|
| idle-close | PASS | Native Close exits 0, protected fixture unchanged |
| discovery-keep-quit | **FAIL latest** | Failed native child-count API during dismissal observation; earlier full run passed keep and quit. Cause unestablished |
| assessment-keep | PASS | Same stopped real worker stays live after Keep; resume reaches Partial terminal delivery, worker reaped; idle close exits 0 |
| assessment-quit | PASS | Real hardened worker stopped/owned at confirmation; explicit Quit exits 0, adopted child dead/reaped, later selected DLL never opens |
| assessment-terminate | PASS | SIGKILL actual app, worker parent-death observed, later selected DLL never opens |
| worker-failure-quit | PASS, narrower than backstop | SIGKILL real worker with confirmation open; live parent reaps, explicit Quit exits 0. Later reads before quit can legitimately occur after a per-file failure; watch is drained at termination, then no later observed opens |

Four active workers observed in the passing lifecycle cases; one actual worker failure with dialog open. This is not a happy-close-only inference. **UI-quit-confirmation-error remains human_needed**, because host-Wayland and broader failure-race/native acceptance remain unverified. Actual Return/Escape/Ctrl+Q key delivery, initial/global focus, focus restoration, 480px/200% reachability and screen-reader usability have not been established by these AT-SPI button actions.

### X11 Guard Matrix

All seven cases pass with actual X11 and unchanged fixtures: accepted-PE positive tracer; preflight **TargetRunning**; startup **Aborted/TargetRunning** with one actual stopped worker reaped, interruption withholding and no later selected-DLL open; native executable lookalikes `gsadvisor-desktop` and `gsadvisor-desktop-worker` both blocked; removed installation maps to **Installation unavailable** without content reads; owned over-limit argv causes **MissingInsight** fail-closed with truthful recovery. Exiting helpers does not automatically retry. The invalid-target scenario establishes unavailable-root handling, not a fabricated `GuardReason::InvalidTarget` envelope; the visibility scenario establishes MissingInsight, not container/HostVisibility acceptance. Pure typed-reason contracts remain separate.

### Deferred Issues and Repair Limit

1. **Local discovery lifecycle failure (WINDOWS 29).** Latest log: `GSA_TEST_FAILURE=Exception;driver_lines=955,810,664,422,371,413`; line 413 calls `get_child_count`, while waiting for dismissal. No exception payload is exposed, and no genuine API error is swallowed. The bounded discovery workload can complete into a large gap tree during observation; that is a hypothesis, not a proven cause. Do not rerun hoping to obtain a pass. A fresh owner-scoped nonintrusive repair must establish stable coordination.
2. **Keyboard/native acceptance (WINDOWS 30).** Default/Escape/focus/overflow remain pending, not satisfied by configured properties or launched-window permission.
3. **Unavailable accounting (WINDOWS 31).** Required missing positives fail, but their assertions count as failures; preflight exceptions precede suite summaries. Distinct unavailable classification still needs implementation, without converting required cases into passing skips.
4. **Standalone regression failure cleanup (WINDOWS 32).** Its actual run observed child death. A surviving-worker cleanup guard is still needed if a deliberately broken PDEATH boundary causes its final assertion to fail; do not mutation-run that boundary before adding owned cleanup.

Three task-local repair attempts were used: (a) initial discovery fixture/tree-bound setup corrected to observe active discovery before bulk terminal rendering; (b) strict Clippy loop correction; (c) asynchronous activation waits for native SENSITIVE state, covered by a new contract. After the last isolated lifecycle failure, no further source repair or lifecycle retry occurred. Guard's already-built distinct suite and the mandated non-GUI shared gate were measured, not rerun as a cure for this defect. See `deferred-items.md` for continuation details. Task 2 remains WIP.

Retained logs: `target/01-05-task2-lifecycle-x11.log` (historical **6 exercised / 4 failed / 0 unavailable**, 28.804s; discovery and idle passed, four premature insensitive actions failed), `target/01-05-task2-lifecycle-x11-final.log` (authoritative latest), `target/01-05-task2-guard-x11.log`, `target/01-05-task2-validation.log`, and both RED/setup records above.

### Pending Coordinated Host Batch — NOT Ready Yet

First repair local discovery observation, unavailable accounting and failure cleanup in a fresh nonintrusive continuation; re-establish a full X11 lifecycle pass. Then obtain **fresh explicit authorization** for one batch, executed by the orchestrator:

```sh
nice -n 10 env CARGO_BUILD_JOBS=2 python3 -B scripts/check_desktop.py --suite lifecycle --backend wayland --wayland-display host
nice -n 10 env CARGO_BUILD_JOBS=2 python3 -B scripts/check_desktop.py --suite guard --backend wayland --wayland-display host
```

- Lifecycle: **6 scenarios / 6 application windows**, including discovery and active-worker keep/quit/termination/failure. In-window confirmation surfaces are additional transient UI, not separate application launches.
- Guard: **7 scenarios / 7 application windows**, including one positive accepted-PE tracer and six negative/abort boundaries.
- Total: **13 scenarios / 13 application windows**, private buses/synthetic HOME/XDG/PID-only observation, no host input injection/activation request, clipboard or external links. Mapping can still disrupt compositor focus; batch duration is not guaranteed by the roughly 65s latest combined X11 measurement. Real keyboard/manual acceptance remains separately pending.
- Both require actual Wayland and no failed/unavailable mandatory cases. Do not run these commands now; prior Task 1 authorization is consumed. No 01-06.

WINDOWS **22 fixed**, original **23 still open** for unfinished Task 2, **27–32 open**, 24–26 remain fixed: **7 open / 25 fixed / 0 waived**. No goal-blocking Task 1 stub or skipped test; intentional empty hidden widgets remain data-wired. Task 2 defects/unrun acceptance are explicit, not placeholders silently marked complete.

## Safety and Next-Step Boundary

No new dependency, serialized field, collection read path, guard exception, worker budget/environment change, network endpoint or auth surface was introduced. Protected collector/guard/inspection/CLI/schema/golden/manifests remain unchanged against the ledger base. Original implementation runs used isolated X11; the separately authorized orchestrator batch now adds actual host-Wayland evidence. Every run used owned private buses, launched-PID observation and synthetic stores. No host clipboard, unrelated accessibility tree, external link, compositor setting, package install or privileged action was used.

Continue **Task 2 only**, starting with owner-scoped local repair under nonintrusion constraints. Do not request/run the host batch until the local failure is resolved. Preserve history, original ledger and **4/10 completed-plan count**. No 01-06. Native-human/adaptive/appearance/installed/Orca and all six whole-phase requirements remain pending.

## Self-Check: PASSED

- All 11 key paths exist; original RED/WIP, `27419ec`, Task 2 RED `a164bd1` and WIP `fd2b648` are ancestors of HEAD.
- Parsed YAML confirms `status: halted`, one completed task, no completed requirements, Task 2 WIP, and string-valued verification references.
- Original ledger and fixed snapshot reproduce 7 commits, 181,186 diff characters and 45,297 tokens; both actual RED records and historical failed runs remain intact.
- WINDOWS has 7 open / 25 fixed / 0 waived entries. No unearned Task 2 GREEN/Wayland/keyboard/backstop claim. Stub/skipped-test scan found no placeholder; actual remaining defects are recorded above.
- This self-check validates checkpoint artifacts and accounting, **not plan completion**.
