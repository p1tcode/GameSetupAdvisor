# Space Marine 2: setup evidence and advice limits

## Current decision

When Space Marine 2 has frame generation enabled and its per-game configuration
requests the identified alternate D3D12 pacing component, GameSetupAdvisor recommends
`PROTON_VKD3D_LOWLATENCY=0` if the player wants to keep frame generation.
The fork author lists frame generation as unsupported for that matched revision.
Players who prefer alternate pacing can turn off frame generation in the game.
The card names the selected edit location and how to restore the original value.
[Upstream limitation](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md#status--limitations)

Advice requires an unambiguous saved game flag, a single selected per-game setting,
and exact runner and alternate DLL matches. Other combinations retain their existing
evidence status. Neither a gameplay capture nor a benchmark is required.

`VKD3D_CONFIG=descriptor_heap` requests `VK_EXT_descriptor_heap` descriptor handling
in VKD3D-Proton v3.1+, while `no_upload_hvv` controls upload-memory placement. These are
separate flags in both reviewed component revisions. Their configuration and sources are
presented neutrally from collected D3D12/runner/Vulkan evidence (`graphics.vkd3d_descriptor_heap`);
older `no_upload_hvv` reports remain background context in details, with no universal
upload-heap token change or trial proposed. See [Source Register](reference/sources.md)
and [Advice Review Notes](advice-review.md).

## Collected evidence

- **Runner script:** the bounded `proton` entry file must match the embedded full
  SHA-256 and size before its source revision is identified. A runner version label
  alone is insufficient. This does not authenticate every runner module.
- **Alternate bundle:** both architectures of `d3d12.dll` and `d3d12core.dll`
  must match full SHA-256, size, PE architecture and unique roles. Partial, duplicate
  or custom sets do not establish the four-file reference. Reads use `RunningGameCheck`
  and bounded in-process PE inspection; inspected content is never executed.
- **Saved frame generation:** configured via declarative probe `data/games/space_marine_2.toml`
  (reading the selected prefix's `Saber/Space Marine 2/storage/user/<uid>/MainLocal/config/platform_usr_settings.cfg`
  when exactly one numeric account directory exists). Private paths/account IDs and
  unrelated preferences are discarded, and binary configuration files are not decoded.

These facts describe saved configuration and included files. They do not identify
the active account, DLSS/FSR variant, selected GPU, renderer or loaded DLLs. Current
prefix matches and optional imported-session observations remain separate evidence.

## Source and artifact scope

- [S002: CachyOS entry script](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
  defines selector handling and file deployment.
- [S003: low-latency fork](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md)
  requires game-side integration and records a frame-generation limitation at this
  revision.
- The official `cachyos-11.0-20261015-slr` x86_64 archive SHA-256
  `35e16eab636724e3ed7aa8e2dbc33eb8e102e0c63bbc28b5a39af544c75d5bd3` component digests
  are stored in `data/knowledge/components.toml`.

## History and interrupted collection

Optional facts preserve older captures' canonical bytes and IDs. Offline
reassessment withholds withdrawn recommendations even for historical triggers;
original immutable captures remain unchanged and historical when reopened.
Interrupted collection withholds actions and completed setup verification while
retaining safe evidence and its stop reason.
