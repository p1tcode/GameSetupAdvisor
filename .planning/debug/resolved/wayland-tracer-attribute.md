---
status: resolved
trigger: "Final 01-04 host-Wayland tracer fails default and strict cases with GSA_TEST_FAILURE=AttributeError."
created: "2026-11-04T12:57:22.153Z"
updated: "2026-11-04T15:17:36Z"
resolved: "2026-11-04"
---

## Current Focus

hypothesis: Non-atomic AT-SPI tree traversal enqueues a vanished child (None), then calls clear_cache on it; class-only diagnostics erase the failing call chain.
test: Scoped repair and internal guardrails passed; the orchestrator's authorized final default/strict host-Wayland batch also passed on 2026-11-04 (2 exercised, 0 failed, 0 unavailable).
expecting: Archive on actual final Wayland evidence, not X11 substitution or an inferred human visual review. Historical inner Wayland traceback remains unavailable.
next_action: Close plan 01-04 metadata and archive this investigation. Do not rerun passing checks, open more host windows or start 01-05 in this closeout.
bug_class: concurrency (order violation across separate remote count/child calls; deterministic replay possible with synthetic object schedule).
reasoning_checkpoint:
  hypothesis: snapshot assumes every child returned after get_child_count is present; asynchronous native tree replacement returns None and causes the observed clear_cache AttributeError.
  confirming_evidence:
    - Unmodified driver plus scratch diagnostics reproduced explicit-X11 failure at observe:480 -> wait:359 -> snapshot:339; attribute=clear_cache and null_receiver=True.
    - Deterministic missing-child fixture reproduces the same snapshot:339 AttributeError; complete fixture returns rows.
    - Official libatspi allows NULL child results; installed methods exist. Failure occurs on Library return after report, where the native tree changes.
  falsification_test: If the receiver is non-None, or a complete tree still triggers AttributeError after absence handling, this diagnosis does not account for that failure; do not swallow it.
  fix_rationale: Reject an incomplete traversal wholesale and sample again only within the caller's existing deadline. Do not skip nodes into a successful partial snapshot, restart scenarios, catch API errors or renew bounds. Emit only fixed exception kinds and numeric driver-source locations to retain causality without payloads.
  blind_spots: Historical Wayland traceback was lost; isolated X11 reproduced the null-child defect in a real native transition and the repaired final host-Wayland batch now passes. That pass does not reconstruct the old traceback or prove the exact historical trigger. Cross-distro compatibility and later human acceptance are not established.
  candidate_causes:
    - code: unconditional None.clear_cache; confirmed with actual X11 and deterministic replay.
    - environment/data: asynchronous AT-SPI child disappearance between calls; confirmed null receiver during native navigation, not evidence of a Wayland-specific defect.
    - environment: missing GI method; contradicted by introspection and null receiver.
    - config: private bus/backend startup failure; contradicted for the reproduced case by reaching post-assessment Library return.
  and_gate: Yes — a nullable child result during changing native state AND unconditional dereference are required. Both confirmed. Missing location is a separate diagnostic defect, not the cause of the null result.

## Symptoms

expected: The final default and strict native-Wayland tracer completes discovery, explicit Assess, accepted guarded PE evidence, navigation/refresh and unchanged synthetic-input checks.
actual: Both cases failed in the user-authorized batch on 2026-11-03: 2 exercised, 2 failed, 0 unavailable, 12.689 seconds.
errors: Historical parent reported GSA_TEST_FAILURE=AttributeError; main.run_case called launch_case, whose line 262 invoked require at line 39. The historical inner attribute/location was not retained; the later isolated-X11 reproduction identified None.clear_cache without recovering that old trace.
timeline: Task-1 Wayland passed before final 01-04 service/refresh changes; final isolated X11 passed. The pending final Wayland replay failed after the independent observer-entry shared-test fix.
reproduction: nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host. This is historical evidence, NOT permission to rerun visible tests now.

## Historical Investigation Constraints

These applied during diagnosis; the later user-authorized final batch and closeout are recorded below.

- User resumed development on 2026-11-04, preserving minimally intrusive testing requirements. No host-native windows, focus/activation requests, real accessibility-tree inspection, host clipboard/link operations or desktop-setting changes during diagnosis.
- Use owned synthetic data, private D-Bus/AT-SPI and bounded launched-PID-only observation. Xvfb is only separately labeled X11 validation, not Wayland acceptance.
- Preserve all committed 01-04 implementations and the verified observer-entry fix 3be21fd. No new package installation, guard bypass, fake activation, weakened assertion or retry-until-green.
- Plan remains halted at 3/10 complete until a separately coordinated actual host-Wayland replay passes. Do not start 01-05 or mark phase requirements complete.
- Root /home/pit/Projects/GameSetupAdvisor; branch gsd/phase-01-desktop-assessment-workspace. Nested debugger managers cannot spawn on this runtime; dispatch the debugger directly.

