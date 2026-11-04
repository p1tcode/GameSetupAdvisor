---
schema_version: 1
open_count: 7
waived_count: 0
fixed_count: 25
total_count: 32
last_updated: 2026-11-04T18:04:00.060Z
---

# Broken Windows Ledger

> Cross-phase defect register. With `workflow.windows_enforce` enabled, `/gsd-ship` blocks while `open_count > 0`.
> Waive with `gsd-tools windows waive <id> "<reason>"` (reason required).
> Mark fixed with `gsd-tools windows fixed <id>`.

| id | phase | kind | file | line | description | status | reason | recorded_at | resolved_at |
|----|-------|------|------|------|-------------|--------|--------|-------------|-------------|
| 1 | 01 | unrun-verify | scripts/check_desktop.py |  | 01-02 X11 tracer not run: mandatory first host-Wayland positive tracer is blocked at native row activation. | fixed |  | 2026-11-03T17:19:57.503Z | 2026-11-03T17:47:38.964Z |
| 2 | 01 | unrun-verify | src/workspace/mod.rs |  | 01-02 workspace tests not created or run: task 2 expansion prohibited until the production tracer passes. | fixed |  | 2026-11-03T17:19:57.549Z | 2026-11-03T17:47:39.012Z |
| 3 | 01 | unrun-verify | src/desktop/mod.rs |  | 01-02 post-extraction Wayland tracer not run: task 2 has not started. | fixed |  | 2026-11-03T17:19:57.598Z | 2026-11-03T17:47:39.061Z |
| 4 | 01 | unrun-verify | tests/cli_contract.rs |  | 01-02 task 2 CLI/collection/report/history contract command not run: task 2 has not started. | fixed |  | 2026-11-03T17:19:57.646Z | 2026-11-03T17:47:39.108Z |
| 5 | 01 | unmet-truth | scripts/check_desktop.py |  | 01-02 positive host-Wayland tracer fails: discovered native LIST_ITEM has no AT-SPI action interface; no assessment or accepted PE evidence proved. | fixed |  | 2026-11-03T17:19:57.696Z | 2026-11-03T17:47:39.156Z |
| 6 | 01 | deviation | scripts/check_desktop.py |  | Resolved prior RED preflight: use the actual accessibility-services registry directory. | fixed |  | 2026-11-03T17:47:39.205Z | 2026-11-03T17:48:25.833Z |
| 7 | 01 | deviation | scripts/check_desktop.py |  | Resolved prior build/private startup: supported CSS loader and absolute dbus-daemon with empty fixture PATH. | fixed |  | 2026-11-03T17:47:39.253Z | 2026-11-03T17:48:25.883Z |
| 8 | 01 | deviation | scripts/check_desktop.py |  | Resolved prior private AT-SPI setup: dbus-daemon implementation and service directory limited to org.a11y.Bus. | fixed |  | 2026-11-03T17:47:39.301Z | 2026-11-03T17:48:25.935Z |
| 9 | 01 | deviation | src/desktop/mod.rs |  | Resolved native activation: real ListView and visible button click instead of assuming LIST_ITEM has AT-SPI Action. | fixed |  | 2026-11-03T17:47:39.354Z | 2026-11-03T17:48:25.984Z |
| 10 | 01 | deviation | tests/test_workspace_projection.py |  | Added unittest reporter adapter for real Rust projection assertions because the RED classifier has no Rust-console adapter. | fixed |  | 2026-11-03T17:47:39.402Z | 2026-11-03T17:48:26.036Z |
| 11 | 01 | deviation | src/workspace/mod.rs |  | Resolved introduced strict large-enum lint by boxing the owned terminal report projection. | fixed |  | 2026-11-03T17:47:39.450Z | 2026-11-03T17:48:26.085Z |
| 12 | 01 | deviation | tests/test_collection_progress.py |  | 01-03 added unittest evidence adapters preserving real compiled Rust assertions because the RED classifier has no Rust-console adapter. | fixed |  | 2026-11-03T18:17:09.554Z | 2026-11-03T18:17:27.502Z |
| 13 | 01 | deviation | tests/desktop_worker_contract.rs |  | 01-03 serialized live procfs cases against short-lived test workers and kept process-global worker panic hooks out of the test runner. | fixed |  | 2026-11-03T18:17:09.604Z | 2026-11-03T18:17:27.553Z |
| 14 | 01 | deviation | scripts/check_desktop.py |  | 01-03 strengthened both native tracer lanes with frozen-terminal elapsed assertions and recorded contributor-required implementation decisions. | fixed |  | 2026-11-03T18:17:09.655Z | 2026-11-03T18:17:27.604Z |
| 15 | 01 | deviation | src/collection/tests.rs |  | 01-03 corrected the new denied-permit test closure with an explicit unit result type; strict lint and collection tests pass. | fixed |  | 2026-11-03T18:17:09.704Z | 2026-11-03T18:17:27.657Z |
| 16 | 01 | deviation | src/inspection/mod.rs |  | 01-03 escaped argv[0] as Rustdoc code after the strict documentation gate caught an unintended link; full validation passes. | fixed |  | 2026-11-03T18:17:09.751Z | 2026-11-03T18:17:27.708Z |
| 17 | 01 | deviation | tests/test_workspace_contract.py |  | 01-04 added a unittest reporter adapter preserving actual Rust assertions for the RED classifier; both classified RED records and final adapter runs pass. | fixed |  | 2026-11-03T18:50:06.403Z | 2026-11-03T18:50:59.626Z |
| 18 | 01 | deviation | scripts/check_desktop.py |  | 01-04 strengthened native tracer navigation/refresh/retained-evidence checks and recorded contributor-required decisions outside the narrow task file lists; final X11 passes, host replay tracked separately. | fixed |  | 2026-11-03T18:50:06.453Z | 2026-11-03T18:51:10.303Z |
| 19 | 01 | deviation | scripts/check_desktop.py |  | 01-04 removed a newly added invalid global-focus assertion after owned-process evidence showed an inactive host toplevel; original required tracer checks remain, no host activation or keyboard-focus pass claimed. | fixed |  | 2026-11-03T18:50:06.502Z | 2026-11-03T18:51:10.352Z |
| 20 | 01 | unrun-verify | scripts/check_desktop.py |  | Final 01-04 host-Wayland default/strict tracer after service/refresh changes is deferred for a coordinated testing window under the user nonintrusion constraint; earlier task-1 Wayland and final X11 are not final Wayland evidence. | fixed |  | 2026-11-03T18:50:06.549Z | 2026-11-04T15:22:26.277Z |
| 21 | 01 | deviation | src/collection/tests.rs | 1883 | 01-04 default shared gate failed in unchanged public_observer_entry_boundaries_use_only_isolated_fixture_environment (135/136 library tests passed); focused case passes but cause is unestablished and default gate remains unpassed. | fixed |  | 2026-11-03T18:50:06.597Z | 2026-11-04T12:59:38.120Z |
| 22 | 01 | unrun-verify | scripts/check_desktop.py |  | 01-05 Task 1 host-Wayland default/strict tracer is pending fresh coordinated authorization; isolated X11 is not Wayland evidence and Task 1 is not GREEN. | fixed |  | 2026-11-04T16:02:58.119Z | 2026-11-04T17:45:17.376Z |
| 23 | 01 | unrun-verify | scripts/check_desktop.py |  | 01-05 Task 2 lifecycle/guard suites on Wayland and X11 plus new worker lifecycle contracts are not implemented or run; Task 1 host-Wayland gate blocks expansion and quit-error backstop stays human_needed. | open |  | 2026-11-04T16:02:58.166Z |  |
| 24 | 01 | deviation | src/workspace/mod.rs |  | 01-05 Task 1 requires shared projection/progress exports, minimal busy-safe Appearance, native tracer assertions and contributor decision notes outside the narrow task file list; no later-plan acceptance is inferred. | fixed |  | 2026-11-04T16:02:58.217Z | 2026-11-04T16:03:36.603Z |
| 25 | 01 | deviation | src/desktop/library_view.rs |  | 01-05 isolated X11 caught an introduced startup panic from assuming ScrolledWindow child was the content Box; retain the explicit content reference instead of downcasting through the automatic Viewport. | fixed |  | 2026-11-04T16:02:58.268Z | 2026-11-04T16:03:36.650Z |
| 26 | 01 | deviation | src/workspace/session.rs |  | 01-05 added regression and fixed vanished installations with interrupted evidence but no finalized report disappearing from retained Library navigation. | fixed |  | 2026-11-04T16:02:58.319Z | 2026-11-04T16:03:36.703Z |
| 27 | 01 | unrun-verify | scripts/check_desktop.py |  | 01-05 Task 2 host-Wayland lifecycle (6 cases/windows) remains unrun; fresh authorization only after local discovery lifecycle repair. | open |  | 2026-11-04T18:03:59.805Z |  |
| 28 | 01 | unrun-verify | scripts/check_desktop.py |  | 01-05 Task 2 host-Wayland guard (7 cases/windows) remains unrun; X11 7/7 is not Wayland evidence. | open |  | 2026-11-04T18:03:59.857Z |  |
| 29 | 01 | unmet-truth | scripts/check_desktop.py | 413 | 01-05 latest isolated X11 lifecycle failed discovery dismissal AT-SPI traversal (5/6 pass); cause unestablished and repair budget exhausted. | open |  | 2026-11-04T18:03:59.909Z |  |
| 30 | 01 | unmet-truth | src/desktop/attempt_view.rs |  | 01-05 actual keyboard/default/Escape/focus/overflow acceptance and host quit-error backstop remain human_needed; native keep actions are narrower evidence. | open |  | 2026-11-04T18:03:59.961Z |  |
| 31 | 01 | deviation | scripts/check_desktop.py |  | 01-05 missing-positive/preflight errors fail nonzero but need distinct unavailable-case accounting before lifecycle acceptance. | open |  | 2026-11-04T18:04:00.009Z |  |
| 32 | 01 | deviation | tests/desktop_worker_contract.rs |  | 01-05 standalone parent-death regression needs surviving-worker cleanup on a failing PDEATH assertion; actual passing run observed worker death. | open |  | 2026-11-04T18:04:00.060Z |  |

