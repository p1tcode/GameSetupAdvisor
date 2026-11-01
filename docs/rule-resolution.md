# Recommendation conflict resolution

## Scope

The remaining Phase 4 rule-engine slice combines evaluated rules for the **same
setting**. It is used by saved-manual assessment, automatic assessment and offline
snapshot reassessment. Native-Linux assessment still excludes the Windows catalog.
Resolution is pure: it performs no collection, network access or setting changes.

The built-in catalog contains three initial draft rules and one
[human-reviewed saved-frame-generation exclusion](space-marine-2.md).
Conflict scenarios use explicitly hypothetical reviewed
fixtures; they do not establish a real game compatibility claim. Cross-setting
interactions remain the responsibility of the individual combination rules.

## Policy v1

1. Preserve every rule's identity, version, assessment, reasons, source references
   and human-review record. Rules may share a setting but not a rule ID; catalogs
   are bounded to 64 rules. Each rule must reference the sources its implemented
   evaluator depends on, and its human review must cover those pinned revisions.
2. Draft rules and reviewed rules known to be outside the setup's scope are
   `not_actionable`. They neither supply advice nor veto an applicable reviewed
   rule. Missing applicability is **not** the same as known inapplicability.
3. Convert actionable candidates to concrete values: `keep_configured` uses the
   collected configured value, `keep_default` uses the scoped documented default,
   and `review_manual_disable` means Boolean false. Values must fit the rule's
   domain, availability must be established and the individual assessment must
   support a proposal. Unknown values, missing/stale review or source evidence,
   and unresolved reviewed rules withhold advice for the setting.
4. Different known proposed values produce `conflict`, even if one rule has
   stronger evidence. A known disagreement remains a conflict when another rule
   is unresolved. With no known disagreement, any unresolved reviewed rule makes
   the setting `unresolved`. If all applicable reviewed rules agree on a known
   value, their proposals are `supported`.
5. Evidence strength is the weakest referenced source, using the existing A–D
   source scale. Actionable candidates receive dense ranks within their setting:
   equally strong candidates tie, and stronger evidence sorts first. Rule ID
   breaks presentation ties deterministically. Unranked results follow ranked
   results. **Rank is not permission to select a winner.**

For conflict or unresolved outcomes, each rule's final `recommendation` becomes
`insufficient_basis`. Its original finding remains visible, and its candidate is
explicitly labelled as withheld. Related rule IDs make the disagreement or missing
basis traceable. Stored-fact reports with conflicts/unresolved results are partial;
automatic collection retains its existing guard/status semantics.

For example, these are hypothetical evaluated proposals, not production rules:

| Candidates for one Boolean setting | Outcome |
| --- | --- |
| Keep configured `true` (A), manually disable (B) | Conflict; both candidates shown; neither is final advice |
| Keep configured `false` (A), keep default `false` (A) | Supported; equal evidence rank |
| Keep configured `true` (A), reviewed rule with unknown component (B) | Unresolved; advice withheld |
| Keep configured `true` (B), unreviewed draft proposing disable (A) | Reviewed proposal supported; draft supplies no advice |

This does not add a general-purpose rule language. Catalog entries still use the
implemented setting evaluators; new source-dependent behavior needs implementation,
fixtures and human applicability review.

## Reports and immutable history

`SettingReport.resolution` is an optional extension shared by report v1, automatic
v2, snapshot v1 and reassessment v1. It contains the resolution policy version,
pre-resolution candidate, outcome, source strength, evidence rank and related rule
IDs. `recommendation` remains the final advice field; consumers must not execute a
candidate from resolution metadata.

Earlier captures omit `resolution`; deserialization keeps it absent and
serialization omits it again. They retain canonical bytes/content IDs and their
original findings. `snapshot show` renders captured results without recomputing
advice. `snapshot reassess` applies current resolution to captured facts only.
Comparison treats changed resolution as an assessment change, not a setup change
or an invented catalog update. Source catalog versions/hashes remain independent
from the explicit resolution-policy version.

Text output shows strength/rank alongside the resolution. Conflicting candidates
are labelled as withheld, with both the policy explanation and related rule IDs.
Full rule evidence and final advice remain available in JSON.

## Verification (2026-11-01)

- **120 Rust/schema tests** and the full validation gate passed, including strict
  Clippy, formatting, rustdoc, synthetic CLI/guard lifecycle checks and both
  dependency/license gates.
- Hypothetical evaluated proposals cover stronger-versus-weaker disagreement,
  equivalent actions, equal-strength ties, weakest-source ranking, unknown values,
  out-of-domain values, stale/missing/ambiguous evidence, draft/inapplicable exclusion,
  setting isolation, multi-rule catalog identity and deterministic input ordering.
- Legacy captures round-trip with unchanged canonical bytes. Reassessment adds
  resolution only to the derived result; comparison reports assessment changes
  without inventing setup or catalog changes.
- Guarded local CS2 remains native-scoped with no Windows settings. Space Marine 2
  retains **26/27** usable binary results and three explicitly non-actionable draft
  settings in text/JSON. Both guards completed. Two existing snapshots reassessed
  successfully; their bytes/modes/timestamps and all three registrations were
  preserved.
