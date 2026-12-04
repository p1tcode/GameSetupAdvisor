# Source register

Updated 2026-11-22. This register records research. Approval applies to individual
rules, not entire sources. Published conditional checks are described in the
[review record](advice-review.md). Store facts and references; do not import
third-party prose or implementation code into the catalog.

| ID | Pinned source / location | Finding and remaining work |
| --- | --- | --- |
| S001 | [Valve Proton README](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/README.md#L293-L321), commit `bc896217ffcd67f892f952b010f898fe7bd0f0a1` | `STEAM_COMPAT_CONFIG`, explicit environment overrides, unspecified values and `PROTON_USE_WINED3D`; rule applicability review pending |
| S002 | [Proton-CachyOS runner](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton#L1214-L1218), commit `26827b131c93a1ef9e29f27e0260f1051fccbff5`; environment mapping near line 2036 | Tag `cachyos-11.0-20261015-slr` resolved through its annotated tag; selector requires the compatibility flag and component directory; rule applicability review pending |
| S003 | [Low-latency fork README](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md#L5-L70), commit `f4e0518cdd35fee0629e25367422bcbc17cbc122` | Reflex/waitable-swapchain alternatives, separate offset tuning and frame-generation limitation; variant-specific scope still needs review; do not infer inactivity from a missing log line |
| S004 | [Faugus 2.5.4 paths](https://github.com/Faugus/faugus-launcher/blob/bc87d336bb76804c1d747e95a33274e67058be23/faugus/path_manager.py), commit `bc87d336bb76804c1d747e95a33274e67058be23` | XDG config/data/state paths and migration side effects at module import; inspect as text only |
| S005 | [Faugus 2.5.5 paths](https://github.com/Faugus/faugus-launcher/blob/e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb/faugus/path_manager.py), commit `e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb` | Same relevant config, environment, game and running-state paths as 2.5.4 |
| S006 | [Faugus game loading](https://github.com/Faugus/faugus-launcher/blob/bc87d336bb76804c1d747e95a33274e67058be23/faugus/launcher.py#L3947-L3953) | Empty-list baseline plus selected game-record fields; Phase 3 also researches runner/config semantics below |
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
| S019 | [proc_pid_cmdline(5)](https://man7.org/linux/man-pages/man5/proc_pid_cmdline.5.html), [proc_pid_task(5)](https://man7.org/linux/man-pages/man5/proc_pid_task.5.html), S017, [Linux exit sequence](https://github.com/torvalds/linux/blob/v6.18/kernel/exit.c), [proc task fields](https://github.com/torvalds/linux/blob/v6.18/fs/proc/array.c) and [task flags](https://github.com/torvalds/linux/blob/v6.18/include/linux/sched.h); checked 2026-11-18, flags also checked against installed 7.3.4-1-cachyos headers | Command memory can disappear during exit. State/identity is rechecked through the same descriptor. A terminal state or `PF_EXITING` proves the task stopped userspace execution, not that its siblings did. Require one remaining thread or two matching, bounded task inventories with stable identities and exit evidence for every task. Missing/unreadable task entries never mean the whole process vanished. Unknown live metadata still fails closed. |

Phase 1 rechecked S001's documented override behavior, S002's component-directory
selection condition and environment mapping, and S003's offset range/default and
integration/frame-generation limitations. Format research alone does not approve
advice. The original settings-catalog rules still have no review record. The corresponding
metadata is bundled in `data/settings/catalog.toml`; original facts and references
are used without copying third-party implementation code.

The same catalog now includes G001–G003, the exact DXVK, VKD3D-Proton and
DXVK-NVAPI revisions pinned by S002. On 2026-11-18 the official CachyOS
`11.0-20261015-slr` x86_64 archive again matched SHA-256
`35e16eab636724e3ed7aa8e2dbc33eb8e102e0c63bbc28b5a39af544c75d5bd3`.
Its standard component DLLs were streamed without execution for full hashes,
sizes and PE architectures; version records were compared with the release's
gitlinks. References cover eight DXVK, four VKD3D-Proton and two NVAPI DLLs.
GSA reports each matched subset, without treating absent/custom files as broken
or authenticating the whole runner. Standard-cache guidance additionally requires
the reviewed entry script and explicit standard-component request; see the
[scope review](advice-review.md#reviewed-standard-graphics-artifacts-and-cache-scope).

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

## Verification backlog

- Pin the Steam client/build and corroborate VDF/ACF semantics, precedence and
  update behavior beyond the locally observed key names.
- Verify real launch-chain identification from allowlisted metadata for all four
  launchers. Synthetic processes are not proof of real launcher coverage.
- Expand MangoHud/Gamescope/protonfixes coverage and verify actual wrapper
  participation before treating declarations as effective settings.
- Review PCGamingWiki/ProtonDB source terms before incorporating their facts;
  no content from them is bundled now.

Review records identify the reviewer, date, source IDs and exact rule scope.
The owner delegates source-based approval to the coding agent. Updating a source
revision requires rechecking the associated rules.

## Phase 3 collection references

These IDs accompany automatic reports independently of the recommendation-rule
catalog. They document researched formats, not rule approval or detected builds.
Sources were consulted as format references; no upstream implementation was copied.

| ID | Version/pin | Scope |
| --- | --- | --- |
| C001 | [Protontricks 1.13.0](https://github.com/Matoking/protontricks/blob/aa8f1b1337e9c2c1bbd79f1d1d1537d22374036e/src/protontricks/steam.py), same-pin `util.py` | Steam paths, v28/v29 appinfo container, app/Deck/global/legacy/stable mapping priority, custom descriptors and built-in aliases; global mapping alone is insufficient |
| C002 | [Faugus 2.5.4 runner](https://github.com/Faugus/faugus-launcher/blob/bc87d336bb76804c1d747e95a33274e67058be23/faugus/runner.py), same-pin `path_manager.py`, `config_manager.py`, `utils.py`, `launcher.py` | Game records, environment array, per-game launch assignments, global runner inheritance, explicit prefix and system SLR path |
| C003 | [Faugus 2.5.5 runner](https://github.com/Faugus/faugus-launcher/blob/e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb/faugus/runner.py) | Compared relevant fields with 2.5.4; same limited fixture contracts |
| C004 | [Lutris 0.5.22](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/config.py), same-pin `settings.py`, `util/settings.py`, `database/{games,schema,categories}.py`, `gui/lutriswindow.py` | System → runner → game precedence and per-key environment merge; installed library rows link names to `configpath`; `.hidden` category excludes entries from the normal UI; legacy-config/data fallback and `pga_path`; bounded in-memory identity projection plus mapping-only YAML |
| C005 | [Heroic 2.22.4](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/blob/59fd6cc39418415dec5c99339d63fd4d62f1d584/src/backend/game_config.ts), same-pin `config.ts`, `constants/paths.ts`, Legendary constants/library and common types | Versioned app-key configuration, global `defaultSettings`, shallow overrides, Legendary index paths; only Epic subset implemented |
| C006 | [GOverlay 1.9.4](https://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/bgmod.lpr) | Wrapper-relative/global config selection (per-game `[Env]` does not merge global), gating/exception behavior and bare `game-performance` control. The optional global comparison never enters launch facts or precedence; installed build and runtime participation remain unverified. |
| C007 | [Unreal Engine UGameUserSettings, 5.6 API](https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Runtime/Engine/UGameUserSettings?application_version=5.6) | VSync/frame-rate-limit config declarations; no effective hierarchy or custom game-class inference |
| C008 | [ValvePython VDF 3.4](https://github.com/ValvePython/vdf/blob/v3.4/vdf/__init__.py) | Binary KeyValues tag constants and terminators; independently implemented bounded decoder, no dependency or copied implementation |
| C009 | [Valve Steam Runtime README](https://github.com/ValveSoftware/steam-runtime/blob/63a2b0050a4466a92b5c314eef1e0de93c5f53f4/README.md), commit `63a2b0050a4466a92b5c314eef1e0de93c5f53f4` | Native-game runtimes versus Proton dependencies; Scout/Soldier/Sniper/Steam Runtime 4 app IDs; generations are not interchangeable upgrades; exact installed runtime build remains unknown |
| C010 | [ArchWiki Steam launch options](https://wiki.archlinux.org/index.php?title=Steam&oldid=887938#Launch_options), revision `887938`, checked through the MediaWiki revision API | Options without `%command%` are appended arguments; the marker allows command substitution/wrappers; implementation accepts literals only and performs no shell evaluation |
| C011 | [Valve Proton compatibility-tool template](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/compatibilitytool.vdf.template), commit `bc896217ffcd67f892f952b010f898fe7bd0f0a1` | `from_oslist`/`to_oslist` distinguish configured Windows-to-Linux compatibility; read alongside the selected custom tool path; no platform inference from runtime dependency alone |
| C015 | [Gamescope option definitions](https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/src/main.cpp) and same-pin `src/steamcompmgr.cpp`, commit `309eee74f967d458cf71836619132010f88ee796`, checked 2026-11-06 | Literal foreground/background and refresh-divisor arguments, last declaration within each invocation and mangoapp request. Bounded Steam parser; configured only, no installed build or runtime/FPS inference. |
| C016 | [MangoHud 0.8.4](https://github.com/flightlessmango/MangoHud/tree/992103e4fb744897826de04ea00a2f71e7018214), README, `data/MangoHud.conf`, `src/config.cpp`, `src/overlay_params.cpp`; checked 2026-11-07 | File/environment and `read_cfg` precedence, cap/preset lists, `MANGOHUD_FPS_LIMIT` initial choice, timing and sync declarations. README and implementation differ on automatic file ordering; candidates remain unresolved. |
| C017 | [DXVK 3.1.1](https://github.com/doitsujin/dxvk/tree/b1a1c99ab52b687cf950d62c88bc2fa316b41663), README, `dxvk.conf`, `src/util/config/config.cpp`; checked 2026-11-07 | File then inline declarations, last applicable key, executable sections, cap/latency/sync controls. Installation directory does not establish working directory; no version/API/runtime inference. |

Session-log formats were checked 2026-11-07: C018 is the [Proton header](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/proton);
C019 is [DXVK-NVAPI's banner and call results](https://github.com/jp7677/dxvk-nvapi/tree/9c0f214cb66b543ed6604ef04c29fde98832dc77/src)
(`nvapi.cpp`, `nvapi_d3d.cpp`, `util/util_statuscode.h`). S003's same pinned revision
also supplies `libs/vkd3d/device.c` build IDs and
[`framepacer/waitable_dxgi_swapchain.h`](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/libs/vkd3d/framepacer/waitable_dxgi_swapchain.h)
counters; C017's `src/dxvk/dxvk_instance.cpp` supplies the DXVK version banner.
These support historical log statements only, never exact loaded-binary identity.
C020 is CachyOS Proton's [`utilities.py` environment-log subsection](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/utilities.py),
checked 2026-11-07. Its extra header separator and `Inherited environment` section
are accepted; the values are discarded rather than interpreted as runtime messages.
C021 is [Wine 11.0's loader](https://github.com/wine-mirror/wine/blob/db11d0fe6a169c457e23d007e20404643d067aa8/dlls/ntdll/loader.c):
known graphics DLL names and native/builtin load types, without paths or binary identity.
C022 is [standard VKD3D swapchain diagnostics](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/libs/vkd3d/swapchain.c).
Its same-revision [frame-rate documentation](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#frame-rate-limit),
checked 2026-11-09, describes `VKD3D_FRAME_RATE`: positive FPS caps and zero disabling
this limiter. Negative values remain uninterpreted. C025 reuses R001 below for
`DXVK_FRAME_RATE` removal; that legacy declaration is visible but excluded from
target comparisons until the selected build is established. Neither is runtime proof.
C023 is [the software pacer's mode selection](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/libs/vkd3d/framepacer/framepacer.cpp),
same-pin `framepacer/util/util_log.h`, `include/private/vkd3d_debug.h` and
`swapchain.c`; it bypasses the standard driver sleep/mode calls. All three were checked
2026-11-07. C019 also documents ignored-but-accepted markers and repeated
info-result suppression. These observations do not establish sustained activity or benefit.
C023's same-pin [`framepacer_mode_low_latency.h`](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/libs/vkd3d/framepacer/framepacer_mode_low_latency.h#L469-L478)
was checked on 2026-11-17: offset conversion accepts base prefixes before bounding
the result. GSA preserves only canonical decimal spellings; it does not infer the
effective value of an unsupported spelling. S002's entry-script hash was rechecked
against the embedded artifact reference; S003 documents the 0–500 µs range and
100 µs default. Neither fact approves game-specific low-latency or FG advice.
K010 reuses S003's shader-cache section, checked 2026-11-17, corroborated by C022's
upstream README: the special path `0` disables VKD3D's own cache, while other
values choose a directory. Application-managed pipeline libraries are an explicit
alternative. The cache-removal review therefore preserves that intent and requires
the exact identified alternate bundle; ordinary runner labels cannot activate it.
C024 reuses [GameMode 1.8.2's README and example config](https://github.com/FeralInteractive/gamemode/tree/c54d6d4243b0dd0afcb49f2c9836d432da171a2b),
checked 2026-11-08: literal `[general] renice` amounts 0–20, with 0 declaring no
niceness change; distribution/system/user layering. The daemon's working-directory
override, installed version and active clients remain unresolved. Process-name
observations do not authenticate implementations or establish policy contention.

C028 is [ananicy-cpp revision 3554447](https://gitlab.com/ananicy-cpp/ananicy-cpp/-/tree/3554447c1ca495478bd00e002078847dfd2205d6), checked 2026-11-16:
`src/main.cpp` uses `/etc/ananicy.d/ananicy.conf`, while the same-revision README
names `ananicy-cpp.conf`; `ANANICY_CPP_CONF` can override either. GSA retains both
as separate candidates. `include/config.hpp` and `src/config.cpp` define the
`apply_nice`, `rule_load` and `type_load` gates. Only explicit lowercase booleans are retained;
GSA does not infer installed defaults or an active config from these files.

C034 / K011–K012, checked 2026-11-17, joins C024's explicit GameMode governor
settings with the pinned [CachyOS wrapper](https://github.com/CachyOS/CachyOS-Settings/blob/f79b237defab24c45c1d49ad570abd9d3dc03609/usr/bin/game-performance)
(878 bytes, SHA-256 `51abdbe9dce6b8783981d1058f72b7db29adbf88c466049354ab9be822f5f551`)
and power-profiles-daemon 0.30, revision `5b4994c8a91290481bef87a5bae95391d0ec677f`.
Its [Intel driver](https://gitlab.freedesktop.org/upower/power-profiles-daemon/-/blob/5b4994c8a91290481bef87a5bae95391d0ec677f/src/ppd-driver-intel-pstate.c)
forces `powersave` to allow EPP; its [AMD driver](https://gitlab.freedesktop.org/upower/power-profiles-daemon/-/blob/5b4994c8a91290481bef87a5bae95391d0ec677f/src/ppd-driver-amd-pstate.c)
uses `performance` for the performance profile. This distinction excludes AMD
from the governor-disagreement advice. Current sysfs values are configuration,
not measured performance or proof of a game's active policy owner.

C035 / K013 pins [falcond](https://github.com/PikaOS-Linux/falcond/tree/98f92fb093fecc7cfa9d728fd015b1ef2942ac37),
checked 2026-11-17. The README warns against GameMode coexistence; `config.zig`,
`profiles.zig`, `matcher.zig` and `daemon_actions.zig` establish the power gate,
selected-mode directory and partial user-field overrides by profile name.
Only explicit booleans and supported modes are interpreted. Code and README differ
on defaults and filename-versus-name wording; unknown defaults remain unknown.
Generic Proton fallback needs runtime parent/exclusion checks and cannot enable
this advice. Custom build paths, installed versions and active profiles are unverified.

C032 / K009 extends the same pinned ananicy-cpp review to `src/rules.cpp` and
the README's rules/types sections, checked 2026-11-17. Exact names precede optional
regex matching; explicit fields override type fields. GSA independently parses a
narrow JSON-line subset, withholds duplicate definitions, and matches installed
filenames without exporting names or paths. No upstream implementation is copied.
Per-game association additionally requires a selected executable or a same-App-ID
Steam store URL in the comment heading its contiguous rule block. Comments are
association clues, not daemon syntax or proof of the process the game uses.
The bounded default-directory inventory includes `.rules`, `.types` and `.cgroups`
to detect unsupported cross-kind definitions. K008 reuses C024's GameMode revision;
`daemon/gamemode-sched.c` also shows that an unexpected existing priority can cause
GameMode to refuse the change. Different saved targets do not prove a runtime fight.

C006 was rechecked on 2026-11-17 for CPU-controller coverage. `bgmod.lpr` recognizes
the presence of the `game-performance` control in the selected `[Env]` section,
including an assignment of `0`; its final wrapper insertion is gated by Tweaks.
GSA retains a typed presence/value category, never exports it as an environment
assignment, and excludes the unselected global profile from requests. Older
captures omit this optional field and preserve their canonical bytes.

C036 / K014 reuses GOverlay revision `1e7284a695bc3e6097b37f4d10edc52515f72d27`,
checked 2026-11-18: [checkbox save/load](https://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/tweaks_md3.pas#L2016-L2021),
[command generation](https://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/overlayunit.pas#L10080-L10107),
[command constant](https://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/configkeys.pas)
and C006's wrapper. `[Config] gamemode=1` saves UI state; command generation inserts
`-- env gamemoderun`, without consulting the Tweaks gate. `bgmod` itself does not
read that switch. GSA compares saved state with the explicit Steam wrapper and
never invents another request from the checkbox or unselected global profile.

C029 / K007 is the [Mesa environment reference](https://docs.mesa3d.org/envvars.html),
retrieved 2026-11-16, HTML SHA-256
`f394e515123a5b0f1715d394d8defb339cd41fbb34251f8ea3c3b762b4b4caa8`.
It documents GPU requests, device visibility, disk shader-cache controls and Mesa
OpenGL software rendering. C030 reuses R010's
[NVIDIA 580.82.09 manual](https://download.nvidia.com/XFree86/Linux-x86_64/580.82.09/README/primerenderoffload.html),
rechecked 2026-11-16: Vulkan/EGL offload and GLX library selection are distinct.
This manual describes `__VK_LAYER_NV_optimus` as device ordering; the variable's
`*_only` names must not be interpreted as universal filtering behavior.
The [535.54.03 manual](https://download.nvidia.com/XFree86/Linux-x86_64/535.54.03/README/primerenderoffload.html)
instead describes filtering, confirming why driver-version scope matters.
C022's pinned VKD3D README supplies the zero-based device-index definition.
Graphics cards retain literal source order and disabled GOverlay declarations;
PCI matches are configuration clues, not active device or user-space driver identity.

C031 is the [PCI ID Repository](https://pci-ids.ucw.cz/), checked 2026-11-17.
Its documented vendor/device/subsystem format supports local name lookup in
`/usr/share/hwdata/pci.ids`, `misc/pci.ids` or `pci.ids`, using the first available
database. Reads are guarded and limited to 4 MiB; the file hash is recorded.
Only matching display labels are retained; subsystem labels and unrelated entries
are discarded. Duplicate matches, unsafe labels and missing names stay unresolved.
No database is bundled, downloaded or executed. Labels supply no feature or
application-GPU claims. NVIDIA's [620.70.06 device list](https://github.com/NVIDIA/open-gpu-kernel-modules/blob/620.70.06/README.md)
also corroborates the reported `10de:2c02` as GeForce RTX 5080.

C033 is the kernel's [PCI sysfs interface](https://www.kernel.org/doc/html/latest/PCI/sysfs-pci.html),
checked 2026-11-17. GSA reads only class/vendor/device identity attributes, marks
bounded-inventory failures explicitly and rechecks the device list for changes.
Completeness applies to the visible host PCI inventory, not Vulkan enumeration,
container access, future external-GPU connections or active rendering. K007's
same saved HTML hash also documents the vendor/device selector forms used by
the reviewed conditional obsolete-selector cleanup.

These format references support evidence display, not approved tuning advice.
C026 is [Proton's component version-file packaging](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/Makefile.in),
checked 2026-11-09: the DXVK, DXVK-NVAPI and VKD3D-Proton post-source rules save
submodule status under `files/lib/wine/*/version`.
[Git's status markers](https://git-scm.com/docs/git-submodule#Documentation/git-submodule.txt-statuscachedrecursivepath82308203)
distinguish differing, uninitialized and conflicted source revisions. GSA keeps
only exact revisions and numeric release descriptions; branch names are discarded.
These are packaged claims, not DLL authentication, runtime selection or advice inputs.
C027 extends the historical component display, checked 2026-11-10:
[DXVK's banner](https://github.com/doitsujin/dxvk/blob/a78a467cadb22bee928904290cf8e7921b121851/src/dxvk/dxvk_instance.cpp)
reports its build-supplied version; bounded numeric git-describe labels, including
the observed `pcos` suffix, are retained without treating them as upstream releases.
[VKD3D's build-ID output](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/libs/vkd3d/device.c)
and [build configuration](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/meson.build)
support comparing its 15-digit source prefix, retaining the modified-tree marker.
Label/prefix matches and differences remain neutral; neither authenticates DLLs,
identifies the main rendering process or approves a version-dependent rule.
Collectors accept bounded literal subsets; unsupported values stay unknown. Preset
inheritance/active selection and inherited runtime environments are not resolved.
Custom preset collection follows C016's `parse_preset_config`, checked 2026-11-10:
`MANGOHUD_PRESETSFILE` or the user config's `MangoHud/presets.conf`, exact numeric
section headers, first matching section and `inherit` markers. Referenced choices
are retained; the reference's default cycle `-1,0,1,2,3,4` supplies candidates when
no selector is declared, without establishing this installation's active choice.
Main file/environment declarations remain separate; no commands are executed.
Flatpak host files
are candidates, not proof of container visibility. Real launcher chains and
installed builds remain unverified.

## DXVK-NVAPI release references (2026-11-01)

These facts are embedded in `data/components/dxvk-nvapi.toml`, with an independent
version/hash. They provide informational context and artifact identity, not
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

## Recommendation research (2026-11-06)

These references support the [next decision batch](advice-review.md#first-implementation-batch),
not additional published recommendations. Pins identify the material inspected;
they do not identify installed or loaded software. Mutable manuals need a pinned
revision or retained content fingerprint before being used by a published rule.
Only original summaries are retained; no upstream code or community posts are copied.

| ID | Primary source and inspected revision | Relevant scope |
| --- | --- | --- |
| R001 | [DXVK 3.0 release](https://github.com/doitsujin/dxvk/releases/tag/v3.0), tag resolves to `97fe0c66f89d3c8977578e1b500907306d4af536` | Removal of `DXVK_FRAME_RATE`; replacement configuration and upstream preference for external limiters. Do not apply to older releases or assume a fork follows upstream. |
| R002 | [DXVK 3.1.1 configuration](https://github.com/doitsujin/dxvk/blob/b1a1c99ab52b687cf950d62c88bc2fa316b41663/dxvk.conf), `b1a1c99ab52b687cf950d62c88bc2fa316b41663` | Distinct `0`, positive, negative and `-1` cap semantics; latency-sleep defaults and prerequisites. Disabling latency sleep also disables Reflex; a forced heuristic can regress pacing. |
| R003 | [MangoHud 0.8.4 README](https://github.com/flightlessmango/MangoHud/blob/992103e4fb744897826de04ea00a2f71e7018214/README.md) and [configuration](https://github.com/flightlessmango/MangoHud/blob/992103e4fb744897826de04ea00a2f71e7018214/data/MangoHud.conf), `992103e4fb744897826de04ea00a2f71e7018214` | File selection, environment override and `read_cfg`, selectable FPS caps, early/late limiter tradeoff, presentation-mode precedence, mangoapp integration and local logging. Configuration does not prove active participation. |
| R004 | [Vulkan Loader driver interface](https://github.com/KhronosGroup/Vulkan-Loader/blob/f61c41f6b4c0a2fa3d2b900ab690febbf3235172/docs/LoaderDriverInterface.md), `f61c41f6b4c0a2fa3d2b900ab690febbf3235172` | Manifest API version describes the driver's advertised maximum; device properties must establish hardware support. Multiple drivers/devices can coexist. |
| R005 | [Gamescope README](https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/README.md) and [option definitions](https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/src/main.cpp), `309eee74f967d458cf71836619132010f88ee796` | Foreground `-r` and unfocused `-o` differ; `--mangoapp` is the documented overlay route. `--framerate-limit` uses refresh divisors, so its numeric argument is not a universal exact-FPS target. |
| R006 | [Linux intel_pstate manual](https://docs.kernel.org/admin-guide/pm/intel_pstate.html), live manual checked 2026-11-06 | Active/passive modes, HWP and EPP explain why a governor name alone is insufficient. No generic performance-policy recommendation follows. |
| R007 | [GameMode 1.8.2 README](https://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/README.md) and [daemon documentation](https://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/daemon/README.md), `c54d6d4243b0dd0afcb49f2c9836d432da171a2b` | Temporary policy changes, configuration layering and reference-counted requests to one daemon. Priority changes are configurable. Presence of `gamemoderun` is not evidence of activation or a measured benefit. |
| R008 | [AMD FSR swapchain manual](https://gpuopen.com/manuals/fsr_sdk/techniques/frame-interpolation-swap-chain/), live manual checked 2026-11-06; separate sections for 3.1.6, 3.1.7 and 4.0.2 | Version-specific base-frame-rate and pacing guidance. Does not establish which implementation a Linux/Proton game uses, or justify a generic frame-generation conflict. |
| R009 | [Mesa environment variables](https://docs.mesa3d.org/envvars.html), live manual checked 2026-11-06 | Cache controls and GPU-selection declarations are driver-specific; selected runtime driver and debugging intent matter. |
| R010 | [NVIDIA PRIME render offload](https://download.nvidia.com/XFree86/Linux-x86_64/580.82.09/README/primerenderoffload.html), driver manual 580.82.09 | X-screen offload setup and distinct Vulkan/EGL versus GLX environment requirements; not universal Wayland configuration guidance. |
| R011 | [NVIDIA Reflex SDK overview](https://developer.nvidia.com/performance-rendering-tools/reflex), live page checked 2026-11-06 | Integration and latency markers distinguish pipeline latency from frame-time/FPS observations. This is not native CS2 implementation evidence. |
| R012 | [Space Marine 2 developer Q&A](https://community.focus-entmt.com/focus-entertainment/space-marine-2/blogs/464-q-a-recap), published 2026-10-05, checked 2026-11-06 | Ongoing optimization and a question about decoupling Reflex from frame generation. It does not validate the older upload-heap workaround or a Linux low-latency-fork conflict. |
| R013 | [DXVK driver requirements](https://github.com/doitsujin/dxvk/wiki/Driver-support), live wiki checked 2026-11-06, DXVK 3.x section | User-space driver and Vulkan feature requirements, including older-GCN qualifications. Use the matching component's requirements, not only a blanket API-version threshold. |
| R014 | [CachyOS gaming guide](https://wiki.cachyos.org/configuration/gaming/#do-not-combine-gamemode-and-ananicy-cpp), live page checked 2026-11-06 | Documents GameMode/ananicy-cpp process-niceness overlap. Applicable settings, service state and matching game rules must establish whether the assessed setup has that overlap. |
| R015 | [CachyOS game-performance wrapper](https://github.com/CachyOS/CachyOS-Settings/blob/f79b237defab24c45c1d49ad570abd9d3dc03609/usr/bin/game-performance), `f79b237defab24c45c1d49ad570abd9d3dc03609` | Delegates to `powerprofilesctl`, falling back to `tlpctl`; requests a performance-profile hold if available. Do not count the wrapper and its backend as independent controllers. A wrapper name alone does not establish the local implementation or backend. |
| R016 | [Valve Steam Runtime known issues](https://github.com/ValveSoftware/steam-runtime/blob/8cb6d88c6c4467e76a1176d4815f6dac0eb9cd24/doc/steamlinuxruntime-known-issues.md), `8cb6d88c6c4467e76a1176d4815f6dac0eb9cd24` | Runtime generation mapping, migration/restart issue and container resource visibility, including vkBasalt shaders. Historical workarounds require current applicability checks; packaging alone does not prove failure. |
| R017 | [GE-Proton README](https://github.com/GloriousEggroll/proton-ge-custom/blob/e55060ae05e16e01891a1fef7d110e2ae4648ead/README.md), `e55060ae05e16e01891a1fef7d110e2ae4648ead` | Supported Steam/umu launch route, automatic protonfixes, branch-specific options and Warframe cap/VSync notes. The latter need current game corroboration; no generic recommendation to switch to GE. |
| R018 | [umu-launcher README](https://github.com/Open-Wine-Components/umu-launcher/blob/e2b203a1fdd2af9f35166f5713cb3f85d72587e2/README.md), `e2b203a1fdd2af9f35166f5713cb3f85d72587e2` | Runtime setup and GAMEID/STORE selection of game fixes. Confirm an applicable fix and actual identity before claiming a missing fix. Old examples do not establish the current runtime requirement. |
| R019 | [Valve Proton changelog](https://github.com/ValveSoftware/Proton/wiki/Changelog), raw Markdown SHA-256 `521dacff9c00b2700b262a04551bcd3a4dc75a64a231a436b04ca46724f9a3a1`, checked 2026-11-06; [Space Marine 2 tracker #8072](https://github.com/ValveSoftware/Proton/issues/8072), metadata checked same day | Release-specific regressions/fixes; historical 9.0-4 SM2 overlay restriction versus 10.0-1 EAC EOS overlay change. Issue open and updated 2026-11-04; neither tracker state nor an old report establishes current game-wide failure. No comments or logs imported. |
| R020 | [Bazzite common gaming issues](https://docs.bazzite.gg/Gaming/Common_gaming_issues/index.html), live guide checked 2026-11-06 | Unsupported GameMode launch wrapper, prefix ownership and filesystem troubleshooting. Scope to Bazzite and observed conditions; do not generalize its performance opinions or security-policy changes. |
| R021 | [Nobara falcond guide](https://wiki.nobaraproject.org/general-usage/additional-software/falcond), live guide checked 2026-11-06 | Explicit warning against combining falcond with Feral/Falcon GameMode; global/per-game profiles and status file. Repo availability is not proof of installation or active policy ownership. Profile scripts remain unexecuted. |
| R022 | [Valve Proton developer guidance](https://partner.steamgames.com/doc/steamhardware/proton), live manual checked 2026-11-06 | EAC/BattlEye require game-developer integration/enablement. Identify per-title support; generic anti-cheat middleware support is insufficient. |
| R023 | [ArchWiki Steam troubleshooting](https://wiki.archlinux.org/title/Steam/Troubleshooting) and [ProtonDB](https://www.protondb.com/), discovery review 2026-11-06 | Leads for upstream verification, not approved tuning evidence. ArchWiki direct access was challenged; indexed material includes older settings. ProtonDB describes crowdsourced reports; match date, hardware, runner and symptoms, never treat aggregate ratings as tuning proof. Bulk ingestion and reuse terms remain unreviewed. |

The GitHub release APIs identified DXVK 3.1.1 (2026-09-15), MangoHud 0.8.4
(2026-05-27), VKD3D-Proton 3.1 (2026-10-28) and CachyOS's existing
20261015-slr release (published 2026-10-20) during this pass. These dates bound
the research; no latest-version label is treated as an upgrade recommendation.
The existing Valve Proton reference S001 still matched the inspected `proton_11.0`
branch head. Existing K-source review records and catalog contents were not changed.

C037 / K015: [Khronos Vulkan-Loader driver interface](https://github.com/KhronosGroup/Vulkan-Loader/blob/71833aaa9d5c51329b898d82b2b0194f670c2ff6/docs/LoaderDriverInterface.md),
filter architecture and `loader.c` at the same revision, checked 2026-11-18.
Driver manifests are filtered by case-insensitive globs; select matches override
exclusions. `VK_DRIVER_FILES` takes precedence over `VK_ICD_FILENAMES`, and either
replacement prevents `VK_ADD_DRIVER_FILES` from extending normal discovery.
Filter support, loader-settings bypasses, exclusive direct-driver loading and
application use remain scope conditions. The parser retains a closed pattern
vocabulary and private path-list markers, not arbitrary manifest names or paths.

C038: VKD3D configuration token definitions, checked 2026-11-18, at the
[standard revision](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/include/private/config_flag_decl.h)
and [low-latency revision](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/include/private/config_flag_decl.h).
Both declare `descriptor_heap` and `no_upload_hvv` as separate flags.
The [device extension table](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/libs/vkd3d/device.c)
associates the descriptor flag with `VK_EXT_descriptor_heap`; the pinned
[README](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#environment-variables)
documents the upload-memory override and possible GPU-performance cost.
These facts support neutral option explanations, not a game-specific remedy,
verified driver support or a claim about the selected/loaded renderer.

C039: Proton switch interpretation, checked 2026-11-18 against the exact
[CachyOS entry script](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
and [GOverlay export logic](https://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/bgmod.lpr).
The script's `check_environment` calls clear a request only for an empty string
or `0`; `false`, `off` and `no` remain nonempty requests. It checks
`PROTON_USE_WAYLAND` after `PROTON_ENABLE_WAYLAND`, and `PROTON_USE_SDL` after
`PROTON_PREFER_SDL`, independently of assignment order. Interpret only individually
reviewed calls after exact entry-script verification. The script does not directly
read every Proton-looking option; this does not establish what other modules,
Wine or later wrappers support. GOverlay exports the selected enabled `[Env]`
values literally. Saved requests do not establish runtime use or appropriateness.

C040–C042: launcher configuration review, 2026-11-18. C040 rechecked Faugus
[2.5.4](https://github.com/Faugus/faugus-launcher/blob/bc87d336bb76804c1d747e95a33274e67058be23/faugus/runner.py)
and [2.5.5](https://github.com/Faugus/faugus-launcher/blob/e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb/faugus/runner.py):
`extract_env_from_message` runs before `load_env_from_file`, so `envar.json`
overrides launch assignments. Generated global Wayland/WoW64 and game SDL switches
precede them. Child-only GPU selections are separate. GameMode/MangoHud requests
come from the game-record flags; global UI defaults are not a launch-time merge.
`Linux-Native` explicitly selects a native game route; runtime/umu use remains separate.

C041 rechecked Lutris [configuration](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/config.py),
[launch controls](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runner_interpreter.py)
and [Linux runner](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/linux.py):
system → runner → game merges environment values by key and replaces ordinary
checkbox/command fields. GameMode and MangoHud remain conditional on availability;
Gamescope changes the overlay route. A native runner does not justify scanning a
stale Wine prefix or custom Wine path. Its
[Wine selection helper](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/util/wine/wine.py)
uses `custom_wine_path` only when the cascaded `version` is `custom`; an unused
path is not evidence of the selected runner.

C042 rechecked Heroic [game configuration](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/blob/59fd6cc39418415dec5c99339d63fd4d62f1d584/src/backend/game_config.ts)
and [environment construction](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/blob/59fd6cc39418415dec5c99339d63fd4d62f1d584/src/backend/launcher.ts).
The shallow merge replaces `enviromentOptions` as a whole, even for an empty game
array; ordinary game checkboxes override defaults. Generated compatibility
environment, inherited values and installed launcher code remain unverified.
These reviews support saved-source explanations, not runtime claims or new tuning actions.

C043: [Linux execve](https://man7.org/linux/man-pages/man2/execve.2.html) and
[path resolution](https://man7.org/linux/man-pages/man7/path_resolution.7.html),
reviewed 2026-11-18. Executable lookup depends on the process's root, working
directory and permissions; scripts also need their interpreter. A bounded host
metadata check therefore establishes only a regular file's size and execute mode
bits. Absolute launch paths, game-directory candidates and `/usr/bin` candidates
are separate observations. Missing candidates do not establish command absence;
positive metadata does not establish PATH selection or launch success. Private
paths are discarded and wrappers are never executed by the collector.

C044 covers native Lutris 0.5.22 runner inheritance, Wine/Proton locations,
the umu entry point and the DXVK/VKD3D switches. A matched installation identifies
files on disk. The game renderer and Lutris process environment remain unverified.
[Wine runner](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/wine.py),
[Proton discovery](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/util/wine/proton.py),
[Steam libraries](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/util/steam/config.py),
[DLL manager](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/util/wine/dll_manager.py).