## Evidence

- The consumed `.planning/phases/01-desktop-assessment-workspace/.continue-here.md` recorded the failed final replay and independent shared-test repair; its tracked history is preserved, including `bfac87e`. The failed result is retained in Symptoms above and the plan summary after closeout removes the handoff.
- timestamp: 2026-11-04T13:03:31Z
  checked: Resume preflight and repository identity.
  found: Correct root and gsd/phase-01-desktop-assessment-workspace branch; clean checkout. Serena instructions loaded. Existing debug state has one evidence item and no eliminated hypotheses.
  implication: Investigation can proceed in place; host-Wayland remains prohibited and the independent observer repair is not being reopened.
- timestamp: 2026-11-04T13:04:51Z
  checked: Project instructions, configured skills, prior-resolution lookup, 01-04 summary/handoff, CONTEXT D-17/preferences and backend research/UI/validation contracts.
  found: No project skills or configured debugger skills; MemPalace MCP/CLI and local knowledge-base absent. No prior pattern available. Native assertions must remain strict and actual Wayland acceptance stays separate from X11.
  implication: Proceed from current evidence; do not rerun the already-passing shared Rust gate or alter phase bookkeeping.
- timestamp: 2026-11-04T13:04:51Z
  checked: Complete scripts/check_desktop.py, Python test conventions, and 63d6922..5966e1b driver diff.
  found: New final scenarios add Library return/refresh traversal; snapshot dereferences all desktop/root/child values unconditionally. main reduces every non-AssertionError to only its class. No driver unit tests exist. validate.py does not yet run the native driver or Python unit discovery.
  implication: Null access is a specific candidate; class-only diagnostics independently hide the discriminating location. SBFL skipped (no failing/pass per-test coverage spectrum). No live git bisect: host-window restriction; source-history comparison used instead.
- timestamp: 2026-11-04T13:04:51Z
  checked: Distro GI 3.58.1 type introspection only (no get_desktop call, bus or display access), Context7 library resolution and official AT-SPI documentation.
  found: Accessible.clear_cache/get_process_id/get_action_iface and Action.get_n_actions/get_action_name/do_action exist. Context7 indexed Rust AT-SPI clients, not libatspi GI; official get_child_at_index docs explicitly allow NULL on exception. get_desktop docs allow NULL for unsupported index. https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/method.Accessible.get_child_at_index.html and /func.get_desktop.html read.
  implication: Missing installed methods is less likely; nullable object handling and exact native error location still need proof. No Wayland platform fault established.
- timestamp: 2026-11-04T13:06:00Z
  checked: Deterministic stdlib Mock snapshot experiments without GI initialization, official libatspi get_child_at_index implementation, and local pkg-config versions.
  found: Missing desktop raises AttributeError at snapshot:322; missing root at snapshot:329; missing child at snapshot:339; complete singleton tree returns one row. AT-SPI 2.62.1/GTK 4.24.1 installed. Upstream child getter can return NULL for disposed/no returned child without creating a GError itself; absence and raised API errors must not be conflated.
  implication: Null dereference is reproducible, but its link to the historical host failure remains unproven. Count then child retrieval is non-atomic; no deadlock or concurrent writes in Python itself. Manual minimal repro used instead of a new property-testing dependency.
- timestamp: 2026-11-04T13:09:50Z
  checked: One isolated Xvfb/X11 baseline batch with fresh synthetic HOME/XDG and private D-Bus/AT-SPI, through scratch diagnostic wrapper; no source behavior changes.
  found: 3 exercised / 1 failed / 0 unavailable, 17.434 seconds. Explicit X11 failed at observe:480 -> wait:359 -> snapshot:339, attribute clear_cache, null_receiver=True. Default X11 accepted real PE and unchanged fixtures (5470 name/description reads); strict-Wayland-unavailable negative passed. Binary SHA-256 5c6ffcc898de26e69787d36f1c44f21aa14c7970ae1cc5d82dc546a9c6d122e8.
  implication: Real native traversal reproduces the nullable-child defect without host windows. No Wayland-only platform claim is warranted. Bounded launcher cleanup completed with process exit; the batch is failure evidence, not retried until green.
