## Deferred Items

- Default shared validation failed in the pre-existing `collection::tests::public_observer_entry_boundaries_use_only_isolated_fixture_environment` test (01-04 execution, 2026-11-03).
  status: open
  **Evidence:** `target/01-04-validation.log`: `cargo test-all` ran 136 library tests, 135 passed and this isolated-child test failed at `src/collection/tests.rs:1883`. Its parent assertion prints only child stdout, so the failing child's actual assertion is not available in that report. The exact focused all-features test subsequently passed (1/1). The cause is not established; a concurrency/race explanation is only a hypothesis. No collection/guard/worker source changed in 01-04; do not treat the focused pass as a passing default shared gate.
  **Next:** Owner-scoped investigation with retained child stderr and controlled scheduling, then one justified `python3 scripts/validate.py` run. No unrelated repair or repeated broad retry was attempted. The remaining non-GUI gate components were separately exercised and passed.

- Final 01-04 host-Wayland replay requires a coordinated short testing window.
  status: open
  **Command:** `python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host`.
  **Evidence needed:** Default/strict actual GDK Wayland, native Library return/refresh and retained report, explicit Assess with accepted PE evidence, no selection/refresh content reads, unchanged fixtures. Task 1's earlier host-Wayland pass predates the final service/refresh changes. Final Xvfb-X11 passes are separate evidence, not a substitute.
  **User constraint:** Work was explicitly moved to the background because repeated native windows/focus changes disrupt other work and gaming. No further host windows after that steering. Do not request host activation, alter compositor/settings/focus policy, install a compositor, touch other apps or hide tests with a production bypass. Continue independent nonintrusive work; coordinate the remaining visible test through the orchestrator. AT-SPI global FOCUSED cannot establish logical row-focus restoration in an inactive toplevel; actual keyboard/focus/Orca acceptance remains with 01-07/01-10.
