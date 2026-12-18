<!-- AUTO-GENERATED FILE — DO NOT EDIT DIRECTLY. -->
<!-- Regenerate with: python3 scripts/generate_docs.py -->

# Tweak & Environment Variable Reference (Auto-Generated)

This catalog is generated directly from `data/knowledge/env_vars.toml` (the single source of truth
shared by `gsa-launch`, `gsa-run`, `gsa-collect`, `gsa-core`, and `gsa-advice`).

- **Registry version:** `1.0.0`
- **Total tracked environment variables:** **117**
  - **Tier 1 (`gsa-run` allowlisted):** 106 variables selectable in `gsa-run` profiles (106 total Tier 1 entries)
  - **Collection-only (`collect_only`):** 11 variables inspected read-only for diagnosis/redaction
- **Allowlisted `gsa-run` system wrappers:** `game-performance`, `gamemoderun`

## Tier 1 vs Tier 2 (`custom_env`) vs Hard-Denied Variables

- **Tier 1 (Curated Allowlist):** Validated by strict value grammars in `gsa-launch` and selectable directly in
  the Desktop **Tweaks** tab or `gsadvisor profile set --env KEY=VALUE`.
- **Tier 2 (`custom_env`, opt-in):** Allows custom engine/Wine variables (including validated `WINEDLLOVERRIDES`) when
  explicitly requested, subject to identifier validation and the hard-deny filter.
- **Hard-Denied (Never Allowed):** `LD_*` (`LD_PRELOAD`, `LD_LIBRARY_PATH`, `LD_AUDIT`), `BASH_FUNC_*`, `PYTHON*`,
  `PATH`, `IFS`, `BASH_ENV`, `ENV`, `SHELL`, `HOME`, `USER`, `TMPDIR`, `XDG_*`, `WINEPREFIX`, `PROTONPATH`,
  `STEAM_COMPAT_DATA_PATH`, `STEAM_COMPAT_CLIENT_INSTALL_PATH`, `GTK_MODULES`, `GTK_PATH`, `QT_PLUGIN_PATH`,
  `GSA_DISABLE`, and similar loader/shell/runtime-root variables.

## Graphics & Vulkan (`graphics`)

