# Phase 3: automatic collection contract

Implemented 2026-10-31 within the scope below. Normal workflow: `discover` → `analyze GAME` → one
assessment. Manual registration remains an optional fallback; missing facts are
coverage gaps, never required form fields.

## Discovery exception approved by the user

On 2026-10-31 the user approved reading launcher **identity/index metadata** before
a target is selected, including while games run. Discovery projects game IDs,
display names and installation/executable paths only. Mixed index/config files
are necessarily read as bytes but their settings are discarded during discovery.
Steam appinfo application types distinguish support tools from selectable games;
exact known support IDs provide a fallback when type metadata is missing. Support
tools have their own report list. Lutris records without a title use a labelled
fallback only for validated name-and-ten-digit-timestamp filenames.
No account credential files are read. Discovery does not inspect game binaries.

After selection, a single target guard covers configuration reads, system
collection, automatic binary selection and worker inspection. Settings are read
again under that guard. Discovery is not proof that the game is stopped. Unknown
process visibility blocks collection; detected startup aborts further work.

## Boundaries

- Integration policies are per native/Flatpak instance: `auto`, `enabled`,
  `disabled`. Disabled instances are not opened. Policies are stored only in the
  application's own private XDG configuration area.
- Read-only host access is bounded and shared by discovery, adapters and system
  collection. Known installation-root aliases may be resolved explicitly;
  descendant symlinks are refused. Account names, private paths, raw launch
  commands, arbitrary environment and unknown fields are not exported.
- Concurrently changed or replaced configuration is discarded. Lutris's database
  is read through the same bounded file boundary, then queried only as a read-only
  in-memory copy. SQLite never receives launcher paths or opens their databases;
  no journal, recovery or launcher/helper process is used.
- Installed, configured and running are distinct. PE references never establish
  the configured graphics API or actual feature use. Driver/module information
  and Vulkan manifest declarations are static observations, not runtime probes.
- The new automatic-assessment envelope contains the collected facts, provenance,
  static evidence and rule results together. Existing saved manual profiles are
  not overwritten and production advice remains human-review gated.

## Commands and policy persistence

After building, run from the repository directory. `GAME` is an exact public key
from discovery, not a path or bare store ID. Copy that key into the second command:

```sh
./target/debug/gsadvisor discover
./target/debug/gsadvisor analyze GAME
```

Add `--json` for structured output. The schemas are `schema --discovery` and
`schema --automatic`. `register`/`list`/`check`/`inspect` retain their manual
semantics. Discovery includes saved registrations; automatic analysis uses their
paths, not their saved declarations. Personal profiles remain independent.

`integrations` lists all eight launcher/type combinations. For example,
`integrations steam-flatpak disabled` disables that instance. `enabled` reports a
missing root; `auto` quietly skips one. Policies are a strict map stored in
`$XDG_CONFIG_HOME/gamesetupadvisor/integrations.json` (default `~/.config`). A
private mode-0600 temporary file, exclusive update lock, sync and atomic rename
avoid partial updates. Application-owned directory symlinks are refused; the
directory must be mode 0700. A crash can leave a lock; no stale lock is silently
removed. Policy changes never rewrite registrations or launcher configuration.

## Supported configuration scope

Version numbers below identify researched formats, **not detected launcher builds**.
Installed launcher build remains unknown. Unsupported explicit versions and
ambiguous sources are gaps, never guessed upgrades to coverage.

| Adapter | Discovery | Guarded configuration |
| --- | --- | --- |
| Steam, native/Flatpak | KeyValues1 `libraryfolders.vdf`, `appmanifest_*.acf`; numeric ID/build, title and install directory; appinfo v28/v29 type metadata | Account-consensus launch options, bounded literal wrapper chains, per-game/Deck/app/global/legacy/stable compatibility choice, custom descriptors and built-in aliases across libraries |
| Faugus 2.5.4/2.5.5, native/Flatpak | `games.json` IDs, titles and absolute executable paths | Global `envar.json` assignment array, overridden by literal game `launch_arguments`; game runner `Default` refers to global selection; explicit absolute runner or the pinned system CachyOS SLR location; prefix and MangoHud/GameMode declarations |
| Lutris 0.5.22, native/Flatpak | Installed `pga.db` library rows link names/config IDs to `games/*.yml`; YAML supplies executable/working directory | Revalidated library membership, then mapping-only YAML; `system.env` per-key merge system → runner → game for Wine/Linux records; explicit prefix/custom Wine path |
| Heroic 2.22.4, native/Flatpak | Legendary/Epic `legendaryConfig/legendary/installed.json` | `config.json/defaultSettings`, then `GamesConfig/<app>.json`; absent/v0 or v0.1 game config; shallow game overrides replace `enviromentOptions` arrays; explicit prefix/runner and MangoHud/GameMode declarations |

