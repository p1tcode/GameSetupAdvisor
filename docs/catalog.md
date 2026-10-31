# Initial catalog and version model

Status: Phase 1 catalog and candidate rule functions implemented. All initial rules
remain **draft** until their evidence and applicability receive the human review
required by PLAN.md §6. Metadata is in `data/settings/catalog.toml`; production
reports withhold recommendations and reviewed defaults. See `phase1.md` for coverage.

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
