# Native Linux and Steam Linux Runtime

## Platform, compatibility tool and runtime are different facts

Steam's configured launch selection can describe a native Linux game, a Windows
game using a compatibility tool, or an unresolved choice. Steam Linux Runtime is
a Linux library/container environment used both directly by native games and as
a declared dependency of Proton. Its presence does not by itself identify the
game's selected platform, the effective executable, or actual runtime use.

The automatic report's optional `execution` object records:

- `platform`: `native_linux`, `windows` or `unknown`, based on launcher metadata.
- `compatibility`: no compatibility tool, Steam Linux Runtime, other declared
  Linux compatibility, Windows compatibility, or unknown.
- `source`: the selected Steam configuration/mapping source, when established.
- `steam_runtime`: an identified runtime, its selection/dependency source and
  whether its installation root was found. This is not a runtime health check.

The collector preserves existing per-game/Deck/app-default/global precedence.
It does not infer a native selection merely because a game's platform list
includes Linux when a higher-priority compatibility choice exists.

## Supported metadata

- Case-insensitive built-in tool and alias lookup matches the normalized appinfo
  keys. This resolves entries such as `SteamLinuxRuntime_sniper`; ambiguous alias
  matches are refused rather than selecting an arbitrary installation.
- Known built-in runtime app IDs identify Scout (1070560), Soldier (1391110),
  Sniper (1628350) and Steam Runtime 4 (4183110). They are recorded only when the
  selected mapping resolves to that ID, not from guessed directory names.
- A matching custom `compatibilitytool.vdf` supplies `from_oslist`/`to_oslist`
  alongside the installation path from the same bounded read. Exact Windows →
  Linux and Linux → Linux declarations are supported. Missing/other declarations
  remain unknown; custom tools take precedence over built-in lookalike names.
- A selected compatibility tool's `toolmanifest.vdf` may declare
  `require_tool_appid`. Known runtime dependencies are resolved through installed
  app manifests, independently of the game's platform. Missing runtime roots and
  malformed/unsupported dependency declarations produce coverage gaps.
- A `PROTONPATH` override invalidates the prior platform/runtime classification;
  the replacement's platform is not guessed from its name. Runtime dependency
  metadata can still be read from the selected replacement.

All these configuration reads use the selected-game continuous guard and existing
bounded, read-only host interface. Installed runtime payloads, launch scripts and
game binaries are never executed. Disabled integration policies remain in effect.
Other launcher adapters currently retain unknown platform classification unless
their independently supported facts establish it in a future extension.

## Report and collection scope

For a launcher-declared native-Linux selection, the current Windows compatibility
rules are not evaluated in the resulting report, and the generic DXVK-NVAPI
release-feature list is omitted. This is a declaration-based assessment scope,
not a statement that an arbitrary wrapper could never launch a Windows program.
An unsupported chain remains visible and actual execution remains unknown.

Native collection retains supported launcher, GOverlay/MangoHud, Linux/default
game-configuration declarations and system evidence. It skips the PE candidate
search, Wine prefix/runner component scans, Proton runner-version interpretation,
DXVK configuration and Windows-specific Unreal config locations. Stray DLLs do
not turn a native installation into a Windows assessment. No ELF or launch-script
parser is implemented yet; `native_elf_and_script_inspection` explicitly records
that gap. Native settings/recommendation coverage therefore remains partial.

Unknown platform selections retain the existing conservative Windows-evidence
collection and explicit unknowns. A known Windows compatibility selection retains
the PE/NVAPI workflow, even if it declares the same Linux runtime as a native game.
Full catalog references remain in JSON for knowledge provenance; native text
shows the relevant collection references rather than the Windows advice catalog.

Text shows a directly selected Steam runtime once, without repeating an identical
runner-selection entry; a Windows runner and its runtime dependency remain separate.
New native captures omit the PE-specific delayed-import coverage entry; the broader
native ELF/script inspection and runtime-use gaps still apply. Optional Unreal
configuration probes do not imply engine identity, so absent locations are quiet.
Actual read/parse failures remain visible. The Unreal source is shown in text only
when an observation or coverage gap references that format; JSON retains the full
source catalog. Existing snapshots retain their original captured coverage.

## Steam launch options

Literal options without `%command%` are appended game arguments. Even strings
such as `PROTON_USE_WINED3D=1` or `mangohud` are arguments in this form, not collected
environment assignments or requested wrappers. Raw argument values are discarded.

With `%command%`, the existing bounded wrapper/environment grammar applies.
Quoted/embedded or duplicate command placeholders, dynamic expansion and shell
operators are unsupported. An otherwise literal template with an unrecognized
wrapper/argument form reports `launch.unsupported_wrapper_or_arguments` separately
from `launch.literal_syntax`. No wrapper is executed to determine its behavior.

## History and schema compatibility

`execution` is an optional extension to automatic v2 and reassessment v1.
Earlier automatic v2 snapshots without it remain readable: absent metadata is not
invented, and serialization omits the field so their canonical bytes/content IDs
remain stable. Existing snapshot v1 files need no rewrite or migration.

Comparison includes the recorded execution declaration. Scoped NVAPI context is
an assessment difference, so a Windows/native scope change is not misreported as
a changed catalog. Offline reassessment honors captured platform declarations;
old snapshots with no declaration keep their unknown scope. Reading, comparing
and reassessing history performs no new platform discovery.

Research references: C001, C009–C011 in [the source register](sources.md).

## Verification (2026-11-01)

- The full validation gate passed with **111 Rust/schema tests**, strict Clippy,
  formatting, rustdoc, both CLI names, unprivileged/lifecycle checks and both
  dependency/license gates. Synthetic automatic startup cancellation was **113 ms**.
- Fixtures cover mixed-case runtime names and aliases, missing installations,
  ambiguous aliases, custom-tool shadowing, Windows compatibility with a Linux
  runtime dependency, argument-only options and rejection of active shell syntax.
  The final diagnostic path also retains the launch-input length bound.
- The live synthetic native CLI scenario preserves source bytes/modes/timestamps,
  checks that Windows binary/runner-version candidates are not opened, and verifies
  native snapshot save/comparison/reassessment. A running synthetic native target
  blocks collection before any platform metadata is collected.
- The guarded local CS2 assessment resolves native Linux and the installed Sniper
  runtime from Steam's app-default mapping. At that milestone its opaque wrapper
  was unsupported; the later [CS2 collector](cs2.md) recognizes the legacy
  Goverlay/CachyOS chain and projects selected script exports and saved video
  settings. Native game ELF/entry-script inspection remains uncollected. Windows settings
  and generic NVAPI feature context are omitted from this scope.
- The guarded local Space Marine 2 assessment identifies a Windows compatibility
  selection and Steam Runtime 4 as a separate runner-manifest dependency. It
  retains **26 usable binaries from 27 attempts** and the Windows/NVAPI assessment.
- Both pre-extension snapshots load and reassess without adding invented platform
  metadata. Their bytes/modes/timestamps and all three personal registration files
  are preserved. Real launcher startup-chain verification remains outstanding.
- A subsequent report-cleanup pass passed the code-validation gate with **112
  Rust/schema tests**, including optional-config error retention and native/Windows
  coverage checks. Both local reports were rerun with completed guards and exit 3:
  CS2 shows Sniper once without irrelevant Unreal/PE entries; Space Marine 2 keeps
  its separate runner/runtime dependency and **26/27** usable binary results.
