---
status: investigating
trigger: "Final 01-04 host-Wayland tracer fails default and strict cases with GSA_TEST_FAILURE=AttributeError."
created: "2026-11-04T12:57:22.153Z"
updated: "2026-11-04T12:57:22.153Z"
---

## Current Focus

hypothesis: Unknown; the sanitized driver diagnostic hides the failing attribute and inner location.
test: Inspect the current native driver and supported GI/AT-SPI APIs; use non-GUI reproduction or isolated X11 where useful.
expecting: A precise, evidence-backed cause and a scoped repair, without host-window launches.
next_action: gather initial evidence

## Symptoms

expected: The final default and strict native-Wayland tracer completes discovery, explicit Assess, accepted guarded PE evidence, navigation/refresh and unchanged synthetic-input checks.
actual: Both cases failed in the user-authorized batch on 2026-11-03: 2 exercised, 2 failed, 0 unavailable, 12.689 seconds.
errors: Parent reports GSA_TEST_FAILURE=AttributeError; main.run_case calls launch_case, whose line 262 invokes require at line 39. Inner attribute/location is not yet known.
timeline: Task-1 Wayland passed before final 01-04 service/refresh changes; final isolated X11 passed. The pending final Wayland replay failed after the independent observer-entry shared-test fix.
reproduction: nice -n 10 env CARGO_BUILD_JOBS=2 python3 scripts/check_desktop.py --suite tracer --backend wayland --wayland-display host. This is historical evidence, NOT permission to rerun visible tests now.

## Constraints

- User resumed development on 2026-11-04, preserving minimally intrusive testing requirements. No host-native windows, focus/activation requests, real accessibility-tree inspection, host clipboard/link operations or desktop-setting changes during diagnosis.
- Use owned synthetic data, private D-Bus/AT-SPI and bounded launched-PID-only observation. Xvfb is only separately labeled X11 validation, not Wayland acceptance.
- Preserve all committed 01-04 implementations and the verified observer-entry fix 3be21fd. No new package installation, guard bypass, fake activation, weakened assertion or retry-until-green.
- Plan remains halted at 3/10 complete until a separately coordinated actual host-Wayland replay passes. Do not start 01-05 or mark phase requirements complete.
- Root /home/pit/Projects/GameSetupAdvisor; branch gsd/phase-01-desktop-assessment-workspace. Nested debugger managers cannot spawn on this runtime; dispatch the debugger directly.

## Evidence

- `.planning/phases/01-desktop-assessment-workspace/.continue-here.md` records the exact failed final replay and previously verified independent shared-test repair.

## Eliminated

None yet.

## Resolution

root_cause: Pending.
fix: None.
verification: Pending.
files_changed: None.
