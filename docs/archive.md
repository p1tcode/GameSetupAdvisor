# Historical documentation

The documentation reset on 2026-11-05 retired the generated planning workflow,
superseded design proposal and repeated implementation/test narratives. The
archive is the existing Git history, so these files need no duplicate archive
tree in the working checkout. [PLAN](../PLAN.md) defines current product scope.

The complete pre-cleanup snapshot is commit
`b599973dc8b5a58ccb71bd12404d62d6aa5d8f6b`. No history was rewritten.

| Historical material | Path at that commit |
| --- | --- |
| Original MVP plan and revision history | `PLAN.md` |
| Full decision and desktop dependency approvals | `docs/decisions.md`, `docs/desktop-dependencies.md` |
| Five-phase roadmap, requirements, state and source ingestion | `.planning/` |
| Desktop UI choices, plans and verification records | `.planning/phases/01-desktop-assessment-workspace/` |
| Unresolved lifecycle investigation | `.planning/debug/lifecycle-discovery-dismissal.md` |
| Publication observer diagnosis and repair | `.planning/debug/wayland-response-publication.md`, `publication-observer-local.md`, `publication-observer-repair.md` in the same directory |
| Earlier whole-setup architecture proposal | `docs/superpowers/specs/2026-11-01-deterministic-advisor-design.md` |
| Original implementation contracts and verification chronology | `docs/phase1.md`, `docs/phase2.md`, `docs/phase3.md` |
| Detailed collection, storage, versioning and platform contracts | Other `docs/` files at this commit |
| Initial parser/format experiments | `docs/probes.md` |

Read a record without restoring obsolete instructions into the checkout:

```sh
git show b599973dc8b5a58ccb71bd12404d62d6aa5d8f6b:PLAN.md
git show b599973dc8b5a58ccb71bd12404d62d6aa5d8f6b:.planning/debug/publication-observer-repair.md
git ls-tree -r --name-only b599973dc8b5a58ccb71bd12404d62d6aa5d8f6b .planning docs
```

If a shallow clone lacks the commit, fetch the earlier repository history first.
Historical phase locks, temporary launch permissions, progress counts and old
backlogs are not current instructions. Current requirements live in PLAN and
CONTRIBUTING; source/review evidence remains in the retained documents and catalogs. Archiving a failed or unrun check does not
turn it into a pass; the unresolved native issue remains in PLAN.
