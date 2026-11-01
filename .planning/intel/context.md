## Usage — automatic workflow
- source: docs/usage.md

DATA_hGBNo4bi_START
Normal use is automatic. Saved manual profiles remain separate fallback inputs;
they contain your declarations, not synchronized launcher settings.

Run from the repository directory after building. `GAME` below is the exact key
shown by `discover`; replace the placeholder with that key. It is not a path or
bare Steam App ID. `--json` selects structured output.

Discovery reads identity/index metadata, including while games run. Stop the
selected game before `analyze`; the guard blocks collection or aborts on detected
startup. Supported launcher/configuration sources supply configured declarations,
system collection supplies static hardware/driver details, and automatic binary
selection supplies included-file evidence in the same report, with source labels.
Game-side integration and actual runtime use cannot always be established offline;
unsupported or inconclusive evidence stays unknown instead of becoming a required
manual entry. Optional manual input remains available for unusual setups/testing.

Use `integrations` to view policies. For example, `integrations heroic-flatpak
disabled` skips that launcher instance. `auto` discovers when present; `enabled`
also reports a missing instance. See [Phase 3 coverage](phase3.md) for exact
formats and limitations. Manual registrations appear in discovery too; automatic
analysis uses their paths only. Use `check` to assess their saved manual facts.
DATA_hGBNo4bi_END

## Usage — independent manual profiles and static inspection
- source: docs/usage.md

DATA_Qp9iAWtF_START
`GAME` is not a Steam App ID, executable name or path. Profiles are local records,
not launcher presets. A profile named `low-latency` enables nothing by its name.
Its values depend entirely on the inputs supplied when that record was created.

`--profile` is optional on `register`, `check` and `inspect`; omission always means
`default`. There is no remembered active profile. Profiles do not inherit values
from one another, and each registration saves its own game directory.

