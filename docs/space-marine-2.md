# Space Marine 2: setup evidence and advice limits

## Current decision

When Space Marine 2 has frame generation enabled and its per-game configuration
requests the identified alternate D3D12 pacing component, recommend
`PROTON_VKD3D_LOWLATENCY=0` if the player wants to keep frame generation.
The author lists frame generation as unsupported for the matched fork revision.
Players who prefer alternate pacing can turn off frame generation in the game.
The card names the selected edit location and how to restore the original value.
[Upstream limitation](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md#status--limitations)

Advice requires an unambiguous saved game flag, a single selected per-game setting
and exact runner and alternate DLL matches. The setup check alone still reports
whether the request is recognized. Other combinations retain their existing
evidence status. Neither a gameplay capture nor a benchmark is required.

`VKD3D_CONFIG=descriptor_heap` requests a descriptor-management path.
`no_upload_hvv` controls upload-memory placement. These are separate flags in both
reviewed component revisions. Their exact configuration and sources now have a
neutral card; older upload-heap reports remain background in details, with no
universal token change or trial proposed. See [C038](sources.md) and the
[current advice review](advice-review.md#keep-in-preview).

## Collected evidence

- **Runner script:** the bounded `proton` entry file must match the embedded full
  SHA-256 and size before its source revision is identified. A runner version label
  alone is insufficient. This does not authenticate every runner module.
- **Alternate bundle:** both architectures of `d3d12.dll` and `d3d12core.dll`
  must match full SHA-256, size, PE architecture and unique roles. Partial, duplicate
  or custom sets do not establish the four-file reference. Reads use the existing
  process guard and static inspection worker; inspected content is never executed.
- **Saved frame generation:** for Steam App ID `2183900`, the collector reads the
  selected prefix's known `Saber/Space Marine 2/storage/user` location. Exactly one
  numeric account directory must exist and remain stable. Only
  `MainLocal/config/platform_usr_settings.cfg` is read. The accepted shape is
  `PlatformUserSettings.Video` version 2, with `frameGenerationRef` version 1 and a
  Boolean `flag`. Missing/null references, duplicate keys, unsupported versions,
  multiple accounts and failed reads remain unknown. Private paths/account IDs and
  unrelated preferences are discarded. The binary configuration files are not decoded.

These facts describe saved configuration and included files. They do not identify
the active account, DLSS/FSR variant, selected GPU, renderer or loaded DLLs. Current
prefix matches and optional imported-session observations remain separate evidence.

## Source and artifact scope

- [S002: CachyOS entry script](https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/proton)
  defines selector handling and file deployment. The reviewed WineD3D interaction
  can explain skipped D3D12 deployment, independently of game compatibility.
- [S003: low-latency fork](https://github.com/netborg-afps/vkd3d-low-latency/blob/f4e0518cdd35fee0629e25367422bcbc17cbc122/README.md)
  requires game-side integration and records a frame-generation limitation at this
  revision. The conditional recommendation applies when its documented limitation
  matches the saved game and per-game component settings.
- The official `cachyos-11.0-20261015-slr` x86_64 archive is 347,335,620 bytes,
  SHA-256 `35e16eab636724e3ed7aa8e2dbc33eb8e102e0c63bbc28b5a39af544c75d5bd3`.
  Its digest was verified before reading members without extraction/execution.
  Embedded script/DLL references are in `data/settings/catalog.toml`.

## History and interrupted collection

Optional facts preserve older captures' canonical bytes and IDs. Offline
reassessment withholds the withdrawn recommendation even for historical triggers;
original immutable captures remain unchanged and historical when reopened.
Interrupted collection withholds actions and completed setup verification while
retaining safe evidence and its stop reason. Tests cover source matching,
selection, parser failures, compatibility and withdrawal. They do not establish
Space Marine 2 gameplay compatibility or performance gains.