````json
[
  {
    "id": 1,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-02 X11 tracer not run: mandatory first host-Wayland positive tracer is blocked at native row activation.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.503Z",
    "resolved_at": "2026-11-03T17:47:38.964Z",
    "milestone": null
  },
  {
    "id": 2,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "src/workspace/mod.rs",
    "line": null,
    "description": "01-02 workspace tests not created or run: task 2 expansion prohibited until the production tracer passes.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.549Z",
    "resolved_at": "2026-11-03T17:47:39.012Z",
    "milestone": null
  },
  {
    "id": 3,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "src/desktop/mod.rs",
    "line": null,
    "description": "01-02 post-extraction Wayland tracer not run: task 2 has not started.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.598Z",
    "resolved_at": "2026-11-03T17:47:39.061Z",
    "milestone": null
  },
  {
    "id": 4,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "tests/cli_contract.rs",
    "line": null,
    "description": "01-02 task 2 CLI/collection/report/history contract command not run: task 2 has not started.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.646Z",
    "resolved_at": "2026-11-03T17:47:39.108Z",
    "milestone": null
  },
  {
    "id": 5,
    "kind": "unmet-truth",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-02 positive host-Wayland tracer fails: discovered native LIST_ITEM has no AT-SPI action interface; no assessment or accepted PE evidence proved.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.696Z",
    "resolved_at": "2026-11-03T17:47:39.156Z",
    "milestone": null
  },
  {
    "id": 6,
    "kind": "deviation",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "Resolved prior RED preflight: use the actual accessibility-services registry directory.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:47:39.205Z",
    "resolved_at": "2026-11-03T17:48:25.833Z",
    "milestone": null
  },
  {
    "id": 7,
    "kind": "deviation",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "Resolved prior build/private startup: supported CSS loader and absolute dbus-daemon with empty fixture PATH.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:47:39.253Z",
    "resolved_at": "2026-11-03T17:48:25.883Z",
    "milestone": null
  },
  {
    "id": 8,
    "kind": "deviation",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "Resolved prior private AT-SPI setup: dbus-daemon implementation and service directory limited to org.a11y.Bus.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:47:39.301Z",
    "resolved_at": "2026-11-03T17:48:25.935Z",
    "milestone": null
  },
  {
    "id": 9,
    "kind": "deviation",
    "phase": "01",
    "file": "src/desktop/mod.rs",
    "line": null,
    "description": "Resolved native activation: real ListView and visible button click instead of assuming LIST_ITEM has AT-SPI Action.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:47:39.354Z",
    "resolved_at": "2026-11-03T17:48:25.984Z",
    "milestone": null
  },
  {
    "id": 10,
    "kind": "deviation",
    "phase": "01",
    "file": "tests/test_workspace_projection.py",
    "line": null,
    "description": "Added unittest reporter adapter for real Rust projection assertions because the RED classifier has no Rust-console adapter.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:47:39.402Z",
    "resolved_at": "2026-11-03T17:48:26.036Z",
    "milestone": null
  },
  {
    "id": 11,
    "kind": "deviation",
    "phase": "01",
    "file": "src/workspace/mod.rs",
    "line": null,
    "description": "Resolved introduced strict large-enum lint by boxing the owned terminal report projection.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T17:47:39.450Z",
    "resolved_at": "2026-11-03T17:48:26.085Z",
    "milestone": null
  },
  {
    "id": 12,
    "kind": "deviation",
    "phase": "01",
    "file": "tests/test_collection_progress.py",
    "line": null,
    "description": "01-03 added unittest evidence adapters preserving real compiled Rust assertions because the RED classifier has no Rust-console adapter.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:17:09.554Z",
    "resolved_at": "2026-11-03T18:17:27.502Z",
    "milestone": null
  },
  {
    "id": 13,
    "kind": "deviation",
    "phase": "01",
    "file": "tests/desktop_worker_contract.rs",
    "line": null,
    "description": "01-03 serialized live procfs cases against short-lived test workers and kept process-global worker panic hooks out of the test runner.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:17:09.604Z",
    "resolved_at": "2026-11-03T18:17:27.553Z",
    "milestone": null
  },
  {
    "id": 14,
    "kind": "deviation",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-03 strengthened both native tracer lanes with frozen-terminal elapsed assertions and recorded contributor-required implementation decisions.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:17:09.655Z",
    "resolved_at": "2026-11-03T18:17:27.604Z",
    "milestone": null
  },
  {
    "id": 15,
    "kind": "deviation",
    "phase": "01",
    "file": "src/collection/tests.rs",
    "line": null,
    "description": "01-03 corrected the new denied-permit test closure with an explicit unit result type; strict lint and collection tests pass.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:17:09.704Z",
    "resolved_at": "2026-11-03T18:17:27.657Z",
    "milestone": null
  },
  {
    "id": 16,
    "kind": "deviation",
    "phase": "01",
    "file": "src/inspection/mod.rs",
    "line": null,
    "description": "01-03 escaped argv[0] as Rustdoc code after the strict documentation gate caught an unintended link; full validation passes.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:17:09.751Z",
    "resolved_at": "2026-11-03T18:17:27.708Z",
    "milestone": null
  },
  {
    "id": 17,
    "kind": "deviation",
    "phase": "01",
    "file": "tests/test_workspace_contract.py",
    "line": null,
    "description": "01-04 added a unittest reporter adapter preserving actual Rust assertions for the RED classifier; both classified RED records and final adapter runs pass.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:50:06.403Z",
    "resolved_at": "2026-11-03T18:50:59.626Z",
    "milestone": null
  },
  {
    "id": 18,
    "kind": "deviation",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-04 strengthened native tracer navigation/refresh/retained-evidence checks and recorded contributor-required decisions outside the narrow task file lists; final X11 passes, host replay tracked separately.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:50:06.453Z",
    "resolved_at": "2026-11-03T18:51:10.303Z",
    "milestone": null
  },
  {
    "id": 19,
    "kind": "deviation",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-04 removed a newly added invalid global-focus assertion after owned-process evidence showed an inactive host toplevel; original required tracer checks remain, no host activation or keyboard-focus pass claimed.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:50:06.502Z",
    "resolved_at": "2026-11-03T18:51:10.352Z",
    "milestone": null
  },
  {
    "id": 20,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "Final 01-04 host-Wayland default/strict tracer after service/refresh changes is deferred for a coordinated testing window under the user nonintrusion constraint; earlier task-1 Wayland and final X11 are not final Wayland evidence.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:50:06.549Z",
    "resolved_at": "2026-11-04T15:22:26.277Z",
    "milestone": null
  },
  {
    "id": 21,
    "kind": "deviation",
    "phase": "01",
    "file": "src/collection/tests.rs",
    "line": 1883,
    "description": "01-04 default shared gate failed in unchanged public_observer_entry_boundaries_use_only_isolated_fixture_environment (135/136 library tests passed); focused case passes but cause is unestablished and default gate remains unpassed.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-03T18:50:06.597Z",
    "resolved_at": "2026-11-04T12:59:38.120Z",
    "milestone": null
  },
  {
    "id": 22,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-05 Task 1 host-Wayland default/strict tracer is pending fresh coordinated authorization; isolated X11 is not Wayland evidence and Task 1 is not GREEN.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-04T16:02:58.119Z",
    "resolved_at": "2026-11-04T17:45:17.376Z",
    "milestone": null
  },
  {
    "id": 23,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-05 Task 2 lifecycle/guard suites on Wayland and X11 plus new worker lifecycle contracts are not implemented or run; Task 1 host-Wayland gate blocks expansion and quit-error backstop stays human_needed.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-04T16:02:58.166Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 24,
    "kind": "deviation",
    "phase": "01",
    "file": "src/workspace/mod.rs",
    "line": null,
    "description": "01-05 Task 1 requires shared projection/progress exports, minimal busy-safe Appearance, native tracer assertions and contributor decision notes outside the narrow task file list; no later-plan acceptance is inferred.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-04T16:02:58.217Z",
    "resolved_at": "2026-11-04T16:03:36.603Z",
    "milestone": null
  },
  {
    "id": 25,
    "kind": "deviation",
    "phase": "01",
    "file": "src/desktop/library_view.rs",
    "line": null,
    "description": "01-05 isolated X11 caught an introduced startup panic from assuming ScrolledWindow child was the content Box; retain the explicit content reference instead of downcasting through the automatic Viewport.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-04T16:02:58.268Z",
    "resolved_at": "2026-11-04T16:03:36.650Z",
    "milestone": null
  },
  {
    "id": 26,
    "kind": "deviation",
    "phase": "01",
    "file": "src/workspace/session.rs",
    "line": null,
    "description": "01-05 added regression and fixed vanished installations with interrupted evidence but no finalized report disappearing from retained Library navigation.",
    "status": "fixed",
    "reason": "",
    "recorded_at": "2026-11-04T16:02:58.319Z",
    "resolved_at": "2026-11-04T16:03:36.703Z",
    "milestone": null
  },
  {
    "id": 27,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-05 Task 2 host-Wayland lifecycle (6 cases/windows) remains unrun; fresh authorization only after local discovery lifecycle repair.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-04T18:03:59.805Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 28,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-05 Task 2 host-Wayland guard (7 cases/windows) remains unrun; X11 7/7 is not Wayland evidence.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-04T18:03:59.857Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 29,
    "kind": "unmet-truth",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": 413,
    "description": "01-05 latest isolated X11 lifecycle failed discovery dismissal AT-SPI traversal (5/6 pass); cause unestablished and repair budget exhausted.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-04T18:03:59.909Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 30,
    "kind": "unmet-truth",
    "phase": "01",
    "file": "src/desktop/attempt_view.rs",
    "line": null,
    "description": "01-05 actual keyboard/default/Escape/focus/overflow acceptance and host quit-error backstop remain human_needed; native keep actions are narrower evidence.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-04T18:03:59.961Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 31,
    "kind": "deviation",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-05 missing-positive/preflight errors fail nonzero but need distinct unavailable-case accounting before lifecycle acceptance.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-04T18:04:00.009Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 32,
    "kind": "deviation",
    "phase": "01",
    "file": "tests/desktop_worker_contract.rs",
    "line": null,
    "description": "01-05 standalone parent-death regression needs surviving-worker cleanup on a failing PDEATH assertion; actual passing run observed worker death.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-04T18:04:00.060Z",
    "resolved_at": null,
    "milestone": null
  }
]
````