Only supplied values are used. `--env` describes an environment value manually;
the application does not read your shell's gaming environment. Recognized literal
assignments in `--launch-options` override matching `--env` values. This parser
supports a limited assignment syntax; see [the exact grammar](phase1.md#launch-option-grammar-and-precedence).
Original launch-command text and unrecognized fields are discarded.

Omitted or unsupported information stays **unknown**. For example, a saved
`PROTON_VKD3D_LOWLATENCY=1` describes a requested selection. It does not prove
that Steam currently uses it, the required component exists, or the game uses it.

Registrations are create-only and are not automatically refreshed. To record
different inputs, register a new profile and explicitly provide all inputs you
want it to contain. Saving or selecting a profile never changes launcher or game
settings. Private registration files live in
`$XDG_CONFIG_HOME/gamesetupadvisor/registrations/` (normally
`~/.config/gamesetupadvisor/registrations/`). Reports hide the actual directory.

The inspection report is separate: it does not update a saved profile or become
input to a later `check`. Selecting two profiles with the same game directory and
the same files therefore gives the same kind of static evidence even if their
saved launch settings differ (guard timings can vary).
DATA_Qp9iAWtF_END

## Usage — reading incomplete or guarded results
- source: docs/usage.md

DATA_hxdgtRcf_START
- `$GAME` is the hidden saved game directory. `<file-1>` means the first `--file`
  argument; `<file-2>` means the second. Filenames are hidden in shareable reports.
- **Included** means declared/present in the evidence, not enabled or used.
- **Configured** in a `check` report means the saved input describes a requested
  setting. Its origin tells you where that saved value came from.
- **Runtime use: unknown** means the tool has not established actual game use.
- **Partial / exit 3** means a report was produced with incomplete evidence or
  draft rules. It does not by itself mean the command failed.
- **Guard: Completed** only describes process monitoring. Check the successful-file
  count and each file result to see whether any binary evidence was collected.
- **TooLarge** (in JSON, `too_large`) means the file exceeded the current 1 GiB
  ceiling and no binary contents were parsed. This is a work bound, not something
  to correct in the saved profile.
- **ParserLimit** (`parser_limit`) means the bounded PE-data cache, read-count or
  structure budget was exhausted. File size below 1 GiB alone does not guarantee
  that its layout can be decoded. No incomplete evidence is reported as success.
- **Partial process insight** means some allowed process metadata could not be
  read; the guard used the available fields. It is separate from a file-size error.
- **Blocked / exit 4** means the guard refused collection before file inspection.
  **Aborted / exit 5** means it stopped an inspection after monitoring detected
  startup, lost visibility or became stale.

Draft rules currently withhold recommendations. Inspection is explicitly limited
to selected files and implemented process signals; real launcher-chain detection
is still unverified. See [Phase 2 details](phase2.md) for limits and verification.
DATA_hxdgtRcf_END

## Development — toolchain, editor and current networking status
- source: docs/development.md

DATA_v0knFEvh_START
The repository pins Rust 1.99.1, including Clippy, rustfmt, rust-analyzer and the
standard-library source component (`rust-src`). With rustup available, running
Cargo in the project installs missing pinned components. Explicit installation:

```sh
rustup component add --toolchain 1.99.1 rust-analyzer rust-src clippy rustfmt
cargo install cargo-deny --version 0.20.2 --locked
```

Run development tools as a normal user. Dependency installation and advisory
database refreshes can access the network. The current product binary makes no
network requests; the governing product requirements permit declared network
access. This permission does not authorize telemetry or private configuration
uploads.

Use Neovim 0.11 or newer with `nvim-lspconfig`. The development machine uses
Neovim 0.12.6, native `vim.lsp.config` / `vim.lsp.enable`, and `nvim-cmp`.
Rust support is configured in the existing personal LSP configuration at
`~/.config/nvim/plugin/lsp.lua`:

The personal configuration applies these Rust settings to this Neovim profile;
the project documents the setup without changing other contributors' editor files.
DATA_v0knFEvh_END

## Development — shared validation and CI
- source: docs/development.md

DATA_21x1KpDu_START
The runner accepts CLI arguments directly (or after an optional `--`), defaults to
`--help`, and stops before launch if validation fails. It resolves the project
directory from its own location. For example, `./scripts/dev.sh check demo --json`
validates and assesses a registered game. The runner forwards exit code 3 for a
partial report; this is expected while the catalog's rules are draft.

The script uses the project root even when called from another working directory,
stops at the first failed check, and returns a nonzero exit code. It does not
install tools or rewrite source files. A missing cargo-deny produces an actionable
error rather than silently skipping dependency checks.

| Check | Command / policy |
| --- | --- |
| Language-server availability | `rust-analyzer --version` from the pinned toolchain |
| Formatting | `cargo fmt-check`; apply changes separately with `cargo fmt --all` |
| Compilation | `cargo check-all`; workspace, all targets and all features |
| Linting | `cargo lint`; same target coverage, `-D warnings` |
| Tests | `cargo test-all`; workspace/all features, including doctests |
| Documentation | `cargo doc-check` with `RUSTDOCFLAGS=-D warnings`; no dependency docs |
| Build | Both command names, locked dependency resolution |
| Runtime smoke | Existing unprivileged CLI check, empty effective capabilities and elevation-command traps |
| Dependencies | `cargo deny --locked check`; advisories, license allowlist, bans and sources |

CI splits the same script into `--group code` and `--group dependencies` jobs.
The code group also verifies the installed language-server executable. The default
local invocation runs both groups. Runtime smoke tests currently target host
debug binaries in the default `target/` directory, so run the gate without a
custom cross-compilation target or target-directory override.
DATA_21x1KpDu_END

## Historical Phase 0 probes — parser findings, not product capabilities
- source: docs/probes.md

DATA_oAYam0Jp_START
Performed: 2026-10-31. These probes inform decisions; they are not implemented
product capabilities or a substitute for Phase 2 integration tests.

| Check | object 0.40.0 | pelite 0.10.0 (`std`, default features disabled) |
| --- | --- | --- |
| PE32 and PE32+ headers | Passed | Passed |
| Import library | Passed | Passed |
| Named imported symbol | Passed | Not independently checked |
| Named export | Passed | Export lookup returned `Misaligned` on both fixtures |
| Resource-directory presence | Passed | Passed |
| Fixed version information and version string | High-level decoder not identified | Passed |
| Empty and 1/32/64/128-byte truncated headers | All rejected | All rejected |

Decision: start Phase 2 with `object` for PE structure and evaluate a bounded
version-resource decoder, with `pelite` as a possible supplement. Do not enable
`pelite`'s `unsafe_alignment` feature to work around this probe. Parser integration
still needs malformed-resource tests, fuzzing, limits and a worker process.
The truncated-header checks are a small smoke test, not a parser robustness claim.
DATA_oAYam0Jp_END

## Historical Phase 0 probes — process visibility
- source: docs/probes.md

DATA_5ix0PUVv_START
A synthetic child was made non-dumpable with `prctl(PR_SET_DUMPABLE, 0)`. The probe
and child ran as the normal user with empty effective capabilities.

- `stat`, `status`, `cmdline` and `cgroup` remained readable.
- `exe` and `cwd` returned EACCES.
- The real UID from `status` matched the user.
- The proc directory was **not** root-owned on this host (`fs.suid_dumpable = 2`).
  Directory ownership is therefore unsuitable as the same-user identity test.
- One full pass over 217 same-user processes took approximately 11 ms, with no
  basic-metadata read errors in that pass. This is a sample, not a latency bound.
- PID 1 was systemd; the three inspected container/sandbox marker files were absent.
  Such checks remain heuristics, not proof of complete host visibility.

Decision: retain `/proc` polling and the existing allowlist. Basic unreadable
identity fails closed; denied `exe`/`cwd` permits partial-insight classification
from the other signals. No `environ` access is justified by this probe.

The documentation comparison found that inotify cannot identify the originating
process and also observes the analyzer's own reads. It is not a replacement for
process polling. No privileged fanotify/netlink experiment was performed. Real
launcher-chain detection, start latency, worker termination deadlines and PID
namespace rejection remain Phase 2 validation work; 250 ms / 1 s are still proposed
targets, not measured guarantees.
DATA_5ix0PUVv_END

## Historical Phase 0 probes — configuration and inventory limitations
- source: docs/probes.md

DATA_uZDxtxMJ_START
Only presence, bounded key-name checks and package versions were retained.
Inspected Steam files were stable during the key-name probe. Their contents,
account IDs, paths and actual launch options were not copied into fixtures.

- Steam key observations: `libraryfolders`/`path`/`apps`; `AppState`/`appid`/
  `name`/`installdir`/`buildid`; `CompatToolMapping`; and the
  `UserLocalConfigStore` → `Software` → `Valve` → `Steam` → `apps` key candidates,
  including `LaunchOptions`. Key presence alone does not verify precedence.
- Faugus 2.5.4 and 2.5.5 pinned `path_manager.py` sources agree on the relevant
  XDG config, environment and game paths, as well as state `running-games.json`.
- Those Faugus modules perform migration work at import time: never import or
  execute them to discover configuration. Read their source as text.
- Faugus has no local game records; Heroic has no local configuration. Synthetic
  fixtures are required, with coverage restricted to their verified shape.
- Native Steam data and Flatpak Steam data both exist. An unavailable Flatpak
  executable means actual Flatpak installation remains unverified.
DATA_uZDxtxMJ_END

## Historical Phase 0 probes — build and privilege checks
- source: docs/probes.md

DATA_MPgM72No_START
- Rust 1.99.1 was installed by rustup for the project pin; no global default changed.
- Both binaries built. Formatting, Clippy with warnings denied, and the two CLI
  integration tests passed.
- The smoke check ran all available help/version entry points as a non-root user
  with `CapEff = 0`, and with elevation-command traps and isolated XDG paths.
- The same smoke check passed inside an unprivileged, network-less namespace
  using `unshare --user --map-current-user --net`.
- cargo-deny 0.20.2 passed advisories, bans, licenses and sources. It reported only
  unused entries in the intentionally broader permissive-license allowlist.
- CI is configured but has not run on GitHub until the changes are pushed.
DATA_MPgM72No_END

## Coverage — implemented inventory as documented on 2026-11-01
- source: docs/coverage.md

DATA_3iCttkv9_START
Implementation updated: 2026-11-01. Environment inventory checked: 2026-10-31.
Package versions, directory presence and explicitly selected
configuration key names were inspected. No personal configuration values, game
names, account IDs or command lines are reproduced here.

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
DATA_3iCttkv9_END

## Coverage — observed development environment, not universal support
- source: docs/coverage.md

DATA_aUrllPuM_START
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

Version strings above identify researched formats, not detected local launcher
versions. Unknown explicit format versions are rejected; formats without version
markers retain an `unknown_version` gap. No real launcher startup chain is verified.
DATA_aUrllPuM_END

## Coverage — retained verification limits and withdrawn acceptance claim
- source: docs/coverage.md

DATA_0KA4Efs7_START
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
DATA_0KA4Efs7_END

## Draft review — CS2 in-game low latency
- source: docs/advice-review.md

DATA_tQpQNZ6G_START
Date: 2026-11-01. **Draft proposals; not approved or applied.**

These actions were produced by `discover` → `analyze GAME --preview-advice` from
the local installations. The text below quotes the proposed action fields;
conditions, evidence and rollback are part of each proposal's scope.

`cs2.in_game_low_latency` v1

> Your saved mode is Enabled + Boost (2). Compare Enabled (1) as the balanced
> baseline; keep Boost if you deliberately prioritize lowest latency over power
> and maximum FPS.

- **Collected:** native Linux selection; saved `r_low_latency=2`; the saved NVIDIA
  device matches an installed PCI device.
- **Condition:** use this only if native CS2 exposes Low Latency for the intended
  NVIDIA GPU. Check the setting in-game; a saved value does not establish driver
  behavior.
- **Evidence:** [NVIDIA's CS2 Reflex guide](https://www.nvidia.com/en-us/geforce/news/counter-strike-2-released-featuring-nvidia-reflex/)
  recommends Enabled and describes Boost's power/FPS tradeoff. The article is
  Windows-oriented. [Pinned convar labels](https://github.com/SteamDatabase/GameTracking-CS2/blob/00037586b57e4f3efabf50076a15ce2a6c2f3004/DumpSource2/convars.txt#L8319-L8320)
  establish what the saved mode means. Neither source measures this machine's
  latency. The trial is a choice of priorities, not a claim that mode 2 is broken.
- **Undo:** restore the previous in-game mode if the comparison is worse for your
  priorities.

Other supported saved modes: mode 0 proposes trying Enabled; mode 1 proposes
keeping Enabled. Missing/unsupported modes or an unmatched saved NVIDIA device
withhold this candidate's action.
DATA_tQpQNZ6G_END

## Draft review — CS2 Proton-only declarations
- source: docs/advice-review.md

DATA_deaCTr1l_START
`cs2.native_proton_declarations` v1

> Remove the listed Proton-only declarations from CS2's own launch options/profile
> when they serve no wrapper-specific purpose. Configure native low latency in
> the game.

- **Collected:** selected Goverlay `fgmod` script declarations for
  `PROTON_ENABLE_NVAPI`, `PROTON_ENABLE_WAYLAND`, `PROTON_ENABLE_HDR`.
- **Condition:** confirm the wrapper launches native Linux CS2 and does not
  independently consume these names. Use a per-game profile; do not remove them
  from a shared script used by Windows games.
- **Evidence:** [pinned Proton entry script](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton).
  These Proton controls do not configure native CS2's renderer. `ENABLE_HDR_WSI`
  and native Vulkan layers are separate controls, outside this removal proposal.
- **Benefit:** configuration clarity; no FPS or latency improvement is claimed.
- **Undo:** restore the original per-game declarations if the wrapper needs them.
DATA_deaCTr1l_END

## Draft review — Space Marine 2 conditional upload-heap trial
- source: docs/advice-review.md

DATA_ZRZdoPa8_START
`sm2.upload_heap_trial` v1

> If Space Marine 2 has poor GPU utilization or CPU-bound performance, compare the
> same scene with no_upload_hvv added to VKD3D_CONFIG. Merge it into one
> comma-separated value, preserving other tokens.

- **Collected:** Steam game identity, Windows compatibility selection, exact
  supported CachyOS entry script, `VKD3D_CONFIG=descriptor_heap` from the selected
  Goverlay configuration.
- **Proposed trial value:** `VKD3D_CONFIG=descriptor_heap,no_upload_hvv`.
- **Conditions:** confirm the symptom first; skip when already performing well.
  Check inherited/wrapper values before editing. Compare the same settings in
  both CPU-heavy and GPU-heavy scenes. Stop the game before changing settings.
- **Evidence:** [upstream option semantics](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#environment-variables)
  document possible GPU-performance cost. One [same-game report](https://github.com/HansKristian-Work/vkd3d-proton/issues/1406#issuecomment-2351065301)
  found 100→117 FPS in a CPU-bound comparison and 100→88 FPS in a GPU-bound
  comparison. Another [RTX 4070 Super report](https://github.com/HansKristian-Work/vkd3d-proton/issues/2257)
  found only scene-dependent partial help.
- **Differences:** those reports use older game/runner/driver versions. The local
  runner is CachyOS `11.0.20261015-slr`, and the installed NVIDIA driver is
  `615.78.08`, versus `565.77` in the NVIDIA report. Steam build `26074365` has no
  verified mapping to the reported patch versions. The active GPU and current
  bottleneck are not established. AMD cases have no collected AMD driver version;
  the NVIDIA version is not substituted for it.
- **Undo:** restore the original `VKD3D_CONFIG` value if performance or stability
  worsens. An older report alone is not a reason to retain the workaround.

This is a conditional trial, not a current-build fix or a predicted FPS gain.
If the token is already collected, the candidate instead proposes comparing
without that token while preserving the others.
DATA_ZRZdoPa8_END

## Draft review — unmatched fourth candidate and verification limits
- source: docs/advice-review.md

DATA_LQLHZOyK_START
`cachyos.legacy_nvapi_toggle` is implemented but did not match the local Space
Marine 2 capture: no `PROTON_ENABLE_NVAPI` declaration was collected there. It is
not part of these three real-setup proposals and remains pending separate review.

Add `--json` for structured output. All fresh local collection guards completed.
Normal assessment withheld draft actions; both existing snapshots reassessed
without inventing the newly added context. Application-owned config/data/state
file contents, modes and modification times were preserved.

The code-validation suite passed, followed by targeted populated-schema and
vendor-matching checks. Validation covers collection/matching/rendering, review
gates and history semantics; it does not validate gameplay performance.
DATA_LQLHZOyK_END

## Space Marine 2 — withdrawal and absent active approval
- source: docs/space-marine-2.md

DATA_H50I7ULR_START
The v1 recommendation below is **withdrawn from current assessment** following
the 2026-11-01 applicability audit. Its text was a fixed template triggered by
collected saved settings and exact artifact matches, not an unconditional banner.
However, the trigger did not establish the game's required low-latency integration.
The automated checks tested data collection and rule execution, not game compatibility.

The pinned fork states two distinct facts: low-latency pacing requires game-side
Reflex or waitable DXGI swapchains (README line 5), and that fork revision lists
frame generation as unsupported (line 70). Neither the saved enabled flag nor
included DLLs establish that pacing is active, that this game fails with frame
generation, or that the game lacks the integration. No gameplay test established
any of those conclusions. This is not a universal incompatibility between frame
generation and low-latency technologies.

The v2 candidate explicitly requires D3D12 and game-integration evidence and has
**no active human-review approval**. All current rules are draft. The real saved
setting and artifact facts remain available. Reassessment removes the actionable
advice; immutable old snapshots retain their historical results.

On 2026-11-01, Per explicitly approved this narrow source/applicability rule after
seeing the linked selector, the fork's limitation, the local saved flag and the
exact artifact matches. That approval was suspended after the subsequent
applicability challenge; it does not approve v2 or establish game compatibility.
DATA_H50I7ULR_END

## Space Marine 2 — retained script identity and four-file selection extension
- source: docs/space-marine-2.md

DATA_rzjBL6mt_START
The selected runner's `version` file supplies a strictly parsed family/version
label. It does not establish a source revision. The bounded `proton` entry script
must additionally match the reference size and full SHA-256 before
`facts.runner_script` records a source revision. This identifies that script, not
every file in the runner's source tree. `facts.runner.revision` stays absent.

Four additional static-worker selections cover `d3d12.dll` and `d3d12core.dll` in
both `i386-windows` and `x86_64-windows` under
`files/lib/wine/vkd3d-low-latency`. Every file must match its reference's full
SHA-256, byte size, PE architecture and unique collection role. An incomplete,
changed, duplicate or custom set does not match. Collection keeps the existing
guard, no-follow opens, isolated parser/hash workers and time limits. The maximum
selection count is now 36 (the existing 32 plus four reference-gated files).

The result is `facts.bundled_low_latency`, with `binary_inspection` provenance;
it never identifies the effective prefix copy or claims that the game used it.
DATA_rzjBL6mt_END

## Space Marine 2 — saved Boolean collection without inferred integration
- source: docs/space-marine-2.md

DATA_7eNbbh4J_START
For Steam app `2183900` (native or Flatpak Steam), the collector uses the selected
prefix's known `%LOCALAPPDATA%/Saber/Space Marine 2/storage/user` location. Exactly
one numeric account directory must exist, and its membership is rechecked after
the read. Account IDs and private paths are not exported. Multiple accounts,
symlinks and read/parse failures withhold the fact.

Only `MainLocal/config/platform_usr_settings.cfg` is read. The accepted JSON
shape is `PlatformUserSettings.Video`, `json_version = 2`, with
`frameGenerationRef` containing `json_version = 1` and a Boolean `flag`.
Duplicate keys, future versions, strings instead of Booleans and malformed JSON
are rejected. A missing or null reference is not interpreted as disabled.
Other values, including account data and unrelated preferences, are discarded.

`features.saved_frame_generation_enabled` records that saved on/off declaration
with `game_config` provenance. It does not invent a DLSS/FSR variant, graphics API,
selected GPU, active account or runtime state. The withdrawn v1 rule incorrectly
treated that flag and the included artifacts as sufficient for game-specific advice.
The v2 candidate requires API and integration evidence and remains unreviewed.

The binary `.cfg` files remain outside this collector. The initial diagnostic
established that this separate JSON file contains the required setting; it did
not decode or change the binary files.
DATA_7eNbbh4J_END

## Space Marine 2 — history and withdrawal verification
- source: docs/space-marine-2.md

DATA_k3NfHdCX_START
The three new fact fields are optional and omitted when absent, preserving earlier
captures' canonical bytes and IDs. Reassessment can use these captured facts
offline. Current reassessment withholds the withdrawn advice, including for old
captures containing its original triggers. Non-completed guards withhold actionable
advice in both automatic assessment and later snapshot reassessment.

Catalog 0.2.1 was checked through the normal `discover` → `analyze` workflow on
the local Space Marine 2 installation, in both text and JSON. Both guards completed.
The saved enabled flag, exact S002 entry script and exact S003 alternate-component
set remained collected; static inspection returned **30/31** usable results.
All four settings rules were draft with `insufficient_basis`; the replacement was
v2 with `rule_unreviewed`. The quoted action and recommendations header were absent.

Both existing local snapshots reassessed in text and JSON with catalog 0.2.1 and
no actionable recommendation. These older captures predate v1 advice; a separate
regression reconstructs a historical v1 result and verifies that reassessment
withdraws it while preserving the original canonical bytes. All application-owned
config/data/state file contents, modes and modification times were preserved in
the local check, including the snapshots and three personal registrations.

`python3 scripts/validate.py --group code` passed: **134 Rust/schema tests**,
text/JSON goldens, formatting, strict Clippy, rustdoc, 18 settings CLI scenarios,
guarded inspection/collection lifecycle checks and unprivileged/offline checks.
These checks verify the withdrawal and software behavior. They establish no
gameplay compatibility result or useful tuning recommendation.
DATA_k3NfHdCX_END

## Source register — research is not recommendation approval
- source: docs/sources.md

DATA_AVnSSaRU_START
Updated: 2026-11-01. This register records research, not completed human rule
review. **No rule is currently approved for recommendations.** Store facts and
references; do not import third-party prose or implementation code into the catalog.

| ID | Pinned source / location | Finding and remaining work |
| --- | --- | --- |
| S001 | [Valve Proton README](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/README.md#L293-L321), commit `bc896217ffcd67f892f952b010f898fe7bd0f0a1` | `STEAM_COMPAT_CONFIG`, explicit environment overrides, unspecified values and `PROTON_USE_WINED3D`; human rule review pending |
| S002 | [Proton-CachyOS runner](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton#L1214-L1218), commit `26827b131c93a1ef9e29f27e0260f1051fccbff5`; environment mapping near line 2036 | Tag `cachyos-11.0-20261015-slr` resolved through its annotated tag; selector requires the compatibility flag and component directory; human rule review pending |
| S003 | [Low-latency fork README](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md#L5-L70), commit `f4e0518cdd35fee0629e25367422bcbc17cbc122` | Reflex/waitable-swapchain alternatives, separate offset tuning and frame-generation limitation; variant-specific scope still needs review; do not infer inactivity from a missing log line |
| S004 | [Faugus 2.5.4 paths](https://github.com/Faugus/faugus-launcher/blob/bc87d336bb76804c1d747e95a33274e67058be23/faugus/path_manager.py), commit `bc87d336bb76804c1d747e95a33274e67058be23` | XDG config/data/state paths and migration side effects at module import; inspect as text only |
| S005 | [Faugus 2.5.5 paths](https://github.com/Faugus/faugus-launcher/blob/e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb/faugus/path_manager.py), commit `e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb` | Same relevant config, environment, game and running-state paths as 2.5.4 |
| S006 | [Faugus game loading](https://github.com/Faugus/faugus-launcher/blob/bc87d336bb76804c1d747e95a33274e67058be23/faugus/launcher.py#L3947-L3953) | Empty-list baseline plus selected game-record fields; Phase 3 also researches runner/config semantics below |

Phase 1 rechecked S001's documented override behavior, S002's component-directory
selection condition and environment mapping, and S003's offset range/default and
integration/frame-generation limitations. This remains agent research, not human
approval. Production rules still have no review record. The corresponding
metadata is bundled in `data/settings/catalog.toml`; original facts and references
are used without copying third-party implementation code.
DATA_AVnSSaRU_END

## Source register — parser, process, schema and storage references
- source: docs/sources.md

DATA_U3hQOgKX_START
| S007 | [object 0.40.0](https://docs.rs/object/0.40.0/object/read/pe/index.html) and downloaded crate source | MIT OR Apache-2.0; tested headers/sections/exports/resources; `ReadCache` retains exact-range allocations and needs external bounds; its high-level import iterator assumes names share a section, so normal imports now use independently bounded per-RVA reads through its typed records; no high-level version-info decoder found in inspected source |
| S008 | [pelite 0.10.0](https://docs.rs/pelite/0.10.0/pelite/resources/version_info/index.html) and downloaded crate source | MIT; tested version strings/fixed info and imports; export lookup rejected the generated fixtures with `Misaligned` |
| S009 | [proc_pid_status(5)](https://man7.org/linux/man-pages/man5/proc_pid_status.5.html), man-pages 6.19 | `Uid:` ordering and capabilities; supports checking real UID and empty `CapEff` |
| S010 | [inotify(7)](https://man7.org/linux/man-pages/man7/inotify.7.html), man-pages 6.19 | No originating PID, self-generated events, queue overflow and pseudo-filesystem limitations; unsuitable as sole start detector |
| S011 | [clap 4.6.7](https://docs.rs/clap/4.6.7/clap/) | MIT OR Apache-2.0; production CLI dependency locked in Cargo.lock; help/version behavior tested |
| S012 | [schemars 1.2.3](https://docs.rs/schemars/1.2.3/schemars/) and [serde 1.0.229](https://docs.rs/serde/1.0.229/serde/) | Typed serialization and draft-2020-12 schema generation; checked-in schema/golden contract tests; embedded snapshot report definitions omit standalone `$id` values so references remain rooted in the enclosing schema |
| S013 | [jsonschema 0.60.2](https://docs.rs/jsonschema/0.60.2/jsonschema/) | Development-only schema validation; default features disabled, including external reference retrieval |
| S014 | [rustix 1.1.6](https://docs.rs/rustix/1.1.6/rustix/fs/index.html) and downloaded crate source | Safe descriptor-relative storage/collection; process limits, parent-death signal, wait-without-reaping and group termination; history uses `renameat_with` / `RenameFlags::NOREPLACE` for atomic create-only publication and `renameat` for separate mutable marks |
| S015 | [Microsoft PE format](https://learn.microsoft.com/en-us/windows/win32/debug/pe-format), page source revision `55e845e9f3a6a3261f59a2f460f61edc25ffcdd5` (2026-09-10) | PE32/PE32+, section/RVA mapping, import/export and three-level resource tables; data fixtures constructed from format facts |
| S016 | [VS_VERSIONINFO](https://learn.microsoft.com/en-us/windows/win32/menurc/vs-versioninfo), source revision `310582d9354eaaa9e3619f382f597e966cc65580`; [VS_FIXEDFILEINFO](https://learn.microsoft.com/en-us/windows/win32/api/verrsrc/ns-verrsrc-vs_fixedfileinfo), source revision `9267262487657894a8af112d7165006fed5035a7` | Revisions reported by page metadata; binary length, UTF-16 key, DWORD alignment, fixed signature and numeric versions; arbitrary strings discarded |
| S017 | [proc_pid_stat(5)](https://man7.org/linux/man-pages/man5/proc_pid_stat.5.html) and [PR_SET_PDEATHSIG(2const)](https://man7.org/linux/man-pages/man2/PR_SET_PDEATHSIG.2const.html), man-pages 6.19 | Start time is field 22; parent-death signal is thread-parent based, not retroactive and cleared on fork; worker checks expected parent PID/start time after installing signal |
| S018 | [rusqlite 0.40.2](https://github.com/rusqlite/rusqlite/blob/v0.40.2/src/serialize.rs), downloaded `libsqlite3-sys 0.38.2` / SQLite 3.53.2 | MIT bindings and bundled public-domain SQLite; safe read-only in-memory deserialization, per-connection limits and progress callbacks; default extension-loading features disabled; never given launcher paths |

Faugus and runner sources are read to understand behavior and formats, not copied
or translated into this MIT project. Synthetic fixtures contain invented values.
Parser crate versions were obtained from crates.io and tested as separate temporary
probe dependencies. Phase 2 selects object 0.40.0 with only PE/core/std reading
features; pelite remains probe-only. The fixed numeric version decoder is bounded
and independently implemented from the format documentation, without string copying.
The large-file follow-up rechecked the pinned crate's `ReadRef`, `ReadCache` and
import-section limitations. Its convenience import iterator also traverses delay
imports, contrary to our documented normal-import-only scope; the new path
explicitly traverses only the normal directory. Normal import descriptor/thunk traversal uses S015's
format facts and object record types, with independent RVA resolution for each
name/table, IAT fallback and ordinal imports; arbitrary names remain private.
DATA_U3hQOgKX_END

## Source register — stated verification backlog
- source: docs/sources.md

DATA_Reglso0S_START
- Pin the Steam client/build and corroborate VDF/ACF semantics, precedence and
  update behavior beyond the locally observed key names.
- Verify real launch-chain identification from allowlisted metadata for all four
  launchers. Synthetic processes are not proof of real launcher coverage.
- Expand MangoHud/Gamescope/protonfixes coverage and verify actual wrapper
  participation before treating declarations as effective settings.
- Review PCGamingWiki/ProtonDB source terms before incorporating their facts;
  no content from them is bundled now.

Human review records will identify the reviewer, date, source IDs and exact rule
scope. Updating a source revision requires rechecking the associated rules.
DATA_Reglso0S_END

## Source register — researched collection formats
- source: docs/sources.md

DATA_kGu7cQll_START
These IDs accompany automatic reports independently of the recommendation-rule
catalog. They document researched formats, not human approval or detected builds.
Sources were consulted as format references; no upstream implementation was copied.

| ID | Version/pin | Scope |
| --- | --- | --- |
| C001 | [Protontricks 1.13.0](https://github.com/Matoking/protontricks/blob/aa8f1b1337e9c2c1bbd79f1d1d1537d22374036e/src/protontricks/steam.py), same-pin `util.py` | Steam paths, v28/v29 appinfo container, app/Deck/global/legacy/stable mapping priority, custom descriptors and built-in aliases; global mapping alone is insufficient |
| C002 | [Faugus 2.5.4 runner](https://github.com/Faugus/faugus-launcher/blob/bc87d336bb76804c1d747e95a33274e67058be23/faugus/runner.py), same-pin `path_manager.py`, `config_manager.py`, `utils.py`, `launcher.py` | Game records, environment array, per-game launch assignments, global runner inheritance, explicit prefix and system SLR path |
| C003 | [Faugus 2.5.5 runner](https://github.com/Faugus/faugus-launcher/blob/e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb/faugus/runner.py) | Compared relevant fields with 2.5.4; same limited fixture contracts |
| C004 | [Lutris 0.5.22](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/config.py), same-pin `settings.py`, `util/settings.py`, `database/{games,schema,categories}.py`, `gui/lutriswindow.py` | System → runner → game precedence and per-key environment merge; installed library rows link names to `configpath`; `.hidden` category excludes entries from the normal UI; legacy-config/data fallback and `pga_path`; bounded in-memory identity projection plus mapping-only YAML |
| C005 | [Heroic 2.22.4](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/blob/59fd6cc39418415dec5c99339d63fd4d62f1d584/src/backend/game_config.ts), same-pin `config.ts`, `constants/paths.ts`, Legendary constants/library and common types | Versioned app-key configuration, global `defaultSettings`, shallow overrides, Legendary index paths; only Epic subset implemented |
| C006 | [GOverlay 1.9.4](https://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/bgmod.lpr) | Wrapper-relative/global config paths, `[Env]` gating/exception behavior; recognized configured chains do not prove runtime participation or installed build |
| C007 | [Unreal Engine UGameUserSettings, 5.6 API](https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Runtime/Engine/UGameUserSettings?application_version=5.6) | VSync/frame-rate-limit config declarations; no effective hierarchy or custom game-class inference |
| C008 | [ValvePython VDF 3.4](https://github.com/ValvePython/vdf/blob/v3.4/vdf/__init__.py) | Binary KeyValues tag constants and terminators; independently implemented bounded decoder, no dependency or copied implementation |
| C009 | [Valve Steam Runtime README](https://github.com/ValveSoftware/steam-runtime/blob/63a2b0050a4466a92b5c314eef1e0de93c5f53f4/README.md), commit `63a2b0050a4466a92b5c314eef1e0de93c5f53f4` | Native-game runtimes versus Proton dependencies; Scout/Soldier/Sniper/Steam Runtime 4 app IDs; generations are not interchangeable upgrades; exact installed runtime build remains unknown |
| C010 | [ArchWiki Steam launch options](https://wiki.archlinux.org/index.php?title=Steam&oldid=887938#Launch_options), revision `887938`, checked through the MediaWiki revision API | Options without `%command%` are appended arguments; the marker allows command substitution/wrappers; implementation accepts literals only and performs no shell evaluation |
| C011 | [Valve Proton compatibility-tool template](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/compatibilitytool.vdf.template), commit `bc896217ffcd67f892f952b010f898fe7bd0f0a1` | `from_oslist`/`to_oslist` distinguish configured Windows-to-Linux compatibility; read alongside the selected custom tool path; no platform inference from runtime dependency alone |

The DXVK/MangoHud scalar readers only report file declarations; version-specific
defaults, units, precedence and effects are not used for advice. Native/Flatpak
paths and all documented subsets are fixture-tested; real launcher chains and
installed launcher builds remain unverified.
DATA_kGu7cQll_END

## Source register — DXVK-NVAPI release evidence, not upgrade advice
- source: docs/sources.md

DATA_8xmnspQd_START
These facts are embedded in `data/components/dxvk-nvapi.toml`, with an independent
version/hash. They provide informational context and artifact identity, not human
approval of recommendation rules. Only original factual metadata is retained.

| ID | Version/pin | Scope |
| --- | --- | --- |
| N001 | [DXVK-NVAPI 0.9.3 release](https://github.com/jp7677/dxvk-nvapi/releases/tag/v0.9.3), source commit `9c0f214cb66b543ed6604ef04c29fde98832dc77` | Published 2026-10-30; OMM needs VKD3D-Proton 3.1+ and `VK_KHR_opacity_micromap`; layer-free Vulkan Reflex; driver context R615+; official archive fingerprint |
| N002 | [0.9.3 README](https://github.com/jp7677/dxvk-nvapi/blob/9c0f214cb66b543ed6604ef04c29fde98832dc77/README.md) | Layer-free Reflex additionally needs winevulkan 1.4.357+, `VK_NV_low_latency` rev 2 and application enablement (RDR2 caveat); alternative layer uses `VK_NV_low_latency2`; modern NVAPI paths and environment semantics |
| N003 | [DXVK-NVAPI 0.9.2 release](https://github.com/jp7677/dxvk-nvapi/releases/tag/v0.9.2), source commit `f9fdf268e888d17ae9875a4f01908164ff05f740` | Published 2026-05-12; official archive fingerprint for identifying older included copies |
| N004 | [Valve Proton source](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/proton) | `arch_pe_dir` layouts; component prefix copies; NVAPI environment rewrites show why launcher declarations do not establish effective values |

The 0.9.3 annotated tag object is `158df97a071dc8b9cdba6a8feceb5c90bc27bd6f`;
the pinned revision above is its resolved commit. Archive SHA-256 values checked
against the GitHub release API's published digests:

- 0.9.3: `284033c38e463ba31d40466d650d0c411df6f64bbf8ed3d19c9ca0cadf31dfd3`
- 0.9.2: `60c284223530d643c446c263f1e1a96c6de7b5ff21796219646da734d97a70d6`

Member hashes/sizes/architectures are recorded in the catalog. Research downloads
were held outside the repository; neither the DLLs nor upstream probes were run.
The CLI never downloads references. R610/R615 driver-setting additions, VRAM
reporting, crash/race fixes and ARM64 builds are release changes, not evidence that
a particular game benefits or that an automatic upgrade is appropriate.
DATA_8xmnspQd_END
