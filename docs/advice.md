# Advice-first implementation and review preview

This document describes the implemented preview at `b419a13`. The user subsequently
selected a general, deterministic, LLM-free approach with declared network
lookups; see the [design for approval](superpowers/specs/2026-11-01-deterministic-advisor-design.md).
The candidates below remain unapproved during that redesign.

## Product acceptance

The next product milestone is useful, defensible answers for the automatically
selected CS2 and Space Marine 2 setups. Collection and passing software tests
support this milestone; neither proves game compatibility or a tuning benefit.

Recommendations may use documented behavior or comparable experience. A reported
workaround can justify a conditional trial with visible differences and an undo
step. It cannot justify a measured gain or a universal compatibility assertion.
Only the facts relevant to a decision gate that decision: unresolved wrapper
execution does not erase a known saved game setting, but it does limit claims
about the effective environment.

## First preview

The user requested review of exact report wording before publication. Advice
catalog `data/knowledge/advice.toml` therefore contains four **draft** candidates:

The [real-setup review](advice-review.md) quotes the three proposals that matched
the local installations and documents their conditions, sources and rollback.

| Candidate | Collected basis | Proposed decision | Evidence limit |
| --- | --- | --- | --- |
| CS2 in-game low latency | Steam app identity, native platform, supported saved mode, saved NVIDIA device matching an installed PCI device | Enabled as baseline; Boost is a deliberate power/FPS/latency tradeoff | NVIDIA's guide is Windows-oriented; Linux menu availability and driver behavior require confirmation |
| Native CS2 Proton declarations | Native platform and specific launcher/script declarations | Clean up per-game Proton-only settings when wrappers do not need them | Script exports remain declarations; shared scripts and native HDR/layers need separate handling |
| Legacy NVAPI toggle | Collected legacy toggle and exact pinned CachyOS entry script | Stop relying on `PROTON_ENABLE_NVAPI`; remove it if it serves only Proton | Wrappers may consume it; this is not proof NVAPI is active and is not a reason to force NVAPI |
| Space Marine 2 upload heaps | Steam identity, Windows platform, exact runner script, collected `VKD3D_CONFIG` tokens | Symptom-dependent `no_upload_hvv` A/B trial, preserving other tokens | Older reports conflict by scene and hardware; no bottleneck or symptom is measured locally |

The withdrawn saved-frame-generation exclusion remains suspended. None of these
candidates asserts a tested Space Marine 2 low-latency/FG conflict or missing game
integration.

### Usage

From the repository root after building, use the exact game key returned by
`discover`; it is a record identifier, not a path or plain Steam App ID:

```sh
./target/debug/gsadvisor discover
./target/debug/gsadvisor analyze GAME --preview-advice
./target/debug/gsadvisor analyze GAME --preview-advice --json
```

`--preview-advice` exposes unapproved proposals for review. It performs the normal
guarded collection and no setting changes. Ordinary assessment lists pending
candidates without exposing proposed actions. Drafts never populate `action`;
preview proposals live in `proposed_action`, with `status=draft` and no review.
Blocked, aborted or failed collection suppresses both actions and proposals.

Publication requires an explicit per-rule review record covering every referenced
source revision. Source changes invalidate that record. No CLI flag approves a
rule. The first reviewed set will appear in ordinary `analyze` without requiring
manual facts or a preview flag.

## Knowledge and case matching

Six references record source scope and retrieval date. Official source-code
semantics, vendor guidance, mirrored convar labels and individual reports retain
different evidence strengths. A finding uses its weakest referenced source;
source strength is not a confidence percentage or a measurement.

Three Space Marine 2 cases retain both improvement and regression outcomes. The
report compares public game identity, game version/build, runner, GPU, driver and
reported bottleneck. It does not invent a Steam-build-to-patch mapping, active GPU
or performance symptom. A matching game alone cannot turn an old case into a
current validated fix. Data contains original factual summaries and references,
not copied reports, attachments or private user details.
Driver comparisons use installed devices of the reported vendor; a known driver
from another GPU vendor cannot fill a missing value. Installed driver matches
still do not establish which device/driver was used at runtime.

The current implementation is offline. Research is performed during catalog authoring;
assessment and reassessment use embedded versioned knowledge with a content hash.

## Collection and history

`advice_context` records public Steam app identity and a closed allowlist of
numeric tuning declarations. `VKD3D_CONFIG` accepts only `descriptor_heap` and
`no_upload_hvv` tokens in this slice; other values become unknown rather than
exporting raw strings. Launcher order, source and configured provenance are
retained. Goverlay `fgmod` exports remain separate script declarations.

Both `advice_context` and `advice` are optional additions to automatic v2. Their
absence preserves older snapshots' serialized bytes and IDs. Reassessment runs
current advice against captured context only; old captures without public app
identity do not gain a guessed identity from their title or key. Preview proposals
are not carried into a normal reassessment. Comparisons classify context changes
as configuration, catalog updates as knowledge and findings as assessments.

## Next coverage, driven by decisions

After review of this first report, the next decisions to implement are:

1. Game-specific low-latency integration evidence and version-scoped recommended
   paths for standard VKD3D, the alternate fork and native CS2.
2. Frame-generation variant and selected game settings, rather than an enabled
   Boolean alone, where needed for a decision.
3. VSync, game/MangoHud/Gamescope frame caps and the user's responsiveness versus
   presentation goals; multiple limiters are not automatically a conflict.
4. NVAPI/Reflex overrides, replacement DLLs, HDR/Wayland and wrapper settings, each
   with an applicable documented decision or a specifically identified blocker.

This preview does not claim complete Proton-variable coverage. The expanded
declaration allowlist supplies inputs for upcoming rules, not automatic approval
of every collected setting.