- timestamp: 2026-11-04T13:12:15Z
  checked: RED run of agent-authored tests/test_desktop_driver.py, using synthetic accessibles and fake clock only.
  found: 19 tests executed; 12 failures/10 subtest errors. Missing child reproduces None.clear_cache; missing root/desktop also reproduce unsafe dereference. Main diagnostics lose numeric location and can echo AssertionError payloads; parser accepts arbitrary prefixed payloads. Existing ownership/privacy/complete-tree/cycle/API-error contracts pass. One total-node fixture hit the earlier child-count guard, so adjust fixture ordering without changing that guard.
  implication: Tests distinguish complete sampling from partial-success/null-skipping, require bounded persistent-absence failure, and protect against exception swallowing. Added deadline and negative-root-count assertions fail closed at adjacent boundaries; none removes native acceptance checks.
- timestamp: 2026-11-04T13:13:00Z
  checked: Focused GREEN run after driver patch and correction of synthetic total-node fixture.
  found: All 19 tests pass in 0.004 seconds. snapshot resamples only a None-marked incomplete traversal under its original deadline; missing desktop, negative root count, real API errors, foreign PIDs, private sentinels and exhaustion fail. Diagnostics contain fixed error kinds and at most six numeric driver lines; the parent accepts at most four strictly shaped records.
  implication: Local deterministic repair established; native compatibility, causal reversion and mutation guardrails still pending. No Rust/product behavior or native scenario assertions changed.
- timestamp: 2026-11-04T13:16:00Z
  checked: One post-fix `nice -n 10 env CARGO_BUILD_JOBS=2 PYTHONDONTWRITEBYTECODE=1 python3 -B scripts/check_desktop.py --suite tracer --backend x11` batch.
  found: PASS, 3 exercised / 0 failed / 0 unavailable in 18.679 seconds. Both positives accepted PE and unchanged fixtures, with actual GDK X11 proof; default fallback read 5450 names/descriptions, explicit X11 read 5401, both had 275 nonempty descriptions. Strict-Wayland-unavailable rejection passed. Binary SHA-256 unchanged from failing baseline (5c6ffcc898de26e69787d36f1c44f21aa14c7970ae1cc5d82dc546a9c6d122e8).
  implication: Scoped native compatibility passes on the same product executable; no scenario retry, guard bypass, activation substitution or native assertion deletion. Existing launcher finally blocks cleaned owned helpers. This is not Wayland acceptance.
- timestamp: 2026-11-04T13:16:00Z
  checked: `/tmp/opencode/gsa-driver-guardrails.py` in-memory source replay and mutation checks, bounded to 60 seconds.
  found: Pre-fix HEAD source reran the targeted regression and reproduced None.clear_cache; current source passed. Eight mutants killed: skip missing child, skip missing root, treat empty as incomplete, extend deadline, accept negative root count, leak exception class name, unbounded trace, and accept arbitrary prefixed payload. All 100 fixed-source repetitions passed (1900 test executions).
  implication: Causal reconfirmation and mutation guardrails pass for the reproduced driver defect, including partial-success and privacy anti-overfitting. Hand-seeded Python mutations used instead of unavailable Stryker; no installation. In-memory exact-source replay replaces forbidden stash/reset/worktree reversion.
- timestamp: 2026-11-04T13:16:00Z
  checked: Distro-interpreter isolated `-I -B` unittest run, scoped diff, native Library return/render source, and repository hook configuration.
  found: All 19 contracts pass under `/usr/bin/python3 -I -B -m unittest discover -s tests -p test_desktop_driver.py -v`. Native Library return switches GtkStack page; library rendering replaces coverage children, supporting the changing-tree schedule without requiring product changes. Diff check clean; driver changes are 41 added/6 removed lines. Only driver, new tests and this debug record differ. No configured custom hooks or active standard hooks; normal commit execution will still be used.
  implication: Adjacent ownership/privacy/count/deadline/API-error checks and X11 native integration pass. Previously passing broad Rust/shared gate deliberately not repeated for Python-only edits. Wayland, cross-distro and final human/native acceptance remain unverified.
- timestamp: 2026-11-04T13:17:21Z
  checked: Scoped source commit with repository/branch assertions and explicit two-path staging.
  found: Commit d2a7b4d994d4967fcfb8c48a514e268a0aeeb831 (`fix(01-04): handle disappearing AT-SPI children in native tracer`) contains only scripts/check_desktop.py and tests/test_desktop_driver.py. Normal commit path used; no hook bypass. Prior observer fix and implementation commits preserved.
  implication: Hand off only the coordinated native replay. Keep this session unarchived and 01-04 halted; STATE/ROADMAP/REQUIREMENTS/WINDOWS/SUMMARY and approved contracts were not changed.

## Eliminated