| Variable | Tier | Grammar | Default | Windows-only | Conflict Group | Flags |
| --- | --- | --- | --- | --- | --- | --- |
| `VKD3D_CONFIG` | `tier1` | `vkd3d_config` | `descriptor_heap` | Yes | `vkd3d_config` | `advice-key` |
| `VKD3D_SHADER_CACHE_PATH` | `collect_only` | `private_path` | — | Yes | — | `private-path` |
| `DRI_PRIME` | `tier1` | `gpu_selector` | `1` | No | `gpu_selector` | — |
| `MESA_VK_DEVICE_SELECT` | `tier1` | `gpu_selector` | — | No | `gpu_selector` | — |
| `MESA_VK_DEVICE_SELECT_FORCE_DEFAULT_DEVICE` | `tier1` | `bool01` | `1` | No | — | — |
| `__NV_PRIME_RENDER_OFFLOAD` | `tier1` | `bool01` | `1` | No | `nvidia_prime` | — |
| `__VK_LAYER_NV_optimus` | `tier1` | `enum` | `NVIDIA_only` | No | `nvidia_prime` | — |
| `__GLX_VENDOR_LIBRARY_NAME` | `tier1` | `enum` | `nvidia` | No | `nvidia_prime` | — |
| `MESA_SHADER_CACHE_DISABLE` | `tier1` | `bool_tf` | `true` | No | — | — |
| `LIBGL_ALWAYS_SOFTWARE` | `tier1` | `bool_tf` | `true` | No | — | — |
| `VKD3D_VULKAN_DEVICE` | `tier1` | `int_range` | `0` | Yes | `gpu_selector` | — |
| `VK_LOADER_DRIVERS_DISABLE` | `tier1` | `driver_filter` | `*lvp*` | No | `vk_driver_filter` | — |
| `VK_LOADER_DRIVERS_SELECT` | `tier1` | `driver_filter` | `*nvidia*` | No | `vk_driver_filter` | — |
| `VK_DRIVER_FILES` | `collect_only` | `private_path` | — | No | — | `private-path` |
| `VK_ICD_FILENAMES` | `collect_only` | `private_path` | — | No | — | `private-path` |
| `VK_ADD_DRIVER_FILES` | `collect_only` | `private_path` | — | No | — | `private-path` |
| `__GL_SHADER_DISK_CACHE_SKIP_CLEANUP` | `tier1` | `bool01` | `1` | No | `nvidia_shader_cache` | `advice-key` |
| `__GL_SHADER_DISK_CACHE_SIZE` | `tier1` | `int_range` | `12884901888` | No | `nvidia_shader_cache` | `advice-key` |
| `MESA_SHADER_CACHE_MAX_SIZE` | `tier1` | `size_with_unit` | `12G` | No | `mesa_shader_cache` | `advice-key` |
| `AMD_VULKAN_ICD` | `tier1` | `enum` | `RADV` | No | `amd_vulkan_icd` | `advice-key` |
| `RADV_PERFTEST` | `tier1` | `radv_perftest` | `transfer_queue` | No | — | `advice-key` |
| `RADV_DEBUG` | `tier1` | `radv_debug` | `nodcc` | No | — | `advice-key` |
| `DXVK_ASYNC` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `DXVK_STATE_CACHE` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `DXVK_HDR` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `DXVK_HUD` | `tier1` | `dxvk_hud` | `fps` | Yes | — | `advice-key` |
| `DXVK_CONFIG` | `tier1` | `dxvk_config` | `dxgi.syncInterval=0` | Yes | — | — |
| `VKD3D_FILTER_DEVICE_NAME` | `collect_only` | `presence_only` | — | Yes | — | `advice-key` |
| `DXVK_FILTER_DEVICE_NAME` | `tier1` | `safe_substring` | — | Yes | — | `advice-key` |
| `DXVK_SHADER_CACHE` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `VKD3D_FEATURE_LEVEL` | `tier1` | `enum` | `12_2` | Yes | — | `advice-key` |
| `VKD3D_DISABLE_EXTENSIONS` | `tier1` | `vk_extensions` | — | Yes | — | `advice-key` |
| `NVPRESENT_ENABLE_SMOOTH_MOTION` | `tier1` | `bool01` | `1` | No | — | `advice-key` |
| `NVPRESENT_QUEUE_FAMILY` | `tier1` | `nvpresent_queue` | `graphics` | No | — | `advice-key` |
| `__GL_SHADER_DISK_CACHE` | `tier1` | `bool01` | `1` | No | `nvidia_shader_cache` | `advice-key` |

## Proton Runtime & Compatibility (`proton`)

