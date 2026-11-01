# CS2 automatic configuration coverage

The ordinary `discover` → `analyze GAME` workflow reads Steam's saved launch
options and CS2 video settings. No manual launch string or saved profile is needed.

## Launch-chain declarations

The literal chain grammar recognizes:

```text
<selected Goverlay fgmod> dlss-swapper game-performance %command%
```

The private script path stays internal. Reports identify the three wrappers in
order as `goverlay_fgmod`, `dlss_swapper`, `game_performance`. Bare helper names and
their `/usr/bin/` forms are recognized, with no guessed PATH resolution. Arguments
after `%command%` remain literal game arguments. Without `%command%`, all options
remain appended game arguments, including text that resembles wrapper names.

`launch_chain.status = supported` describes **syntax**, not verified execution.
The referenced CachyOS `dlss-swapper` exports Proton NGX / DXVK-NVAPI DLSS
overrides. Its `game-performance` requests a performance power profile during
execution. The names in launch options establish neither installed script identity
nor successful runtime effects. The application never invokes either helper.

### Legacy generated fgmod exports

The selected script is read under the continuous selected-game process guard,
through the same bounded, no-follow, read-only boundary as other configuration.
The accepted declaration layout has a Bash shebang, a `1.7.2` or `1.7.3` label and
unique generated export-block markers. These are format labels, not exact upstream
source identity. The block is limited to 128 lines; the file to 2 MiB / 4,096 lines.

Allowlisted literal numeric exports appear under
`configured_tools["goverlay.fgmod.export.<KEY>"]`, with a script-hash observation
named `goverlay.fgmod.script`. Unknown names, credentials and private path values
are discarded. Multiple assignments on one export line are supported. Conflicting
literal declarations remain ambiguous. Dynamic export lines are omitted with a
specific coverage gap while independent literal lines remain available. Inherited
Wine DLL override expressions and preload paths are never expanded or exposed.

These declarations do not enter the effective environment used by recommendation
rules. `wrapper_effects_unverified` withholds advice that would otherwise assume
the launch environment was reconstructed. No script is sourced, executed or changed.

## Saved video configuration

For Steam app `730`, native or Flatpak, the collector reads
`userdata/<account>/730/local/cfg/cs2_video.txt` only when exactly one numeric
account directory exists. Membership is rechecked after reading. Account IDs and
paths never appear in reports. Multiple/changing accounts and symlinks withhold
the saved declarations.

The supported shape is a single `video.cfg` object with `Version = 16`. Duplicate
keys, future versions and out-of-range values are rejected. The narrow allowlist
covers resolution, saved device IDs, fullscreen, VSync, low-latency mode and refresh
numerator/denominator. Zero refresh fields are retained as raw values, not converted
into a guessed refresh rate. A saved device ID does not select a runtime GPU.

Facts are stored as `game_declarations["cs2.saved.<key>"]`. Text reports summarize
resolution, VSync and the saved low-latency mode. The pinned game convar description
maps `r_low_latency`: `0` off, `1` on, `2` NVIDIA-only on + Boost. This labels saved
configuration; it does not establish runtime support or an optimal mode.

## Sources

- C012: [Goverlay generator](https://github.com/benjamimgois/goverlay/blob/a78db94c1fdd2dd9b6c4e9eb2f19904f03fdf20d/overlayunit.pas),
  export insertion anchored after `# Execute the original command`.
- C013: [CachyOS helper scripts](https://github.com/CachyOS/CachyOS-Settings/tree/f79b237defab24c45c1d49ad570abd9d3dc03609/usr/bin),
  `dlss-swapper` and `game-performance`; upstream behavior, not local identity.
- C014: [Mirrored CS2 convar description](https://github.com/SteamDatabase/GameTracking-CS2/blob/00037586b57e4f3efabf50076a15ce2a6c2f3004/DumpSource2/convars.txt#L8319-L8320),
  saved low-latency value labels. The collector's file schema was checked against
  local build `26334290`, format 16.

This closes the automatic information-collection gap exposed by the real CS2
installation. A second production recommendation still requires an applicable,
reviewed decision; these declarations alone do not claim a performance improvement.

## Actual acceptance (2026-11-01)

Fresh normal CLI runs discovered CS2 and automatically reported the complete
three-wrapper chain, saved 3072×1728 resolution, VSync off, low-latency mode 2
(on + NVIDIA Boost), and literal Goverlay declarations including MangoHud,
NVAPI, Wayland and HDR flags. Both text and JSON guards completed. The script's
dynamic export line was specifically omitted without discarding the independent
literal declarations. Private paths and raw launch commands were absent.

Validation passed with **133 Rust/schema tests**, strict Clippy and formatting.
The full validation run also passed the CLI matrices, guard/lifecycle checks,
offline/unprivileged checks and both dependency/license gates. After correcting
the real-script dynamic-export case, the real CLI acceptance and Rust/schema
suite were rerun successfully. The temporary local diagnostic was removed.
