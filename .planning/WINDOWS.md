---
schema_version: 1
open_count: 5
waived_count: 0
fixed_count: 0
total_count: 5
last_updated: 2026-11-03T17:19:57.696Z
---

# Broken Windows Ledger

> Cross-phase defect register. With `workflow.windows_enforce` enabled, `/gsd-ship` blocks while `open_count > 0`.
> Waive with `gsd-tools windows waive <id> "<reason>"` (reason required).
> Mark fixed with `gsd-tools windows fixed <id>`.

| id | phase | kind | file | line | description | status | reason | recorded_at | resolved_at |
|----|-------|------|------|------|-------------|--------|--------|-------------|-------------|
| 1 | 01 | unrun-verify | scripts/check_desktop.py |  | 01-02 X11 tracer not run: mandatory first host-Wayland positive tracer is blocked at native row activation. | open |  | 2026-11-03T17:19:57.503Z |  |
| 2 | 01 | unrun-verify | src/workspace/mod.rs |  | 01-02 workspace tests not created or run: task 2 expansion prohibited until the production tracer passes. | open |  | 2026-11-03T17:19:57.549Z |  |
| 3 | 01 | unrun-verify | src/desktop/mod.rs |  | 01-02 post-extraction Wayland tracer not run: task 2 has not started. | open |  | 2026-11-03T17:19:57.598Z |  |
| 4 | 01 | unrun-verify | tests/cli_contract.rs |  | 01-02 task 2 CLI/collection/report/history contract command not run: task 2 has not started. | open |  | 2026-11-03T17:19:57.646Z |  |
| 5 | 01 | unmet-truth | scripts/check_desktop.py |  | 01-02 positive host-Wayland tracer fails: discovered native LIST_ITEM has no AT-SPI action interface; no assessment or accepted PE evidence proved. | open |  | 2026-11-03T17:19:57.696Z |  |

````json
[
  {
    "id": 1,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-02 X11 tracer not run: mandatory first host-Wayland positive tracer is blocked at native row activation.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.503Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 2,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "src/workspace/mod.rs",
    "line": null,
    "description": "01-02 workspace tests not created or run: task 2 expansion prohibited until the production tracer passes.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.549Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 3,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "src/desktop/mod.rs",
    "line": null,
    "description": "01-02 post-extraction Wayland tracer not run: task 2 has not started.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.598Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 4,
    "kind": "unrun-verify",
    "phase": "01",
    "file": "tests/cli_contract.rs",
    "line": null,
    "description": "01-02 task 2 CLI/collection/report/history contract command not run: task 2 has not started.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.646Z",
    "resolved_at": null,
    "milestone": null
  },
  {
    "id": 5,
    "kind": "unmet-truth",
    "phase": "01",
    "file": "scripts/check_desktop.py",
    "line": null,
    "description": "01-02 positive host-Wayland tracer fails: discovered native LIST_ITEM has no AT-SPI action interface; no assessment or accepted PE evidence proved.",
    "status": "open",
    "reason": "",
    "recorded_at": "2026-11-03T17:19:57.696Z",
    "resolved_at": null,
    "milestone": null
  }
]
````
