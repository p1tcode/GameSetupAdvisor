<!-- AUTO-GENERATED FILE — DO NOT EDIT DIRECTLY. -->
<!-- Regenerate with: python3 scripts/generate_docs.py -->

# Rule & Check Reference (Auto-Generated)

This reference is generated directly from `data/knowledge/advice.toml`, `data/knowledge/rules/*.toml`,
`data/knowledge/components.toml`, `data/knowledge/exceptions.toml`, `data/games/*.toml`, and
`data/engines/*.toml`.

- **Knowledge catalog version (`advice.toml`):** `0.4.0`
- **Total active rules:** **82** (43 core rules in `advice.toml` + 39 declarative DSL rules in `rules/*.toml`)
- **Pinned sources:** 68
- **Component capabilities:** 1 (`components.toml` v`0.2.2`)
- **Game & engine config probes:** 5 game(s), 1 engine(s)

## Rule Index

| Rule ID | Catalog Source | Version | Target | Priority | Title | Sources |
| --- | --- | --- | --- | --- | --- | --- |
| `cpu.gamemode_ananicy_priority` | `advice.toml` | v2 | `cpu_priority_overlap` | — | Choose one intended CPU-priority manager for this game | `K008`, `K009`, `K014` |
| `cpu.gamemode_power_profile` | `advice.toml` | v2 | `cpu_power_overlap` | — | Choose one CPU power-policy request for this game | `K008`, `K011`, `K012`, `K014` |
| `cpu.gamemode_falcond` | `advice.toml` | v2 | `falcond_overlap` | — | Use the intended controller for this game's falcond profile | `K008`, `K013`, `K014` |
| `graphics.stale_dri_prime` | `advice.toml` | v2 | `stale_dri_prime` | — | Remove an obsolete Mesa PCI GPU selector | `K007`, `K024` |
| `graphics.stale_mesa_device` | `advice.toml` | v2 | `stale_mesa_device` | — | Remove an obsolete Mesa Vulkan PCI GPU selector | `K007`, `K024` |
| `graphics.mesa_shader_cache` | `advice.toml` | v1 | `mesa_shader_cache` | — | Allow Mesa's disk shader cache when its disable override is unintended | `K007` |
| `graphics.vkd3d_shader_cache` | `advice.toml` | v3 | `vkd3d_shader_cache` | — | Use the normal VKD3D shader cache | `K003`, `K010`, `K004`, `K019`, `K020`, `K021` |
| `graphics.mesa_software_rendering` | `advice.toml` | v1 | `mesa_software_rendering` | — | Remove an unintended Mesa OpenGL software-rendering request | `K007` |
| `cs2.in_game_low_latency` | `advice.toml` | v2 | `cs2_latency` | — | Choose CS2's in-game low-latency mode | `K001`, `K002` |
| `cs2.native_proton_declarations` | `advice.toml` | v2 | `native_proton_declarations` | 85 | Clean up Windows and Proton options on native Linux games | `K003` |
| `cachyos.legacy_nvapi_toggle` | `advice.toml` | v1 | `legacy_nvapi` | — | Replace reliance on the legacy NVAPI enable toggle | `K003` |
| `sm2.upload_heap_trial` | `advice.toml` | v2 | `sm2_upload_trial` | — | Space Marine 2 upload-heap workaround: applicability unestablished | `K003`, `K004`, `K005`, `K006` |
| `graphics.wined3d_low_latency` | `advice.toml` | v1 | `wined3d_low_latency` | — | Resolve WineD3D and low-latency renderer requests | `K003` |
| `graphics.vulkan_driver_filter` | `advice.toml` | v1 | `vulkan_driver_filter` | — | Remove an unintended all-driver Vulkan exclusion | `K015` |
| `space_marine_2.frame_generation_pacing` | `advice.toml` | v1 | `sm2_frame_generation_pacing` | — | Use standard D3D12 pacing to keep frame generation | `K003`, `K016` |
| `proton.renderer_default` | `advice.toml` | v2 | `proton_default` | — | Proton's Direct3D renderer choice | `K003`, `K017`, `K018`, `K022`, `K023`, `K031` |
| `proton.fsync_default` | `advice.toml` | v1 | `proton_default` | — | Proton's synchronization policy | `K003`, `K017`, `K018`, `K022`, `K023` |
| `proton.session_logging` | `advice.toml` | v1 | `proton_default` | — | Proton debug logging during normal play | `K003`, `K017`, `K018`, `K022`, `K023` |
| `cyberpunk.frame_generation_gpu` | `advice.toml` | v1 | `cyberpunk_frame_generation` | — | Match Cyberpunk's saved DLSS frame-generation mode to the configured GPU | `K007`, `K025`, `K026`, `K027` |
| `steam.wrapper_argument` | `advice.toml` | v1 | `steam_wrapper` | — | Start the intended tool before the Steam game | `K008`, `K028`, `K029`, `K030` |
| `steam.gamescope_overlay` | `advice.toml` | v1 | `steam_wrapper` | — | Use the supported MangoHud overlay inside Gamescope | `K028`, `K029` |
| `graphics.vkd3d_descriptor_heap` | `advice.toml` | v1 | `vkd3d_descriptor_heap` | — | Enable VKD3D descriptor heap for DirectX 12 | `K004`, `K032` |
| `proton.ntsync` | `advice.toml` | v1 | `PROTON_USE_NTSYNC` | 60 | Enable kernel NTSYNC synchronization when supported | `K003`, `K033` |
| `proton.wayland` | `advice.toml` | v1 | `proactive` | — | Opt in to Proton's native Wayland driver when needed | `K003`, `K033` |
| `proton.hdr_prerequisites` | `advice.toml` | v1 | `proactive` | — | Ensure Wayland or Gamescope is enabled for Proton HDR | `K033`, `K048` |
| `proton.dlss_upgrade` | `advice.toml` | v1 | `proactive` | — | Upgrade bundled DLSS libraries when supported | `K003`, `K033` |
| `proton.fsr4_upgrade` | `advice.toml` | v1 | `proactive` | — | Upgrade bundled AMD FSR libraries to FSR 4 when supported | `K003`, `K033` |
| `proton.xess_upgrade` | `advice.toml` | v1 | `proactive` | — | Upgrade bundled Intel XeSS libraries when supported | `K003`, `K033` |
| `proton.local_shader_cache` | `advice.toml` | v1 | `proactive` | — | Keep per-game local shader caches with supporting Proton builds | `K003`, `K033` |
| `proton.wow64_and_laa` | `advice.toml` | v1 | `PROTON_USE_WOW64` | 25 | Match 32-bit WoW64 and Large Address Aware options to the game binary | `K003`, `K033` |
| `proton.pipewire` | `advice.toml` | v1 | `PROTON_USE_PIPEWIRE` | 20 | Optional native PipeWire audio driver for Proton | `K003`, `K033` |
| `proton.unsupported_flag` | `advice.toml` | v1 | `proactive` | — | Remove Proton options not read by the selected runner | `K003`, `K033` |
| `graphics.nvidia_shader_cache` | `advice.toml` | v1 | `__GL_SHADER_DISK_CACHE_SIZE` | 55 | Keep NVIDIA shader cache roomy and clean up mismatched GPU variables | `K007`, `K035` |
| `graphics.obsolete_dxvk` | `advice.toml` | v1 | `proactive` | — | Clean up obsolete DXVK and debug overlay variables | `K034`, `K033` |
| `cpu.power_wrapper` | `advice.toml` | v1 | `proactive` | 50 | Use the right CPU performance wrapper for your system | `K008`, `K011`, `K033`, `K036` |
| `proton.dxvk_d3d8` | `advice.toml` | v1 | `proactive` | — | Translate Direct3D 8 through DXVK when supported | `K003`, `K033` |
| `proton.nvapi_policy` | `advice.toml` | v1 | `proactive` | — | Resolve conflicting NVAPI, GPU-hiding, and NVIDIA library flags | `K003`, `K033` |
| `proton.optiscaler_anticheat` | `advice.toml` | v1 | `proactive` | — | Avoid OptiScaler DLL injection on anti-cheat titles | `K003`, `K033` |
| `proton.sdl_alias` | `advice.toml` | v1 | `proactive` | — | Remove shadowed PROTON_PREFER_SDL when PROTON_USE_SDL is set | `K003` |
| `graphics.shader_cache_size` | `advice.toml` | v1 | `proactive` | — | Configure Mesa shader cache size and clean up mismatched cache limits | `K007`, `K033`, `K035` |
| `graphics.leftover_debug_flags` | `advice.toml` | v1 | `proactive` | — | Clean up leftover RADV_DEBUG and DXVK_HUD diagnostic flags | `K007`, `K037` |
| `graphics.amd_vulkan_icd` | `advice.toml` | v1 | `AMD_VULKAN_ICD` | 70 | Prefer Mesa RADV over AMDVLK for AMD Vulkan gaming | `K007`, `K033` |
| `graphics.gamescope_nvidia_upscale_fifo` | `advice.toml` | v1 | `DXVK_CONFIG` | 75 | Avoid Gamescope upscaler + VSync crash on NVIDIA | `K029`, `K037`, `K045` |
| `cpu.sched_ext_conflict` | `rules/cpu.toml` | v1 | `cpu.sched_ext` | 72 | Avoid stacking GameMode or ananicy-cpp on top of sched_ext | `K044`, `K033` |
| `cpu.scaling_driver_policy` | `rules/cpu.toml` | v1 | `proactive` | 84 | Check CPU scaling driver and governor policy | `K057` |
| `cpu.amd_x3d_vcache_mode` | `rules/cpu.toml` | v1 | `proactive` | 74 | Prefer 3D V-Cache CCD scheduling on dual-CCD AMD X3D CPUs | `K058` |
| `cpu.hybrid_pe_topology` | `rules/cpu.toml` | v1 | `proactive` | 40 | Consider WINE_CPU_TOPOLOGY P-core pinning if hybrid Intel CPUs stutter | `K058` |
| `bodycam.dlss_frame_generation` | `rules/games.toml` | v1 | `AllowDLSSGSwapchain` | 80 | Disable DLSS Frame Generation in Bodycam to avoid Proton crashes | `K046` |
| `graphics.vulkan_icd_health` | `rules/graphics.toml` | v1 | `system.vulkan_icd` | 95 | Ensure hardware Vulkan drivers (and 32-bit support) are installed | `K041` |
| `graphics.hybrid_prime_offload` | `rules/graphics.toml` | v1 | `__NV_PRIME_RENDER_OFFLOAD` | 78 | Clean up conflicting hybrid-GPU PRIME offload flags | `K007`, `K035` |
| `graphics.obsolete_radv_perftest` | `rules/graphics.toml` | v1 | `RADV_PERFTEST` | 76 | Remove outdated RADV_PERFTEST placeholder flags | `K042` |
| `graphics.nvapi_capability` | `rules/graphics.toml` | v1 | `DXVK_ENABLE_NVAPI` | 74 | Keep NVAPI enabled for NVIDIA DLSS and Reflex titles | `K043` |
| `graphics.launcher_dxvk_vkd3d_disabled` | `rules/graphics.toml` | v1 | `proactive` | 84 | Re-enable DXVK or VKD3D-Proton in launcher settings | `K049`, `K031`, `K052` |
| `graphics.launcher_nvapi_disabled` | `rules/graphics.toml` | v1 | `proactive` | 73 | Keep DXVK-NVAPI enabled in launcher settings for DLSS titles | `K043`, `K049`, `K052` |
| `graphics.vkd3d_dxr_unsupported` | `rules/graphics.toml` | v1 | `proactive` | 78 | Remove VKD3D_CONFIG DXR flags when Vulkan ray tracing is unavailable | `K004`, `K041` |
| `graphics.proton_no_d3d11_on_d3d11_only` | `rules/graphics.toml` | v1 | `proactive` | 93 | Remove PROTON_NO_D3D11=1 on Direct3D 11-only games | `K003` |
| `graphics.gpu_rebar_and_pcie` | `rules/graphics.toml` | v1 | `proactive` | 68 | Check GPU Resizable BAR and PCIe link width | `K053` |
| `graphics.nvidia_module_health` | `rules/graphics.toml` | v1 | `proactive` | 87 | Check NVIDIA kernel module settings (modeset, VRAM preservation, open module) | `K054` |
| `graphics.amd_dpm_low` | `rules/graphics.toml` | v1 | `proactive` | 88 | Reset AMD GPU DPM performance level from low to auto | `K055` |
| `graphics.vrr_not_capable` | `rules/graphics.toml` | v1 | `proactive` | 64 | Check display VRR capability for Gamescope --adaptive-sync | `K055`, `K029` |
| `graphics.smooth_motion_dlss_fg_conflict` | `rules/graphics.toml` | v1 | `proactive` | 82 | Avoid combining NVIDIA Smooth Motion with in-game DLSS Frame Generation | `K056` |
| `graphics.gamescope_double_upscaling` | `rules/graphics.toml` | v1 | `gamescope.resolution_scaling` | 62 | Avoid Gamescope upscaling when the game includes a built-in temporal upscaler | `K029` |
| `pacing.conflicting_fps_caps` | `rules/pacing.toml` | v1 | `pacing.fps_cap` | 85 | Use one frame-rate limiter at a time | `K037` |
| `proton.local_protonfix_overlap` | `rules/proton.toml` | v1 | `proton.protonfixes` | 65 | Avoid duplicating variables already applied by Protonfixes | `K040` |
| `proton.outdated_runner` | `rules/proton.toml` | v1 | `proton.runner_version` | 70 | Consider a newer Proton release for better compatibility | `K003`, `K040` |
| `proton.stale_prefix_version` | `rules/proton.toml` | v2 | `proton.prefix_version` | 60 | Refresh a Wine prefix after a Proton downgrade or multi-major jump | `K003` |
| `proton.missing_wrapper` | `rules/proton.toml` | v1 | `launch.wrapper` | 88 | Install, fix, or remove missing launch wrapper commands | `K033` |
| `proton.missing_steam_runtime` | `rules/proton.toml` | v1 | `steam.linux_runtime` | 96 | Install required Steam Linux Runtime container | `K047` |
| `proton.launcher_anticheat_runtime` | `rules/proton.toml` | v1 | `proactive` | 92 | Enable launcher Easy Anti-Cheat or BattlEye runtime support | `K049`, `K031` |
| `proton.lutris_missing_umu` | `rules/proton.toml` | v1 | `proactive` | 89 | Install umu-launcher for Lutris Proton runners | `K050`, `K031` |
| `proton.missing_umu_runtime` | `rules/proton.toml` | v1 | `proactive` | 89 | Initialize the umu steamrt3 runtime for non-Steam Proton launches | `K050` |
| `proton.prefix_arch_mismatch` | `rules/proton.toml` | v1 | `proactive` | 91 | Recreate 32-bit Wine prefix for 64-bit game executable | `K051` |
| `proton.prefix_dll_overrides` | `rules/proton.toml` | v1 | `proactive` | 80 | Review leftover DLL overrides in prefix user.reg | `K051` |
| `proton.retired_vkd3d_heap` | `rules/proton.toml` | v1 | `proactive` | 75 | Remove retired PROTON_VKD3D_HEAP variable | `K004`, `K032` |
| `cpu.windows_filesystem` | `rules/system.toml` | v1 | `system.filesystem` | 90 | Avoid NTFS, exFAT, or FAT32 drives for Proton prefixes and games | `K039` |
| `cpu.vm_max_map_count` | `rules/system.toml` | v1 | `vm.max_map_count` | 80 | Raise vm.max_map_count for memory-heavy games | `K038` |
| `cpu.split_lock_mitigate` | `rules/system.toml` | v1 | `kernel.split_lock_mitigate` | 75 | Disable split-lock mitigation to prevent CPU stalls in Windows games | `K038` |
| `cpu.rlimit_nofile` | `rules/system.toml` | v1 | `RLIMIT_NOFILE` | 70 | Raise open file descriptor limit for Proton ESync | `K039` |
| `cpu.flatpak_sandbox_overrides` | `rules/system.toml` | v1 | `proactive` | 88 | Grant missing Flatpak sandbox permissions | `K059` |
| `cpu.low_disk_space` | `rules/system.toml` | v1 | `proactive` | 90 | Free up disk space on game, prefix, or shader-cache drive | `K060` |
| `cpu.memory_swap_health` | `rules/system.toml` | v1 | `proactive` | 78 | Check system swap and vm.swappiness configuration | `K060` |
| `cpu.headless_display` | `rules/system.toml` | v1 | `proactive` | 65 | Verify display output connection | `K055` |

