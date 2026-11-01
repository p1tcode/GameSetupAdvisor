# Context

## Coverage and development-machine inventory
- source: docs/coverage.md

~~~~text
DATA_aqCUN08w_START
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
DATA_aqCUN08w_END
~~~~

## Development tooling — Network requirement corrected by ADR

The governing network requirement below takes precedence over the original DOC's offline-contract wording. It does not claim networking is already implemented. See ../INGEST-CONFLICTS.md, INFO.
- source: docs/decisions.md

~~~~text
DATA_ONypXow5_START
- Correct the earlier network requirement: the user explicitly said that
  network access was never a limitation they wanted and is acceptable when
  declared. This corrects the recorded requirement; it is not approval for
  telemetry or private configuration uploads.
- The user rejected an LLM-assisted core. The selected approach is deterministic,
  version-aware lookup and assessment, fully useful without an LLM. Optional AI
  belongs to a separately decided future feature.
- The user agreed to this direction. The
  [written design](superpowers/specs/2026-11-01-deterministic-advisor-design.md)
  records proposed implementation choices for separate approval. No product-code
  change or new recommendation approval is implied by this documentation update.
DATA_ONypXow5_END
~~~~

Original development notes, with the offline-contract wording superseded only as a governing product requirement:
- source: docs/development.md

~~~~text
DATA_5SbZlJlH_START
## Toolchain

The repository pins Rust 1.99.1, including Clippy, rustfmt, rust-analyzer and the
standard-library source component (`rust-src`). With rustup available, running
Cargo in the project installs missing pinned components. Explicit installation:

```sh
rustup component add --toolchain 1.99.1 rust-analyzer rust-src clippy rustfmt
cargo install cargo-deny --version 0.20.2 --locked
```

Run development tools as a normal user. Dependency installation and advisory
database refreshes can access the network; this is separate from the product's
offline runtime contract.

## Language server

Use the `rust-analyzer` executable on PATH, with the project root as the working
directory. The rustup proxy selects the version from `rust-toolchain.toml`.
To verify the selected server:

```sh
rust-analyzer --version
rustup which rust-analyzer
```

### Neovim

Use Neovim 0.11 or newer with `nvim-lspconfig`. The development machine uses
Neovim 0.12.6, native `vim.lsp.config` / `vim.lsp.enable`, and `nvim-cmp`.
Rust support is configured in the existing personal LSP configuration at
`~/.config/nvim/plugin/lsp.lua`:

```lua
vim.lsp.config('rust_analyzer', {
    cmd = { 'rust-analyzer' },
    capabilities = require('cmp_nvim_lsp').default_capabilities(),
    settings = {
        ['rust-analyzer'] = {
            checkOnSave = true,
            check = {
                command = 'clippy',
                allTargets = true,
                extraArgs = { '--locked', '--', '-D', 'warnings' },
            },
            cargo = { features = 'all' },
        },
    },
})
vim.lsp.enable('rust_analyzer')
```

`nvim-lspconfig` supplies Cargo workspace discovery and passes these settings to
rust-analyzer during initialization. The capabilities line integrates the existing
`nvim-cmp` completion setup; omit it in a profile that does not use that plugin.
The rustup-managed server is used instead of installing another server through
Mason. Each Cargo workspace supplies its own toolchain selection.

Existing `LspAttach` mappings and format-on-save apply to Rust too. In the
configured development profile: `K` shows hover information, `gd` jumps to a
definition, `gr` finds references, `gl` shows diagnostics, `<F2>` renames,
`<F3>` formats and `<F4>` opens code actions. Formatting requests use rustfmt.

Restart Neovim after updating the personal configuration, then open a Rust file
from the project root. Inspect the active server with:

```vim
:checkhealth vim.lsp
:lua print(vim.inspect(vim.lsp.get_clients({ bufnr = 0, name = 'rust_analyzer' })))
```

Run the shared checks from Neovim while its current directory is the project root:

```vim
:!cargo lint
:!cargo test-all
:terminal python3 scripts/validate.py
:terminal ./scripts/dev.sh
```

The personal configuration applies these Rust settings to this Neovim profile;
the project documents the setup without changing other contributors' editor files.

