# Desktop dependency adoption review

## Decision record — APPROVED (both exact scopes)

| Field | Recorded value |
| --- | --- |
| Plan / checkpoint | `01-01` / `01-01-02`, `gate="blocking-human"` |
| Evidence checked | 2026-11-02 |
| Authorized reviewer | The project user in this OpenCode session, as explicitly disclosed in the approval question; no alternate reviewer name supplied |
| Actual reviewer response | **Approve both scopes** |
| Decision date | **2026-11-03**, current user-facing date |
| Approval recorded at (actual UTC) | **2026-11-02T23:51:06Z** (2026-11-03T00:51:06+01:00 locally) |
| Exact-version license allowance | **APPROVED** — only `target-lexicon =0.13.5` / `Apache-2.0 WITH LLVM-exception` in the proposed `gtk4 =0.11.5` / `libadwaita =0.9.2` graph |
| Native dynamic-library / development-tool boundary | **APPROVED** — distro-managed dynamic GTK >=4.14 / libadwaita >=1.5, binding features `v4_12` / `v1_5`, LGPL/MIT obligations and development-only GI/AT-SPI tooling as bounded below |
| Continuation to `01-02` | **AUTHORIZED within these exact scopes**; implementation, both dependency audits and native acceptance remain separate gates |

This is an evidence packet and actual human disposition, not a dependency
adoption, implemented license-policy change, legal attestation or native-product
acceptance. Authorization comes from the user's explicit response, not phase
execution or UI-SPEC approval. No legal name or machine username is inferred;
the reviewer identity is the session identity disclosed in the question.

The user selected **“Approve both scopes”**, described in the question as
**“Authorize these exact dependency and licensing scopes, record my approval,
and continue Phase 1 implementation.”** The question expressly named the exact
target-lexicon exception, the GTK/libadwaita dynamic-library boundary, the
4.14/1.5 native floor, `v4_12`/`v1_5` features and development-only GI/AT-SPI tools.
Its displayed 2026-11-02 date preceded the user-facing date rollover; this record
uses the current **2026-11-03** decision date and the actual UTC recording time
above, not a backdated approval or an invented exact click timestamp.

**Evidence correction, 2026-11-02:** the complete MIT license text is present as
`libadwaita-0.9.2/LICENCE` in the checksum-verified published archive and matches
the [exact-version docs.rs source][adw-license]. The earlier filename search
omitted the British spelling `LICENCE`; the resulting license-text evidence gap
is now resolved. GNOME GitLab web retrieval remains unavailable, separately
documented below, but is not an additional adoption blocker given the verified
published artifact. **Both scopes now have the explicit human approval recorded
above; the evidence correction alone did not authorize adoption.**

## Exact proposed packages and provenance

Read-only official registry queries on 2026-11-02 returned these exact identities.
All three versions were reported **not yanked**. The registry responses establish
published identity and declarations, not safety, complete graph approval or legal
compliance. No package was installed, added, upgraded or executed by this review.

