# Source register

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

Phase 1 rechecked S001's documented override behavior, S002's component-directory
selection condition and environment mapping, and S003's offset range/default and
integration/frame-generation limitations. This remains agent research, not human
approval. Production rules still have no review record. The corresponding
metadata is bundled in `data/settings/catalog.toml`; original facts and references
are used without copying third-party implementation code.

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

Human review records will identify the reviewer, date, source IDs and exact rule
scope. Updating a source revision requires rechecking the associated rules.

## Phase 3 collection references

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
installed launcher builds remain unverified. See [Phase 3](phase3.md).

## DXVK-NVAPI release references (2026-11-01)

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
