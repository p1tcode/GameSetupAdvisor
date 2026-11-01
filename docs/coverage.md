# Coverage and development-machine inventory

Implementation updated: 2026-11-01. Environment inventory checked: 2026-10-31.
Package versions, directory presence and explicitly selected
configuration key names were inspected. No personal configuration values, game
names, account IDs or command lines are reproduced here.

## Implemented coverage

Advice-first follow-up: four [review-preview candidates](advice.md) connect saved
CS2 settings, native/Proton scope and Space Marine 2 experience reports to proposed
actions. Publication is pending the user's requested exact-output review.

CS2 follow-up: the normal workflow now identifies the legacy Goverlay/CachyOS
wrapper chain and collects selected script exports plus saved video settings.
See [CS2 format, provenance and limits](cs2.md). Runtime wrapper effects and a
reviewed CS2 tuning recommendation remain outside this collection slice.

| Area | Current state |
| --- | --- |
| CLI | Discover, analyze, integration policies, manual register/list/check/inspect, snapshot save/list/show/compare/mark/reassess, seven current schemas, text/JSON; both binary names |
| Core | Typed facts, conservative version comparison, bounded launch parsing, deterministic rule evaluation and redaction |
| Quality | Formatting, Clippy, rule/parser/CLI tests, JSON Schema validation, text/JSON goldens, unprivileged smoke check, cargo-deny and CI |
| Launcher adapters | Native/Flatpak identity discovery; Steam and Faugus supported configuration subsets; limited Lutris YAML and Heroic Legendary reading; per-instance policies |
| Rule engine / game analysis | Four original draft settings rules plus four advice-preview candidates with scoped actions and comparable cases; three preview candidates match the local CS2/Space Marine 2 setups; publication pending [report review](advice-review.md); earlier saved-frame-generation recommendation remains suspended |
| PE parser / process guard | Explicit level-2 PE32/PE32+ inspection through a bounded demand-read cache, streaming hashes, 1 GiB file ceiling, normal imports/exports, fixed numeric versions; `/proc` guard and bounded worker; synthetic native/Wine-style targets verified |
| Reports / snapshots | Immutable automatic v2 captures, separate user-experience marks, same-instance/game/profile comparison, offline reassessment and explicit old-schema rejection; see [history](history.md) |
| Automatic system collection | PCI GPU vendor/device/driver, module-version file when present, numeric kernel release, session type and declared Vulkan manifest API versions; runtime capabilities unknown |
| Native Linux / Steam Runtime | Launcher-declared platform and runtime/dependency scoping; known runtime app IDs and literal argument-only options; native ELF/script inspection and native recommendation rules remain unimplemented; see [native coverage](native-linux.md) |

Manual assertions are recorded as such; they are not detected facts. The registration
path is not inspected by `register` or `check`. See [Phase 1 contracts](phase1.md) for exact supported fields,
grammar, limits, schema and exit codes. The core currently models only the component
families and feature facts needed by the initial catalog. Installed launcher build
identification, runtime GPU selection/Mesa details and additional version grammars
remain unknown. See [Phase 3](phase3.md) for automatic collection bounds.

`inspect` uses a separate [versioned envelope](../schemas/inspection-v1.json).
Coverage is limited to explicit selections, normal imports and recognized symbols.
Delay imports, dynamically selected DLLs, Authenticode, actual API use and fork
identity are not established. Real launcher early-start chains remain unverified;
the report always includes that gap. [Phase 2 verification](phase2.md) distinguishes
synthetic results from launcher coverage. Generated fixtures cover the former
64 MiB boundary and the new 1 GiB ceiling; no real game binary is part of the
automated suite. Separate guarded local checks successfully parse the user's
Space Marine 2 root/retail executables and root-level `libxess.dll`. See
[large-file bounds](large-pe.md).

## Observed environment

| Component | Observed version / state | Fixture implication |
| --- | --- | --- |
| Rust | 1.99.1; rustfmt, Clippy, rust-analyzer and rust-src available | Toolchain pin and LSP initialization verified |
| Steam native | Distribution package `1.0.0.87-3`; data present | Package version is not the Steam client's format/build version |
| Steam Flatpak | Data directory present; `flatpak` unavailable on PATH | Installation and runtime availability unverified |
| Faugus | `2.5.4-1` | Config and environment filenames present; no `games.json`; synthetic data needed |
| Lutris | `0.5.22-3` | XDG data directory present; legacy config directory absent |
| Heroic | `2.22.4-1` | Native configuration and Flatpak data directory absent |
| GOverlay | `1.9.4-1.1` | Limited bgmod declarations; effective wrapper participation unknown |
| MangoHud | `0.8.4-1.1` | Release/commit relationship still needs checking |
| Proton-CachyOS SLR | `1:11.0.20261015-1` | Package label does not alone identify the effective prefix DLL |

## Adapter coverage matrix