Reference: [rust-analyzer configuration](https://rust-analyzer.github.io/book/configuration.html),
[Neovim LSP configuration](https://neovim.io/doc/user/lsp.html#vim.lsp.config()),
checked 2026-10-31.

## Validation

For one command that validates and then launches the CLI:

```sh
./scripts/dev.sh
./scripts/dev.sh --version
```

The runner accepts CLI arguments directly (or after an optional `--`), defaults to
`--help`, and stops before launch if validation fails. It resolves the project
directory from its own location. For example, `./scripts/dev.sh check demo --json`
validates and assesses a registered game. The runner forwards exit code 3 for a
partial report; this is expected while the catalog's rules are draft.

To run validation on its own:

```sh
python3 scripts/validate.py
```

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

Cargo aliases are defined in `.cargo/config.toml`. Locked commands keep dependency
resolution consistent with `Cargo.lock`. The documentation alias alone retains
Cargo's ordinary warning behavior; the shared validator promotes rustdoc warnings
to errors.

CI splits the same script into `--group code` and `--group dependencies` jobs.
The code group also verifies the installed language-server executable. The default
local invocation runs both groups. Runtime smoke tests currently target host
debug binaries in the default `target/` directory, so run the gate without a
custom cross-compilation target or target-directory override.
DATA_5SbZlJlH_END
~~~~

## Phase 0 technical probes — Historical findings, not implementation backlog
- source: docs/probes.md

~~~~text
DATA_ZJfFUI6p_START
Performed: 2026-10-31. These probes inform decisions; they are not implemented
product capabilities or a substitute for Phase 2 integration tests.

## PE parsers

Temporary probe artifacts are under `/tmp/opencode/gamesetupadvisor-pe-probe/`.
Only the findings are part of the project. Minimal C and resource inputs were
written for the probe and compiled with Clang, lld-link and llvm-rc into synthetic
x86 and x64 DLLs. No game binary was read, loaded or executed.

The consumer imports `synthetic_provider` from a synthetic provider DLL, exports
`synthetic_feature`, and embeds fixed/string version information `1.2.3.4`.
The parsers read ordinary byte buffers, with no executable mapping.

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

## Process visibility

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

No command lines, environment values or process identities are stored in these
notes. The synthetic child was terminated and reaped by the probe.

Decision: retain `/proc` polling and the existing allowlist. Basic unreadable
identity fails closed; denied `exe`/`cwd` permits partial-insight classification
from the other signals. No `environ` access is justified by this probe.

The documentation comparison found that inotify cannot identify the originating
process and also observes the analyzer's own reads. It is not a replacement for
process polling. No privileged fanotify/netlink experiment was performed. Real
launcher-chain detection, start latency, worker termination deadlines and PID
namespace rejection remain Phase 2 validation work; 250 ms / 1 s are still proposed
targets, not measured guarantees.

## Configuration formats and local inventory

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

See `coverage.md` and `tests/fixtures/README.md` for inventory and fixture scope.

## Build and privilege checks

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
DATA_ZJfFUI6p_END
~~~~

## First real-setup advice preview — Draft, not approved or applied
- source: docs/advice-review.md

~~~~text
DATA_XiRLzlZ3_START
Date: 2026-11-01. **Draft proposals; not approved or applied.**

These actions were produced by `discover` → `analyze GAME --preview-advice` from
the local installations. The text below quotes the proposed action fields;
conditions, evidence and rollback are part of each proposal's scope.

## 1. CS2 — in-game low latency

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

## 2. CS2 — Proton-only declarations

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

## 3. Space Marine 2 — symptom-dependent upload-heap trial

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

## Candidate not triggered

`cachyos.legacy_nvapi_toggle` is implemented but did not match the local Space
Marine 2 capture: no `PROTON_ENABLE_NVAPI` declaration was collected there. It is
not part of these three real-setup proposals and remains pending separate review.

## Reproduce and verification

From the repository root, these game keys select discovered records:

```sh
./target/debug/gsadvisor analyze steam-native-730-55c4a05332ee --preview-advice
./target/debug/gsadvisor analyze steam-native-2183900-263fdf8bd55c --preview-advice
```

Add `--json` for structured output. All fresh local collection guards completed.
Normal assessment withheld draft actions; both existing snapshots reassessed
without inventing the newly added context. Application-owned config/data/state
file contents, modes and modification times were preserved.

The code-validation suite passed, followed by targeted populated-schema and
vendor-matching checks. Validation covers collection/matching/rendering, review
gates and history semantics; it does not validate gameplay performance.
DATA_XiRLzlZ3_END
~~~~

## Space Marine 2 — Collected facts and withdrawn recommendation
- source: docs/space-marine-2.md

~~~~text
DATA_UcvDLr13_START
## Current status — suspended in catalog 0.2.1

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

## Historical v1 decision — no longer active

With saved frame generation enabled and the exact supported CachyOS entry script
and alternate DLL set identified:

- No collected low-latency selector override: **keep the standard VKD3D path**;
  leave `PROTON_VKD3D_LOWLATENCY` unset, or explicitly set it to `0`.
- Explicit `0`: **keep it** while using that saved frame-generation configuration.
- Explicit `1` (including `STEAM_COMPAT_CONFIG=vkd3dlowlatency`): **change it to
  `PROTON_VKD3D_LOWLATENCY=0`** while using that saved configuration.

The stated reason was that the exact included alternate fork documents that frame
generation is unsupported. Treating this as applicable game compatibility advice
was not justified by the collected evidence. An omitted selector is not evidence
that inherited environment variables or runner scripts cannot supply an override.

The recommendation appeared near the top of automatic text reports and in
the structured `settings` array. The formerly reviewed rule was
`proton.vkd3d_low_latency.saved_frame_generation` v1. It is separate from the
three initial draft rules, which retain their original review status.

## Evidence collected automatically

### Runner entry script

The selected runner's `version` file supplies a strictly parsed family/version
label. It does not establish a source revision. The bounded `proton` entry script
must additionally match the reference size and full SHA-256 before
`facts.runner_script` records a source revision. This identifies that script, not
every file in the runner's source tree. `facts.runner.revision` stays absent.

### Included alternate DLL set

Four additional static-worker selections cover `d3d12.dll` and `d3d12core.dll` in
both `i386-windows` and `x86_64-windows` under
`files/lib/wine/vkd3d-low-latency`. Every file must match its reference's full
SHA-256, byte size, PE architecture and unique collection role. An incomplete,
changed, duplicate or custom set does not match. Collection keeps the existing
guard, no-follow opens, isolated parser/hash workers and time limits. The maximum
selection count is now 36 (the existing 32 plus four reference-gated files).

The result is `facts.bundled_low_latency`, with `binary_inspection` provenance;
it never identifies the effective prefix copy or claims that the game used it.

### Saved frame generation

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

## Pinned references and historical review

- S002: CachyOS Proton
  [`26827b131c93a1ef9e29f27e0260f1051fccbff5`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton),
  lines 1214–1218 (component selection), 1851–1858 and 2036 (explicit zero removes
  the selector). The release tree's `extras/vkd3d-low-latency` gitlink pins S003.
- S003: vkd3d-low-latency
  [`f4e0518cdd35fee0629e25367422bcbc17cbc122`](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md#L70),
  line 5 requires game-side Reflex or waitable DXGI swapchains; line 70 states:
  **“Frame Generation is currently not supported.”** These are separate requirements
  and limitations, not a Space Marine 2 compatibility result.
- The [maintainer's game-integration discussion](https://github.com/netborg-afps/vkd3d-low-latency/discussions/2)
  describes the Reflex and waitable-swapchain paths. The audit found no Space Marine 2
  result there; absence from that discussion does not prove lack of game support.
- Official `cachyos-11.0-20261015-slr` x86_64 release archive: 347,335,620 bytes,
  SHA-256 `35e16eab636724e3ed7aa8e2dbc33eb8e102e0c63bbc28b5a39af544c75d5bd3`.
  Its published digest was verified before reading the tar members. Archive
  members were read without extracting or executing them. The four DLL hashes
  and entry-script hash are in `data/settings/catalog.toml`; therefore catalog
  identity covers both rule metadata and artifact references. The application
  itself uses only embedded references and operates offline.

On 2026-11-01, Per explicitly approved this narrow source/applicability rule after
seeing the linked selector, the fork's limitation, the local saved flag and the
exact artifact matches. That approval was suspended after the subsequent
applicability challenge; it does not approve v2 or establish game compatibility.

## History and interrupted collection

The three new fact fields are optional and omitted when absent, preserving earlier
captures' canonical bytes and IDs. Reassessment can use these captured facts
offline. Current reassessment withholds the withdrawn advice, including for old
captures containing its original triggers. Non-completed guards withhold actionable
advice in both automatic assessment and later snapshot reassessment.

## Historical v1 application checks (2026-11-01)

Fresh `discover` → `analyze` runs in JSON and text produced **one `keep_default`
recommendation labelled `source_verified`** on the local Space Marine 2
installation. Collected inputs were the saved enabled flag, CachyOS
`11.0.20261015-slr`, the exact S002 entry script and all four matching S003 release
DLLs. Both guards completed. Static collection returned 30 usable files from 31
attempts, including all four newly selected alternate-component DLLs.

These runs demonstrated that real collected facts triggered the implemented
decision. The earlier claim that this met the useful-recommendation acceptance
criterion is withdrawn: they did not validate the game-specific applicability.

All validation checks passed: **128 Rust/schema tests**, formatting, strict Clippy,
rustdoc, the settings CLI matrix, guarded inspection/collection lifecycle checks,
unprivileged/offline checks and both dependency/license gates. Coverage includes
incomplete/mismatched DLL sets, duplicate artifacts, JSON format/version failures,
multiple/changing accounts, unsupported launch syntax and interrupted capture.

Both existing local snapshots loaded and reassessed under catalog 0.2.0 without
inventing missing evidence or advice. Their bytes, modes and timestamps and all
three personal registrations were preserved.

## Withdrawal verification (2026-11-01)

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
DATA_UcvDLr13_END
~~~~