## Detailed Rule Specifications

### Rules from `advice.toml`

#### `cpu.gamemode_ananicy_priority` — Choose one intended CPU-priority manager for this game

- **Metadata:** Version: `v2` · Evaluator: `cpu_priority_overlap` · Reviewed: `2026-11-18` by Codex (source review delegated by project owner)
- **Rationale:** The saved GameMode target and matching installed-file ananicy rules request different niceness values. If ananicy is intended to manage this game, removing its explicit GameMode launch request avoids requesting both policies.
- **Sources:** [`K008`](https://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/README.md), [`K009`](https://gitlab.com/ananicy-cpp/ananicy-cpp/-/blob/3554447c1ca495478bd00e002078847dfd2205d6/src/rules.cpp), [`K014`](https://github.com/benjamimgois/goverlay/tree/1e7284a695bc3e6097b37f4d10edc52515f72d27)
- **Limitations & conditions:**
  - This is conditional configuration guidance, not proof of active contention or lost performance. GameMode can refuse to change a priority another controller already changed.
  - Matching installed filenames also need a selected executable or a same-App-ID rule annotation. Runtime process names, daemon overrides and reload state remain conditions. Unassociated installers, regex-only rules, duplicate definitions, incomplete reads and realtime/idle schedulers do not authorize this action.
  - Removing gamemoderun also removes its other requested behavior, including any GAMEMODERUNEXEC wrapper. Keep it when those features are required; do not disable a shared service from this check.
  - Requires exactly one explicit gamemoderun in supported native Steam launch options. A selected per-game GOverlay gamemode=1 checkbox is reconciled with that command, never counted as another request. Shared profiles are not edited; switch/command mismatches alone do not recommend enabling or disabling GameMode.

#### `cpu.gamemode_power_profile` — Choose one CPU power-policy request for this game

- **Metadata:** Version: `v2` · Evaluator: `cpu_power_overlap` · Reviewed: `2026-11-18` by Codex (source review delegated by project owner)
- **Rationale:** GameMode's explicit desiredgov=performance and the reviewed Intel power-profile driver's powersave governor policy differ. If game-performance and that service are the intended power-policy manager, removing this game's GameMode launch request avoids requesting the competing governor policy.
- **Sources:** [`K008`](https://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/README.md), [`K011`](https://github.com/CachyOS/CachyOS-Settings/blob/f79b237defab24c45c1d49ad570abd9d3dc03609/usr/bin/game-performance), [`K012`](https://gitlab.freedesktop.org/upower/power-profiles-daemon/-/blob/5b4994c8a91290481bef87a5bae95391d0ec677f/src/ppd-driver-intel-pstate.c), [`K014`](https://github.com/benjamimgois/goverlay/tree/1e7284a695bc3e6097b37f4d10edc52515f72d27)
- **Limitations & conditions:**
  - Conditional saved-configuration guidance; no active contention, failed activation or performance loss is claimed. An active P-state powersave governor permits hardware energy/performance preferences and is not itself a problem.
  - Requires a supported native Steam launch, one gamemoderun request, a game-performance request, exact standard-path wrapper hash/size, an observed power-profiles-daemon name, complete Intel P-state/EPP inventory and an explicit saved desiredgov=performance. AMD, missing EPP, other backends, unresolved paths/configuration and unknown defaults do not authorize this action.
  - PATH, the installed daemon implementation, active backend, available performance profile and GameMode overrides remain conditions. Removing gamemoderun also removes its other features and any GAMEMODERUNEXEC wrapper; shared services must not be disabled.
  - Requires exactly one explicit gamemoderun in supported native Steam launch options. A selected per-game GOverlay gamemode=1 checkbox is reconciled with that command, never counted as another request. Shared profiles are not edited; switch/command mismatches alone do not recommend enabling or disabling GameMode.

#### `cpu.gamemode_falcond` — Use the intended controller for this game's falcond profile

- **Metadata:** Version: `v2` · Evaluator: `falcond_overlap` · Reviewed: `2026-11-18` by Codex (source review delegated by project owner)
- **Rationale:** Upstream warns against running falcond alongside GameMode. This launch requests GameMode while the observed falcond configuration enables power-profile control and matching installed-file profiles explicitly request performance mode. If those profiles manage this game, remove its explicit GameMode launch request.
- **Sources:** [`K008`](https://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/README.md), [`K013`](https://github.com/PikaOS-Linux/falcond/blob/98f92fb093fecc7cfa9d728fd015b1ef2942ac37/README.md), [`K014`](https://github.com/benjamimgois/goverlay/tree/1e7284a695bc3e6097b37f4d10edc52515f72d27)
- **Limitations & conditions:**
  - A matching installed filename is a configuration clue, not confirmation that the game runs that process or activates the profile. An idle daemon, generic Proton fallback, unrelated profiles or an unspecified default are insufficient.
  - Requires an observed falcond process name, explicit global power enablement, a resolved profile mode, complete profile/game inventories and explicit performance_mode=true in every matching profile. User fields override by profile name. Missing, ambiguous, mixed or disabled settings withhold this advice.
  - Installed version, custom build paths, daemon overrides, reload state, runtime process names and backend support remain conditions. Keep GameMode when its other features or GAMEMODERUNEXEC are needed; the change affects only this game's explicit Steam wrapper.
  - Requires exactly one explicit gamemoderun in supported native Steam launch options. A selected per-game GOverlay gamemode=1 checkbox is reconciled with that command, never counted as another request. Shared profiles are not edited; switch/command mismatches alone do not recommend enabling or disabling GameMode.

#### `graphics.stale_dri_prime` — Remove an obsolete Mesa PCI GPU selector

- **Metadata:** Version: `v2` · Evaluator: `stale_dri_prime` · Reviewed: `2026-11-19` by Codex (source review delegated by project owner)
- **Rationale:** This saved DRI_PRIME vendor/device ID does not match the completed host PCI inventory. If the card is no longer used, removing the obsolete per-game selector restores the applicable driver's normal selection policy.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html), [`K024`](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/game.py)
- **Limitations & conditions:**
  - A missing host PCI match does not prove the game fails or chooses the wrong GPU. Preserve an external GPU that will be reconnected and deliberate temporary configurations.
  - Only one resolved per-game selector on a native launcher installation is eligible. Shared profiles, repeated assignments, other collected GPU selectors, incomplete inventories and numeric/API indices withhold the action.
  - The driver/layer must use the variable. No replacement GPU, runtime device or performance gain is inferred.

#### `graphics.stale_mesa_device` — Remove an obsolete Mesa Vulkan PCI GPU selector

- **Metadata:** Version: `v2` · Evaluator: `stale_mesa_device` · Reviewed: `2026-11-19` by Codex (source review delegated by project owner)
- **Rationale:** This saved MESA_VK_DEVICE_SELECT vendor/device ID does not match the completed host PCI inventory. If the card is no longer used, removing the obsolete per-game selector restores the selection layer's normal device policy.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html), [`K024`](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/game.py)
- **Limitations & conditions:**
  - A missing host PCI match does not prove application failure, Vulkan visibility or which device is active. Preserve external GPUs and deliberate temporary setups.
  - A single resolved per-game selector and complete PCI inventory are required. Shared profiles, other GPU/visibility controls, repeated assignments, unsupported IDs and the list command are excluded.
  - The game's Vulkan path must use Mesa's device-selection layer. Removing the override does not choose a replacement GPU or establish performance.

#### `graphics.mesa_shader_cache` — Allow Mesa's disk shader cache when its disable override is unintended

- **Metadata:** Version: `v1` · Evaluator: `mesa_shader_cache` · Reviewed: `2026-11-16` by Codex (source review delegated by project owner)
- **Rationale:** An explicit true value disables Mesa's disk shader cache. Setting false permits it without deleting caches or changing Steam's shader-download settings.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html)
- **Limitations & conditions:**
  - No stutter or performance gain is measured or promised.
  - An installed kernel driver does not establish that the game uses Mesa. Keep intentional debugging and storage policies.
  - Only a resolved per-game edit location can produce a proposal; shared global profiles and unsupported launch chains withhold it.

#### `graphics.vkd3d_shader_cache` — Use the normal VKD3D shader cache

- **Metadata:** Version: `v3` · Evaluator: `vkd3d_shader_cache` · Reviewed: `2026-11-19` by Codex (source review delegated by project owner)
- **Rationale:** VKD3D-Proton normally caches compiled shaders for reuse. Leaving the cache path unset permits that policy. An explicit value of 0 disables this component’s own cache.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K010`](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md#shader-cache), [`K004`](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#environment-variables), [`K019`](https://support.cdprojektred.com/en/cyberpunk/pc/sp-technical/issue/1556/cyberpunk-2077-system-requirements), [`K020`](https://store.steampowered.com/app/1361210/Warhammer_40000_Darktide/), [`K021`](https://store.steampowered.com/app/2183900/Warhammer_40000_Space_Marine_2/)
- **Limitations & conditions:**
  - Requires a reviewed entry script and all four matching component DLLs. A documented Direct3D 12 title may also match with the normal renderer selectors unset in checked launch settings. WineD3D and unresolved renderer selection are excluded. A runner version label or missing files alone never enables this action.
  - Keep deliberate application-managed pipeline libraries, game workarounds, debugging and storage policies. An unknown VKD3D_CONFIG value withholds this proposal.
  - An edit requires one resolved per-game declaration. Shared profiles, repeated values, custom paths, disabled gates, native games and known non-D3D12 renderers are excluded.
  - Game use of the identified D3D12 component remains conditional. More disk space may be used; no stutter reduction or FPS gain is promised.

#### `graphics.mesa_software_rendering` — Remove an unintended Mesa OpenGL software-rendering request

- **Metadata:** Version: `v1` · Evaluator: `mesa_software_rendering` · Reviewed: `2026-11-16` by Codex (source review delegated by project owner)
- **Rationale:** LIBGL_ALWAYS_SOFTWARE=true requests software rendering in the relevant Mesa OpenGL path. Setting false stops forcing it; this is not a claim about a Vulkan game's renderer.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html)
- **Limitations & conditions:**
  - Keep deliberate software rendering for remote sessions, debugging and hardware-driver workarounds.
  - Hardware and OpenGL applicability remain explicit conditions; no GPU-selection or FPS outcome is promised.
  - Only a resolved per-game edit location can produce a proposal; shared global profiles and unsupported launch chains withhold it.

#### `cs2.in_game_low_latency` — Choose CS2's in-game low-latency mode

- **Metadata:** Version: `v2` · Evaluator: `cs2_latency`
- **Rationale:** NVIDIA recommends Enabled as the baseline. Enabled + Boost is a deliberate lowest-latency tradeoff, with extra power use and potentially lower FPS. The saved mode lets this advice address your current choice.
- **Sources:** [`K001`](https://www.nvidia.com/en-us/geforce/news/counter-strike-2-released-featuring-nvidia-reflex/), [`K002`](https://github.com/SteamDatabase/GameTracking-CS2/blob/00037586b57e4f3efabf50076a15ce2a6c2f3004/DumpSource2/convars.txt#L8319-L8320)
- **Limitations & conditions:**
  - The NVIDIA guide is Windows-oriented; the Linux menu must expose and honor this setting. No latency reduction is measured here.
  - Saved NVIDIA device selection is configuration, not proof of the active GPU. A matching installed NVIDIA device is required for this candidate.

#### `cs2.native_proton_declarations` — Clean up Windows and Proton options on native Linux games

- **Metadata:** Version: `v2` · Evaluator: `native_proton_declarations` · Priority: `85` · Reviewed: `2026-11-05` by Project owner (conversation approval)
- **Rationale:** This game runs natively on Linux rather than through Proton, so Windows-only Proton, DXVK, VKD3D, and NVAPI variables have no effect here.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
- **Limitations & conditions:**
  - This is configuration cleanup only.
  - If you use a shared launch script or global wrapper across Windows and native games, only edit the per-game profile.

#### `cachyos.legacy_nvapi_toggle` — Replace reliance on the legacy NVAPI enable toggle

- **Metadata:** Version: `v1` · Evaluator: `legacy_nvapi` · Reviewed: `2026-11-05` by Project owner (conversation approval)
- **Rationale:** The exact collected CachyOS entry script does not read PROTON_ENABLE_NVAPI. Its NVAPI controls are PROTON_DISABLE_NVAPI and PROTON_FORCE_NVAPI; availability also depends on runner defaults and the driver.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
- **Limitations & conditions:**
  - Removing an unused Proton toggle is cleanup, not proof that NVAPI is currently active.
  - An external wrapper may interpret the legacy name. Confirm that before removing it from the game's profile; do not edit a shared wrapper globally.
  - Do not replace it blindly with PROTON_FORCE_NVAPI=1: that also spoofs driver/vendor information in this revision.

#### `sm2.upload_heap_trial` — Space Marine 2 upload-heap workaround: applicability unestablished

- **Metadata:** Version: `v2` · Evaluator: `sm2_upload_trial`
- **Rationale:** Older same-game reports describe opposing outcomes from disabling host-visible upload heaps. They do not establish a configuration change for the collected setup.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K004`](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#environment-variables), [`K005`](https://github.com/HansKristian-Work/vkd3d-proton/issues/1406#issuecomment-2351065301), [`K006`](https://github.com/HansKristian-Work/vkd3d-proton/issues/2257)
- **Limitations & conditions:**
  - Reports concern older game/runner/driver versions. Matching the game alone does not validate a workaround.
  - No token change or gameplay comparison is proposed. Guidance requires an applicable documented issue and remedy.
  - This is unrelated to the alternate low-latency fork's game integration or a frame-generation conflict.

#### `graphics.wined3d_low_latency` — Resolve WineD3D and low-latency renderer requests

- **Metadata:** Version: `v1` · Evaluator: `wined3d_low_latency` · Reviewed: `2026-11-18` by Codex (source review delegated by project owner)
- **Rationale:** The reviewed entry script skips VKD3D file selection when WineD3D is requested. If the selected low-latency D3D12 path is intended, remove the conflicting WineD3D request with the explicit numeric 0.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
- **Limitations & conditions:**
  - This describes the exact reviewed runner's saved selection path, not a loaded renderer or a gameplay failure.
  - Requires both explicit requests, verified entry script and all four alternate DLLs, one known per-game WineD3D assignment and supported native Steam/Windows collection. Other versions, shared profiles and unresolved values are excluded.
  - Preserve deliberate WineD3D workarounds and Vulkan requirements. The change does not approve low latency or frame generation for this game and does not promise performance gains.

#### `graphics.vulkan_driver_filter` — Remove an unintended all-driver Vulkan exclusion

- **Metadata:** Version: `v1` · Evaluator: `vulkan_driver_filter` · Reviewed: `2026-11-18` by Codex (source review delegated by project owner)
- **Rationale:** The explicit * disable filter requests excluding every discovered Vulkan driver unless a select filter provides exceptions. Remove the per-game request if this exclusion was unintended.
- **Sources:** [`K015`](https://github.com/KhronosGroup/Vulkan-Loader/blob/71833aaa9d5c51329b898d82b2b0194f670c2ff6/docs/LoaderDriverInterface.md)
- **Limitations & conditions:**
  - Requires one resolved native Steam per-game disable declaration, an installed GPU and no collected select declaration. Unknown select values, shared profiles, repeated disable values and incomplete collection withhold action.
  - Applicable Vulkan loader/version and normal discovery remain conditions. Exclusive direct-driver loading, loader settings, inherited environment and later wrappers are not established.
  - Preserve deliberate debugging, isolation and compatibility filters. Removing this request does not select a GPU, prove Vulkan works or predict performance.

#### `space_marine_2.frame_generation_pacing` — Use standard D3D12 pacing to keep frame generation

- **Metadata:** Version: `v1` · Evaluator: `sm2_frame_generation_pacing` · Reviewed: `2026-11-18` by Codex (source review delegated by project owner)
- **Rationale:** Space Marine 2 has frame generation enabled. The alternate D3D12 pacing component requested by this game documents frame generation as unsupported.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K016`](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md#status--limitations)
- **Limitations & conditions:**
  - Requires a single resolved per-game assignment, saved in-game frame generation enabled, and the matching runner script and alternate DLLs.
  - The player can instead keep the alternate pacing component and turn off frame generation in the game. Saved requests do not prove which component ran.

#### `proton.renderer_default` — Proton's Direct3D renderer choice

- **Metadata:** Version: `v2` · Evaluator: `proton_default` · Reviewed: `2026-11-22` by Codex (source review delegated by project owner)
- **Rationale:** DXVK is the usual Proton path for Direct3D 9–11. WineD3D selects an OpenGL compatibility path. Leaving the override unset preserves the runner’s choices for the game.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K017`](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/README.md#runtime-config-options), [`K018`](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/proton), [`K022`](https://github.com/ValveSoftware/Proton/blob/e2becb87430ca3ff510d949d9e75fa9b401da489/proton), [`K023`](https://github.com/ValveSoftware/Proton/blob/db9e6ffbf24a95b104fb699dd62532c70a2f9a51/proton), [`K031`](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/wine.py#L1174-L1251)
- **Limitations & conditions:**
  - Keep intentional WineD3D workarounds. A GPU inventory or Vulkan driver manifest does not establish DXVK support. Renderer aliases, compatibility flags, DLL overrides and alternate component requests take this check out of scope.
  - Steam checks require a matching installed starter script. Native Lutris checks additionally require a verified Wine library entry, matching named Proton installation, explicit DXVK selection, and one isolated per-game WineD3D request. Inherited environment and gameplay remain unverified.

#### `proton.fsync_default` — Proton's synchronization policy

- **Metadata:** Version: `v1` · Evaluator: `proton_default` · Reviewed: `2026-11-19` by Codex (source review delegated by project owner)
- **Rationale:** The reviewed runner requests FSync unless its compatibility settings disable it. Leaving PROTON_NO_FSYNC unset preserves game-specific decisions.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K017`](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/README.md#runtime-config-options), [`K018`](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/proton), [`K022`](https://github.com/ValveSoftware/Proton/blob/e2becb87430ca3ff510d949d9e75fa9b401da489/proton), [`K023`](https://github.com/ValveSoftware/Proton/blob/db9e6ffbf24a95b104fb699dd62532c70a2f9a51/proton)
- **Limitations & conditions:**
  - Kernel capabilities, the Wine build and other synchronization mechanisms determine which mechanism runs. Preserve intentional synchronization workarounds.
  - Applies to saved Steam launch settings and a matching installed starter script. Inherited environment, runner user settings and gameplay remain unverified.

#### `proton.session_logging` — Proton debug logging during normal play

- **Metadata:** Version: `v1` · Evaluator: `proton_default` · Reviewed: `2026-11-19` by Codex (source review delegated by project owner)
- **Rationale:** PROTON_LOG=1 asks the runner to write a session debug log. Ordinary play can use the default once troubleshooting is finished.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K017`](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/README.md#runtime-config-options), [`K018`](https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/proton), [`K022`](https://github.com/ValveSoftware/Proton/blob/e2becb87430ca3ff510d949d9e75fa9b401da489/proton), [`K023`](https://github.com/ValveSoftware/Proton/blob/db9e6ffbf24a95b104fb699dd62532c70a2f9a51/proton)
- **Limitations & conditions:**
  - Only the explicit numeric 1 in a single per-game source qualifies. A past log or a custom channel list does not trigger this change. Removing the option leaves existing logs intact.
  - Applies to saved Steam launch settings and a matching installed starter script. Inherited environment, runner user settings and gameplay remain unverified.

#### `cyberpunk.frame_generation_gpu` — Match Cyberpunk's saved DLSS frame-generation mode to the configured GPU

- **Metadata:** Version: `v1` · Evaluator: `cyberpunk_frame_generation` · Reviewed: `2026-11-19` by Codex (source review delegated by project owner)
- **Rationale:** The game's stock NVIDIA single-frame and multi-frame modes support different GPU generations. The per-user mode, multiplier, PCI identity and selected configuration determine whether a correction applies.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html), [`K025`](https://www.cyberpunk.net/en/news/51296/patch-2-21), [`K026`](https://download.nvidia.com/XFree86/Linux-x86_64/575.64/README/supportedchips.html), [`K027`](https://www.nvidia.com/en-us/geforce/news/dlss-4-5-dynamic-multi-frame-generation-6x-mode-released/)
- **Limitations & conditions:**
  - Requires a fresh, readable per-user graphics setting for Steam App ID 1091500. Other frame-generation implementations and idle multipliers receive no DLSS advice.
  - Only a single inventoried adapter or an isolated explicit PCI device selection that restricts Vulkan visibility qualifies. Conflicting or unresolved choices, incomplete inventory and unknown NVIDIA IDs withhold the action.
  - Applies only to the stock implementation. Known replacement indicators and unread mod-marker directories suppress advice. Preserve intentional mods, driver overrides and alternate-GPU setups. Runtime GPU use remains unverified.

#### `steam.wrapper_argument` — Start the intended tool before the Steam game

- **Metadata:** Version: `v1` · Evaluator: `steam_wrapper` · Reviewed: `2026-11-20` by Codex (source review delegated by project owner)
- **Rationale:** A tool name in the game-argument position does not start a wrapper. Steam substitutes the game command at %command%.
- **Sources:** [`K008`](https://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/README.md), [`K028`](https://github.com/flightlessmango/MangoHud/blob/992103e4fb744897826de04ea00a2f71e7018214/README.md#normal-usage), [`K029`](https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/README.md#examples), [`K030`](https://partner.steamgames.com/doc/steamhardware/steamframe/loadgames?l=english)
- **Limitations & conditions:**
  - Matches a whole, literal per-game Steam field naming GameMode, MangoHud or Gamescope, with an optional leading %command%.
  - Tool availability in the Steam launch environment and the user's intent require confirmation.

#### `steam.gamescope_overlay` — Use the supported MangoHud overlay inside Gamescope

- **Metadata:** Version: `v1` · Evaluator: `steam_wrapper` · Reviewed: `2026-11-20` by Codex (source review delegated by project owner)
- **Rationale:** MangoHud documents the standalone wrapper as unsupported with Gamescope. Gamescope's --mangoapp option requests the supported overlay.
- **Sources:** [`K028`](https://github.com/flightlessmango/MangoHud/blob/992103e4fb744897826de04ea00a2f71e7018214/README.md#normal-usage), [`K029`](https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/README.md#examples)
- **Limitations & conditions:**
  - Matches one Gamescope invocation and one standalone MangoHud wrapper in the selected Steam command.
  - The installed Gamescope build, mangoapp availability and overlay use during play remain unverified.

#### `graphics.vkd3d_descriptor_heap` — Enable VKD3D descriptor heap for DirectX 12

- **Metadata:** Version: `v1` · Evaluator: `vkd3d_descriptor_heap` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** VKD3D-Proton's VK_EXT_descriptor_heap path can improve DirectX 12 CPU overhead and frame times when the game uses Direct3D 12, the selected runner ships vkd3d-proton 3.1 or newer, and the host Vulkan driver exposes VK_EXT_descriptor_heap. GSA checks for documented exceptions and prefix d3d12core crash dumps first, respects explicit no_descriptor_heap opt-outs, and recommends removing descriptor_heap or setting no_descriptor_heap if crashes occur.
- **Sources:** [`K004`](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#environment-variables), [`K032`](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/include/private/config_flag_decl.h)
- **Limitations & conditions:**
  - Evaluates each game from its collected Direct3D 12 evidence, selected VKD3D-Proton capability, unprivileged host Vulkan probe, and sanitized prefix Unreal Engine crash contexts. Static evidence does not guarantee compatibility in every game or scene; revert using the undo steps if glitches, crashes or regressions occur.
  - Multi-API games (such as Direct3D 11 and Direct3D 12) only use VKD3D-Proton when launched in Direct3D 12 mode. Host Vulkan probe results reflect the host loader and may differ inside custom containers or overridden driver environments.
  - Requires a single resolved per-game configuration source on a native Steam, Lutris, Heroic or Faugus installation. Shared global profiles, unknown VKD3D_CONFIG tokens, WineD3D overrides and ambiguous multi-GPU setups without an explicit GPU selector withhold edits.

#### `proton.ntsync` — Enable kernel NTSYNC synchronization when supported

- **Metadata:** Version: `v1` · Target: `PROTON_USE_NTSYNC` · Evaluator: `proactive` · Priority: `60` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** Your kernel exposes the NTSYNC device and this Proton build supports it, reducing Windows thread-synchronization CPU overhead.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Trade-off: tiny chance of game-specific timing bugs; revert to ESync or FSync if a title behaves oddly.

#### `proton.wayland` — Opt in to Proton's native Wayland driver when needed

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** PROTON_ENABLE_WAYLAND=1 runs compatible Proton builds directly on Wayland instead of XWayland (required for native Wayland HDR), but disables Steam Overlay.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Disables Steam Overlay. Recommended proactively only for HDR; excluded inside Gamescope and on X11.

#### `proton.hdr_prerequisites` — Ensure Wayland or Gamescope is enabled for Proton HDR

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-17` by Project owner (conversation approval)
- **Rationale:** PROTON_ENABLE_HDR=1 requires either Proton's native Wayland driver (PROTON_ENABLE_WAYLAND=1) or a Gamescope HDR session to expose HDR output, and modern Mesa 25.1+ / NVIDIA 595+ drivers no longer need legacy ENABLE_HDR_WSI=1.
- **Sources:** [`K033`](https://wiki.cachyos.org/configuration/gaming/), [`K048`](https://wiki.archlinux.org/title/HDR_monitor_support)
- **Limitations & conditions:**
  - Monitor and compositor HDR enablement remain separate display settings.

#### `proton.dlss_upgrade` — Upgrade bundled DLSS libraries when supported

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** PROTON_DLSS_UPGRADE=1 lets a supporting Proton build supply newer DLSS libraries for games shipping NVIDIA DLSS super-resolution or frame-generation DLLs on NVIDIA RTX 20+ hardware.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Withheld and warned against when anti-cheat files are detected. Requires NVIDIA RTX 20+ and DLSS DLLs. Revert if visual artifacts occur.

#### `proton.fsr4_upgrade` — Upgrade bundled AMD FSR libraries to FSR 4 when supported

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** PROTON_FSR4_UPGRADE=1 (RDNA 4) or PROTON_FSR4_RDNA3_UPGRADE=1 (RDNA 3) enables Proton's FSR 4 library upgrade path for games bundling AMD FidelityFX FSR 3.1+ DLLs.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Requires compatible AMD RDNA 3/4 hardware and FSR 3.1+ game support; withheld when anti-cheat markers are detected.

#### `proton.xess_upgrade` — Upgrade bundled Intel XeSS libraries when supported

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** PROTON_XESS_UPGRADE=1 lets a supporting Proton build supply newer XeSS libraries for games shipping libxess.dll.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Withheld and warned against when anti-cheat markers are detected; revert if XeSS artifacts occur.

#### `proton.local_shader_cache` — Keep per-game local shader caches with supporting Proton builds

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** PROTON_LOCAL_SHADER_CACHE=1 isolates compiled shaders per game prefix so global shader cache eviction does not force recompilation stutter.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Requires a Proton script supporting PROTON_LOCAL_SHADER_CACHE and uses additional disk space per game.

#### `proton.wow64_and_laa` — Match 32-bit WoW64 and Large Address Aware options to the game binary

- **Metadata:** Version: `v1` · Target: `PROTON_USE_WOW64` · Evaluator: `proactive` · Priority: `25` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** 32-bit Windows games without anti-cheat can optionally use Wine's modern WoW64 mode, whereas PROTON_FORCE_LARGE_ADDRESS_AWARE has no effect on 64-bit games.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Optional opt-in: skipped when anti-cheat markers exist, and some legacy 32-bit DRM or mod loaders prefer multilib Wine.

#### `proton.pipewire` — Optional native PipeWire audio driver for Proton

- **Metadata:** Version: `v1` · Target: `PROTON_USE_PIPEWIRE` · Evaluator: `proactive` · Priority: `20` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** PROTON_USE_PIPEWIRE=1 enables Proton's direct PipeWire audio driver instead of PulseAudio bridging when supported by your runner.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Optional opt-in: some games and headsets experience microphone regressions or crackling under Wine PipeWire; revert if voice chat or audio breaks.

#### `proton.unsupported_flag` — Remove Proton options not read by the selected runner

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** Static scanning of the selected runner's proton script found configured PROTON_* switches that this build does not read.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - External wrapper scripts may still read a variable independently. Switching to a fork that supports the flag is an alternative to removing it.

#### `graphics.nvidia_shader_cache` — Keep NVIDIA shader cache roomy and clean up mismatched GPU variables

- **Metadata:** Version: `v1` · Target: `__GL_SHADER_DISK_CACHE_SIZE` · Evaluator: `proactive` · Priority: `55` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** Setting a 12 GiB __GL_SHADER_DISK_CACHE_SIZE limit prevents NVIDIA's small default cache from evicting shaders without growing without bound, and GPU flags targeting missing hardware have no effect.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html), [`K035`](https://download.nvidia.com/XFree86/Linux-x86_64/580.82.09/README/openglenvvariables.html)
- **Limitations & conditions:**
  - Uses up to 12 GiB for NVIDIA's shader cache unless per-game PROTON_LOCAL_SHADER_CACHE=1 is already enabled.

#### `graphics.obsolete_dxvk` — Clean up obsolete DXVK and debug overlay variables

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** DXVK 3.0 removed DXVK_FRAME_RATE, upstream DXVK 2.x+ ignores DXVK_ASYNC, DXVK_STATE_CACHE=0 disables caching, and PROTON_DLSS_INDICATOR=1 leaves a debug watermark enabled.
- **Sources:** [`K034`](https://github.com/doitsujin/dxvk/releases/tag/v3.0), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Preserve DXVK_ASYNC if using a custom dxvk-gplasync build, and keep debug flags while actively troubleshooting.

#### `cpu.power_wrapper` — Use the right CPU performance wrapper for your system

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `50` · Reviewed: `2026-12-02` by Project owner (conversation approval)
- **Rationale:** Using game-performance (with power-profiles-daemon or tuned-ppd) or GameMode (where supported without conflicting schedulers) keeps CPU boost policies tuned for gaming.
- **Sources:** [`K008`](https://github.com/FeralInteractive/gamemode/blob/c54d6d4243b0dd0afcb49f2c9836d432da171a2b/README.md), [`K011`](https://github.com/CachyOS/CachyOS-Settings/blob/f79b237defab24c45c1d49ad570abd9d3dc03609/usr/bin/game-performance), [`K033`](https://wiki.cachyos.org/configuration/gaming/), [`K036`](https://docs.bazzite.gg/Gaming/Game_Launchers/)
- **Limitations & conditions:**
  - Avoid stacking GameMode with game-performance, sched_ext, or ananicy-cpp.

#### `proton.dxvk_d3d8` — Translate Direct3D 8 through DXVK when supported

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Teamwork M1 worker (source review delegated by project owner)
- **Rationale:** PROTON_DXVK_D3D8=1 routes Direct3D 8 games through DXVK (Vulkan) instead of WineD3D OpenGL when d3d8 imports are detected and the runner supports it.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Excluded when WineD3D is explicitly requested. Revert if an older Direct3D 8 title relies on WineD3D quirks.

#### `proton.nvapi_policy` — Resolve conflicting NVAPI, GPU-hiding, and NVIDIA library flags

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Teamwork M1 worker (source review delegated by project owner)
- **Rationale:** PROTON_DISABLE_NVAPI blocks DLSS and Reflex on NVIDIA GPUs, PROTON_HIDE_NVIDIA_GPU conflicts with DLSS upgrade or forced NVAPI, and PROTON_NVIDIA_LIBS does not apply on non-NVIDIA hosts or with PROTON_USE_WOW64=1.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Preserve intentional troubleshooting overrides when deliberately testing without NVAPI or WoW64.

#### `proton.optiscaler_anticheat` — Avoid OptiScaler DLL injection on anti-cheat titles

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Teamwork M1 worker (source review delegated by project owner)
- **Rationale:** PROTON_USE_OPTISCALER replaces or hooks upscaler libraries and can trigger integrity failures or kicks when Easy Anti-Cheat or BattlEye is present.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Applies only when anti-cheat files are observed in the game directory and PROTON_USE_OPTISCALER is enabled.

#### `proton.sdl_alias` — Remove shadowed PROTON_PREFER_SDL when PROTON_USE_SDL is set

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Teamwork M1 worker (source review delegated by project owner)
- **Rationale:** PROTON_USE_SDL takes precedence over PROTON_PREFER_SDL in Proton, leaving PROTON_PREFER_SDL redundant when both are configured.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
- **Limitations & conditions:**
  - Keep PROTON_PREFER_SDL only if an external wrapper reads that name independently.

#### `graphics.shader_cache_size` — Configure Mesa shader cache size and clean up mismatched cache limits

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Teamwork M1 worker (source review delegated by project owner)
- **Rationale:** Setting MESA_SHADER_CACHE_MAX_SIZE=12G expands Mesa's shader cache ceiling on AMD or Intel GPUs, while vendor-specific cache size variables have no effect on absent GPU vendors.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html), [`K033`](https://wiki.cachyos.org/configuration/gaming/), [`K035`](https://download.nvidia.com/XFree86/Linux-x86_64/580.82.09/README/openglenvvariables.html)
- **Limitations & conditions:**
  - Skip MESA_SHADER_CACHE_MAX_SIZE if already set globally in environment.d, and revert if disk space is limited.

#### `graphics.leftover_debug_flags` — Clean up leftover RADV_DEBUG and DXVK_HUD diagnostic flags

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Reviewed: `2026-12-02` by Teamwork M1 worker (source review delegated by project owner)
- **Rationale:** Leftover RADV_DEBUG options can hurt performance or visual correctness, and DXVK_HUD adds overlay clutter or overlaps with MangoHud during ordinary play.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html), [`K037`](https://github.com/doitsujin/dxvk/blob/a78a467cadb22bee928904290cf8e7921b121851/README.md)
- **Limitations & conditions:**
  - Keep RADV_DEBUG for intentional driver workarounds and DXVK_HUD when actively troubleshooting.

#### `graphics.amd_vulkan_icd` — Prefer Mesa RADV over AMDVLK for AMD Vulkan gaming

- **Metadata:** Version: `v1` · Target: `AMD_VULKAN_ICD` · Evaluator: `proactive` · Priority: `70` · Reviewed: `2026-12-02` by Teamwork M1 worker (source review delegated by project owner)
- **Rationale:** AMD_VULKAN_ICD overrides Mesa RADV (the default open-source AMD Vulkan driver); removing unnecessary overrides or selecting RADV improves DXVK and VKD3D-Proton compatibility.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Keep AMDVLK only if you specifically tested this title and require it.

#### `graphics.gamescope_nvidia_upscale_fifo` — Avoid Gamescope upscaler + VSync crash on NVIDIA

- **Metadata:** Version: `v1` · Target: `DXVK_CONFIG` · Evaluator: `proactive` · Priority: `75` · Reviewed: `2026-12-17` by Project owner (conversation approval)
- **Rationale:** On NVIDIA proprietary drivers, Gamescope's pre-emptive upscaling path with non-default filters (-F fsr, nis, nearest, pixel, sgsr) and resolution scaling crashes gamescope-wl with a Vulkan semaphore import error when a Vulkan/DXVK/VKD3D swapchain presents with strict VSync (VK_PRESENT_MODE_FIFO_KHR). Setting DXVK_CONFIG=dxgi.syncInterval=0 (DXVK), VKD3D_SWAPCHAIN_PRESENT_MODE=IMMEDIATE (Direct3D 12), disabling in-game VSync, or leaving the Gamescope upscaler filter off prevents the crash.
- **Sources:** [`K029`](https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/README.md#examples), [`K037`](https://github.com/doitsujin/dxvk/blob/a78a467cadb22bee928904290cf8e7921b121851/README.md), [`K045`](https://github.com/ValveSoftware/gamescope/issues/1662)
- **Limitations & conditions:**
  - Only affects Vulkan, DXVK, and VKD3D-Proton swapchains presenting with strict VSync (FIFO) while Gamescope scales with a non-linear -F filter on the NVIDIA proprietary driver. Games with in-game VSync off, non-FIFO present modes, OpenGL/WineD3D rendering, or Gamescope WSI disabled do not crash.
  - Raised to Medium priority when VSync (FIFO) is evidenced in saved game or pacing configs, and Low priority when in-game VSync state is unverified.

### Rules from `rules/cpu.toml`

#### `cpu.sched_ext_conflict` — Avoid stacking GameMode or ananicy-cpp on top of sched_ext

- **Metadata:** Version: `v1` · Target: `cpu.sched_ext` · Priority: `72` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** A kernel sched_ext scheduler is already active on this system, so extra CPU renice or scheduling tweaks from GameMode or ananicy-cpp are usually redundant or counterproductive.
- **Sources:** [`K044`](https://wiki.cachyos.org/configuration/sched-ext/), [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - Using game-performance to toggle power-profiles-daemon alone stays safe alongside sched_ext.

#### `cpu.scaling_driver_policy` — Check CPU scaling driver and governor policy

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `84` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Using legacy acpi-cpufreq with the powersave governor pins CPU clocks to minimum, and modern AMD Ryzen CPUs (Zen 2+ with CPPC) perform better with amd-pstate-epp than legacy acpi-cpufreq.
- **Sources:** [`K057`](https://www.kernel.org/doc/html/latest/admin-guide/pm/cpufreq.html)
- **Limitations & conditions:**
  - Pre-Zen AMD CPUs without CPPC remain on acpi-cpufreq.

#### `cpu.amd_x3d_vcache_mode` — Prefer 3D V-Cache CCD scheduling on dual-CCD AMD X3D CPUs

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `74` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** On dual-CCD AMD Ryzen X3D processors (such as 7950X3D and 9950X3D), amd_x3d_mode=frequency biases scheduling toward the non-3D CCD rather than the 3D V-Cache CCD.
- **Sources:** [`K058`](https://www.kernel.org/doc/html/latest/arch/x86/topology.html)
- **Limitations & conditions:**
  - Switch back to frequency mode if non-gaming compute workloads benefit from higher boost clocks.

#### `cpu.hybrid_pe_topology` — Consider WINE_CPU_TOPOLOGY P-core pinning if hybrid Intel CPUs stutter

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `40` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** On Intel Hybrid P+E CPUs, Windows games under Wine/Proton can occasionally schedule render threads onto Efficiency cores unless constrained with WINE_CPU_TOPOLOGY.
- **Sources:** [`K058`](https://www.kernel.org/doc/html/latest/arch/x86/topology.html)
- **Limitations & conditions:**
  - Apply only if frame pacing stutters; modern Linux kernels with EEVDF and Intel Thread Director handle many titles automatically.

### Rules from `rules/games.toml`

#### `bodycam.dlss_frame_generation` — Disable DLSS Frame Generation in Bodycam to avoid Proton crashes

- **Metadata:** Version: `v1` · Target: `AllowDLSSGSwapchain` · Evaluator: `bodycam_dlss_frame_generation` · Priority: `80` · Reviewed: `2026-12-15` by Project owner (conversation approval)
- **Rationale:** Bodycam's saved Engine.ini enables NVIDIA DLSS Frame Generation (AllowDLSSGSwapchain=1). On Linux under Proton/VKD3D-Proton, Bodycam's Streamline DLSS-G swapchain integration triggers D3D12 descriptor-heap (d3d12core) and UE5 RHIThread access-violation crashes in the lobby and during play.
- **Sources:** [`K046`](https://www.protondb.com/app/2406770)
- **Limitations & conditions:**
  - Applies only to Bodycam (Steam App ID 2406770) running via Windows compatibility (Proton/Wine) when AllowDLSSGSwapchain=1 is saved in Bodycam/Saved/Config/Windows/Engine.ini.
  - Standard NVIDIA DLSS upscaling and DLAA are unaffected; only DLSS Frame Generation needs to be turned off.
  - Future Bodycam, NVIDIA Streamline, or VKD3D-Proton updates may resolve this crash; re-test if desired and keep Frame Generation if it runs stably on your build.

### Rules from `rules/graphics.toml`

#### `graphics.vulkan_icd_health` — Ensure hardware Vulkan drivers (and 32-bit support) are installed

- **Metadata:** Version: `v1` · Target: `system.vulkan_icd` · Priority: `95` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Games running through DXVK or VKD3D-Proton depend on a working hardware Vulkan driver (ICD); missing drivers or software-only llvmpipe cause severe slowdowns or launch failures.
- **Sources:** [`K041`](https://github.com/KhronosGroup/Vulkan-Loader/blob/main/docs/LoaderInterfaceArchitecture.md)
- **Limitations & conditions:**
  - Requires installing your distro's hardware Vulkan driver package (and 32-bit multilib Vulkan package for 32-bit games).

#### `graphics.hybrid_prime_offload` — Clean up conflicting hybrid-GPU PRIME offload flags

- **Metadata:** Version: `v1` · Target: `__NV_PRIME_RENDER_OFFLOAD` · Priority: `78` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Combining NVIDIA and Mesa PRIME offload variables—or leaving PRIME offload flags set on a single-GPU system—can send rendering to the wrong GPU or do nothing.
- **Sources:** [`K007`](https://docs.mesa3d.org/envvars.html), [`K035`](https://download.nvidia.com/XFree86/Linux-x86_64/580.82.09/README/openglenvvariables.html)
- **Limitations & conditions:**
  - Keep explicit PRIME variables only if your laptop setup intentionally routes a specific adapter.

#### `graphics.obsolete_radv_perftest` — Remove outdated RADV_PERFTEST placeholder flags

- **Metadata:** Version: `v1` · Target: `RADV_PERFTEST` · Priority: `76` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Modern Mesa RADV already enables ACO and GPL by default (and retired old nggc and sam toggles), so leaving aco, gpl, nggc, or sam in RADV_PERFTEST has no benefit.
- **Sources:** [`K042`](https://docs.mesa3d.org/drivers/radv.html)
- **Limitations & conditions:**
  - Other active RADV_PERFTEST tokens (if any) are preserved.

#### `graphics.nvapi_capability` — Keep NVAPI enabled for NVIDIA DLSS and Reflex titles

- **Metadata:** Version: `v1` · Target: `DXVK_ENABLE_NVAPI` · Priority: `74` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Disabling dxvk-nvapi or Reflex on an NVIDIA GPU prevents games with bundled NVIDIA libraries from using DLSS or NVIDIA Reflex, while forcing NVAPI on non-NVIDIA hardware has no effect.
- **Sources:** [`K043`](https://github.com/jp7677/dxvk-nvapi/blob/0f26995d8126617d4d99f62c9571715fc7765da1/README.md)
- **Limitations & conditions:**
  - Keep NVAPI disabled only if you specifically disabled it to work around a crash in this game.

#### `graphics.launcher_dxvk_vkd3d_disabled` — Re-enable DXVK or VKD3D-Proton in launcher settings

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `84` · Launchers: `heroic`, `lutris`, `bottles` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Your launcher explicitly disables DXVK or VKD3D-Proton for a confirmed Direct3D 9-11 or Direct3D 12 Windows title, forcing slow WineD3D OpenGL fallback or breaking Direct3D 12.
- **Sources:** [`K049`](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/blob/main/src/backend/storeManagers/legendary/games.ts), [`K031`](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/wine.py#L1174-L1251), [`K052`](https://github.com/bottlesdevs/Bottles/blob/main/bottles/backend/models/config.py)
- **Limitations & conditions:**
  - Keep DXVK disabled only if you intentionally prefer WineD3D OpenGL for a specific compatibility workaround.

#### `graphics.launcher_nvapi_disabled` — Keep DXVK-NVAPI enabled in launcher settings for DLSS titles

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `73` · Launchers: `heroic`, `lutris`, `bottles` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Your launcher explicitly disables DXVK-NVAPI on a proprietary NVIDIA RTX setup for a title bundling DLSS or Streamline libraries, hiding DLSS and NVIDIA Reflex.
- **Sources:** [`K043`](https://github.com/jp7677/dxvk-nvapi/blob/0f26995d8126617d4d99f62c9571715fc7765da1/README.md), [`K049`](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/blob/main/src/backend/storeManagers/legendary/games.ts), [`K052`](https://github.com/bottlesdevs/Bottles/blob/main/bottles/backend/models/config.py)
- **Limitations & conditions:**
  - Keep NVAPI disabled only if deliberately troubleshooting a crash in this title.

#### `graphics.vkd3d_dxr_unsupported` — Remove VKD3D_CONFIG DXR flags when Vulkan ray tracing is unavailable

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `78` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** VKD3D_CONFIG enables DXR ray tracing, but the probed Vulkan hardware device does not expose VK_KHR_ray_tracing_pipeline and VK_KHR_acceleration_structure.
- **Sources:** [`K004`](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#environment-variables), [`K041`](https://github.com/KhronosGroup/Vulkan-Loader/blob/main/docs/LoaderInterfaceArchitecture.md)
- **Limitations & conditions:**
  - Host vulkaninfo probe reflects the host Vulkan loader; container runtimes may expose different ICDs.

#### `graphics.proton_no_d3d11_on_d3d11_only` — Remove PROTON_NO_D3D11=1 on Direct3D 11-only games

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `93` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** PROTON_NO_D3D11=1 disables Direct3D 11, but completed static PE inspection found only Direct3D 11 imports and no Direct3D 12, Vulkan, or OpenGL fallback.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
- **Limitations & conditions:**
  - Keep PROTON_NO_D3D11=1 only if an external launcher argument or plugin switches the game to a non-D3D11 backend.

#### `graphics.gpu_rebar_and_pcie` — Check GPU Resizable BAR and PCIe link width

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `68` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Sysfs PCI device telemetry indicates either Resizable BAR is disabled (BAR1 <= 256 MiB) or the GPU is running at a narrower PCIe link width than its hardware maximum.
- **Sources:** [`K053`](https://www.kernel.org/doc/html/latest/PCI/pci.html)
- **Limitations & conditions:**
  - Integrated GPUs sharing system memory can report <= 256 MiB BAR1 apertures normally.

#### `graphics.nvidia_module_health` — Check NVIDIA kernel module settings (modeset, VRAM preservation, open module)

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `87` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Missing nvidia_drm.modeset=1 breaks Wayland/Gamescope presentation, PreserveVideoMemoryAllocations=0 risks VRAM corruption on resume, and NVIDIA 560+ recommends the open kernel module for RTX 20+ GPUs.
- **Sources:** [`K054`](https://download.nvidia.com/XFree86/Linux-x86_64/580.82.09/README/kernel_open.html)
- **Limitations & conditions:**
  - Keep the proprietary module on pre-Turing GTX 10/older GPUs or when a specific system workaround requires it.

#### `graphics.amd_dpm_low` — Reset AMD GPU DPM performance level from low to auto

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `88` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Sysfs power_dpm_force_performance_level is set to low, pinning AMD GPU clocks to minimum frequencies during play.
- **Sources:** [`K055`](https://www.kernel.org/doc/html/latest/gpu/amdgpu/thermal.html)
- **Limitations & conditions:**
  - Keep low only when deliberately testing ultra-low-power limits.

#### `graphics.vrr_not_capable` — Check display VRR capability for Gamescope --adaptive-sync

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `64` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Gamescope requests --adaptive-sync, while connected AMD/Intel DRM outputs report vrr_capable=0 in sysfs.
- **Sources:** [`K055`](https://www.kernel.org/doc/html/latest/gpu/amdgpu/thermal.html), [`K029`](https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/README.md#examples)
- **Limitations & conditions:**
  - vrr_capable sysfs reporting is checked for AMD and Intel DRM connectors only; NVIDIA proprietary connectors do not reliably expose vrr_capable in sysfs.

#### `graphics.smooth_motion_dlss_fg_conflict` — Avoid combining NVIDIA Smooth Motion with in-game DLSS Frame Generation

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `82` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** NVPRESENT_ENABLE_SMOOTH_MOTION=1 enables driver-level frame generation while the game's saved configuration already enables DLSS Frame Generation, causing double-interpolated frames and extra latency.
- **Sources:** [`K056`](https://download.nvidia.com/XFree86/Linux-x86_64/595.45/README/openglenvvariables.html)
- **Limitations & conditions:**
  - Keep NVPRESENT_ENABLE_SMOOTH_MOTION=1 only if you turn off in-game DLSS Frame Generation.

#### `graphics.gamescope_double_upscaling` — Avoid Gamescope upscaling when the game includes a built-in temporal upscaler

- **Metadata:** Version: `v1` · Target: `gamescope.resolution_scaling` · Evaluator: `proactive` · Priority: `62` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Running Gamescope at a lower nested game resolution (-w/-h below -W/-H, or with a spatial -F fsr/nis/sgsr filter) adds a second post-UI spatial scaling pass on top of the game's built-in temporal upscaler (DLSS, FSR 2/3/4, or XeSS), softening the image and HUD while adding GPU filter overhead. Matching Gamescope's game resolution to the display output and letting the game's temporal upscaler handle scaling in a single pass yields sharper visuals, native-resolution UI, and lower overhead.
- **Sources:** [`K029`](https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/README.md#examples)
- **Limitations & conditions:**
  - Skips pixel-art Nearest/Pixel integer filters and downsampling (nested resolution higher than output).
  - DLSS is only counted on NVIDIA GPUs; FSR and XeSS apply across vendors. Keep Gamescope scaling only if a specific title's built-in upscaler is broken or fails to scale its UI.

### Rules from `rules/pacing.toml`

#### `pacing.conflicting_fps_caps` — Use one frame-rate limiter at a time

- **Metadata:** Version: `v1` · Target: `pacing.fps_cap` · Priority: `85` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Multiple active FPS caps can fight each other, introducing uneven frame pacing or extra input latency.
- **Sources:** [`K037`](https://github.com/doitsujin/dxvk/blob/a78a467cadb22bee928904290cf8e7921b121851/README.md)
- **Limitations & conditions:**
  - Leave one preferred limiter (in-game, MangoHud, DXVK, or Gamescope) and turn the others off.

### Rules from `rules/proton.toml`

#### `proton.local_protonfix_overlap` — Avoid duplicating variables already applied by Protonfixes

- **Metadata:** Version: `v1` · Target: `proton.protonfixes` · Priority: `65` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Your runner already applies built-in Protonfixes for this game, so repeating the same variables manually can cause surprises if the fix is updated later.
- **Sources:** [`K040`](https://github.com/Open-Wine-Components/umu-protonfixes)
- **Limitations & conditions:**
  - Keep your manual override only if you deliberately want a different value than the built-in fix.

#### `proton.outdated_runner` — Consider a newer Proton release for better compatibility

- **Metadata:** Version: `v1` · Target: `proton.runner_version` · Priority: `70` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Your selected runner is from an older Proton generation and misses newer DXVK, VKD3D-Proton, Wayland, and NTSync improvements.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton), [`K040`](https://github.com/Open-Wine-Components/umu-protonfixes)
- **Limitations & conditions:**
  - Keep an older Proton release only if this specific game is known to regress on newer Proton builds.

#### `proton.stale_prefix_version` — Refresh a Wine prefix after a Proton downgrade or multi-major jump

- **Metadata:** Version: `v2` · Target: `proton.prefix_version` · Priority: `60` · Reviewed: `2026-12-18` by Teamwork S3-M2 maintainer
- **Rationale:** This game's Wine prefix was initialized by a newer Proton release (prefix downgrade) or an older release at least two major versions behind the selected runner, which can leave incompatible registry entries or runtime files behind. Normal 1-major forward migrations are handled automatically by Proton.
- **Sources:** [`K003`](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
- **Limitations & conditions:**
  - Recreating a Wine prefix removes prefix-local saves or installed redistributables unless backed up first.

#### `proton.missing_wrapper` — Install, fix, or remove missing launch wrapper commands

- **Metadata:** Version: `v1` · Target: `launch.wrapper` · Priority: `88` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Your launch configuration requests wrapper tools or explicit wrapper scripts that were not found or lack executable permissions on this host, which can silently break launches or disable overlays.
- **Sources:** [`K033`](https://wiki.cachyos.org/configuration/gaming/)
- **Limitations & conditions:**
  - If you launch inside a custom container or Flatpak sandbox that bundles these tools, ignore host absence.

#### `proton.missing_steam_runtime` — Install required Steam Linux Runtime container

- **Metadata:** Version: `v1` · Target: `steam.linux_runtime` · Priority: `96` · Reviewed: `2026-12-17` by Project owner (conversation approval)
- **Rationale:** The selected Proton or compatibility tool declares a required Steam Linux Runtime that was not found in your Steam library. Launching without it commonly fails immediately or crashes at startup.
- **Sources:** [`K047`](https://github.com/ValveSoftware/steam-runtime/blob/63a2b0050a4466a92b5c314eef1e0de93c5f53f4/README.md)
- **Limitations & conditions:**
  - Checks installed Steam library manifests on disk; Steam may still download the runtime on first launch if online.

#### `proton.launcher_anticheat_runtime` — Enable launcher Easy Anti-Cheat or BattlEye runtime support

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `92` · Launchers: `heroic`, `lutris` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Anti-cheat files (Easy Anti-Cheat or BattlEye) were detected in this game, while your launcher explicitly disables the Proton anti-cheat runtime bridge.
- **Sources:** [`K049`](https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher/blob/main/src/backend/storeManagers/legendary/games.ts), [`K031`](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/wine.py#L1174-L1251)
- **Limitations & conditions:**
  - Requires the matching Proton anti-cheat runtime when playing online; single-player/offline modes may not need it.

#### `proton.lutris_missing_umu` — Install umu-launcher for Lutris Proton runners

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `89` · Launchers: `lutris` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Lutris is configured to launch this game with a Proton build, but no executable umu-run / umu-launcher binary was found in Lutris's checked paths.
- **Sources:** [`K050`](https://github.com/Open-Wine-Components/umu-launcher/blob/main/README.md), [`K031`](https://github.com/lutris/lutris/blob/159d7a21e5f171b815328e7e85aa40cfc3125ac8/lutris/runners/wine.py#L1174-L1251)
- **Limitations & conditions:**
  - Checks standard host and Lutris runtime directories; custom PATH entries outside standard locations are unverified.

#### `proton.missing_umu_runtime` — Initialize the umu steamrt3 runtime for non-Steam Proton launches

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `89` · Launchers: `lutris`, `heroic`, `faugus`, `bottles`, `itch` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** This non-Steam game uses umu-run / umu-launcher, but the required ~/.local/share/umu/steamrt3 runtime container was not detected on disk.
- **Sources:** [`K050`](https://github.com/Open-Wine-Components/umu-launcher/blob/main/README.md)
- **Limitations & conditions:**
  - umu-run downloads steamrt3 on first online launch; offline launches fail without it.

#### `proton.prefix_arch_mismatch` — Recreate 32-bit Wine prefix for 64-bit game executable

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `91` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** The Wine prefix (system.reg #arch=win32) or Bottles configuration (Arch: win32) is 32-bit, which cannot execute a 64-bit Windows game binary.
- **Sources:** [`K051`](https://wiki.winehq.org/Wine_User%27s_Guide#Wine_Registry)
- **Limitations & conditions:**
  - Recreating a prefix removes local non-cloud saves unless backed up first.

#### `proton.prefix_dll_overrides` — Review leftover DLL overrides in prefix user.reg

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `80` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Leftover [Software\Wine\DllOverrides] entries such as dxgi=n,b, d3d12=n,b, or nvapi64=d in user.reg can override or disable Proton's DXVK, VKD3D-Proton, and NVAPI translation layers.
- **Sources:** [`K051`](https://wiki.winehq.org/Wine_User%27s_Guide#Wine_Registry)
- **Limitations & conditions:**
  - Keep overrides that are intentionally required by a mod loader such as OptiScaler, ReShade, or Special K.

#### `proton.retired_vkd3d_heap` — Remove retired PROTON_VKD3D_HEAP variable

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `75` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** PROTON_VKD3D_HEAP was an experimental Proton flag that has been retired and superseded by VKD3D-Proton 3.2+ and VKD3D_CONFIG (descriptor_heap / no_descriptor_heap).
- **Sources:** [`K004`](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#environment-variables), [`K032`](https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/include/private/config_flag_decl.h)
- **Limitations & conditions:**
  - Keep only if launching a pinned legacy Proton build that explicitly still reads PROTON_VKD3D_HEAP.

### Rules from `rules/system.toml`

#### `cpu.windows_filesystem` — Avoid NTFS, exFAT, or FAT32 drives for Proton prefixes and games

- **Metadata:** Version: `v1` · Target: `system.filesystem` · Priority: `90` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Running Steam games or Wine prefixes from NTFS, exFAT, or FAT32 partitions often causes launch failures or broken saves because those filesystems lack native Linux ownership and symlink semantics.
- **Sources:** [`K039`](https://github.com/ValveSoftware/Proton/wiki/Using-a-NTFS-disk-with-Linux-and-Windows)
- **Limitations & conditions:**
  - Moving the Steam library or prefix to an ext4, btrfs, or xfs Linux partition requires free space on a Linux-formatted drive.

#### `cpu.vm_max_map_count` — Raise vm.max_map_count for memory-heavy games

- **Metadata:** Version: `v1` · Target: `vm.max_map_count` · Priority: `80` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Your current vm.max_map_count limit is below 1048576, which can make large DirectX 12 games crash during loading or gameplay.
- **Sources:** [`K038`](https://www.kernel.org/doc/html/latest/admin-guide/sysctl/vm.html)
- **Limitations & conditions:**
  - Increasing vm.max_map_count raises virtual memory area limits globally for the OS session and requires sysctl configuration.

#### `cpu.split_lock_mitigate` — Disable split-lock mitigation to prevent CPU stalls in Windows games

- **Metadata:** Version: `v1` · Target: `kernel.split_lock_mitigate` · Priority: `75` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Your kernel currently enforces split-lock / bus-lock mitigation, which deliberately throttles older Windows games that perform unaligned atomic memory locks on Intel and AMD Zen 5 CPUs.
- **Sources:** [`K038`](https://www.kernel.org/doc/html/latest/admin-guide/sysctl/vm.html)
- **Limitations & conditions:**
  - Disabling split-lock detection trades strict alignment enforcement for smooth frame pacing in affected games.

#### `cpu.rlimit_nofile` — Raise open file descriptor limit for Proton ESync

- **Metadata:** Version: `v1` · Target: `RLIMIT_NOFILE` · Priority: `70` · Reviewed: `2026-12-11` by Teamwork S3-M2 maintainer
- **Rationale:** Your current open-file hard limit is below 524288, so Proton cannot raise its file descriptor limit for ESync and may fail under high handle counts.
- **Sources:** [`K039`](https://github.com/ValveSoftware/Proton/wiki/Using-a-NTFS-disk-with-Linux-and-Windows)
- **Limitations & conditions:**
  - Requires updating systemd DefaultLimitNOFILE (needs a reboot) or PAM limits.d (needs re-login).

#### `cpu.flatpak_sandbox_overrides` — Grant missing Flatpak sandbox permissions

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `88` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Flatpak sandboxes isolate devices, filesystems, and sockets by default, blocking /dev/ntsync, external game/config paths, or native Wine Wayland unless granted via overrides.
- **Sources:** [`K059`](https://docs.flatpak.org/en/latest/sandbox-permissions.html)
- **Limitations & conditions:**
  - Grant only the specific device, filesystem, or socket permissions needed by your launcher.

#### `cpu.low_disk_space` — Free up disk space on game, prefix, or shader-cache drive

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `90` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Less than 5 GiB of free space was detected on your game library, Wine prefix, or shader cache filesystem, risking shader compilation failures, save corruption, or out-of-space crashes.
- **Sources:** [`K060`](https://www.kernel.org/doc/html/latest/admin-guide/blockdev/zram.html)
- **Limitations & conditions:**
  - Measured via read-only statvfs on the resolved mount point.

#### `cpu.memory_swap_health` — Check system swap and vm.swappiness configuration

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `78` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** Systems with <= 16 GiB RAM and zero swap risk out-of-memory kills during heavy shader compilation, while high vm.swappiness on disk-only swap (without ZRAM) causes gameplay stuttering.
- **Sources:** [`K060`](https://www.kernel.org/doc/html/latest/admin-guide/blockdev/zram.html)
- **Limitations & conditions:**
  - High vm.swappiness values (such as 150) are intentional and exempted when ZRAM swap is active.

#### `cpu.headless_display` — Verify display output connection

- **Metadata:** Version: `v1` · Evaluator: `proactive` · Priority: `65` · Reviewed: `2026-12-18` by Project owner (conversation approval)
- **Rationale:** DRM connector sysfs inspection detected zero connected physical displays, which can prevent fullscreen or Gamescope output negotiation.
- **Sources:** [`K055`](https://www.kernel.org/doc/html/latest/gpu/amdgpu/thermal.html)
- **Limitations & conditions:**
  - Ignore if running intentionally inside a headless streaming host with a virtual compositor.

## Component Capabilities & Runner Artifacts

| Capability ID | Component | Minimum Version | Required Vulkan Extension | Sources |
| --- | --- | --- | --- | --- |
| `vkd3d.descriptor_heap` | `vkd3d_proton` | `3.1+` | `ext_descriptor_heap` | `CAP001`, `CAP002` |

- **Verified runner artifact sets:** 1 entry script(s) with 18 SHA-256 pinned component DLL references in `data/knowledge/components.toml`.

## Declarative Game & Engine Probes

### Game Probes (`data/games/*.toml`)

| File | Title | Steam | GOG | Epic | Executables |
| --- | --- | --- | --- | --- | --- |
| `bodycam.toml` | Bodycam | `2406770` | — | — | `bodycam-win64-shipping.exe`, `bodycam.exe` |
| `cs2.toml` | Counter-Strike 2 | `730` | — | — | `cs2`, `cs2.exe` |
| `cyberpunk.toml` | Cyberpunk 2077 | `1091500` | `1423049311`, `2093619782` | `ginger`, `77f2b98e2cef40c8a7437518bf420e47` | `cyberpunk2077.exe`, `redprelauncher.exe` |
| `darktide.toml` | Warhammer 40,000: Darktide | `1361210` | — | `6e227b67c8a440d494df092659656614` | `darktide.exe` |
| `space_marine_2.toml` | Warhammer 40,000: Space Marine 2 | `2183900` | — | `f4496574c0474f7fa718e76be31f3a6b` | `warhammer 40000 space marine 2.exe`, `warhammer 40000 space marine 2 - retail.exe` |

### Engine Probes (`data/engines/*.toml`)

- **`unreal.toml` (Unreal Engine):** reads section `/Script/Engine.GameUserSettings` keys `bUseVSync`, `FrameRateLimit` across 4 bounded config locations.

## Source-Pinned Exceptions (`data/knowledge/exceptions.toml`)

No active exceptions are currently registered (`entries = []`).
