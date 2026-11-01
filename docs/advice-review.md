# First real-setup advice preview for review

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
