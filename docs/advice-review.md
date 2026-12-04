# Recommendation research and review

Updated 2026-12-02. The project owner delegates source-based recommendation review
and approval to the coding agent going forward; technical sign-off from the owner
is not required. Record the evidence, applicability, exclusions and exact change
before publication. Insufficient evidence still withholds advice.
Catalog 0.4.0 publishes thirty-three checks across Steam, Lutris, Heroic and Faugus launch settings, per-game Proton
settings (NTSync, Wayland, HDR, DLSS/FSR4/XeSS upgrades, local shader cache, WoW64, PipeWire and dead-flag detection),
CPU and power policy (CachyOS, Bazzite, Nobara), GPU selection, rendering, VKD3D descriptor heap, shader caches, DXVK 3.0 migrations and game-specific frame generation.
Their review records and exclusions are below.
Assess a game to see matching recommendations; open a card for conditions, sources
and undo steps. **Preview draft suggestions** reveals the remaining proposals.
Desktop and CLI share evaluation; neither applies changes. The Space Marine 2
upload-heap trial proposal has been removed: older opposing reports remain
background context, with no token change or gameplay comparison offered.

## Research conclusion

### Steam wrapper placement and Gamescope overlays, approved 2026-11-20

Steam passes launch options to the game unless the line includes `%command%`.
When a per-game line contains only `gamemoderun`, `mangohud` or `gamescope`
(optionally after `%command%`), show the correct placement if the user intended
to start that tool. Gamescope uses `gamescope -- %command%`. Keep deliberate
game arguments. The original line restores the prior setup.
[Valve launch options](https://partner.steamgames.com/doc/steamhardware/steamframe/loadgames?l=english) · [GameMode usage](https://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/README.md#requesting-gamemode) · [Gamescope examples](https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/README.md#examples)

When Steam requests both the standalone MangoHud wrapper and Gamescope, recommend
removing the wrapper and using Gamescope’s `--mangoapp` if the user wants the
overlay and has the helper. Preserve an existing `--mangoapp`, other Gamescope
options and game arguments. Restore the saved original line to undo. Both checks
require a fully read per-game Steam source and an understood command.
[MangoHud’s Gamescope instructions](https://github.com/flightlessmango/MangoHud/blob/992103e4fb744897826de04ea00a2f71e7018214/README.md#gamescope)

### Lutris and Cyberpunk 2077, approved 2026-11-19

The two stale PCI selector checks now cover native Lutris installations with an
indexed Wine or Linux runner, fully read profiles and a single per-game selector.
An unmatched vendor/device pair qualifies for removal when the user has retired
that adapter. The original assignment restores the selection. Evidence and source
revisions are recorded under K007 and K024 in the [catalog](../data/knowledge/advice.toml).

For Cyberpunk 2077, read the selected prefix’s per-user graphics menu selection.
When stock DLSS Frame Generation is saved on an identified AMD, Intel or GeForce
RTX 20/30 GPU, suggest **Off**. On GeForce RTX 40, suggest **2×** for a saved
multi-frame mode. Keep the previous menu choice for undo. A known replacement,
unknown GPU, ambiguous selection or missing settings file withholds the edit.
The collector recognizes the shipped version-152 menu keys. It uses a saved value
or the saved list’s own index/value mapping and ignores packaged defaults.
See [CD Projekt Red’s patch notes](https://www.cyberpunk.net/en/news/51296/patch-2-21),
[NVIDIA’s PCI IDs](https://download.nvidia.com/XFree86/Linux-x86_64/575.64/README/supportedchips.html)
and [NVIDIA’s multi-frame mode requirements](https://www.nvidia.com/en-us/geforce/news/dlss-4-5-dynamic-multi-frame-generation-6x-mode-released/).

### Per-game Proton defaults, approved 2026-11-19

For a Windows game, GSA checks the selected Steam launch settings, any active
GOverlay profile and the selected runner entry script. With a reviewed script
and no conflicting overrides, leave `PROTON_USE_WINED3D` and `PROTON_NO_FSYNC`
unset so Proton can apply its game profile. A per-game `=1` can be removed
when the specific workaround has ended. The renderer change also requires a
Direct3D 9–11 game and suitable Vulkan support. Remove a per-game `PROTON_LOG=1`
after troubleshooting is complete. Each edit identifies its source and undo.
K017–K018 and K022–K023 cover Valve scripts, and K003 covers CachyOS.
[Valve runtime settings](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/README.md#runtime-config-options) · [CachyOS entry script](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)

The VKD3D shader-cache check also covers the normal renderer choice for Cyberpunk
2077, Darktide and Space Marine 2. K019–K021 record their Windows Direct3D 12
requirements. GSA matches the installed script and four standard component files,
then checks for cache and renderer overrides. Leave `VKD3D_SHADER_CACHE_PATH`
unset, or remove a single per-game `=0` if disabling the cache was unintended.
Custom cache paths and application-managed pipeline libraries keep their policy.
Unidentified runners, unread sources and interrupted assessments provide no basis
for these new default decisions.
[VKD3D-Proton shader cache](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#shader-cache)

### Coverage and follow-up

The published checks now include source-scoped controller guidance beyond cleanup.
Broader renderer/driver compatibility and GPU-selection decisions remain unfinished.
Saved frame-cap configuration remains available; the dedicated FPS UI is paused.
References and exact pins are in the [source register](sources.md#recommendation-research-2026-11-06).

The collection audit and implementation status:

- [Pacing collection](../src/collection/pacing/collect.rs) retains MangoHud selectable
  caps, explicit file/environment precedence, `read_cfg`, initial cap override and
  candidate files; DXVK cap/latency controls retain file/inline order and anonymous
  executable sections. Referenced custom MangoHud preset sections retain their
  numeric controls separately; main declarations still take precedence. Private
  paths/section names are omitted. Built-in preset inheritance, active selection,
  installed versions and runtime use remain gaps.
- [Launch-chain collection](../src/collection/chain.rs) now retains supported Steam
  Gamescope foreground/background and refresh-dependent limit arguments, including
  repeats, nested invocations and `--mangoapp`. Desktop/CLI show configured values;
  installed version, runtime participation and other-launcher chains remain gaps.
- [System collection](../src/collection/system.rs) reads PCI/kernel-driver and ICD
  manifest information, with optional readable model names from the local PCI
  database. Names never activate advice. It does not establish the game's selected GPU, user-space
  driver, Vulkan features, display refresh rate or VRR state.
  [GPU configuration](../src/collection/graphics_config.rs) retains supported
  Mesa/NVIDIA/VKD3D and Vulkan-loader controls, ordered sources and disabled GOverlay values.
  Exact PCI-ID requests can be compared with the collected inventory; numeric
  indices are never mapped to PCI order. GLX selection stays separate from Vulkan.
- [Controller collection](../src/collection/controllers.rs) separates GameMode and
  `game-performance` requests, allowlisted daemon-name observations and literal
  GameMode `renice` declarations from distribution/system/user config files.
  Source-linked cards now show the highest explicit collected `renice` value and
  ananicy-cpp `apply_nice`/`rule_load` declarations. C028's README and startup code
  name different config files; both are retained as candidates without choosing
  the active file. Disabled controls and idle GameMode no longer produce the same
  possible-overlap message as two enabled, requested policies.
  The guarded process scan is bounded to 512 entries and exports no PID, path or
  arguments. Known service-cgroup candidates are checked first so a busy process
  table cannot exhaust the scan before those daemons. Membership is only a lookup
  hint ([kernel interface](https://www.kernel.org/doc/html/v6.7/admin-guide/cgroup-v2.html));
  unreadable executable links retain explicitly unverified name-only observations.
  Exact installed-filename ananicy rules and explicit type inheritance now supply
  per-game niceness. This does not establish service activation, runtime process
  selection, GameMode working-directory overrides or shared
  active policy ownership. See the reviewed conditional CPU guidance below.
  Power collection now retains explicit GameMode governor declarations, standard-path
  `game-performance` script identity and current CPU-policy driver/EPP context.
  falcond collection reads explicit global gates, selected-mode profiles and user
  field overrides, then matches installed filenames without exporting names or scripts.
  Generic Proton fallback, custom build paths and actual profile activation remain unknown.
- Explicit FPS comparisons remain supported by the CLI; the dedicated desktop
  overview and goal controls are paused. Selectable lists, candidate files, background caps and
  refresh divisors are excluded from goal comparisons. No input measures frame
  pacing or input latency. A deliberate cap is not an error.

## Findings that change the implementation

| Area | Researched conclusion | Product decision |
| --- | --- | --- |
| FPS limits | DXVK 3.0 removed `DXVK_FRAME_RATE`; current configuration retains other cap controls. [Release](https://github.com/doitsujin/dxvk/releases/tag/v3.0) | Identify the relevant DXVK build before offering a migration. Preserve the intended cap, including game-specific physics limits. |
| Latency controls | DXVK 3.1.1 documents different behavior for automatic, forced and disabled latency sleep, with game/driver and limiter dependencies. [Pinned configuration](https://github.com/doitsujin/dxvk/blob/b1a1c99ab52b687cf950d62c88bc2fa316b41663/dxvk.conf#L99-L136) | Collect these controls and their prerequisites. Do not recommend forcing low latency for every game. |
| Overlay and cap precedence | MangoHud environment settings can supersede files; cap values can be a selectable list. Its Gamescope integration uses mangoapp. [Pinned README](https://github.com/flightlessmango/MangoHud/blob/992103e4fb744897826de04ea00a2f71e7018214/README.md#gamescope) | Resolve configuration precedence and wrapper context before identifying a conflicting or ineffective cap. |
| GPU/driver compatibility | A Vulkan manifest's API version does not establish hardware capability. [Khronos](https://github.com/KhronosGroup/Vulkan-Loader/blob/f61c41f6b4c0a2fa3d2b900ab690febbf3235172/docs/LoaderDriverInterface.md#driver-manifest-file-format) | Match the selected device, user-space driver and required features. PCI identity and the kernel module alone are insufficient. |
| CPU/power policy | Intel's active `powersave` policy is not the generic fixed-low-frequency governor. GameMode can change several policies. [Kernel](https://docs.kernel.org/admin-guide/pm/intel_pstate.html#active-mode), [GameMode](https://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/README.md) | Require driver/mode/EPP, power source, current policy owner and user goal before proposing changes. |
| Competing CPU controllers | CachyOS warns about GameMode and ananicy-cpp both changing process niceness. Its `game-performance` wrapper delegates power-profile control. [Guide](https://wiki.cachyos.org/configuration/gaming/#do-not-combine-gamemode-and-ananicy-cpp), source R015 | Check shared policy ownership, not tool count. Separate installed, requested and active states; repeated requests to one GameMode daemon are not independent controllers. |
| Frame generation | AMD's current manual gives different input-frame-rate guidance for FG 3.1.6 and 4.0.2. [AMD](https://gpuopen.com/manuals/fsr_sdk/techniques/frame-interpolation-swap-chain/#minimum-framerate) | Match technology/version and documented prerequisites. GSA does not measure FPS or require a diagnostic session; a saved enabled flag cannot justify a universal on/off recommendation. |
| Shader-cache stutter | Mesa exposes explicit cache-disable controls, including legitimate debugging uses. [Mesa](https://docs.mesa3d.org/envvars.html#envvar-MESA_SHADER_CACHE_DISABLE) | A restoration candidate needs matching driver/configuration and confirmation that debugging is finished; do not prescribe routine cache deletion. |
| VRR, VSync, HDR and GPU offload | Controls depend on API, compositor, display and driver. NVIDIA's PRIME instructions explicitly distinguish Vulkan/EGL from GLX. [NVIDIA](https://download.nvidia.com/XFree86/Linux-x86_64/580.82.09/README/primerenderoffload.html) | Collect the display and rendering path first. Do not transplant X11/OpenGL settings into an unverified Wayland/Vulkan setup. |

## First implementation batch

These are decision specifications, not new published rules. Start by collecting
the required facts and displaying their provenance in the existing visual cards.

1. **Explain an unexpected FPS cap.** Show the configured game, MangoHud, Gamescope
   and graphics-layer limits together. Distinguish foreground/background limits,
   explicit overrides, selectable presets, defaults and unknown participation.
   The purpose is to find unwanted limits, not routinely recommend adding one.
   Establish whether the user wants maximum FPS or an intentional cap; the presence
   of a cap alone is not a misconfiguration. Preserve intentional limits unless
   the user's goal and applicable evidence support changing them.
   If the user wants 120 FPS but an applicable limiter is configured for 60, point
   to that control and explain the setting and a reversible change when supported. Do not assume the machine
   can reach 120, treat matching limits as conflicts, or remove a physics safeguard.
2. **Repair an intended cap that uses an obsolete DXVK control.** Require the user
   to explicitly want that cap, a supported identified DXVK build with the removed
   variable, and a positive literal value. A saved value alone does not establish
   intent; do not turn an ineffective old setting into a working cap for a user
   seeking maximum FPS. Preserve the chosen FPS in a supported limiter, after
   confirming its availability and precedence.
   Keep the original value for undo. Exclude older DXVK, unverified forks, unrelated
   renderers and ambiguous declarations. Never leave the game uncapped as an
   intermediate instruction. Evidence: R001–R003 in the source register.
3. **Review forced DXVK latency behavior.** Collect `dxvk.latencySleep` and
   `dxvk.disableNvLowLatency2` alongside relevant game/driver support and limiters.
   Compare the saved override with the documented automatic policy and relevant
   game/driver conditions. Preserve deliberate workarounds when applicability is
   uncertain; do not require gameplay measurements. Evidence: R002.
4. **Identify competing CPU-policy controllers.** Start with GameMode/ananicy-cpp
   priority overlap, GameMode/`game-performance` power-policy overlap and Nobara's
   documented falcond/GameMode incompatibility (R021). Resolve
   launcher inheritance, tool identity, applicable settings/rules and read-only
   service state without activating services. Distinguish process priority,
   scheduling/affinity and governor/EPP ownership. Report a documented conflict
   only with matching scope; otherwise show possible overlap or missing evidence.
   Recommend one owner for the affected control with a scoped action and undo;
   do not recommend globally disabling a service from wrapper names alone.
   Evidence: R007, R014–R015. Assessment remains pre-launch.

Frame-limit collection now uses structured source, value, scope and precedence
records for Gamescope, MangoHud and DXVK. The desktop and CLI share their projection;
old captures keep their canonical bytes. The MangoHud README and implementation at
C016 disagree on automatic file priority, so discovered files remain candidates.
Explicit missing/unsafe paths never silently fall back. Referenced custom preset
sections now retain numeric controls and inheritance markers as candidates. Their
values never replace ordinary file/environment declarations or enter FPS target
comparisons. First matching sections are used; unrelated sections and commands
are discarded. Next: exact component identity, active preset/built-in inheritance,
supported game-specific readers;
unreadable or unsupported game/display controls stay explicit gaps. Preserve
overridden declarations and unknown working-directory/container paths. Keep configured values distinct from confirmed runtime use; never take the
minimum of every discovered number as measured FPS. The desktop FPS comparison
panel remains paused. Optional
session logs can help answer a specific participation question. Collecting FPS or
latency measurements is outside the current milestone; runtime investigation must
not block configuration guidance supported by the available facts and sources.

The first batch needs focused collection tests for override ordering, duplicate
or malformed inputs, absent tools, native games, unknown component versions,
foreground/background caps, inactive controllers, same-daemon requests, nonoverlapping
policies and interrupted collection. Existing snapshots must
keep their meaning. Missing facts produce a named evidence gap, not a guessed value.

## Wiki and known-issue research

Use distro guides to discover checks, then verify each claim against the matching
component documentation, release or maintainer-confirmed issue. CachyOS, Bazzite
and Nobara describe different supported setups; distro/image version and launcher
packaging are prerequisites, not interchangeable defaults. ArchWiki and ProtonDB
are discovery leads requiring upstream corroboration. No community text is bundled.
The first batch above stays first; this pass adds the following follow-up candidates:

| Candidate | Evidence needed before recommending a change |
| --- | --- |
| Unavailable or unsupported launch wrapper | Bazzite documents `gamemoderun` as unsupported. Identify the image, actual wrapper availability and launcher/container context; distinguish a missing executable from an unsupported but installed setup. R020. |
| Unsupported GE-Proton launch or missing game-fix identity | GE documents Steam/umu execution; umu selects fixes using game/store identity. Establish the actual launch route and a matching required fix before flagging an omitted/wrong identity. An installed launcher name or default GAMEID alone is insufficient. R017–R018. |
| Runtime or overlay resource mismatch | Valve documents runtime generations, restart requirements after certain migrations and vkBasalt shader paths hidden by containers. Match selected runtime, package context, symptom and resource visibility; do not infer breakage merely from Flatpak or NTFS presence. R016. |
| A known issue or retired workaround for this game/build | Match AppID/store, game build, runner/build, renderer/driver and symptom to a specific upstream fix. Record affected/fixed ranges, source date and unresolved conditions; an open game-wide issue does not mean every setup is broken. R019. |

The C043 wrapper check now collects bounded host-file metadata for recognized
saved commands. Reviewer: Codex under delegated authority, 2026-11-18. Approved
as a neutral setup explanation only: an explicit missing path or absent execute
mode bits withholds complete setup verification and directs the user to that
game's saved wrapper path. Relative paths and bare names remain candidates.
Container paths, permissions, interpreters and actual command selection stay
unverified; this does not publish distro-specific removal advice or a chmod
recipe. Keep original launch options for comparison/undo. No tuning action is
published and no private paths or file contents are retained.

Proton already applies some game-specific options, and GE/umu includes automatic
fixes (S001, R017–R018). Check those before proposing another override. Valve's
changelog records an overlay restriction for Space Marine 2 under Proton 9.0-4
and a broader EAC EOS overlay fix under 10.0-1; this is evidence to investigate
version scope, not proof that every later Space Marine 2 build is fixed. The
game's tracker still contains reports covering different symptoms and environments.
The 11.0-2 notes also list a DXVK 2.7.1-based support branch: a newer Proton major
version does not establish DXVK 3.x or justify its removed-variable migration.
Anti-cheat support also needs the game's developer to enable the relevant integration;
its absence cannot be solved by recommending arbitrary launch flags (R022).

Known-issue cards should distinguish documented issue, conditional workaround,
fixed-in-version and unconfirmed report. Require explicit affected scope rather
than inferring that all earlier builds are broken or all newer builds are fixed.
Retain exact source revisions/comment links, review dates and recheck conditions;
stale or conflicting evidence withholds an action. Keep reviewed facts in the local
catalog initially; automatic web ingestion and private log uploads are not introduced.

## What earns a recommendation

- Evidence is the information and clues collected during an assessment, interpreted
  against researched documentation and known issues. Read existing configuration,
  component/version and system facts; do not require diagnostic runs or measurements.
- Personal impressions, anecdotal outcomes and history ratings never determine
  assessment, confidence or priority. Explicit goals express a preference, not proof.
- Record the concrete configuration issue, expected effect, exact source revision, supported
  game/API/component scope, trigger, exclusions, proposed action and undo.
- Matching configuration and reviewed technical sources can justify guidance
  without a benchmark or gameplay log. Explain the exact change, purpose and
  tradeoffs without promising an FPS or latency improvement.
- When collected clues do not establish runtime behavior, label that part as
  possible or unknown. Give independently supported configuration guidance with
  its conditions; do not turn uncertainty into a requirement for a gameplay capture.
- Automated tests verify collection, applicability, exclusions and presentation.
  Measuring gains, comparing frame-time distributions and building benchmark
  workflows are outside this milestone.
- Require a counterexample where advice is withheld, unchanged or reversed.
  Recheck applicability when the source, game, driver or component changes; withdraw
  stale rules instead of silently inheriting an earlier approval.

### Evidence before a problem label

Unknown, unreviewed, stale or contradictory evidence stays neutral. Red requires
an established problem in the collected setup and a reviewed, matching technical
basis. An unsupported parser input is a collection limit, not proof the command
fails. A duplicated declaration is not itself a broken feature. Current projections
do not assign high priority to either unresolved launch syntax or conflicting advice.

Explicit local Proton-log import now checks App ID and retains the file hash,
size/mtime, recognized component labels/build IDs, runner-label comparison and
separate waitable/Reflex call observations. Reads share assessment guard admission
and a full-file streaming reader (256 KiB chunks, 64 KiB lines, a separate
120-second import budget, and two matching hashes plus file identity checks).
CLI and desktop expose historical evidence; snapshot comparisons
classify it as coverage, not a current setup change. No evaluator consumes it as a
current fact. Ordinary `Proton:` diagnostics (C018 `log()`) are discarded rather
than mistaken for a second session. C020's optional `Inherited environment`
subsection is bounded, recognized only immediately after the main header, and
discarded without parsing its values as messages. Repeated headers remain rejected.
Import failures distinguish a game-ID mismatch from an unexpected header and show
a neutral reason and next step, not a game-setting recommendation.
Imports also retain known graphics DLL load names/types, runner-supplied NVAPI
labels, sleep/mode/marker outcomes and standard/software-pacer diagnostics.
Paths, pointers and process IDs are discarded. Mixed results stay neutral;
older imports retain their original coverage without requiring a new import.
Current Steam manifest builds and prefix/runner SHA-256/size/architecture comparisons
for D3D12, DXGI/D3D9–11 and NVAPI are visible separately. Imported component labels
now compare with the selected runner's reported source prefixes or exact release
tags; custom/modified labels and multiple labels remain explicit. Comparisons do
not approve a rule or identify the earlier session's game build
or loaded bytes; the runner can replace prefix files at launch.
Only if a separate runtime investigation is explicitly requested, verify historical game build,
installation/session identity, loaded DLL hashes, GPU/driver and the applicable
pacing path. This is not a prerequisite for ordinary configuration guidance.
File mtime is not session time;
matching runner labels are not matching binaries. Missing lines, truncated logs,
stale sessions and generic warnings cannot establish failure or measured benefit.
The C018 launcher defaults VKD3D to `warn` even with Proton logging, so ordinary
logs may omit activity counters. Standard VKD3D's C022
`VKD3D_SWAPCHAIN_DEBUG_LATENCY=1` adds mode and tagged-present statements; neither
proves successful driver calls. Never infer inactivity from missing messages.
The importer does not enable logging or launch the game.

For low latency, [S003's pinned README](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md#waitable-dxgi-swapchains-verification)
documents a waitable-swapchain activity counter; its Reflex path requires simulation
and present markers. A zero counter describes that path in the sampled session,
not all low-latency paths. GSA must not interpret the README's missing-line shortcut
as proof without validating logging, loaded build and session coverage. The
[maintainer's compatibility discussion](https://github.com/netborg-afps/vkd3d-low-latency/discussions/2)
is explicitly incomplete and warns that injected waitable swapchains need not
provide the intended input timing. The [Reflex verification discussion](https://github.com/netborg-afps/vkd3d-low-latency/discussions/3)
identifies an accepted sleep-mode call as evidence to inspect; this alone is not a
measured latency improvement. The resolved [DXVK-NVAPI investigation #323](https://github.com/jp7677/dxvk-nvapi/issues/323)
also recorded accepted Reflex calls without corresponding driver calls; verify
the applicable downstream path before claiming it works. C019 also returns OK for
unsupported marker types and suppresses repeated info results: accepted markers
do not establish the required sequence or per-frame activity. This historical
case does not establish a current failure or a Space Marine 2 issue.
[DXVK-NVAPI](https://github.com/jp7677/dxvk-nvapi#environment-variables)
documents logging controls and substantial trace overhead: diagnostic traces and
performance comparisons must be separate. These are research leads, not new rules.

The [C023 software-pacer fork](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/libs/vkd3d/swapchain.c)
bypasses standard `VK_NV_low_latency2` sleep/mode calls and omits the standard
mode diagnostic. Its `framepacer/framepacer.cpp` logs selected modes before
construction and missing calibrated-timestamp support. Neither proves successful
initialization or sustained pacing. NVIDIA driver calls
are therefore not a universal prerequisite. Keep software-pacer evidence separate
from standard driver translation; unidentified processes do not form a verified chain.

Cross-check exact versions against upstream code, release notes and confirmed
issues, including fixed versions and counterexamples. Wiki/ProtonDB reports guide
research; repeated reports are not independent verification. Recommend a change
only when its prerequisites, problem and remedy are established. Otherwise explain which applicability clue is missing. Feature presence, a
successful API call or an FPS plateau cannot establish a performance gain; the app
does not require the user to measure one.

Gameplay comparisons remain user-initiated. No games, overlays, benchmarks or
driver-setting tools were launched during this research. Keep future local result
imports bounded and private; no upload or background benchmarking is implied.

## Reviewed cleanup checks

Both checks offer configuration cleanup, with no promised FPS or latency gain.
The [pinned CachyOS entry script](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
was rechecked on 2026-11-05. Source identity and applicability remain visible in
individual findings.

| Check | Published behavior | Required condition and undo |
| --- | --- | --- |
| `cs2.native_proton_declarations` v1 | List collected Proton-only declarations for native CS2; propose removing those declarations from its per-game profile. | Confirm the wrapper does not use them independently. Keep shared profiles intact. Restore the original declarations if needed. |
| `cachyos.legacy_nvapi_toggle` v1 | For a Windows game using the exact supported CachyOS script, stop relying on `PROTON_ENABLE_NVAPI`; propose removing it from the game profile. | Confirm no wrapper consumes it. Do not substitute `PROTON_FORCE_NVAPI`. Restore the original declaration if needed. |

The second check can apply to Space Marine 2 or another Steam Windows game with
matching evidence. It is withheld when the exact runner script is unknown.

## Reviewed Mesa configuration checks

Accepted on 2026-11-16 by Codex under the owner's delegated review authority.
Mesa's [environment-variable reference](https://docs.mesa3d.org/envvars.html)
documents both controls: `true` disables the disk shader cache, and `false`
allows it; `LIBGL_ALWAYS_SOFTWARE=true` requests software rendering in Mesa's
OpenGL path. Stopping that request does not guarantee hardware rendering. The
retrieved HTML matches K007's recorded SHA-256; each approval pins that revision.
These are configuration decisions, not performance claims.

| Rule | Published conditional change | Conditions and undo |
| --- | --- | --- |
| `graphics.mesa_shader_cache` v1 | `MESA_SHADER_CACHE_DISABLE=true` → `false` in the last per-game source. | The game uses Mesa and disabling the disk cache was not intentional for debugging, storage policy or a workaround. Preserve Steam shader settings and existing caches. Restore `true` in the same source to undo. |
| `graphics.mesa_software_rendering` v1 | `LIBGL_ALWAYS_SOFTWARE=true` → `false` in the last per-game source. | The relevant path uses Mesa OpenGL and hardware rendering is intended. Preserve deliberate software rendering for remote use, debugging or driver workarounds. Restore `true` in the same source to undo. |

Both require an installed GPU with a Mesa-compatible kernel driver and resolved
literal configuration. That driver is an applicability clue, not proof of the
user-space renderer. Shared global profiles, unsupported values, ambiguous chains
and incomplete collection withhold actions. Missing/false overrides are not
flagged. The current assignment, conditional target and Mesa/OpenGL scope appear
on the card; More info contains the source, exclusions and undo steps. Synthetic
tests cover source order, disabled tweaks, shared profiles, unsupported values,
missing compatible hardware and interrupted collection. No gameplay capture or
measurement is required. Neither check establishes a broken setup or promises gains.

## Reviewed CPU-priority guidance

Reviewer: **Codex (source review delegated by project owner)**, 2026-11-17.
Decision: publish `cpu.gamemode_ananicy_priority` v1 as conditional guidance in
catalog 0.3.2. [K008 / GameMode](https://github.com/FeralInteractive/gamemode/tree/c54d6d4243b0dd0afcb49f2c9836d432da171a2b)
and [K009 / ananicy-cpp](https://gitlab.com/ananicy-cpp/ananicy-cpp/-/tree/3554447c1ca495478bd00e002078847dfd2205d6)
establish the saved controls and inheritance. CachyOS's warning motivates checking
the shared policy; it does not establish contention on every installation.

Require a supported Steam `gamemoderun` request, observed ananicy process name,
explicit enabled rule/niceness gates, positive GameMode `renice`, and different
ordinary-scheduler niceness in exact rules matching installed game filenames.
The match also needs a launcher-selected executable or a matching Steam App ID
annotation heading a contiguous rule block. Unassociated bundled installers remain
capture evidence and do not create game-priority cards or advice.
Both file inventories must complete; duplicate definitions, missing type gates,
unsupported syntax, realtime/idle schedulers and same-value targets produce no
removal recommendation. Private filenames and rule paths are not retained.

The proposed change removes only this game's `gamemoderun` launch wrapper, if
ananicy is the intended manager and the matching files represent a used game
process. Preserve `%command%` and other options; restore the original launch line
to undo. Do not disable a shared service. Daemon overrides, reload state, internal
GameMode clients and `GAMEMODERUNEXEC` remain explicit conditions. Removing the
wrapper gives up its other requested features. GameMode's unexpected-priority
check can prevent an adjustment, so neither priority oscillation nor lost FPS is
claimed. No gameplay measurement is requested. The published result is yellow and
conditional, never an established red problem.

**GOverlay follow-up review, 2026-11-18:** Codex approves v2 of the three
controller rules for catalog 0.3.6. K014 pins GOverlay's
`tweaks_md3.pas` (saved `[Config] gamemode=0/1`), `overlayunit.pas`
(`GetLaunchCommand`), `configkeys.pas` (`-- env gamemoderun`) and `bgmod.lpr`.
The checkbox controls generated launch text; `bgmod` does not read it as an
implicit GameMode request. `GetLaunchCommand` does not test the Tweaks gate.
Therefore a saved checkbox alone cannot enable any controller recommendation,
and switching Tweaks off cannot cancel a `gamemoderun` already saved in Steam.

When the selected **per-game** profile saves `gamemode=1` and native Steam has
exactly one supported `gamemoderun`, the existing conditional removal also explains
turning off that checkbox, saving and reconciling Steam's command. Preserve unrelated
options and `%command%`; restore both original states for undo. Shared/unknown
profile scopes keep the Steam-only edit and warn about later regenerated commands.
Zero or repeated wrappers, unsupported chains and non-native/non-Steam launches
cannot authorize these removal checks. Different checkbox/command states are a
neutral configuration comparison, not a recommendation to enable/disable GameMode,
proof of activation or two independent controllers. Installed GOverlay behavior
and internal/inherited clients remain unverified. Old captures without the optional
checkbox field retain their previous meaning and canonical bytes.

## Reviewed power-controller guidance

Reviewer: **Codex (source review delegated by project owner)**, 2026-11-17.
Decision: publish `cpu.gamemode_power_profile` and `cpu.gamemode_falcond` v1 in
catalog 0.3.5 as yellow, conditional guidance. Both require one explicit
`gamemoderun` request in a supported native Steam launch and remove only that
per-game wrapper when the other controller is intended. Preserve `%command%`,
all other options and the original line for undo. GameMode's other features,
custom hooks, `GAMEMODERUNEXEC` and internal clients are explicit tradeoffs.

The power-profile check requires `desiredgov=performance`, a `game-performance`
request, exact standard-path wrapper hash/size, an observed power-profile daemon
name and a complete Intel P-state/EPP inventory. K008/K011/K012 document the
different governor policies. AMD is excluded: the reviewed AMD driver also uses
`performance` for its performance profile. A current `powersave` label alone is
never a problem. PATH, backend identity, available performance profile, installed
implementation and daemon overrides remain conditions; no service is activated.

The falcond check requires an observed daemon name, explicit global power enablement,
a known profile mode, complete profile/game inventories and `performance_mode=true`
in every installed-file profile match. K013 explicitly discourages combining the
controllers. A filename match remains a clue: the user must intend falcond for the
game and the matching process must be used. User fields merge by case-insensitive
profile name, as the reviewed code specifies. Duplicate names, conflicting/disabled
values, unknown defaults, incomplete reads, unrelated profiles and the generic
Proton fallback do not authorize an action. The README differs from code on defaults
and precedence wording; GSA does not infer either. No scripts or private filenames
are retained, and no contention, failure or performance loss is claimed.

## Reviewed PCI-selector cleanup

Reviewer: **Codex (source review delegated by project owner)**, 2026-11-17.
Publish `graphics.stale_dri_prime` and `graphics.stale_mesa_device` v1 conditionally
in catalog 0.3.3. K007's saved HTML hash documents vendor/device selectors and their
normal selection policy. C033 documents the read-only PCI identity files.
The inference is limited to an obsolete selector: a completed, stable host PCI
inventory finds no matching ID, and the user no longer intends to use that card.

Require one resolved assignment in an isolated per-game source, a native launcher
installation and no other collected GPU/visibility selectors. Missing, truncated,
malformed or changed PCI reads; older captures lacking completeness; numeric/API
indices; PCI-address forms; unknown vendor IDs; duplicate assignments and shared
profiles cannot publish the removal. The manual step removes only the exact
assignment; undo restores it. Keep external GPUs to be reconnected and deliberate
temporary setups. Mesa/selection-layer applicability remains conditional; no
replacement device, active renderer, failure or measured benefit is inferred.

## Reviewed VKD3D cache override

Reviewer: **Codex (source review delegated by project owner)**, 2026-11-17.
Publish `graphics.vkd3d_shader_cache` v1 conditionally in catalog 0.3.4. K010
documents the special disable value `0`, custom cache paths and legitimate
application-managed pipeline libraries. K003 establishes the alternate-component
request. Require its enabled selector, exact entry-script identity and all four
matching alternate DLLs; runner version metadata alone is insufficient.

Offer removal of one resolved per-game `VKD3D_SHADER_CACHE_PATH=0` only if disabling
the component's cache was unintended and the game uses that D3D12 component.
Preserve workarounds, debugging/storage choices and application-managed caches.
Exclude shared profiles, repeated assignments, native/known non-D3D12 paths and
unrecognized `VKD3D_CONFIG` declarations. Custom directory values stay private and
never receive this action; redacted paths cannot establish duplicate equality.
Removal permits the normal cache policy; `1` would be a directory name, not an
enable value. Undo restores the exact disable assignment. No cache is deleted,
disk use may increase, and no stutter/FPS improvement is promised.

## Keep in preview

The low-latency setup projection independently verifies the collected entry-script
hash and all four alternate DLL hashes/sizes/architectures. It can confirm that a
literal request is recognized and the documented component is included; it cannot
approve the suspended game/FG rule or infer benefit. S002/S003 were rechecked on
2026-11-17. The pinned offset parser uses base-aware numeric conversion, so GSA now
withholds noncanonical spellings instead of normalizing them to a different decimal
assignment. The documented range/default is context, not an optimum or effective value.

- **CS2 low latency:** proposed Enabled (1), with a keep result when already set.
  [NVIDIA's guide](https://www.nvidia.com/en-us/geforce/news/counter-strike-2-released-featuring-nvidia-reflex/)
  was rechecked on 2026-11-05, but remains Windows-oriented. Native Linux menu and
  driver behavior need corroboration. Enabled + Boost is a priority tradeoff,
  not a broken configuration.
- **Space Marine 2 upload heaps:** older reports remain background context only.
  No token change or gameplay trial is proposed without a documented issue and
  remedy that applies to the collected setup.
  The 2026-11-18 C038 review distinguishes `descriptor_heap` (descriptor handling)
  from `no_upload_hvv` (upload-memory placement). The exact `VKD3D_CONFIG` card now
  leads with neutral token explanations and keeps the old reports in details.
  The same collection/provenance view works beyond Space Marine 2. No new action
  is approved; installed driver support and game applicability remain unestablished.

The machine-readable sources, exact rule scopes and historical case comparisons
live in [the advice catalog](../data/knowledge/advice.toml). Preview is withheld
for incomplete collection, missing prerequisites or a different catalog revision.
CLI review remains available through `gsadvisor analyze GAME_KEY --preview-advice`.

## Reviewed WineD3D / low-latency selection

Reviewer: **Codex (source review delegated by project owner)**, 2026-11-18.
Publish `graphics.wined3d_low_latency` v1 conditionally in catalog 0.3.7.
K003's exact entry script at `26827b131c93a1ef9e29f27e0260f1051fccbff5`
sets an empty VKD3D deployment list in the WineD3D branch (lines 1170–1177),
then selects the alternate directory without repopulating that list (1214–1230).
Its explicit `PROTON_USE_WINED3D=0` removes the compatibility flag and bypasses
the legacy fallback; nonempty text such as `false` is not a disabling value.
This is narrower and more precise than applying Valve README's D3D9–11 summary
to this custom runner. No third-party implementation is copied.

Require a completed supported native Steam/Windows assessment, explicit
`PROTON_USE_WINED3D=1` and `PROTON_VKD3D_LOWLATENCY=1`, the exact entry-script
identity/hash and all four matched alternate DLLs. The proposed numeric `0`
changes only one known per-game renderer assignment, if the D3D12 alternate path
is intended. Preserve intentional WineD3D workarounds and Vulkan compatibility
requirements; do not enable low latency by default. Shared profiles, repeated
assignments, other scripts, unsupported values, native Linux and known D3D11/Vulkan
game paths do not authorize it. Undo restores `1` in the same source.
Compatibility-flag-only requests are explained but do not acquire an edit action.
This finding is yellow/conditional; saved selection is not loaded-component proof
or a claim of failed gameplay or gains. Cache advice requiring an eligible
alternate selection is withheld while this renderer override blocks that path.

## Reviewed standard graphics artifacts and cache scope

Reviewer: **Codex (source review delegated by project owner)**, 2026-11-18.
Approve extending `graphics.vkd3d_shader_cache` to v2, conditionally, in catalog
0.3.8. The official CachyOS `11.0-20261015-slr` x86_64 archive was downloaded
again and matched SHA-256 `35e16eab636724e3ed7aa8e2dbc33eb8e102e0c63bbc28b5a39af544c75d5bd3`.
Streaming inspection without execution established full DLL hashes, sizes and
PE architectures for standard DXVK, VKD3D-Proton and DXVK-NVAPI. Their packaged
version records agree with S002's gitlinks; the references are in the settings
catalog. A file match identifies that packaged artifact, not reproducibility,
the entire runner, selected DLLs or a loaded renderer. Unmatched files stay neutral.

K004's pinned README, shader-cache and pipeline-library sections, explicitly
documents `VKD3D_SHADER_CACHE_PATH=0` and the application-managed alternative.
The additional eligible path requires all four standard VKD3D DLLs matching that
revision, the exact reviewed entry script, explicit `PROTON_VKD3D_LOWLATENCY=0`
and no collected WineD3D request or unresolved renderer selection. Preserve all
existing per-game, cache-intent, API and unknown-`VKD3D_CONFIG` exclusions. The
same conditional removal and undo apply; never replace the cache path with `1`.
Metadata alone, partial DLL matches and an unspecified alternate selector cannot
enable this standard-path recommendation. No new gameplay measurement is required.

## Reviewed Vulkan driver filters

Reviewer: **Codex (source review delegated by project owner)**, 2026-11-18.
Approve `graphics.vulkan_driver_filter` v1 conditionally in catalog 0.3.9.
Khronos Vulkan-Loader revision `71833aaa9d5c51329b898d82b2b0194f670c2ff6`,
`LoaderDriverInterface.md`, `LoaderInterfaceArchitecture.md` and `loader.c`
(driver-filter branch) establish case-insensitive manifest-name globs, disable
before select, and select exceptions. These controls require a loader built with
Vulkan headers 1.3.234 or later. Exclusive direct-driver loading bypasses them.

Only a resolved, single per-game `VK_LOADER_DRIVERS_DISABLE=*` declaration,
without any collected select-filter exception, can suggest removal. Scope it to
native Steam installations with an installed GPU and an intended Vulkan path
using the documented loader behavior. Keep deliberate debugging, isolation and
compatibility filters. Unknown select values, shared profiles, repeated disable
declarations, disabled gates and incomplete assessment withhold the action.
The card says “if disabling all drivers was unintended”; this is yellow advice,
not a claim that the game fails or the active loader was identified. Undo restores
the quoted assignment in the same source. Do not remove driver files or alter
other filters. Unknown inherited/later values remain an explicit condition.

Collect the driver-file override/addition controls as private path lists and
explain their documented precedence. Do not open arbitrary referenced driver
paths, infer a Vulkan version from a manifest or map API indices to PCI order.

## Reviewed Proton switch explanations

Reviewer: **Codex (source review delegated by project owner)**, 2026-11-18.
C039 supports exact saved-value display and conditional interpretation of the
reviewed script's explicit switch calls. An exact script hash/size, Windows launch
context and a resolved collected chain are required. Text `false` is never silently
converted to numeric `0`; alias precedence follows the script's fixed check order.
Unrecognized values are withheld, disabled GOverlay values remain saved-only, and
other runner revisions or unsupported switches stay neutral. Existing stronger
low-latency verification and published action conditions are preserved.

Approve these explanations and repeated-assignment cleanup only. Do not publish
default changes for synchronization, Wayland, HDR, NVAPI, memory workarounds or
upscaler replacement. Their appropriateness requires separate game/driver scope.
No new tuning action or knowledge-catalog revision follows from displaying them.

## Reviewed launcher precedence corrections

Reviewer: **Codex (source review delegated by project owner)**, 2026-11-18.
C040–C042 approve saved-profile explanations and correct Faugus's previously
reversed environment-file/launch-argument order. Preserve each declaration, show
the selected source and keep generated/inherited runtime environment separate.
Lutris checkbox and hook fields follow its normal cascade; Heroic's environment
array replaces rather than merges the global array. Missing/invalid input or an
interrupted assessment cannot establish precedence. Faugus/Lutris native routes
exclude Wine/PE inspection, without asserting which runtime or renderer is used.

This expands configuration visibility only. Saved-layer resolution does not mark
a non-Steam launch chain verified or activate version-dependent tuning advice.
Faugus `envar.json` is explicitly a shared global source and is excluded from
per-game change actions. Tool checkboxes are requests, not proof that multiple CPU
controllers run. No generic synchronization, runner-upgrade or tool-install action
is published by this batch.

### Lutris renderer selection

Reviewed and approved 2026-11-22 under delegated source review for catalog
0.3.14. An indexed native Lutris Wine profile can have **Enable DXVK** on while
its per-game environment explicitly sets `PROTON_USE_WINED3D=1`. Recommend
removing that one assignment only when DXVK is intended for a Direct3D 9–11
game. Undo restores the same assignment in the game's environment variables.
The rule requires a matching named Proton installation, a reviewed entry-script
hash, an executable umu candidate, GPU and Vulkan-manifest evidence. It excludes
shared or repeated assignments, unresolved hooks, explicit DLL overrides,
incompatible known renderers and missing evidence. The affected game title
plays no part in the decision. [Lutris environment construction](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/runner.py#L293),
[Wine graphics controls](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/wine.py#L1174-L1251),
[reviewed Proton sources K003, K017, K018, K022 and K023](../data/knowledge/advice.toml).

## Space Marine 2 frame generation and alternate pacing

Approved `space_marine_2.frame_generation_pacing` v1 for Steam App ID 2183900.
The saved game flag requests frame generation, the matched alternate fork documents
it as unsupported, and the verified CachyOS selector accepts numeric zero to
restore the standard D3D12 path. Show the change in the selected Steam launch
options or per-game GOverlay profile with its undo. Exclude shared profiles,
overlapping assignments, unresolved renderer selection and incomplete attempts.
[Runner selector](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton) · [Fork limitation](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md#status--limitations)

## Proactive Proton, Upscaler, Driver, DXVK, and Distro Rules (Catalog 0.4.0)

Reviewer: **Project owner (conversation approval)**, 2026-12-02.
Publish thirteen proactive and conflict checks (`proton.ntsync`, `proton.wayland`,
`proton.hdr_prerequisites`, `proton.dlss_upgrade`, `proton.fsr4_upgrade`, `proton.xess_upgrade`,
`proton.local_shader_cache`, `proton.wow64_and_laa`, `proton.pipewire`, `proton.unsupported_flag`,
`graphics.nvidia_shader_cache`, `graphics.obsolete_dxvk`, and `cpu.power_wrapper`) in catalog
0.4.0, backed by:

- **Universal `proton` script scanner:** Read-only scan of the selected runner's `proton` entry
  script for allowlisted `PROTON_*` variables (no Python execution), enabling automatic support
  and dead-flag detection across Valve Proton, Proton Experimental, CachyOS Proton and GE-Proton.
- **Read-only host & distro probes:** `/etc/os-release` (allowlisted `DistroFamily`),
  `/sys/class/misc/ntsync/dev`, `/sys/kernel/sched_ext/state`, and standard `/usr/bin/*` tool
  executability (`game-performance`, `gamemoderun`, `mangohud`, `gamescope`, `pipewire`).
- **Expanded PE inspection & anti-cheat safety:** `d3d8`/`d3d9`/`d3d10`/`opengl32` imports,
  prioritized DLSS/FSR/XeSS/Streamline DLL selection, and read-only `EasyAntiCheat`/`BattlEye`
  marker detection that suppresses/warns against upscaler DLL-replacement flags on anti-cheat
  titles. Collection remains strictly read-only and blocked while a game is running.
- **Combined Launch Options & GOverlay Builder:** Synthesizes all actionable reviewed findings
  into copy-ready Steam launch options and GOverlay `[Env]` snippets (allowlisted keys/literals only).

## Reviewed VKD3D descriptor heap and multi-launcher graphics scope

Reviewer: **Project owner (conversation approval)**, 2026-12-02.
Publish `graphics.vkd3d_descriptor_heap` v1 conditionally in catalog 0.3.15, and extend
capability-gated per-game graphics checks (`graphics.vkd3d_descriptor_heap`,
`graphics.mesa_shader_cache`, `graphics.mesa_software_rendering`, `graphics.stale_dri_prime`,
`graphics.stale_mesa_device`, and `graphics.vulkan_driver_filter`) to native Lutris, Heroic
and Faugus installations whenever a single resolved per-game source is identified.

K032 and K004 establish VKD3D-Proton's `VKD3D_CONFIG=descriptor_heap` flag and its
`VK_EXT_descriptor_heap` requirement (formally released in `vkd3d-proton` v3.1 and
present in the pinned CachyOS revision `0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506`).
Rather than maintaining a per-game whitelist database, GSA evaluates every game from its own
collected evidence:

- **Game API proof:** Static PE inspection observing `d3d12.dll` or `D3D12CreateDevice`
  imports, a bundled `d3d12_component`, or a documented Direct3D 12 title. Multi-API titles
  (also importing D3D11 or Vulkan) carry an explicit condition that `descriptor_heap` applies
  only in DirectX 12 mode.
- **Runner capability proof:** Artifact-verified VKD3D-Proton DLLs or packaged
  `files/lib/wine/vkd3d-proton/version` metadata reporting `v3.1+` or a known supporting
  revision (distinct from cryptographic DLL matching, noted in conditions).
- **Host Vulkan driver proof:** Unprivileged, read-only, bounded `/usr/bin/vulkaninfo --text`
  probe verifying `VK_EXT_descriptor_heap` on the PCI-selected GPU or across all detected
  hardware Vulkan GPUs. Multi-GPU disagreement without a resolved PCI selector stays neutral
  (`NeedsEvidence`); missing `vulkaninfo` degrades gracefully to a coverage gap.
- **Exclusions & counterexamples:** Withholds edits when WineD3D is requested, when unknown
  `VKD3D_CONFIG` tokens are present, when a shared global profile (such as Faugus `envar.json`)
  overrides per-game settings, or when a documented exception in `data/knowledge/exceptions.toml`
  applies. Suggests removing `descriptor_heap` (preserving sibling allowlisted tokens) when
  confirmed non-D3D12, when the probed Vulkan driver lacks `VK_EXT_descriptor_heap`, when the
  runner's VKD3D-Proton build predates 3.1, or as optional cleanup when the runner's static
  per-AppID defaults already apply `descriptor_heap`. Every recommendation includes exact
  per-launcher edit steps and reversible undo instructions.

## Expanded Proactive Rules, Flatpak Caveats, and Static Helper Scanning (M1)

Reviewer: **Teamwork M1 worker (source review delegated by project owner)**, 2026-12-02.
Extends the reviewed proactive catalog with seven evidence-backed checks (`proton.dxvk_d3d8`,
`proton.nvapi_policy`, `proton.optiscaler_anticheat`, `proton.sdl_alias`,
`graphics.shader_cache_size`, `graphics.leftover_debug_flags`, and `graphics.amd_vulkan_icd`)
plus deeper handling in existing rules:

- **Bounded static helper scanning (`runner.rs`):** Reads allowlisted Python modules
  (`utilities.py`, `protonfixes/*.py`, `files/share/protonfixes/*.py`) and `gamefixes/`
  per-AppID fallback files read-only under strict byte/file caps without executing Python.
- **NTSync and FSync/ESync interactions:** Recognizes Proton 11+ `PROTON_NO_NTSYNC` defaults,
  detects conflicting/superseded `PROTON_NO_FSYNC`, `PROTON_NO_ESYNC`, `WINEFSYNC`, and `WINEESYNC`
  when `PROTON_USE_NTSYNC=1` is active, and keeps `PROTON_USE_NTSYNC=1` in synthesized commands.
- **Hybrid GPU FSR 4 & absent-DLL cleanup:** Uses resolved PCI selectors (`MESA_VK_DEVICE_SELECT`,
  `DRI_PRIME`) on multi-GPU hosts (`NeedsEvidence` when ambiguous), recognizes newer FidelityFX
  FSR 3.1.4+/4 DLL names, targets `PROTON_FSR4_RDNA3_UPGRADE` when active, and cleans up
  `PROTON_FSR4_*` when binary inspection finds no FSR DLLs.
- **Flatpak & multi-launcher support:** Enables Flatpak edit locations in `proactive.rs` with
  sandbox permission caveats while keeping host binary wrapper additions (`game-performance`,
  Steam `gamemoderun`) restricted to native installations; resolves Lutris `GameMode` cascades
  and extends `GameMode` toggle recommendations to Lutris, Heroic, and Faugus (`launcher.gamemode`).
- **Additional CachyOS/wiki checks:** `PROTON_DXVK_D3D8=1` from `d3d8.dll` PE imports,
  `MESA_SHADER_CACHE_MAX_SIZE=12G` and vendor-mismatched cache cleanup, `RADV_DEBUG`/`DXVK_HUD`
  cleanup, `AMD_VULKAN_ICD=AMDVLK` -> `RADV` when Mesa RADV is probed, NVAPI/GPU-hide/`PROTON_NVIDIA_LIBS`
  conflicts, `PROTON_USE_OPTISCALER` high-priority anti-cheat removal, and `PROTON_PREFER_SDL`
  shadowing by `PROTON_USE_SDL`. Every check includes plain-language goal, evidence basis,
  edit location, and exact rollback guidance.
- **Shader-cache retention & dual FSR 4 cleanup (M1 Iteration 2):** `graphics.nvidia_shader_cache_retention`
  ensures `__GL_SHADER_DISK_CACHE_SKIP_CLEANUP=1` continues to be recommended on NVIDIA-only hosts
  even when `graphics.nvidia_shader_cache` removes leftover `RADV_*` or `AMD_VULKAN_ICD` variables,
  and `proton.fsr4_upgrade` strips both `PROTON_FSR4_UPGRADE` and `PROTON_FSR4_RDNA3_UPGRADE`
  together when both are set on ineligible setups.