| Adapter | Research basis | Synthetic fixtures | Implementation status |
| --- | --- | --- | --- |
| Steam native/Flatpak | KeyValues/appinfo v28/v29; Protontricks 1.13.0 source pin; client build unknown | Cache versions/limits, mapping precedence, native apps, aliases, ambiguous installs, account consensus and all instance paths | Shape-scoped discovery, support-tool separation, literal wrapper chains and guarded compatibility resolution |
| Faugus 2.5.4/2.5.5 native/Flatpak | Pinned paths, records, environment and runner sources | Non-empty games, both config versions, inheritance/overrides, guarded reread and identity mismatch | Implemented subset; dynamic paths, scripts, floating runner choices and arbitrary wrappers remain unknown |
| Lutris 0.5.22 native/Flatpak | Pinned library membership, path selection and configuration precedence | Read-only library copies, orphan exclusion, same-title installations, legacy/Flatpak roots, guarded membership rereads and mapping-only YAML | Limited library identity + configuration reading; busy/WAL databases, YAML tags/anchors/sequences and runner-default evaluation remain unsupported |
| Heroic 2.22.4 native/Flatpak | Pinned versioned game/global configs and Legendary paths | v0.1 configuration, array replacement, unknown versions, Flatpak paths | Limited Epic/Legendary reading; GOG/Nile/sideload and generated defaults not collected |
| DXVK-NVAPI 0.9.2/0.9.3 | Official release archive hashes and 0.9.3 pinned README | Five exact matches, mixed versions, custom hashes, metadata mismatch, cancellation, NVAPI candidate priority, modern Proton layouts, declaration order/gating/redaction | Per-copy release identity and informational OMM/Reflex prerequisites; effective copy, winevulkan/VKD3D versions, device extensions and runtime applicability remain unknown |

Version strings above identify researched formats, not detected local launcher
versions. Unknown explicit format versions are rejected; formats without version
markers retain an `unknown_version` gap. No real launcher startup chain is verified.

The initial guarded local Phase 3 check discovered 26 entries and selected the registered
Space Marine 2 installation without file arguments: 14 of 15 binary attempts
succeeded, including root/retail executables and XeSS; one executable was malformed
for this parser. Both AMD and NVIDIA PCI devices were detected. The launch chain
and automatic Steam compatibility choice stayed unknown. Personal registrations
were unchanged. This is collection validation, not a performance or runtime test.

The Phase 3 follow-up resolves the local quoted GOverlay chain and global
Proton-CachyOS SLR installation from guarded metadata, with **20/21 usable binary
results**. Discovery now separates **7 support tools** from **19 selectable
entries** and labels all **3 Lutris filename fallbacks**. Personal registration
bytes/timestamps were unchanged. Wrapper build/runtime rewrites, effective copies
and real startup-chain detection remain unknown; see [follow-up verification](phase3.md#phase-3-follow-up).

The later Lutris visibility correction replaces YAML-only membership with installed,
non-hidden database entries. The extra local WoW record was hidden in Lutris. Local
discovery now has **18 selectable entries**, including **World Of Warcraft** and
**Battle.net** once each, with authoritative titles. Source files and registrations
retained their bytes/timestamps. All **85 Rust/schema tests** and full validation
passed; [the library-copy contract](phase3.md#lutris-library-membership) documents
unsupported journals/WAL and the explicit missing-index fallback.

The DXVK-NVAPI follow-up passes **92 Rust/schema tests** and full validation.
All five actual official reference DLLs matched through isolated guarded CLI
inspection. Space Marine 2 now yields **26/27 usable binary results**, including
six runner candidates; its four inspected NVAPI copies have unknown versions
because they do not match the official reference artifacts. Registration
bytes/timestamps were preserved. See [release-reference verification](phase3.md#dxvk-nvapi-release-reference-verification).

The Phase 4 history slice passes **104 Rust/schema tests** and full validation,
plus snapshot/mark write-boundary checks. Local history retained both a **26/27**
partial capture and a later missing-insight abort, with working comparison and
offline reassessment. Three personal registrations were preserved. See
[history verification](history.md#verification-2026-11-01).

The native-Linux follow-up passes **111 Rust/schema tests** and full validation.
Local CS2 resolves its native-Linux/Sniper declaration; its opaque wrapper and
unimplemented ELF/script inspection remain explicit. Space Marine 2 retains
**26/27** binary results with a separate Steam Runtime 4 dependency. Existing
history and registrations are preserved; see [native verification](native-linux.md#verification-2026-11-01).

Same-setting rule resolution passes **120 Rust/schema tests** and full validation.
Hypothetical reviewed conflicts withhold advice irrespective of evidence rank;
production drafts remain non-actionable. Local native/Windows reports and both
pre-extension snapshots were checked, preserving all three registrations. See
[rule-resolution verification](rule-resolution.md#verification-2026-11-01).

The earlier [automatic recommendation implementation](space-marine-2.md) passed **128
Rust/schema tests** and all validation checks. Actual automatic text/JSON runs then
produced one keep-default decision from exact runner/alternate-component
matches and a saved frame-generation flag, with 30/31 usable binaries. Existing
snapshots and all three personal registrations passed preservation checks.

That v1 recommendation is now suspended. Those tests established collection and
rule execution, not actual game integration, a runtime conflict or a performance
benefit. Catalog 0.2.1 withholds the advice, including on snapshot reassessment.
The correction passes **134 Rust/schema tests** and the code-validation suite.
Fresh local text/JSON assessments retain the saved flag and exact artifact facts
with completed guards and 30/31 usable binaries, but emit no actionable advice.
See [withdrawal verification](space-marine-2.md#withdrawal-verification-2026-11-01).
