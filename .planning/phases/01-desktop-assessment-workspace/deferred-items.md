## Resolved Verification Items — 01-04 closeout, 2026-11-04

- Default shared validation failed in the pre-existing `collection::tests::public_observer_entry_boundaries_use_only_isolated_fixture_environment` test (01-04 execution, 2026-11-03).
  status: resolved
  **Historical evidence:** `target/01-04-validation.log`: `cargo test-all` ran 136 library tests, 135 passed and this isolated-child test failed at `src/collection/tests.rs:1883`. Its parent printed only child stdout, so the failing child's precise assertion/trigger is unavailable. The exact focused all-features test subsequently passed (1/1); this alone was not a passing shared gate. The original task commits did not change collector/guard/worker source.
  **Resolution:** Owner-scoped commit `3be21fd` isolates the unit oracle from live procfs through a private guard factory while public entry still uses `Guard::start`. Controlled over-limit-argv failure, reversion/reconfirmation, boundary/order mutation and feature/stability checks passed; the historical trigger is not proven to be identical and no race is claimed. One justified `nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/validate.py` passed all checks (136 library, 37 integration tests). Orchestrator reviewed and accepted the repair; WINDOWS 21 remains fixed. See `.planning/debug/resolved/observer-entry-shared-test.md`. No rerun needed for metadata closeout.

- Final 01-04 host-Wayland replay, previously deferred and then failed with sanitized AttributeError.
  status: resolved
  **Actual final command:** `nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host`.
  **Resolution:** After driver-only repair `d2a7b4d`, 19 display-free contracts, eight mutants, 100 repetitions and isolated X11 3/3 passed. The user then selected Run it now for the explained two-window batch. The orchestrator's actual 2026-11-04 final default/strict Wayland result passed: 2 exercised / 0 failed / 0 unavailable, 9.316s, exit 0; both actual Wayland, accepted PE and unchanged fixtures. Binary SHA-256 `5c6ffcc898de26e69787d36f1c44f21aa14c7970ae1cc5d82dc546a9c6d122e8`. See `.planning/debug/resolved/wayland-tracer-attribute.md` and `01-04-SUMMARY.md` for counts and historical-attribution limits. WINDOWS 20 is resolved by this new native evidence, not by task-1 Wayland or X11.
  **Continuing user constraint:** Background/nonintrusive work remains required. This consumed authorization does not permit more host windows, focus requests, compositor changes or real-data inspection. Later appearance/keyboard/focus/Orca/menu acceptance stays pending with its owning plans. Preferences remain in CONTEXT and DISCUSSION-LOG after the consumed handoff is removed.

## Deferred Issues — 01-05 Task 2 checkpoint, 2026-11-04

- Discovery lifecycle observation is not stable; do not run the host batch yet.
  status: open
  **Evidence:** Latest `target/01-05-task2-lifecycle-x11-final.log`: 6 exercised / 1 failed / 0 unavailable, 28.241s. `discovery-keep-quit` failed with payload-free `Exception;driver_lines=955,810,664,422,371,413`; line 413 is native `get_child_count`, while waiting for dismissal. The preceding full run passed this discovery case. Cause is not established: do not call this an incomplete-null snapshot or swallow a genuine API error. Synthetic 4096-registration parsing bounds disk use to 64 KiB via hardlinks but can finish/render a large gap tree during observation. Initial RED setup hit the node bound; that run is not RED. Validated RED later failed the actual C31 heading assertion.
  **Next:** Owner-scoped nonintrusive repair with deterministic discovery coordination, preserving original traversal/privacy/deadline assertions and production behavior. Recheck all 6 lifecycle scenarios on isolated X11 before requesting host authorization. Three repair attempts (fixture setup, introduced strict lint, asynchronous sensitive-state driving) were used; no more retries performed.

- Task 2 native keyboard/default/Escape/focus/overflow acceptance remains untested.
  status: open
  **Scope:** Actual keep-button actions passed, and code configures Adw default/close response and Ctrl+Q. That does not establish real key delivery, safe initial focus, focus restoration or minimum-size/200% usability. Retain manual/native acceptance; do not claim these from source properties or host launch authorization. Quit-error backstop remains human_needed despite the narrower X11 worker-failure-with-dialog-open case.

- Audit unavailable-case accounting and failure-path cleanup before native acceptance.
  status: open
  **Scope:** New profiles fail nonzero on missing positives; successful runs report zero unavailable and do not skip. Missing worker/prerequisite assertions currently count as failures rather than a distinct unavailable class (preflight exceptions precede the suite summary). Extend precise accounting without turning required unavailable scenarios into passing skips. The new standalone Rust parent-death regression's failure path also needs an owned surviving-worker cleanup guard; its actual passing run proved death, not cleanup under a deliberately broken PDEATH boundary. No production worker bypass is permitted.
