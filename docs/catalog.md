# Initial catalog and version model

Status: Catalog **0.2.1** contains four **draft** rules and emits no recommendations.
The [saved-frame-generation exclusion](space-marine-2.md) v1 was suspended after
its game-specific applicability was challenged. Its v2 candidate adds explicit
D3D12/game-integration prerequisites and has no active review approval.
Metadata is in `data/settings/catalog.toml`. See `phase1.md` for historical coverage
and `space-marine-2.md` for the evidence audit and retained artifact collection.

The Phase 4 [resolution policy](rule-resolution.md) ranks same-setting candidates
by source strength, preserves disagreements and withholds conflicting or unresolved
advice. The production human-review gate remains in force.

## Phase 1 starting scope

| Stable setting ID | Input / component | Intended assessment | Required evidence |
| --- | --- | --- | --- |
| `proton.vkd3d_low_latency` | `PROTON_VKD3D_LOWLATENCY`, identified Proton-CachyOS build | Explain component selection and prerequisites; do not equate a requested selector with effective use | Pinned runner code, component presence, actual component identity and launch provenance |
| `vkd3d.low_latency_offset` | `VKD3D_LOW_LATENCY_OFFSET`, identified low-latency fork | Explain separate tuning and the documented range/default; no claimed optimal value | Exact fork revision and its documentation/implementation |
| `proton.use_wined3d` | `PROTON_USE_WINED3D`, `STEAM_COMPAT_CONFIG` | Demonstrate defaults versus explicit override with a documented renderer-selection example | Pinned Proton version and scoped configuration |

The first combination rule candidate is the low-latency fork's documented frame
generation limitation at revision `f4e0518cdd35fee0629e25367422bcbc17cbc122`.
It needs a known selected component, a known configured frame-generation variant
and evidence that the limitation covers that variant. The README's general
wording must not be extended to every external frame-generation mechanism.
Missing component revision, ambiguous wrapper behavior or unknown variant yields
`unclear`, not `conflict` or `suitable`.

Feature facts distinguish `dlss_frame_generation`, `fsr_frame_generation`,
`external_frame_generation` (with a named implementation), and `unknown`.
Recognizing a file or setting does not establish that it was used during a run.

Synthetic Phase 1 scenarios must include:

1. A known component and fully specified applicable combination.
2. The same inputs with unknown component revision.
3. The same inputs with unknown frame-generation variant.
4. Selector requested but component availability unknown or absent.
5. Missing override versus an explicit disabled value.

Drafts may be tested as hypothetical fixtures but cannot generate user-facing
recommendations. Real source review records the reviewer, date, source locations
and applicable versions before promotion to `source-verified`.

## Later catalog additions

`PROTON_DXVK_LOWLATENCY`, DLL overrides, D3D11/D3D12 import evidence, FPS limiter
overlap, Gamescope and MangoHud settings follow after their sources and fixture
coverage are ready. The project still targets these areas; this cut keeps the
first vertical slice explainable and testable.

## Version model

Always retain the original label, detected family, channel/fork, identification
method and an optional parsed representation. A parsed label is not proof of the
identity of the DLL copied into a prefix.

| Family | Recognized representation / comparison policy |
| --- | --- |
| Valve Proton | Numeric release plus separate branch/channel and build revision; experimental labels need a revision, not lexical ordering |
| GE-Proton | GE release sequence within GE only; never compare directly with Valve Proton numbers |
| Proton-CachyOS | Release tuple, build date and suffix/channel, interpreted by a documented grammar; packaged epoch/release and display aliases are separate |
| DXVK | Upstream numeric release or an exact commit; fork identity must match |
| DXVK-NVAPI | Exact upstream release-artifact SHA-256, size and PE architecture; custom builds and numeric version resources alone remain unidentified |
| VKD3D | Distinct upstream/fork identities; exact commit membership for the initial low-latency rule, not guessed ordering between hashes |
| Wine | Numeric release and stable/development/staging identity where known |
| NVIDIA driver | Numeric driver components, separated from distribution package release |
| Mesa | Numeric upstream release and explicit prerelease handling; vendor GPU identity is separate |
| Unknown / floating | Store the label and reason; comparison is `unknown` |

Use explicit comparison outcomes such as `less`, `equal`, `greater` and `unknown`.
No universal semver parser and no `Ord` implementation that invents ordering for
unknown or cross-family versions. Version interval endpoints must belong to the
same family/channel. Commit-limited rules use explicit revision sets.

Every parser grammar needs boundary and unknown-format tests when implemented.
In Phase 1, implement only the families used by the starting catalog; keep the
remaining representations opaque until their grammar is verified.

## Offline DXVK-NVAPI release reference

`data/components/dxvk-nvapi.toml` contains original factual metadata for upstream
0.9.2 and 0.9.3, with 0.9.3 as the explicit reference release (not a claim about
the latest available release). Its independent version and content SHA-256 appear
in automatic reports. It contains no reviewed recommendation rules; the existing
settings catalog and human-review gate continue to control recommendations.

Five artifact fingerprints were computed from official archives after checking
their SHA-256 against GitHub's published asset digests: x86/x64 for 0.9.2 and
x86/x64/ARM64X for 0.9.3. ARM64X has PE machine `0xaa64` and is represented as
`aarch64`, with the upstream `arm64x` member retained. No upstream binaries are
distributed or executed. Matching requires a successful, unchanged PE inspection,
exact whole-file SHA-256, size and architecture. A filename or numeric version
resource is insufficient. This identifies artifact bytes, not reproducibility of
the upstream build, signatures, runtime selection or safety of arbitrary binaries.

The automatic `nvapi.copies` list retains each candidate's anonymous slot and
game/prefix/runner area. `exact_release_artifact: null` means identity/version
unknown (possibly a custom, repackaged, unsupported or unsuccessfully inspected
file), never "NVAPI absent". Different identified releases are reported per copy;
none is chosen as effective. DLL overrides, startup copies, runner rewrites and
actual feature use remain unknown. Raw static-inspection evidence stays separate
from this catalog-based interpretation.

0.9.3 context includes OMM (effective VKD3D-Proton 3.1+ and
`VK_KHR_opacity_micromap`) and layer-free Vulkan Reflex (`VK_NV_low_latency`
revision 2, winevulkan 1.4.357+ and application enablement). NVIDIA R615+ is the
documented driver context, not proof of device extension availability. The
alternative Reflex layer uses `VK_NV_low_latency2`; blanket removal advice is not
supported. All prerequisite satisfaction and runtime applicability remain unknown.
DXVK-NVAPI forwards calls and does not itself implement DLSS, Reflex or PhysX.

The nine collected environment keys are listed in `nvapi::is_key`: Proton
force/disable, DXVK enable, other drivers, experimental D3D12 shader extensions,
Vulkan Reflex enable/fake/disable and reported-driver override. Declarations use
the existing launcher/wrapper order and GOverlay tweaks gate, with source labels.
Only literal 0/1, empty values, and decimal reported-driver overrides in
100..99999 are retained. Other values are unknown and omitted; the layer-disable
key records only empty/nonempty (even `0` is nonempty). Arbitrary DRS settings,
entry-point lists and log paths are omitted. `DXVK_NVAPI_DRIVER_VERSION` never
becomes evidence of the actual installed driver. These are configured literals,
not effective values, defaults or recommendations.

To add a release, pin the tag's source commit, check the official archive digest,
compute member hashes without executing files, and record source-scoped facts.
Do not infer release membership for custom builds or turn a news item into a
recommendation. Any new advice still requires human review of its applicability.