Recognized rule settings: `PROTON_USE_WINED3D`, `PROTON_VKD3D_LOWLATENCY`,
`VKD3D_LOW_LATENCY_OFFSET`, `STEAM_COMPAT_CONFIG`. Values retain source labels and
configuration-file hashes. Explicit absolute `WINEPREFIX`, `PROTONPATH`,
`DXVK_CONFIG_FILE` and `MANGOHUD_CONFIGFILE` paths are private inputs when the
literal grammar is supported. Arbitrary environment is discarded. The analyzer's
shell environment is not substituted for the launcher's inherited environment.

Steam compatibility precedence is explicit per-game mapping → Deck recommendation
(when os-release establishes a Steam Deck) → app mapping → global user mapping →
legacy mapping → stable alias. Native Linux apps without a higher-priority choice
do not inherit a global Proton default or an assumed Proton prefix. Missing or
malformed higher-priority evidence blocks fallback. The selected declaration and
whether its installation was found are separate fields. Ambiguous installations
are unresolved; an explicit `PROTONPATH` updates both the path and its provenance.

Literal chains support assignments, `env`, GameMode, MangoHud, a small Gamescope
option subset and quoted absolute or `./` game-relative `bgmod` paths. No shell,
PATH search or wrapper execution is involved. The report records syntax coverage
and wrapper order, not authenticated wrapper identity or runtime behavior.

Not collected: account credentials or arbitrary account choice, Faugus named/floating runner
resolution and path interpolation, Lutris runner defaults/full YAML, Heroic
GOG/Nile/sideload and generated defaults, scripts and arbitrary wrapper semantics.
An unsupported launch chain makes effective settings unclear, while independently
collected launcher runner/prefix declarations remain available and source-labelled.
Selected index identities are revalidated under the guard before configuration is
used; identity changes discard configuration and stop dependent collection.

Runner `version` labels and numeric PE versions are declarations, not authenticated
fork/commit identities. Runner/package labels never prove which prefix copy is
active. Component revisions and game-side low-latency integration remain unknown.

### Lutris library membership

Configuration files can outlive their library entries or belong to hidden games.
Discovery follows installed, non-hidden rows in the `games` table (`installed=1`,
`name`, `configpath`), excluding membership in Lutris's `.hidden` category through
`games_categories`/`categories`, instead of treating
every YAML file as a current game. Titles come from the library; equal titles are
not merged when they identify distinct installed configurations. Orphan YAML files
are neither opened nor removed. Missing linked configurations are reported.

Lutris selects the legacy XDG config directory when present, otherwise its XDG data
directory. The default index is `data/lutris/pga.db`; literal absolute `pga_path`
in `[lutris]` of `lutris.conf` is supported as an identity-only path projection.
ConfigParser interpolation, quoted paths and DEFAULT inheritance are unsupported.
Native and Flatpak roots follow the same rules.

Database copies are at most 16 MiB. Byte/file identity is checked by the host's
double-read boundary, with a further hash reread after projection. Visible
`-journal`, `-wal` or `-shm` sidecars, WAL-mode headers, concurrent changes,
unsupported schemas, generated columns and views prevent library use. SQLite is
read-only, defensive and in-memory, with extensions disabled, zero attachments,
1 MiB values, 64 KiB SQL and 65,536 VM-opcode limits, 128 columns, depth 32, a one-million-step
progress budget and a one-second progress deadline. At most 4,096 installed rows
are retained. This is a checked file copy, not live database transaction/recovery
support. Busy or unsupported indexes produce a coverage gap rather than promoting
orphan files. Only an absent index permits the labelled config-only fallback.
Membership and index-path selection are checked again under the selected-game
guard before reading game settings.

### Tools and game configuration

These are separately labelled declarations. Only the supported selected GOverlay
chain projects its allowlisted exports into configured launch facts:

- Game-root `dxvk.conf` or explicit absolute selection: unsectioned
  `dxgi.maxFrameLatency`, `d3d9.maxFrameLatency`, `dxgi.syncInterval`,
  `dxgi.maxFrameRate` scalars.
- GOverlay 1.9.4 `bgmod.conf` beside the configured wrapper; a wrapper in a `bgmod`
  directory uses sibling `gameconfig/global`. `[Env]` rule-setting exports require
  `GOVERLAY_TWEAKS=1`; `MANGOHUD_CONFIGFILE` is read regardless of that gate. The
  upstream always-exported `DXIL_SPIRV_CONFIG` is outside our value allowlist.
  Nested literal `env` assignments override earlier wrapper exports. Unrelated
  wrapper controls/unknown variables are discarded. A game-root file without a
  selected wrapper remains only a separate file declaration. Wrapper self-updates,
  executable replacement, dynamic game detection and installed build are unknown.