| Package | Official version record | Published | Declared license | Upstream identity |
| --- | --- | --- | --- | --- |
| `gtk4` **0.11.5** (proposed alias `gtk`) | [crates.io version API][gtk-registry] | 2026-09-20 | `MIT` | [gtk-rs/gtk4-rs][gtk-upstream] |
| `libadwaita` **0.9.2** (proposed alias `adw`) | [crates.io version API][adw-registry] | 2026-07-07 | `MIT` | [GNOME World/Rust/libadwaita-rs][adw-upstream] |
| `target-lexicon` **0.13.5** (research graph's transitive build dependency) | [crates.io version API][lexicon-registry] | 2026-02-15 | **`Apache-2.0 WITH LLVM-exception`** | [Bytecode Alliance/target-lexicon][lexicon-upstream] |

The official [libadwaita dependency record][adw-dependencies] declares
`gtk4 ^0.11`, consistent with the proposed `gtk4 =0.11.5` selection. GTK's record
declares Rust 1.92; libadwaita and target-lexicon return no `rust_version` value.
That absence is not an MSRV claim. The application's Rust 1.99.1 pin is unchanged.

### Published-artifact cross-check and upstream licensing material

Existing local Cargo-cache archives were read without extracting or executing
them. Their SHA-256 digests match the official version API checksums below.
Their embedded `.cargo_vcs_info.json` identifies the pinned upstream revisions;
these are provenance records, not cryptographic publisher attestations. Cached
candidate packages are **not** dependencies adopted by this repository.

| Package | Archive SHA-256 | Embedded upstream revision |
| --- | --- | --- |
| `gtk4` 0.11.5 | `e0f8226c94dd0b65ba2e8fcd8ff402d380e890f6e5a6488e652a0158e827b9bf` | `2fcbc1544689df84b4f607d4dd6e7be668482494`, subdirectory `gtk4` |
| `libadwaita` 0.9.2 | `85b9900e67182a4b5b1f157b448d94f0715c8b9770cce21cf000801917f53bfa` | `df30231e27a00e3759081243ef0c31e71ddf7760`, subdirectory `libadwaita` |
| `target-lexicon` 0.13.5 | `adb6935a6f5c20170eeceb1a3835a49e12e19d792f6dd344ccc76a985ca5a6ca` | `6647bd7d681d3e218c88568d8285dfd8cae2dd97` |

- **GTK Rust binding:** the [pinned upstream LICENSE][gtk-license] was retrieved.
  It contains the MIT permission grant, copyright/permission-notice retention
  condition and warranty/liability disclaimer. This is not the native GTK license.
- **Adwaita Rust binding:** the registry declares MIT, and the official
  [binding documentation][adw-binding-docs] confirms the library identity.
  The checksum-matching published archive contains **`libadwaita-0.9.2/LICENCE`**.
  Its complete text was read without filesystem extraction and compared with
  the [exact-version docs.rs source][adw-license]: the MIT permission grant,
  copyright/permission-notice retention clause and warranty/liability disclaimer
  match. The archive member is 1,024 bytes with SHA-256
  `8cf56d10131ce201cf69ab74b111d3ebac1acca3833d7efb39ae357224b70edb`.
  This is verified published license text, not merely a manifest declaration.
  The earlier search covered `LICENSE`/`COPYING` but missed `LICENCE`; it did not
  establish that the package lacked license text. Native libadwaita's LGPL text
  remains a separate licensing boundary.
- **target-lexicon:** the [pinned upstream LICENSE][lexicon-license] was retrieved.
  It contains Apache 2.0 **and** the section headed
  `LLVM Exceptions to the Apache 2.0 License`. The first exception addresses
  embedded compiled portions and conditions in sections 4(a), 4(b) and 4(d);
  the second addresses specified GPLv2-combination conflicts. Review the full
  text rather than relabeling the expression as plain `Apache-2.0` or assuming
  every distribution qualifies for an exception. Preserve applicable license,
  attribution and notice material, including the exception.

Registry and upstream pages were retrieved through the configured research
service after the runtime's direct web-fetch action was unavailable. The earlier
GNOME GitLab raw/blob/API requests using the incorrect filename `LICENSE`
returned `CRAWL_HTTP_406`; those historical failures were not retried. A targeted
request for the [correct pinned upstream `LICENCE` path][adw-upstream-license]
also returned `CRAWL_HTTP_406`. That separate upstream-web accessibility
limitation does not invalidate the checksum-verified archive or the successful
docs.rs text comparison, and no longer creates a license-text evidence blocker.

## Why a scoped license-policy change is still required

The existing `deny.toml` covers all project features and development dependencies.
It allows plain `Apache-2.0` and MIT, but not the expression
`Apache-2.0 WITH LLVM-exception`. The existing development-only fuzzer exception
is separately scoped to `libfuzzer-sys =0.4.13` / `NCSA` in
`fuzz/deny.exceptions.toml`; it grants no GTK-stack permission.

The research's P2 scratch audit actually rejected the proposed graph. This is
the recorded research output, **not a newly executed audit in this task**:

```text
error[rejected]: failed to satisfy license requirements
41 │ license = "Apache-2.0 WITH LLVM-exception"
   │ rejected: license is not explicitly allowed
advisories ok, bans ok, licenses FAILED, sources ok
```

Research reported a duplicate-version warning as well. Its package-legitimacy
audit returned `OK` for the three named packages; this review retains that
historical result and freshly checks their official identities, without claiming
to have rerun that audit or resolved the future production graph.

The explicit human decision above permits `01-02` to implement a later
**package-and-version scoped** allowance for `target-lexicon =0.13.5` and precisely
`Apache-2.0 WITH LLVM-exception`; this prelude does not implement it. It must not
become a top-level allowlist entry, an allowance for other versions/packages, a
license relabeling or disabled checks. A materially different graph requires
renewed review/replanning.

Both existing dependency-policy gates must remain intact and run against the
adopted graph in the dependent plan, after approval:

- Root: `cargo deny --locked check`.
- From `fuzz/`: `cargo deny --locked --config ../deny.toml check`.

These are the gates invoked by `scripts/validate.py --group dependencies`.
Neither was run during task `01-01-01`: the proposed graph had deliberately not
been adopted. Any validation of the unchanged CLI graph in this continuation is
baseline evidence only; it cannot pass the proposed graph's future audits. Cargo
package license metadata also does not discharge native shared-library obligations.

## Native GTK/libadwaita boundary

The proposal uses **distro-managed, dynamically linked native GTK 4 and
libadwaita 1**, not copied native implementation code or bundled/static native
libraries. The Rust bindings and the C libraries have different licenses:

| Native library | Official licensing evidence | Proposed deployment floor | Direct Rust binding feature |
| --- | --- | --- | --- |
| GTK 4 (`libgtk-4.so`) | [GTK index][gtk-native] declares `LGPL-2.1-or-later`; [overview][gtk-overview] describes the LGPL boundary | **GTK >=4.14** | `gtk4` 0.11.5: **`v4_12`** |
| libadwaita 1 (`libadwaita-1.so`) | [Native Adwaita index][adw-native] declares `LGPL-2.1-or-later` | **libadwaita >=1.5** | `libadwaita` 0.9.2: **`v1_5`** |

Current Context7 GTK documentation confirms that version features expose APIs
from the corresponding native GTK release; the exact registry records contain
`v4_12` and `v1_5`. The API feature ceiling is not a claim that GTK 4.12 alone is
the deployment baseline. Official Ubuntu 24.04 package pages list
[GTK 4.14.2][ubuntu-gtk] and [libadwaita 1.5.0][ubuntu-adw], with libadwaita's
development package requiring GTK >=4.13.4. This motivates the **planned**
4.14/1.5 floor; it is not an actual Ubuntu build/native-run result. Enabling all
upstream GTK features, a newer API floor or a different packaging boundary is
outside this request.

### Obligations to preserve, not a compliance attestation

The [LGPL 2.1 text published by SPDX][lgpl] supplies the review basis, particularly
sections 1–6. GNU's HTML/text endpoints were unavailable during this review;
the SPDX text was retrieved. The intended distribution must:

- Give prominent notice that GTK and libadwaita are used under the LGPL and
  supply the applicable license text; retain applicable copyright and warranty
  notices, including the license reference wherever relevant copyright notices
  are displayed. Retain the separate MIT binding notices too.
- Preserve a suitable shared-library mechanism: use the user's system library
  at runtime and permit an interface-compatible modified replacement. Do not
  impose restrictions on user modification or reverse engineering for debugging
  such modifications that conflict with section 6.
- Review corresponding-source, changed-file and redistribution obligations if
  native library copies or modifications are ever distributed. Distro-managed
  linkage does not by itself prove compliance or erase notice duties. Static
  linking, vendoring or bundling native libraries is **not** authorized here.
- Keep the application MIT license and `unsafe_code = "forbid"` unchanged. Do not
  copy or closely translate copyleft implementation code into the application.

The intended host-native install must retain process visibility and the worker's
cleared environment. Distro shared libraries must be discoverable without
relaxing worker limits or relying on an inherited `LD_LIBRARY_PATH`. This packet
does not establish linkage of a finished desktop binary: none was built here.

## Development-only native acceptance driver

The proposed AT-SPI driver uses **distro Python GI / Atspi introspection**, with
`at-spi2-core` and the `Atspi-2.0` typelib. Ubuntu names include `python3-gi` and
`gir1.2-atspi-2.0`; this host uses `python-gobject` and an Atspi typelib supplied
by `at-spi2-core`. This adds **no application Rust crate, remote service or
runtime Python dependency to the desktop product**. Distro development tools
retain their own package licenses/notices; no new license allowance for them is
being smuggled into Cargo policy.

The reason is the worker integration boundary in [process-guard.md](process-guard.md):
the supervisor re-executes its own binary. A library call inside a Rust test
executable makes `current_exe()` identify that test executable, not the desktop
product. A future external driver must launch and operate the **actual desktop
executable** to test its worker dispatch. In-process widget assertions alone do
not prove that path or accessibility exposed to external consumers.

Future automated observations must use an isolated D-Bus/display environment,
synthetic game fixtures and application-scoped accessible objects. They must not
inspect other real applications on the user's accessibility bus or private game
files. This prelude neither starts an accessibility bus nor enumerates desktop
objects. AT-SPI automation also does not replace human screen-reader acceptance.

## Observed local prerequisites — no installation performed

Read-only checks on **CachyOS Linux, 2026-11-02** used `command -v`,
`pkg-config --version/--modversion/--cflags-only-I/--libs`, `pacman -Q/-Qo`,
file-existence checks and Python module discovery. Package names are host-specific;
availability is not a native integration or functional-service pass.

| Prerequisite | Observed local evidence | Status / limit |
| --- | --- | --- |
| `pkg-config`, C compiler | `/usr/bin/pkg-config`, version 3.0.10 (`pkgconf 3.0.10-1.1`); `/usr/bin/cc` | Present; no new compilation performed |
| GTK headers/runtime | `pkg-config gtk4`: 4.24.1; `gtk/gtk.h` and `libgtk-4.so` present; package `gtk4 1:4.24.1-1.1` | Newer than planned floor, not floor verification |
| Adwaita headers/runtime | `pkg-config libadwaita-1`: 1.10.0; `adwaita.h` and `libadwaita-1.so` present; package `libadwaita 1:1.10.0-1.1` | Newer than planned floor, not floor verification |
| `desktop-file-utils` | Package 0.28-1.1; `desktop-file-validate` and `update-desktop-database` found | Commands only located; menu database not changed |
| D-Bus | Package 1.16.2-2.1; `dbus-run-session`, `dbus-daemon`, `gdbus` found | No session started or queried |
| Xvfb / `xvfb-run` | Neither command found; `xorg-server-xvfb` absent from installed-package database | **Missing** for isolated headless tests; not installed |
| `xauth` | `/usr/bin/xauth`; `xorg-xauth 1.1.5-1.1` | Present |
| `at-spi2-core` | 2.62.1-1.1; `pkg-config atspi-2`: 2.62.1 | Present; not exercised |
| AT-SPI service executables | `/usr/lib/at-spi-bus-launcher`, `/usr/lib/at-spi2-registryd`, owned by `at-spi2-core` | Present outside PATH; neither started |
| Python / Python GI (`python3-gi` equivalent) | Python 3.14.9; `python-gobject 3.58.1-1`; isolated Python module discovery finds `gi` | Present; Atspi API not imported/exercised |
| Introspection runtime / Atspi typelib | `gobject-introspection-runtime 1.86.0-2.1`; `/usr/lib/girepository-1.0/Atspi-2.0.typelib`, owned by `at-spi2-core` | Present; no accessibility-bus inspection |
| Orca (later human acceptance) | Command and installed package absent | **Missing**; no screen-reader pass claimed |

`pkg-config --libs gtk4 libadwaita-1` reported `-ladwaita-1 -lgtk-4` plus native
support libraries. This is linker-configuration evidence, not inspection of an
application's loaded libraries. Missing Xvfb/Orca must be addressed explicitly
when their later checks are due; permission to review dependencies is not
permission to install host packages now or silently skip native acceptance.

## Verification and evidence limits

Task `01-01-01` ran:

```text
cargo metadata --locked --no-deps --format-version 1
PASS (exit 0): gamesetupadvisor 0.1.0-dev
PASS: binary targets gamesetupadvisor and gsadvisor
PASS: no proposed desktop dependencies in package metadata
```

An unchanged-file comparison against the execution baseline confirmed no changes
to Cargo manifests/lockfiles, dependency policies, application source, approved
plans or the UI contract. The metadata command checks the existing package and
its two CLI targets; `--no-deps` does **not** validate the proposed dependency
graph, run either dependency-policy gate or approve any license.

Task `01-01-02` reran the same metadata command successfully when recording the
actual approval. The package remains `gamesetupadvisor 0.1.0-dev`, with exactly
the `gamesetupadvisor` and `gsadvisor` binary targets and no adopted desktop
dependencies. Comparison against the original plan baseline again found no Cargo,
dependency-policy, application, plan or UI-contract changes. All six Phase 1
requirements remain unchecked and Pending. These automated checks supplement,
but do not supply or replace, the human disposition.

Keep the research evidence separate:

| Evidence | What it establishes | What it does not establish |
| --- | --- | --- |
| Fresh registry, checksum and retrieved license records above | Exact published identities/declarations and observed license texts, including Adwaita's complete published `LICENCE` matched to exact-version docs.rs | Complete supply-chain audit, human policy approval or legal compliance; independent retrieval of the unavailable GNOME GitLab page |
| Research P1: 146 baseline Rust tests | Reported earlier baseline test results | New desktop acceptance; full Python gate was not run in that research |
| Research P2: scratch build and failed license audit | Scratch compilation and actual rejected LLVM-exception expression | Permission to adopt or a green production dependency graph |
| Research P3: scratch GTK-linked discovery/background analysis/self-worker with synthetic PE | Narrow self-worker path, reported partial result/completed guard, redaction and unchanged fixture | Finished application, installed menu workflow or complete assessment coverage |
| Research P4: Wayland/X11 initialization, theme and widget/signal assertions | Those scratch toolkit observations | Actual product menu launch, resizing, keyboard usability, screen-reader or full-workflow acceptance |

Research probes were not rerun, and task `01-01-01` did not run broad application
tests. The continuation's verification results are recorded separately in
`01-01-SUMMARY.md`; no baseline test run establishes native-product acceptance.
Future actual desktop, minimum-distro and human acceptance remain separate gates.

## Exact disposition recorded at checkpoint `01-01-02`

After the published Adwaita license-text correction, the project user in this
OpenCode session explicitly approved **both** unchanged scopes on the decision
date recorded above:

1. Allow **only** `Apache-2.0 WITH LLVM-exception` for
   **`target-lexicon =0.13.5`**, as the transitive build dependency in the proposed
   `gtk4 =0.11.5` / `libadwaita =0.9.2` graph. The later implementation may apply
   only that scoped exception; the global allowlist and both audits stay intact.
2. Accept **distro-managed dynamic native GTK >=4.14 / libadwaita >=1.5** linkage,
   direct binding features **`v4_12` / `v1_5`**, and the associated LGPL/MIT
   notice and replacement obligations, including the separately scoped
   **development-only Python GI/Atspi driver and native test prerequisites**.

The actual response is **“Approve both scopes”**, with the authorization wording
and reviewer identity recorded above. This resolves the `blocking-human` gate
and permits the separately dispatched `01-02` to implement only those scopes.
No Cargo manifest/lockfile, dependency policy or application code is changed by
this decision record. No package or host prerequisite is installed here. Pending,
ambiguous, partial or rejected responses would not have unblocked continuation;
a materially different scope still requires renewed review/replanning.

Even approval of both scopes does **not** authorize an allowlist-wide change,
static/bundled native libraries, copyleft code copying, rule publication,
recommendation approval, telemetry, private-data inspection, weakening the
unsafe-code prohibition or a process-guard/worker bypass. Both CLI names and
their text/JSON behavior remain intact. This disposition completes only the
`01-01` adoption-review prelude, not implementation or native acceptance.
**UI-01, UI-02, UI-03, CORE-01, SAFE-01 and SAFE-02 remain incomplete** until their
full implementation and verification exist.

## Backend/test provisioning clarification — 2026-11-03

This is an execution-time clarification after the completed `01-01` approval,
not a rewrite of that approval or of the 2026-11-02 prerequisite observations.
The project user separately authorized `xorg-server-xvfb`; the orchestrator
records successful installation of **21.1.25-2.1**. The user then clarified:
“it is fine to have if it is only for validating x11 support, but wayland is the
prefered way of driving the application.” This is D-17 in the phase context.

- **Keep the installed Xvfb package.** Xvfb/`xvfb-run`/`xauth` are only X11
  validation prerequisites. They must not be required or started merely to
  install, launch, run or test the Wayland path. No package removal is proposed.
- The product prefers native Wayland, honors supported explicit `GDK_BACKEND`
  selection and discloses genuine X11 fallback. Tests must verify the opened
  GDK display type; requested variables or a Wayland desktop running Xwayland
  do not establish a native Wayland pass.
- The earlier “isolated D-Bus/display environment” test wording is refined,
  not weakened: synthetic tests may explicitly connect to the existing host
  Wayland compositor socket with a **fresh private D-Bus/AT-SPI session** and
  private HOME/XDG/runtime. Resolve the absolute socket before replacing
  XDG_RUNTIME_DIR; do not copy the host runtime directory or inherit a live
  WAYLAND_SOCKET FD. Never observe the user's accessibility bus or other apps.
  A new local compositor is not required just because the runtime directory
  changes. Clipboard round-trips remain confined to genuinely owned isolated
  displays, not the host compositor; all actual-value/privacy controls remain.
- Additional **CI-only** display provisioning is explicitly planned for
  Ubuntu 24.04: official [`sway` 1.9-1build2](https://packages.ubuntu.com/noble/sway),
  [`wtype` 0.4-3](https://packages.ubuntu.com/noble/wtype) and
  [`wl-clipboard` 2.2.1-1build1](https://packages.ubuntu.com/noble/wl-clipboard),
  with normal distro dependencies including
  [`libwlroots12t64` 0.17.1-2.1build1](https://packages.ubuntu.com/noble/libwlroots12t64).
  Corrected research B5 replaces the insufficient plain no-input Weston-headless
  recipe with private headless/Pixman Sway, a retained virtual keyboard, owned
  focus/input and independent clipboard peers. Xvfb remains a separate X11 run,
  never underneath Wayland. This adds no application crate/runtime requirement
  and authorizes **no local administrator installation**. The host-Wayland
  tracer neither requires nor launches these CI tools.
- CI uses private config/runtime/socket/IPC/session/accessibility resources,
  disables Xwayland and host config/autostart, and bounds startup/cleanup. Before
  each headless session's tests, require observed keyboard-seat capability,
  delivered input to the owned client, the unchanged autohiding Appearance
  popover, and byte-exact external-to-GTK and GTK-copy-to-external selection
  transfers. A display-type or same-process clipboard pass is insufficient.
  The full clipboard-privacy matrix remains separately required. No host
  clipboard access, private-application inspection or coverage reduction.
- CI executable licensing stays separate: Sway 1.9 and wtype 0.4 publish MIT
  licenses; wl-clipboard 2.2.1 publishes GPLv3 COPYING. Use distro executables
  with their notices, not copied/linked/bundled implementation. This does not
  extend the approved Cargo exception, application license or native-linkage
  authorization. Record actual CI package versions/origins; tagged upstream
  sources and official package pages establish support, not runtime success.
- Existing GTK/libadwaita versions, scoped target-lexicon allowance, native
  dynamic-library obligations and development-only GI/AT-SPI approval are
  unchanged. No approval is extended to bundling, unsafe code, weakened worker
  limits, a guard bypass or private-data inspection. Missing local/CI tools are
  explicit unmet lane prerequisites, not permission to install or skip them.
- Host-native **actual Wayland** tracer and installed acceptance remain required
  even if headless CI succeeds. X11 compatibility, synthetic accessible-value
  privacy, copied-text privacy, screen-reader usability and actual installed
  menu acceptance remain separately labeled evidence. No new tests or native
  acceptance were performed in this planning clarification.

See `.planning/phases/01-desktop-assessment-workspace/01-RESEARCH.md`, backend
addendum B1–B6, and `01-VALIDATION.md` for the superseding operational contract.
Historical statements below and above describe the review at the time recorded;
the completed approval record itself is unchanged.

## Source register

External records below were checked on 2026-11-02. Pinned source revisions and
artifact checksums are recorded above; rolling documentation is used only for
the stated native-license/API context, not as a pinned package substitute.

- Local authority: `CONTRIBUTING.md`, `Cargo.toml`, `Cargo.lock`, `deny.toml`,
  `fuzz/deny.exceptions.toml`, `docs/process-guard.md`, and the two dependency
  commands in `scripts/validate.py`.
- Planning authority: `01-01-PLAN.md`; `01-RESEARCH.md`, Package Legitimacy Audit
  and P1–P4; `01-UI-SPEC.md`, Authority and Scope. These live under
  `.planning/phases/01-desktop-assessment-workspace/` and remain unchanged.
- Context7 `/gtk-rs/gtk4-rs`, retrieved 2026-11-02: native-library version
  features and `pkg-config` setup, citing upstream `gtk4/README.md` and
  `book/src/project_setup.md`. No installation command from those examples was run.
- Corrected Adwaita license evidence, 2026-11-02: the existing Cargo-cache archive
  `libadwaita-0.9.2.crate`, matching the registry SHA-256 above, contains
  `libadwaita-0.9.2/LICENCE`. Its complete MIT text was read and compared with
  [docs.rs for exactly 0.9.2][adw-license]. The [correct pinned upstream
  path][adw-upstream-license] was requested but returned `CRAWL_HTTP_406`;
  successful artifact verification and unavailable upstream web access are
  distinct observations. The earlier wrong-spelling search/fetch failures are
  retained above as history, not as a current approval prerequisite.

[gtk-registry]: https://crates.io/api/v1/crates/gtk4/0.11.5
[adw-registry]: https://crates.io/api/v1/crates/libadwaita/0.9.2
[lexicon-registry]: https://crates.io/api/v1/crates/target-lexicon/0.13.5
[gtk-upstream]: https://github.com/gtk-rs/gtk4-rs
[adw-upstream]: https://gitlab.gnome.org/World/Rust/libadwaita-rs
[lexicon-upstream]: https://github.com/bytecodealliance/target-lexicon
[adw-dependencies]: https://crates.io/api/v1/crates/libadwaita/0.9.2/dependencies
[gtk-license]: https://raw.githubusercontent.com/gtk-rs/gtk4-rs/2fcbc1544689df84b4f607d4dd6e7be668482494/LICENSE
[adw-license]: https://docs.rs/crate/libadwaita/0.9.2/source/LICENCE
[adw-upstream-license]: https://gitlab.gnome.org/World/Rust/libadwaita-rs/-/raw/df30231e27a00e3759081243ef0c31e71ddf7760/LICENCE
[lexicon-license]: https://raw.githubusercontent.com/bytecodealliance/target-lexicon/6647bd7d681d3e218c88568d8285dfd8cae2dd97/LICENSE
[adw-binding-docs]: https://world.pages.gitlab.gnome.org/Rust/libadwaita-rs/stable/latest/docs/libadwaita/
[gtk-native]: https://docs.gtk.org/gtk4/index.html
[gtk-overview]: https://docs.gtk.org/gtk4/overview.html
[adw-native]: https://gnome.pages.gitlab.gnome.org/libadwaita/doc/1-latest/index.html
[lgpl]: https://spdx.org/licenses/LGPL-2.1-or-later.html
[ubuntu-gtk]: https://packages.ubuntu.com/noble/libgtk-4-dev
[ubuntu-adw]: https://packages.ubuntu.com/noble/libadwaita-1-dev
