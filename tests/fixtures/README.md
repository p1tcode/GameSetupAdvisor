# Synthetic fixture inventory

Every value in this directory is invented. Files are original test data under the
project's MIT license, not copied launcher configurations or proprietary game files.
They are research fixtures for future adapters; no adapter is implemented yet.

| Files | Basis | Limits |
| --- | --- | --- |
| `steam/*.vdf`, `steam/*.acf` | Bounded local key-name observations, 2026-10-31 | Client build and semantics not yet source-verified; no supported-version claim |
| `faugus/2.5.4/config.json` | Local key presence and pinned 2.5.4 path source | Synthetic values; inheritance and runtime effects unverified |
| `faugus/2.5.5/config.json` | Same relevant paths/key-shape candidate | Full 2.5.5 schema verification still required |
| `faugus/*/games.json` | Pinned loader's empty-list baseline | No non-empty game-record schema coverage |

`SYNTHETIC_SECRET_DO_NOT_EXPORT` is an intentional fake secret for future redaction
tests. It is not an API key. Tests must ensure it never appears in exported reports.
The exact synthetic application ID and `/fixtures/` paths carry no real identity.