- Explicit MangoHud configuration: `fps_limit`, `vsync`, `gl_vsync` scalar
  declarations; automatic global/per-executable search is not implemented.
- Small Unreal GameUserSettings subset: `Config/DefaultGameUserSettings.ini` and
  `Saved/Config/{Windows,WindowsNoEditor,Linux}/GameUserSettings.ini`, relative to
  the installation root. Only `[/Script/Engine.GameUserSettings]` `bUseVSync` and
  integral `FrameRateLimit` (0–1000) are retained. The exact source is labelled;
  default/saved declarations are not asserted to be the active profile. Custom
  classes, configuration hierarchy, packed files and prefix AppData are unknown.
  These are optional discovery locations, not engine identification: absent files
  do not create individual coverage gaps. Unreadable, unsafe, oversized, changed,
  cancelled or malformed reads still produce gaps. General game-settings coverage
  stays unknown even when no applicable configuration is found.

Graphics API, frame generation, Gamescope parameters and actual tool effectiveness
are not reliably established by this scope and stay unknown.

### System and automatic binary selection

System collection reads PCI/sysfs display-device vendor/device/driver, a module
version file where present, numeric kernel release, `XDG_SESSION_TYPE`, and
`/usr/share/vulkan/icd.d` API-version declarations. No helper/library is executed.
With multiple GPUs, the selected GPU remains unknown. Marketing names, Mesa
package/version and runtime Vulkan device capabilities are outside coverage.

Game search is deterministic and breadth-first: four directory levels, at most
256 directories / approximately 8,192 entries, 20 game binaries. Executables
and a fixed graphics/upscaler/wrapper DLL-name allowlist are candidates; imported
libraries are not recursively followed. The selected executable is first, then
NVAPI candidates, other executables and D3D12/other allowlisted components.
Prefix `system32`/`syswow64` and known Proton DXVK/VKD3D/NVAPI component directories
contribute at most six binaries per area. Candidates from both architectures are
gathered before truncation, prioritizing NVAPI then D3D12. Runner coverage includes
legacy `files/lib{,64}/wine/{dxvk,vkd3d-proton,nvapi}` and modern
`files/lib/wine/{dxvk,vkd3d-proton,nvapi}/{i386-windows,x86_64-windows}`.
Missing alternative layouts do not imply a wholly missing component directory
when another layout exists. Other errors and truncation remain explicit.
The total is at most 32. Every result has an anonymous slot, area, candidate
role, hash, numeric version and per-file issue. A filename role is not verified
component identity. Limits/skips are explicit.