| Variable | Tier | Grammar | Default | Windows-only | Conflict Group | Flags |
| --- | --- | --- | --- | --- | --- | --- |
| `PROTON_USE_WINED3D` | `tier1` | `bool01` | `1` | Yes | `d3d_renderer` | `advice-key` |
| `PROTON_USE_WINED3D11` | `tier1` | `bool01` | `1` | Yes | `d3d_renderer` | — |
| `PROTON_LOG` | `tier1` | `bool01` | `1` | Yes | — | — |
| `PROTON_VKD3D_LOWLATENCY` | `tier1` | `bool01` | `1` | Yes | `d3d_renderer` | `advice-key` |
| `PROTON_DXVK_LOWLATENCY` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_NO_FSYNC` | `tier1` | `bool01` | `1` | Yes | `wine_sync` | `advice-key` |
| `PROTON_NO_ESYNC` | `tier1` | `bool01` | `1` | Yes | `wine_sync` | `advice-key` |
| `PROTON_NO_NTSYNC` | `tier1` | `bool01` | `1` | Yes | `wine_sync` | `advice-key` |
| `PROTON_USE_NTSYNC` | `tier1` | `bool01` | `1` | Yes | `wine_sync` | `advice-key` |
| `PROTON_FORCE_LARGE_ADDRESS_AWARE` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_HEAP_DELAY_FREE` | `tier1` | `bool01` | `1` | Yes | — | — |
| `PROTON_HEAP_ZERO_MEMORY` | `tier1` | `bool01` | `1` | Yes | — | — |
| `PROTON_HIDE_NVIDIA_GPU` | `tier1` | `bool01` | `1` | Yes | `nvapi` | `advice-key` |
| `PROTON_DISABLE_NVAPI` | `tier1` | `bool01` | `1` | Yes | `nvapi` | `nvapi`, `advice-key` |
| `PROTON_FORCE_NVAPI` | `tier1` | `bool01` | `1` | Yes | `nvapi` | `nvapi`, `advice-key` |
| `PROTON_ENABLE_NVAPI` | `tier1` | `bool01` | `1` | Yes | `nvapi` | `advice-key` |
| `PROTON_ENABLE_WAYLAND` | `tier1` | `bool01` | `1` | Yes | `wayland_driver` | `advice-key` |
| `PROTON_USE_WAYLAND` | `tier1` | `bool01` | `1` | Yes | `wayland_driver` | `advice-key` |
| `PROTON_ENABLE_HDR` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_PREFER_SDL` | `tier1` | `bool01` | `1` | Yes | `sdl_input` | `advice-key` |
| `PROTON_USE_SDL` | `tier1` | `bool01` | `1` | Yes | `sdl_input` | `advice-key` |
| `PROTON_USE_PIPEWIRE` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_USE_WOW64` | `tier1` | `bool01` | `1` | Yes | `wow64_nvidia_libs` | `advice-key` |
| `PROTON_LOCAL_SHADER_CACHE` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_FSR4_UPGRADE` | `tier1` | `bool_or_version_pin` | `1` | Yes | `fsr4_upgrade` | `advice-key` |
| `PROTON_FSR4_RDNA3_UPGRADE` | `tier1` | `bool_or_version_pin` | `1` | Yes | `fsr4_upgrade` | `advice-key` |
| `PROTON_DLSS_UPGRADE` | `tier1` | `bool_or_version_pin` | `1` | Yes | — | `advice-key` |
| `PROTON_XESS_UPGRADE` | `tier1` | `bool_or_version_pin` | `1` | Yes | — | `advice-key` |
| `PROTON_USE_OPTISCALER` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_DLSS_INDICATOR` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_DXVK_D3D8` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_NVIDIA_LIBS` | `tier1` | `bool01` | `1` | Yes | `wow64_nvidia_libs` | `advice-key` |
| `PROTON_NO_D3D11` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_NO_D3D10` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_FSR4_MODEL` | `tier1` | `enum` | `fp8` | Yes | `fsr4_model` | `advice-key` |
| `PROTON_FSR4_INDICATOR` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_MLFG_UPGRADE` | `tier1` | `bool_or_version_pin` | `1` | Yes | — | `advice-key` |
| `PROTON_NVIDIA_LIBS_NO_32BIT` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_NO_STEAMINPUT` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_NO_WM_DECORATION` | `tier1` | `bool01` | `1` | Yes | — | — |
| `PROTON_MEDIA_FORCE_GST` | `tier1` | `bool01` | `1` | Yes | — | — |
| `PROTON_WAYLAND_MONITOR` | `tier1` | `connector_name` | — | Yes | `wayland_monitor` | `advice-key` |
| `SteamDeck` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `PROTON_VKD3D_HEAP` | `collect_only` | `bool01` | `1` | Yes | — | `advice-key` |
| `GAMEID` | `collect_only` | `presence_only` | — | Yes | — | — |
| `STORE` | `collect_only` | `presence_only` | — | Yes | — | — |

## NVIDIA NVAPI & DLSS (`nvapi`)

| Variable | Tier | Grammar | Default | Windows-only | Conflict Group | Flags |
| --- | --- | --- | --- | --- | --- | --- |
| `DXVK_ENABLE_NVAPI` | `tier1` | `bool01` | `1` | Yes | `nvapi` | `nvapi`, `advice-key` |
| `DXVK_NVAPI_ALLOW_OTHER_DRIVERS` | `tier1` | `bool01` | `1` | Yes | — | `nvapi` |
| `DXVK_NVAPI_D3D12_NV_SHADER_EXTN` | `tier1` | `bool01` | `1` | Yes | — | `nvapi` |
| `DXVK_NVAPI_VKREFLEX` | `tier1` | `bool01` | `1` | Yes | — | `nvapi`, `advice-key` |
| `DXVK_NVAPI_FAKE_VKREFLEX` | `tier1` | `bool01` | `1` | Yes | — | `nvapi`, `advice-key` |
| `DISABLE_DXVK_NVAPI_VKREFLEX` | `tier1` | `bool01` | `1` | Yes | — | `nvapi`, `advice-key` |
| `DXVK_NVAPI_DRIVER_VERSION` | `tier1` | `int_range` | `58000` | Yes | — | `nvapi` |
| `DXVK_NVAPI_DRS_SETTINGS` | `tier1` | `drs_settings` | — | Yes | — | `nvapi`, `advice-key` |

## Frame Pacing, VSync & Overlays (`pacing`)

| Variable | Tier | Grammar | Default | Windows-only | Conflict Group | Flags |
| --- | --- | --- | --- | --- | --- | --- |
| `VKD3D_LOW_LATENCY_OFFSET` | `tier1` | `int_range` | `100` | Yes | — | `advice-key` |
| `VKD3D_FRAME_RATE` | `tier1` | `int_range` | `120` | Yes | `fps_cap` | `advice-key` |
| `VKD3D_SWAPCHAIN_PRESENT_MODE` | `tier1` | `enum` | `IMMEDIATE` | Yes | — | `advice-key` |
| `DXVK_FRAME_RATE` | `collect_only` | `int_range` | `120` | Yes | `fps_cap` | `advice-key` |
| `LOW_LATENCY_LAYER` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |
| `LOW_LATENCY_LAYER_REFLEX` | `tier1` | `bool01` | `1` | Yes | — | `advice-key` |

## Wine CPU & Subsystem Controls (`wine`)

| Variable | Tier | Grammar | Default | Windows-only | Conflict Group | Flags |
| --- | --- | --- | --- | --- | --- | --- |
| `WINEFSYNC` | `tier1` | `bool01` | `1` | Yes | `wine_sync` | `advice-key` |
| `WINEESYNC` | `tier1` | `bool01` | `1` | Yes | `wine_sync` | `advice-key` |
| `WINE_DISABLE_FAST_SYNC` | `tier1` | `bool01` | `1` | Yes | `wine_sync` | `advice-key` |
| `WINE_CPU_TOPOLOGY` | `tier1` | `cpu_topology` | `8:0,1,2,3,4,5,6,7` | Yes | — | `advice-key` |
| `WINEDLLOVERRIDES` | `collect_only` | `presence_only` | — | Yes | — | `advice-key` |
| `WAYLANDDRV_PRIMARY_MONITOR` | `tier1` | `connector_name` | — | Yes | `wayland_monitor` | `advice-key` |
| `WINE_AUDIO_DRIVER` | `tier1` | `enum` | `pipewire` | Yes | — | `advice-key` |
| `WINEDEBUG` | `tier1` | `winedebug` | `-all` | Yes | — | `advice-key` |
| `PULSE_LATENCY_MSEC` | `tier1` | `int_range` | `60` | No | — | `advice-key` |

## Window System Integration (WSI) (`wsi`)

| Variable | Tier | Grammar | Default | Windows-only | Conflict Group | Flags |
| --- | --- | --- | --- | --- | --- | --- |
| `ENABLE_HDR_WSI` | `tier1` | `bool01` | `1` | No | — | `advice-key` |
| `ENABLE_GAMESCOPE_WSI` | `tier1` | `bool01` | `1` | No | — | `advice-key` |
| `DISABLE_GAMESCOPE_WSI` | `collect_only` | `bool01` | `1` | No | — | `advice-key` |
| `MESA_VK_WSI_PRESENT_MODE` | `tier1` | `enum` | `mailbox` | No | — | `advice-key` |
| `SDL_VIDEODRIVER` | `tier1` | `enum` | `wayland` | No | — | `advice-key` |
| `SDL_VIDEO_DRIVER` | `tier1` | `enum` | `wayland` | No | `sdl_video_driver` | `advice-key` |
| `SDL_AUDIO_DRIVER` | `tier1` | `enum` | `pipewire` | No | — | `advice-key` |

## Overlays & Capture (`overlay`)

| Variable | Tier | Grammar | Default | Windows-only | Conflict Group | Flags |
| --- | --- | --- | --- | --- | --- | --- |
| `MANGOHUD` | `tier1` | `bool01` | `1` | No | — | `advice-key` |
| `MANGOHUD_DLSYM` | `tier1` | `bool01` | `1` | No | — | `advice-key` |
| `MANGOHUD_CONFIG` | `tier1` | `mangohud_config` | `fps_only` | No | — | — |
| `MANGOHUD_FPS_LIMIT` | `tier1` | `int_range` | `60` | No | `fps_cap` | — |
| `ENABLE_VKBASALT` | `tier1` | `bool01` | `1` | No | — | `advice-key` |
| `OBS_VKCAPTURE` | `tier1` | `bool01` | `1` | No | — | `advice-key` |