- hypothesis: Installed Atspi.Accessible lacks clear_cache (API version mismatch).
  evidence: Type introspection confirms method exists; actual native AttributeError receiver was None, not an Accessible.
  timestamp: 2026-11-04T13:09:50Z
- hypothesis: Only host Wayland or its startup configuration can cause the driver AttributeError.
  evidence: Fresh isolated Xvfb explicit-X11 case failed at post-report Library return with None.clear_cache.
  timestamp: 2026-11-04T13:09:50Z

## Resolution

root_cause: Confirmed native-driver defect — non-atomic AT-SPI child enumeration can return None during tree replacement; snapshot enqueues and dereferences that absent child at clear_cache. The old inner exception handler reported only the class, hiding the location. The final repaired Wayland batch passes, but exact attribution of the old Wayland batch remains unavailable because its inner traceback was not retained.
fix: Invalidate an entire traversal when a root/descendant is absent and resample within the existing deadline, retaining all ownership/privacy/size/positive-state checks and propagating real API errors. Fail closed for missing desktop/negative root count/expired deadline. Replace payload/class-only diagnostics with bounded fixed-vocabulary kind and numeric driver lines, and validate that shape in the parent.
verification:
  target_test: {result: pass, command: 'python3 -B -m unittest discover -s tests -p test_desktop_driver.py -v', tests: 19}
  mutation_check: {result: pass, method: hand-seeded in-memory Python source mutations, mutant_killed: 8, total_valid: 8}
  no_op_deletion: {result: pass, deletion_justified_by_rca: true, notes: 'No native assertion or positive case removed. Only incomplete samples are discarded; raw diagnostic payloads removed for privacy.'}
  adjacent_tests: {result: pass, suites_run: ['19 distro-Python isolated contracts', 'one Xvfb/private-D-Bus tracer batch: 3/3 cases, actual X11, both accepted PE, unchanged fixtures']}
  revert_and_reconfirm: {result: pass, bug_returned_on_revert: true, fixed_on_reapply: true, method: 'Exact pre-fix HEAD and fixed source replayed in memory with identical regression; no stash/reset/worktree mutation'}
  stability: {result: pass, scope: deterministic non-GUI contracts only, runs: 100, test_executions: 1900, failures: 0}
  guardrail_verdict: accepted
  native_wayland: "PASS — orchestrator's user-authorized 2026-11-04 host-Wayland batch: default and strict both OK; 2 exercised/0 failed/0 unavailable, 9.316 seconds, exit 0. No host display was opened by the debugger or closeout agent."
  broad_shared_gate: not rerun; existing verified observer repair and prior full shared-gate pass preserved
files_changed: [scripts/check_desktop.py, tests/test_desktop_driver.py]
commit: d2a7b4d994d4967fcfb8c48a514e268a0aeeb831
oracle_type: derived from complete-snapshot/finite-deadline contract and specified ownership/privacy/backend/positive-evidence invariants, not merely absence of a crash.

## Final Native Evidence and Closeout Acceptance — 2026-11-04

The user selected **Run it now** after the orchestrator explained that two synthetic windows would briefly open, might receive compositor focus and would close afterward. That authorization was used for one batch, not ongoing permission for further host launches:

`nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host`

The orchestrator supplied the actual tool result to this closeout:

| Case | Requested / actual | Scope | Accepted PE | Unchanged fixture | Exercised / failed / unavailable | Names / descriptions read | Nonempty names / descriptions |
|---|---|---|---|---|---|---|---|
| test_default_wayland | wayland / wayland | host-wayland | true | true | 1 / 0 / 0 | 5465 / 5465 | 3754 / 275 |
| test_strict_wayland | wayland / wayland | host-wayland | true | true | 1 / 0 / 0 | 5453 / 5453 | 3735 / 275 |

- Both cases: **OK**. Ran **2 tests in 9.316s**, summary **2 exercised / 0 failed / 0 unavailable**, **exit 0**; checkout clean afterward.
- Both actual binaries: SHA-256 `5c6ffcc898de26e69787d36f1c44f21aa14c7970ae1cc5d82dc546a9c6d122e8`. This matches the repaired driver's isolated X11 evidence and is not the earlier task-1 executable.
- The orchestrator accepted the scoped repair and actual final native result for plan closeout. Commit `d2a7b4d` contains only the driver/test changes; `4a25fb5` preserves the pending checkpoint. No Rust changes occurred in this repair. WINDOWS 20 can now be fixed because actual final Wayland passed.
- No new check was run by closeout. User authorization to launch is not a human appearance, keyboard/focus, Orca, menu or whole-phase acceptance result. Those remain with later plans; original historical traceback caveats remain intact.