Automatic reports now include offline DXVK-NVAPI identity and 0.9.3 release
context; see [the catalog contract](catalog.md#offline-dxvk-nvapi-release-reference).
This required section advances the automatic envelope to `schema_version: v2`
and `schemas/automatic-v2.json`. The historical v1 schema is retained; current
typed automatic-report readers reject v1 instead of guessing missing context.
Discovery, stored-fact, registration and explicit-inspection formats stay at v1.
`schema --automatic` emits the current v2 schema.

The shared configuration boundary admits at most 8,192 operations, 2 MiB/file
(16 MiB for Steam appinfo),
64 MiB aggregate read bytes (including rereads), and 4,096 entries/directory.
It checks a 60-second admission deadline. Bytes are read twice and file identity
is rechecked; changes discard the document. Directory identity is rechecked too.
JSON duplicate keys, excessive structure and unsupported YAML/VDF constructs
are rejected. Directory/file descendants cannot be symlinks. Known root aliases
are explicitly resolved, then reads are descriptor-relative and read-only.
Appinfo v28/v29 decoding has a 2 MiB selected-record ceiling, 65,536 records/keys,
depth 32, 262,144 nodes and 16 MiB decoded-text budget. The last bound prevents
v29 string-table expansion from multiplying memory without limit. Only requested
records are decoded; token/header fields are discarded. Duplicate IDs/keys,
truncation, invalid offsets/key indices and unknown versions fail closed.

Binary collection checks a separate 60-second admission deadline. Existing PE
workers retain their 1 GiB file ceiling, 64 MiB demand cache, five-second wall,
two-second CPU, 512 MiB address-space and bounded-output limits. Local filesystem
admission deadlines do not interrupt a blocked kernel filesystem operation.

## Verification

- Fixtures cover all eight launcher/type locations, both Faugus revisions,
  inheritance, unknown formats, duplicate keys, ambiguous Steam accounts, identity
  revalidation, disabled-instance non-access and NVIDIA/AMD/Intel system data.
- `scripts/check_collection.py` exercises discovery → analysis without file
  arguments, game/prefix/runner evidence, game configuration declarations,
  provenance/redaction, byte/metadata write boundaries, policy persistence and
  corrupt/symlink-policy refusal. Synthetic startup cancellation measured **111 ms**;
  an inotify check confirms no later automatic binary selection opens.
- Full validation passed: formatting, strict Clippy, 64 Rust/schema tests, rustdoc,
  18 manual CLI scenarios, existing inspection lifecycle tests, unprivileged checks
  both dependency/license checks and fuzz-target compilation. New schemas are regenerated by
  `scripts/generate_schemas.py` after a fresh binary build.
- The initial guarded local automatic run discovered **26 entries**, selected Space Marine 2,
  and collected **14 usable results from 15 attempts**, including the root/retail
  executables and XeSS. One executable was reported malformed. It detected AMD and
  NVIDIA GPUs; the unsupported launch chain and automatic runner choice remained
  unknown. Both personal registrations were preserved.

Real Steam/Faugus/Lutris/Heroic startup-chain coverage is still unverified. Runtime
use is not measured. Human source/applicability review remains required before
production recommendations; Phase 4 covers recommendations/history.

### Phase 3 follow-up

Regression fixtures cover v28/v29 parsing and limits, compatibility precedence,
native apps, built-in aliases and ambiguous installations, literal wrapper order,
GOverlay paths/export gates, title fallbacks and support-tool separation. The
automatic lifecycle script includes a quoted external GOverlay wrapper and global
Steam runner resolution. Text output uses prose and scalar values, distinguishes
unspecified from unknown, reports usable/attempted binaries and explains parser
rejection without declaring a file corrupt. JSON retains structured evidence.

The follow-up local check found **19 selectable entries**, **7 separate Steam
support tools** and **3 labelled Lutris filename fallbacks**. Space Marine 2's
quoted GOverlay chain and global Proton-CachyOS SLR installation resolved after
the higher-priority cache checks. The guarded assessment completed with **20 usable
binary results from 21 attempts**, including newly selected runner components;
one PE structure was rejected. All three personal registration files retained
their bytes and modification/change timestamps. An earlier concurrent run aborted;
its reason was not retained, so no cause or successful-collection claim is inferred
from that attempt. These are collection checks, not real game-start validation.

Follow-up validation passed: **77 Rust/schema tests**, formatting, strict Clippy,
rustdoc, 18 stored-setting CLI scenarios, automatic and inspection lifecycle/write
boundary checks, unprivileged checks and both dependency/license gates. Synthetic
automatic startup cancellation measured **113 ms**, with no later binary opened.

### Lutris visibility correction

The user's normal Lutris view showed Battle.net and one World Of Warcraft entry.
The database contained a second installed WoW entry in the `.hidden` category;
YAML-only discovery exposed it because it ignored library visibility. Discovery
now uses visible installed library membership and authoritative display names.
Local verification returned **18 selectable entries**, including exactly those
**2 Lutris entries**, with no Lutris coverage gaps. All eight checked library,
configuration and personal-registration files retained their bytes and mtime/ctime.
Full validation passed with **85 Rust/schema tests**, lifecycle/write-boundary
checks and both dependency/license checks; the fuzz target compiled with the new
locked dependency. Synthetic automatic cancellation measured **111 ms**.

### DXVK-NVAPI release-reference verification

Full validation passed with **92 Rust/schema tests**, strict Clippy, formatting,
rustdoc, 18 stored-setting CLI scenarios, inspection/automatic lifecycle checks
and both dependency/license gates. Automatic cancellation measured **112 ms**,
with no later file opened. Fixtures exercise modern runner layouts, both prefix
architectures under selection pressure, gated/source-labelled NVAPI declarations,
privacy, blocked collection and unreadable-versus-missing directories.

An isolated temporary registration containing all five verified official NVAPI
DLLs matched the expected 0.9.2/0.9.3 identities through the real guarded CLI and
PE workers, including ARM64X. Files retained their hashes and mtime/ctime; no DLL
or upstream probe was executed. Unit tests cover mixed copies, unknown/custom
hashes, numeric-version false positives and cancelled/incomplete evidence.

The guarded local Space Marine 2 assessment completed with **26 usable / 27
attempted** binaries: 15 game, six prefix and six runner candidates. Four NVAPI
copies (two prefix, two runner) were inspected but did not match the official
reference artifacts, so their versions remain unknown. No NVAPI environment
declarations were collected. The three checked personal registration files retained
their bytes and mtime/ctime. This validates collection and reference matching;
effective copies, runtime feature use and real launcher startup chains remain
unverified.
