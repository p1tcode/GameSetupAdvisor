# Space Marine 2: collected facts and withdrawn recommendation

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
