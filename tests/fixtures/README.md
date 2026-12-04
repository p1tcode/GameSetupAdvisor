# Synthetic fixture inventory

Every value in this directory is invented. Files are original test data under the
project's MIT license, not copied launcher configurations or proprietary game files.
They exercise the implemented, explicitly limited Phase 3 adapter formats.

| Files | Basis | Limits |
| --- | --- | --- |
| `steam/*.vdf`, `steam/*.acf` | Key-name observations and Protontricks 1.13.0 | Client build unknown; explicit mapping only; account consensus tested |
| `steam/library_capsule.jpg` | Original 32 × 48 gradient | Exercises local portrait loading in the desktop library |
| `faugus/2.5.4/config.json` | Pinned 2.5.4 paths and configuration | Inheritance/override fixtures; runtime effects unknown |
| `faugus/2.5.5/config.json` | Pinned 2.5.5 compatible fields | Supported subset only |
| `faugus/*/games.json` | Pinned record fields and runner semantics | Non-empty synthetic game and literal assignment override |
| `lutris/0.5.22/game.yml` | Pinned configuration merge | Mapping-only YAML; runner defaults/database excluded |
| `heroic/2.22.4/*.json` | Pinned versioned config and Legendary index | Epic subset; shallow environment-array replacement |

`SYNTHETIC_SECRET_DO_NOT_EXPORT` is an intentional fake secret for future redaction
tests. It is not an API key. Tests must ensure it never appears in exported reports.
The exact synthetic application ID and `/fixtures/` paths carry no real identity.
