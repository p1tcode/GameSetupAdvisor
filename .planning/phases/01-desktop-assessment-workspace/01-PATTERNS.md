# Phase 01: Desktop Assessment Workspace - Pattern Map

**Mapped:** 2026-11-02  
**Files analyzed:** 42 implementation destinations  
**Analogs found:** 30 / 42 — 23 exact role/data-flow matches, 7 limited role matches, 12 without a close analog  
**Source baseline:** `e4ae919aa192152bc0ecd817a748f561fdea02ee`

## Scope and Evidence

- This maps the 36 individually named files in RESEARCH's file map plus six implied/concretized destinations: `src/inspection/mod.rs`, two existing subsystem test files, `tests/support/workspace.rs`, and two files concretizing `tests/fixtures/desktop/`. Proposed names may change; responsibility boundaries must not.
- `01-CONTEXT.md` supplies the locked workflow; the approved `01-UI-SPEC.md` supplies native interaction/copy/visual requirements. RESEARCH's GTK/libadwaita recommendation remains **conditional**: the authorized human must resolve the `target-lexicon` 0.13.5 `Apache-2.0 WITH LLVM-exception` policy mismatch and native dynamic-library licensing boundary before dependency adoption. UI approval is not dependency approval.
- Every existing analog/evidence path named below was verified with repository-root `git ls-files -- <paths>`. No installed toolkit source, build output, scratch probe, or generated runtime mirror is an application analog.
- Fresh source reads, not map assertions, establish the APIs below. The diff from the codebase-map commit contains only the five documented fixes: `docs/development.md`, `docs/large-pe.md`, `docs/phase1.md`, `docs/phase2.md`, `docs/sources.md`; no implementation changes were found in that comparison.
- Root `AGENTS.md`/`CLAUDE.md` and both project skill directories are absent. There are no local `SKILL.md` files to bootstrap. Serena initial instructions were loaded; contributor conventions were read. No build, broad test suite, installation, branch change, or commit was performed.
- **Match terminology:** “exact” means an existing same-role/same-flow pattern, including the current file for a focused modification; it does not mean the desktop feature already exists. “role-match” specifies a limited transferable pattern. Native widgets, their lifecycle, and native testing are not established frontend patterns here.

## File Classification

`N` = new proposed file; `M` = modify; `C` = conditional modification. Documentation/assets use the closest classification role, qualified in parentheses.

| New/Modified File | Change | Role | Data Flow | Closest Analog | Match Quality |
|---|---|---|---|---|---|
| `Cargo.toml` | C | config | batch | `Cargo.toml` | exact, existing target/dependency configuration |
| `Cargo.lock` | C | config | batch | `Cargo.lock` | exact, Cargo-managed resolution |
| `deny.toml` | C | config | batch | `deny.toml` | exact, policy; approval pending |
| `src/bin/gsadvisor_desktop.rs` | N | controller | event-driven | `src/main.rs` | role-match, thin entry only |
| `src/inspection/mod.rs` | M, implied | service | request-response | `src/inspection/mod.rs` | exact, inspection facade |
| `src/inspection/worker.rs` | C | service | request-response, file-I/O | `src/inspection/worker.rs` | exact, hidden worker boundary |
| `src/cli/mod.rs` | M | controller | request-response | `src/cli/mod.rs` | exact, early dispatch |
| `src/collection/progress.rs` | N | model | event-driven | `src/collection/model.rs` | role-match, typed vocabulary only |
| `src/collection/mod.rs` | M | service | file-I/O, request-response | `src/collection/mod.rs` | exact, guarded orchestration |
| `src/collection/tests.rs` | M, implied | test | file-I/O, request-response | `src/collection/tests.rs` | exact, private collector seams |
| `src/workspace/mod.rs` | N | service | request-response | `src/collection/mod.rs` | role-match, facade/export organization |
| `src/workspace/model.rs` | N | model | transform | `src/collection/model.rs` | exact, private-handle/public-projection split |
| `src/workspace/session.rs` | N | store | event-driven | None | no installation-keyed UI reducer |
| `src/workspace/jobs.rs` | N | service | event-driven, file-I/O | `src/collection/mod.rs` | role-match, operations; scheduler is new |
| `src/workspace/presentation.rs` | N | utility | transform | `src/collection/presentation.rs` | exact, structured presentation; DTO is new |
| `src/reports.rs` | C | utility | transform | `src/reports.rs` | exact, shared scalar/reason wording |
| `src/collection/presentation.rs` | C | utility | transform | `src/collection/presentation.rs` | exact, automatic wording |
| `src/lib.rs` | M | config (module exports) | transform | `src/lib.rs` | exact |
| `src/desktop/mod.rs` | N | component | event-driven | None | no native presentation subsystem |
| `src/desktop/application.rs` | N | controller | event-driven | None | no GTK application/main-loop controller |
| `src/desktop/library_view.rs` | N | component | event-driven | None | no native list component |
| `src/desktop/workspace_view.rs` | N | component | event-driven | None | no native adaptive workspace |
| `src/desktop/detail_view.rs` | N | component | event-driven | None | no native disclosure/detail component |
| `src/desktop/theme.rs` | N | service | event-driven | None | no appearance integration |
| `src/desktop/style.css` | N | config (style) | transform | None | no application stylesheet |
| `packaging/io.github.p1tcode.GameSetupAdvisor.desktop.in` | N | config | transform | None | no desktop-entry template |
| `packaging/io.github.p1tcode.GameSetupAdvisor.svg` | N | component (asset) | transform | None | no original application icon |
| `scripts/install_desktop.py` | N | utility | batch, file-I/O | None | no install/uninstall implementation |
| `scripts/check_desktop_install.py` | N | test | batch, file-I/O | `scripts/check_collection.py` | role-match, isolated process/write-boundary checks |
| `tests/workspace_contract.rs` | N | test | transform, event-driven | `tests/report_contract.rs` | role-match, pure contracts; reducer cases are new |
| `tests/desktop_gui.rs` | N | test | event-driven | None | no single-process native harness |
| `tests/desktop_worker_contract.rs` | N | test | request-response, file-I/O | `tests/cli_contract.rs` | exact, executable-level isolated contracts |
| `tests/support/workspace.rs` | N, implied | test | transform | `tests/support/mod.rs` | exact, reusable typed fixture factory |
| `tests/fixtures/desktop/README.md` | N, concretized | config (fixture documentation) | transform | `tests/fixtures/README.md` | exact |
| `tests/fixtures/desktop/scenarios.json` | N, concretized | test (fixture data) | transform | `tests/fixtures/phase1/manual.json` | exact, authored synthetic inputs, not an existing scenario schema |
| `scripts/check_desktop.py` | N | test | event-driven, file-I/O | `scripts/check_collection.py` | role-match, real-process orchestration; native driver is new |
| `scripts/validate.py` | M | utility | batch | `scripts/validate.py` | exact, shared local/CI gate |
| `.github/workflows/ci.yml` | M | config | batch | `.github/workflows/ci.yml` | exact, pinned CI jobs |
| `docs/usage.md` | M | config (documentation) | transform | `docs/usage.md` | exact |
| `docs/development.md` | M | config (documentation) | transform | `docs/development.md` | exact |
| `docs/decisions.md` | M | config (documentation) | transform | `docs/decisions.md` | exact |
| `src/inspection/worker/tests.rs` | M, implied | test | request-response, file-I/O | `src/inspection/worker/tests.rs` | exact, containment regressions |

Existing models, discovery, guard, privacy, evaluators, snapshot storage and existing contract files are **dependencies/regression references**, not a mandate to edit them. The two CLI wrappers and `.cargo/config.toml` need no change if both wrappers retain `cli::run()` and display provisioning wraps the existing validation commands. If a plan moves interception into the wrappers instead, explicitly add both wrapper paths to that plan; do not dispatch twice.

## Current API and Visibility Ledger

These are current signatures, not proposed desktop APIs.

| Callable/type | Source | Boundary useful to the planner |
|---|---|---|
| `pub fn discover() -> Result<(Vec<Game>, DiscoveryReport), &'static str>` | `src/collection/mod.rs:40-107` | Public facade; synchronous environment/policy/registry/index I/O. Returns private handles separately from summaries. No observer or injected host parameter. |
| `pub fn analyze(game: &Game) -> Result<AutomaticReport, &'static str>` | `src/collection/mod.rs:109-120` | Public; resolves/revalidates root, creates guard, performs synchronous work. No cancellation or progress argument. |
| `fn analyze_guarded(game: &Game, paths: &Paths, root: &std::path::Path, guard: &Guard) -> Result<AutomaticReport, &'static str>` | `src/collection/mod.rs:122-128` | Private orchestration seam. Internal collection tests can use it; integration tests cannot. |
| `Game`, `GameSummary`, `DiscoveryReport`, `AutomaticReport` | `src/collection/model.rs:97-145,171-207`; re-export `src/collection/mod.rs:26` | `Game` is Clone, deliberately not Debug/Serialize; its paths/local identity are `pub(crate)`. No public constructor. `AutomaticReport` is Clone/Debug/serde; `DiscoveryReport` is serde but currently **not Clone/Debug**. Do not assume those derives in job events. |
| `pub(crate) trait Host` | `src/collection/io.rs:35-39` | Inside private `collection::io`; do not expose it to widgets or external tests just to make a fake UI backend. |
| `pub fn start(root: &Path) -> Self`, `pub fn reason(&self) -> Option<GuardReason>`, `pub fn summary(&self) -> GuardSummary` | `src/guard/mod.rs:124-126,212-220` | Public guard queries; `permit` and `finish` are crate-private (195-210,222-237). GUI must not independently manage a second guard. |
| `pub fn entry(arguments: &[String]) -> i32`, `pub const WORKER_FLAG: &str` | `src/inspection/worker.rs:23-28` | Public via `inspection::worker`; only CLI currently intercepts the flag. Shared dispatcher is still to be added. |
| `pub(super) fn run(file: File, guard: &Guard, expected: &FileIdentity) -> Result<Packet, FileIssue>` | `src/inspection/worker.rs:157-172` | Private to inspection, not a public configurable worker-launch API. Re-executes `current_exe()`. `Packet` is `pub(super)` (`src/inspection/model.rs:163-171`). |
| `pub(crate) fn collect_file(root: &Path, path: &Path, guard: &Guard, slot: u32) -> FileReport` | `src/inspection/mod.rs:81-117` | Library-internal guarded supervisor entry. External integration tests cannot call it directly. |
| `pub fn assess(r: &AutomaticReport, preview: bool) -> Result<Report, &'static str>` | `src/advice/mod.rs:420-422` | Returns `advice::Report`, not `model::Report`. Collection already calls it with `false`; display must not rerun it with preview enabled. |
| `Catalog::builtin() -> Result<Self, &'static str>` | `src/catalog.rs:66-71` | Public `Catalog.rules`; `Rule` has `id`, `version`, `description` (14-25). Pure explanation lookup, not a reason to reevaluate findings. |
| `code`, `value`, `reason_text` | `src/reports.rs:173-187,276-322` | All **pub(crate)**; available to a library workspace module, not a separate binary crate's private UI modules. |
| `fn value(&Option<SettingValue>) -> String`, `fn issue(CollectionIssue) -> &'static str` | `src/collection/presentation.rs:20-50` | Both private, even within the wider crate. Extract/re-export narrowly only if needed. Automatic `value` differs from shared `reports::value`. |
| `pub(crate) fn file_issue_text(issue: FileIssue) -> String` | `src/inspection/mod.rs:170-185` | Available to library projection; no need to make all inspection internals public. |
| `AutomaticReport::native_scope(&self) -> bool`; `Digest::as_str(&self) -> &str` | `src/collection/model.rs:307-312`; `src/inspection/model.rs:102-105` | Both crate-private. Another reason to keep report projection inside the library. |
| `PrivatePath::for_guard`, `PrivatePath::for_local_storage`; `VersionLabel::public_label` | `src/privacy.rs:23-30`; `src/versions.rs:117-125` | Raw path access is crate-private; version-label helper is private. Public `String::from(version.clone())` yields the safe version label (135-138). Never widen raw access for display. |

## Pattern Assignments

### `src/collection/progress.rs` (model, event-driven)

**Analog:** typed vocabularies in `src/collection/model.rs:6-12`; **gap:** there is no observer API or progress event stream.

```rust
macro_rules! vocabulary {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }
    };
}
```

Copy the closed-enum approach, **not these serialization derives**: new progress is application-only, not a report-schema extension. The five proposed stage names in RESEARCH/UI-SPEC are new. Export only the required observer/stage interface through the collection facade; preserve existing call signatures with no-op delegation. A coalesced latest-stage slot must not block the collector.

### `src/collection/mod.rs` (service, file-I/O/request-response)

**Analog:** the current file. Imports and guard capability selection, lines 28-38:

```rust
use crate::{
    guard::{Guard, GuardState},
    model::*,
    privacy::PrivatePath,
    storage::Registry,
};
use adapters::Collector;
use discovery::Paths;
use io::{Host, ReadOnly};
pub use presentation::{discovery_text, text};
use std::path::PathBuf;
```

**Core/error pattern**, lines 109-120:

```rust
pub fn analyze(game: &Game) -> Result<AutomaticReport, &'static str> {
    let paths = Paths::environment()?;
    // Root resolution is identity discovery, before any settings or binary reads.
    let root = ReadOnly::new(None)
        .resolve_root(&game.installation)
        .map_err(|_| "selected installation is unavailable")?;
    if root == std::path::Path::new("/") {
        return Err("invalid installation root");
    }
    let guard = Guard::start(&root);
    analyze_guarded(game, &paths, &root, &guard)
}
```

Add notifications at actual work boundaries: discovery entry (40), before root resolution (111-114), before `Guard::start` (118), only after admission and before collector work (133-143), and after `guard.finish(false)` before evaluation (169,213). Identity changes remain explicit gaps. Do not emit Collecting evidence for a preflight block; the callback is not authorization for a read.

**Terminal semantics**, lines 169-175:

```rust
let summary = guard.finish(false);
let status = match summary.state {
    GuardState::Blocked => AnalysisStatus::Blocked,
    GuardState::Aborted => AnalysisStatus::Aborted,
    GuardState::Failed => AnalysisStatus::Failed,
    _ => AnalysisStatus::Partial,
};
```

Keep native scoping and interrupted-settings withholding (219-225), and `report.advice = Some(crate::advice::assess(&report, false)?);` (262) unchanged. Progress must not change result bytes/schema or suppress partial reports. Do not replace this pipeline with UI-managed calls to individual collectors.

### `src/collection/tests.rs` (test, file-I/O/request-response)

**Analog:** existing internal fixture/Host tests. Imports at 1-4 use `super::*`, keeping private seams testable without widening them. Copy the interaction-recording fake at 20-42:

```rust
#[derive(Default)]
struct Memory {
    files: BTreeMap<PathBuf, Vec<u8>>,
    aliases: BTreeMap<PathBuf, PathBuf>,
    opened: RefCell<Vec<PathBuf>>,
}
impl Memory {
    fn put(&mut self, path: impl Into<PathBuf>, text: impl AsRef<[u8]>) {
        self.files.insert(path.into(), text.as_ref().to_vec());
    }
}
impl Host for Memory {
    fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
        self.opened.borrow_mut().push(path.into());
        let bytes = self.files.get(path).ok_or(CollectionIssue::Missing)?;
        if bytes.len() as u64 > limit {
            return Err(CollectionIssue::TooLarge);
        }
        use sha2::{Digest, Sha256};
        Ok(Data {
            bytes: bytes.clone(),
            hash: format!("{:x}", Sha256::digest(bytes)),
        })
    }
```

This excerpt is the start of the existing impl, not a complete replacement. The fake implements `list`/`resolve_root` at 44-81. At 187-197, `disabled_instances_are_never_touched` asserts `host.opened.borrow().is_empty()`: copy that negative-side-effect style for preflight/progress regressions. `guard::test_guard` is crate-private and `cfg(test)` (`src/guard/mod.rs:87-111`); external integration tests cannot import it. Add no-op observer parity, real ordering, blocked-stage exclusion and observer nonblocking tests here or in a private companion.

### `src/cli/mod.rs` (controller, request-response)

**Analog:** existing interception at 27-41. This is the complete behavior to factor, not a second protocol:

```rust
pub fn run() {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    if arguments
        .first()
        .is_some_and(|arg| arg == gamesetupadvisor::inspection::worker::WORKER_FLAG)
    {
        let Some(arguments) = arguments[1..]
            .iter()
            .map(|arg| arg.to_str().map(str::to_owned))
            .collect::<Option<Vec<_>>>()
        else {
            std::process::exit(1);
        };
        std::process::exit(gamesetupadvisor::inspection::worker::entry(&arguments));
    }
```

The function continues into Clap after this excerpt. Replace only this duplicated concern with the shared inspection dispatcher. Preserve non-Unicode failure, help/version/error behavior (42-64), exact-key lookup (232-241), preview opt-in (242-245), and status exits (253-259). Both wrappers already call this function; they must remain CLI binaries.

### `src/inspection/mod.rs` (service, request-response)

**Analog:** facade at 1-13, with private `files`/`model`/`reader`, public `worker`, and `pub use model::*`. Add the narrowly public early-dispatch helper here or re-export it here from `worker`; do not expose the packet/supervisor internals. There is **no existing shared dispatcher signature** to import.

Copy the `args_os` recognition/conversion/exit behavior above. The helper must run before either CLI parsing or GTK/Adwaita/GIO initialization. Keep `collect_file`'s fixed typed failure projection (81-117): a rejected file returns no identity/hash/evidence, only `FileIssue`. Do not add arbitrary worker-executable selection.

### `src/inspection/worker.rs` (service, request-response/file-I/O)

**Analog:** current self-worker; imports at 1-21 use `super` for inspection internals and safe Rustix APIs. Existing supervisor launch, lines 157-171:

```rust
pub(super) fn run(file: File, guard: &Guard, expected: &FileIdentity) -> Result<Packet, FileIssue> {
    let executable = std::env::current_exe().map_err(|_| FileIssue::WorkerFailed)?;
    let mut command = Command::new(executable);
    command
        .arg(WORKER_FLAG)
        .arg(std::process::id().to_string())
        .arg(
            process_start(std::process::id())
                .map_err(|_| FileIssue::WorkerFailed)?
                .to_string(),
        )
        .env_clear()
        .stdin(Stdio::from(file));
    let bytes = supervise(&mut command, guard, WALL_LIMIT)?;
```

Change only if this file hosts the factored dispatcher. Preserve `WORKER_FLAG = "--__inspection-worker-v1"`, 65,536-byte output and five-second wall limits (23-25); parent identity/no-new-privileges and CPU=2s, address space=512 MiB, core/file-output=0 (69-92); packet validation (174-207); guarded spawn/process group (222-244).

**Cleanup pattern**, lines 209-220:

```rust
struct ManagedChild {
    child: Child,
    pid: Pid,
}
impl Drop for ManagedChild {
    fn drop(&mut self) {
        // The leader has not been reaped, so this cannot target a reused PGID.
        let _ = kill_process_group(self.pid, Signal::KILL);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
```

This protects the owned inspection subprocess, not an existing GUI close lifecycle. Desktop termination/close confirmation still needs explicit verification. Never increase worker budgets to accommodate GUI initialization; that branch must not initialize GTK.

### `src/bin/gsadvisor_desktop.rs` (controller, event-driven)

**Analog:** `src/main.rs:1-5`, thin entry only:

```rust
mod cli;

fn main() {
    cli::run();
}
```

The alias likewise includes the shared CLI with `#[path = "../cli/mod.rs"]` (`src/bin/gsadvisor.rs:1-6`). Copy thin ownership, **not** the call to CLI. The new binary calls early inspection dispatch first, then the feature-gated native application. It is a separate crate target: use `gamesetupadvisor::...` public exports, not crate-private helpers. No native startup analog exists.

### `src/workspace/mod.rs` (service, request-response)

**Analog:** `src/collection/mod.rs:2-38` for private implementation modules plus selective exports. Keep `model`, `presentation`, `session`, and job implementation boundaries deliberate. Workspace remains toolkit-independent and usable without the desktop feature. Export only what the native application and external contracts need. No generic Host access, private paths, storage writer, GTK object, or process scanner belongs in the widget-facing API.

### `src/workspace/model.rs` (model, transform)

**Analog:** `src/collection/model.rs:97-130`, the existing private-handle/public-summary split. Concrete projection, lines 116-130:

```rust
pub struct GameSummary {
    pub key: String,
    pub title: String,
    pub instance: String,
    pub build: Option<String>,
}
impl From<&Game> for GameSummary {
    fn from(game: &Game) -> Self {
        Self {
            key: game.key.clone(),
            title: game.title.clone(),
            instance: game.instance.id.clone(),
            build: game.build.clone(),
        }
    }
}
```

Copy owned display data, not `Game` itself. Join `GameSummary.instance` to `DiscoveryReport.instances` for typed launcher/installation labels; `GameSummary` does not directly contain those enums. Keep the full key and immutable attempt/report identity in the workspace model. Introduce application-only five-group, finding-ID, discovery/attempt/selection/appearance types; do not add them to `AutomaticReport`, core `Area`, or snapshot schemas. Retain report/guard/evidence/review as independent axes. Shared Patterns below contains fact and privacy excerpts.

### `src/workspace/session.rs` (store, event-driven)

**No close analog.** There is no installation-keyed reducer, previous-report map, or focus/scroll store. Guard transitions (`src/guard/mod.rs:262-280`) illustrate explicit typed transitions but are **not** a UI reducer to transplant; snapshot storage is persistent and therefore the wrong ownership pattern.

Use existing full keys unchanged. Their origin is `src/collection/discovery.rs:230-244`:

```rust
pub(crate) fn key(instance: &Instance, id: &str, path: &Path) -> String {
    let digest = format!(
        "{:x}",
        Sha256::digest([id.as_bytes(), path.as_os_str().as_encoded_bytes()].concat())
    );
    let public = if instance.launcher == Launcher::Steam
        && id.bytes().all(|b| b.is_ascii_digit())
        && id.len() <= 12
    {
        format!("{id}-")
    } else {
        String::new()
    };
    format!("{}-{public}{}", instance.id, &digest[..12])
}
```

Do not recompute keys in the UI, key by title/store ID/list index, or claim collision-free identity. The new pure reducer must own:

- discovery state/list reconciliation, selected full key, and availability independent of retained reports;
- one active operation with immutable owner/token, real stage and monotonic elapsed time;
- latest attempt outcome separate from last finalized report per key;
- finalization eligibility only for usable Partial/Completed **and** `GuardState::Completed`; inconsistent combinations stay diagnostic;
- report/item-keyed selection, disclosures, scroll/focus restoration, and session-only appearance;
- stale/late result handling that stores under the original owner and preserves the user's current reading location.

UI-SPEC 193-198,247-283 is the state policy, including failed refresh retaining the old list, unavailable installations retaining reports, no selection-triggered collection, explicit Retry, and no automatic persistence.

### `src/workspace/jobs.rs` (service, event-driven/file-I/O)

**Analog:** public operation/error handling in `src/collection/mod.rs:40-44,109-120`; **gap:** no application job scheduler/channel/terminal-message protocol exists. The guard's monitoring thread (`src/guard/mod.rs:174-191`) is not permission to reuse its detached-thread lifecycle for UI jobs.

Keep `Vec<Game>` or a full-key handle map on the service side. Execute discovery/analysis on one application worker; own only Rust data across the thread boundary. Revalidate availability at explicit submission. Use proposed immutable owner/token messages, a bounded terminal channel, and a coalesced latest-progress slot. Do not block on a full progress queue, send GTK objects, hold a UI lock through collection, or spawn per-click work. Selection does not enqueue a job.

Reuse fixed collector errors, translating only known messages into allowlisted UI outcomes. Spawn/panic/disconnection become generic failure, not formatted OS errors or panic payloads. Worker ownership, source removal and confirmed-quit behavior need a **new** lifecycle contract; receiver detachment is not cancellation. The fake backend for UI tests should return public summaries/reports and record requests, not manufacture externally unconstructible `Game` handles or expose `Host`.

### `src/workspace/presentation.rs` (utility, transform)

**Analog:** `src/collection/presentation.rs:1-7` imports structured types and `reports::{code, reason_text}`; its `text` function consumes `&AutomaticReport` (118), not raw collector inputs. Copy that separation, not the terminal-text layout or Debug output.

**Missing-versus-unknown pattern**, lines 20-29:

```rust
fn value(value: &Option<SettingValue>) -> String {
    match value {
        None => "unspecified".into(),
        Some(SettingValue::Unknown) => "unknown (unsupported value)".into(),
        Some(SettingValue::CompatFlags(flags)) => {
            list(flags.iter().map(code), "no recognized flags")
        }
        _ => crate::reports::value(value),
    }
}
```

Preserve these meanings while using exact UI-SPEC copy. Build an allowlisted DTO once per terminal result, preserving original report order within each kind, exact rule ID/version, configured fact, assessment/recommendation/review, sources, version context and uncertainty. Keep declarations, findings and gaps distinct. Assign every gap once to an owning group or Report-wide limits; unknown sources retain a safe visible fallback. `Area` does not directly equal the five UI groups.

Useful projection sources, not new evaluators:

- `src/model.rs:370-402`: setting findings and resolution; multiple rules for one setting remain separate.
- `src/advice/model.rs:101-128`: rationale, basis, missing prerequisites, limitations, comparisons, action/proposal distinction.
- `src/inspection/model.rs:83-96,139-146`: PE evidence, anonymous slot, issue, configured/runtime/identity unknowns.
- `src/collection/nvapi.rs:116-152`: exact artifact match versus effective-copy/runtime unknowns.
- `src/catalog.rs:14-25,66-71`: exact rule explanation. Existing text lookup at `src/reports.rs:78-88` matches ID only; for a captured workspace description match ID **and version**, with compatible knowledge identity, otherwise use UI-SPEC C17 rather than attaching a different rule's prose.

Do not parse `collection::text()`, reconstruct applicability, deduplicate rules by setting/title, turn gap counts into coverage percentages, infer game GPU evidence from GTK, or expose `proposed_action` as advice. Source URL activation is a **new restricted UI boundary**, not an existing trusted-link helper: public allowlisted citation, explicit user activation, no auto-fetch/markup interpretation.

### `src/reports.rs` (utility, transform)

**Analog:** the current shared formatter. `reason_text` uses exhaustive typed matching (`276-322`), for example:

```rust
pub(crate) fn reason_text(reason: Reason) -> &'static str {
    match reason {
        Reason::RuleUnreviewed => "Draft rule: human source/applicability review is pending.",
        Reason::VersionUnknown => {
            "The exact component family and pinned revision have not been established."
        }
```

Keep the remainder of that exhaustive match. Prefer using these crate-private helpers from workspace over expanding public API. `reports::value` (181-187) collapses unknown/unspecified and does not format compatibility flags; it is **not sufficient alone** for the UI. If extracting shared scalar helpers, keep CLI strings/goldens byte-stable. `resolution_text`/`action_text` render captured outcomes without evaluating them (189-274); do not call them and then parse the prose into widgets.

### `src/collection/presentation.rs` (utility, transform)

**Analog:** itself, especially 20-65,118-143,333-355. Conditional helper extraction only. Existing `issue` maps `Limit | SelectionLimit` to the same phrase (37); UI-SPEC deliberately distinguishes Collection limit reached from File-selection limit reached. Existing `UnsafePath` and `Cancelled` copy also differs from approved GUI copy. Keep CLI output unchanged and use a GUI-specific exhaustive mapping where necessary; do not claim the current formatter already meets the new UI copy contract.

### `src/lib.rs` (module exports, transform)

**Analog:** public module declarations at 3-15 and stable product constants at 17-24. Add toolkit-independent workspace exports and feature-gated desktop exports. Preserve `TOOL_ID`, `DISPLAY_NAME`, `VERSION`; the desktop application ID is a new packaging/native identifier, not a rename of storage/report identity. Keep evaluation usable in a CLI-only build.

### `src/desktop/mod.rs` (component, event-driven)

**No native analog.** Use the module-privacy organization in `src/lib.rs:3-15` / `src/collection/mod.rs:2-38` only as structural guidance. Own feature-gated native presentation, expose a narrow startup/testable construction surface, and keep pure state/projection in workspace. Do not create a browser frontend or a second evaluator.

### `src/desktop/application.rs` (controller, event-driven)

**No native analog.** Implement the approved application/main-thread lifecycle using RESEARCH and UI-SPEC after the dependency checkpoint. Nonblocking GLib polling of owned service messages, native actions/shortcuts, global one-job sensitivity, and safe close confirmation are new. Never call synchronous collection, blocking receive/join, or a fresh evaluator from a widget signal. Initial System theme, library-first startup, no automatic selected installation, and exact quit/focus behavior belong here. All three executable paths must already have passed hidden-mode dispatch before this code is reached.

### `src/desktop/library_view.rs` (component, event-driven)

**No native list analog.** `src/collection/presentation.rs:66-107` is data/wording evidence only: it distinguishes support tools and disabled/not-checked integrations. Use native list/selection/factory widgets specified by UI-SPEC, not its text renderer. Sort safe title + launcher/type + full key, never deduplicate titles; initially activate none. Preserve previous rows on refresh and focus/scroll on return. The view consumes public display rows and emits selection/refresh intent; it never owns `Game` or starts assessment on selection.

### `src/desktop/workspace_view.rs` (component, event-driven)

**No native adaptive workspace analog.** Use the approved five-group coverage rail and `NavigationSplitView`/breakpoint contract: side-by-side above 960sp, collapsed overview/detail at or below 960sp, compact identity/fact layout at or below 640sp. Keep all five groups even with no findings. Separate latest attempt, prior finalized report and retained interrupted evidence. Preserve stable row objects/IDs and reading context rather than rebuilding lists on every result/theme/timer change. Copy status semantics from collection, not the CLI's dense text composition.

### `src/desktop/detail_view.rs` (component, event-driven)

**No native detail analog.** Consume projected explanation/value/origin/kind/uncertainty first; Sources, Version checks, Collection diagnostics start collapsed and have explicit empty copy. `src/model.rs:370-402` and `src/advice/model.rs:101-128` define content, not widgets. Use safe plain/selectable/wrapping text and native expanders; never input-interpolated Pango markup. Preserve report/item identity, disclosure state, focus and Back restoration. Reading details must perform no collection/network work.

### `src/desktop/theme.rs` (service, event-driven)

**No appearance analog.** Use the conditional toolkit's StyleManager per UI-SPEC: System initially, session-only Light/Dark override, truthful unsupported-System light fallback, high-contrast precedence. This is not a game/system setting collector. No environment mutation, shell settings command, snapshot persistence, or `GTK_THEME` preference mechanism.

### `src/desktop/style.css` (config, transform)

**No stylesheet analog.** Follow UI-SPEC's exact four-size/two-weight typography, spacing, geometry, palette and focus treatment. Embed the asset so startup is checkout-independent. Restrict CSS to the declared floor; newer CSS variables/media queries are not authorized. High contrast suppresses app palette overrides. Native symbolic icons/text fallbacks and desktop fonts require no downloaded media/font package.

### `tests/workspace_contract.rs` (test, transform/event-driven)

**Analog:** `tests/report_contract.rs:1-24,54-74`. Existing test imports and reviewed-contract structure:

```rust
mod support;

use gamesetupadvisor::{model::Report, reports};
use serde_json::Value;

#[test]
fn report_matches_checked_in_schema_and_golden_outputs() {
    let report = support::report();
    let json = reports::json(&report).unwrap();
    assert_eq!(json, include_str!("golden/manual.json"));
    assert_eq!(reports::text(&report), include_str!("golden/manual.txt"));
```

Use public workspace contracts and the same synthetic `AutomaticReport` for projection-versus-core comparisons; do not compare separately collected live reports' variable guard timings. The new table-driven reducer suite covers every report/guard outcome, initial/refresh discovery failure, equal-title keys, disappeared keys, no analysis on selection, duplicate activation while busy, real/no-event progress, token mismatch, late results, previous Partial → blocked/aborted/failed retry, and no persistence. Verify all original gaps and provenance survive, and every display string is redacted. Existing schema contracts remain unchanged (`tests/collection_contract.rs:5-20`).

### `tests/support/workspace.rs` (test support, transform)

**Analog:** `tests/support/mod.rs:15-26`, a reusable typed fixture factory:

```rust
pub fn report() -> Report {
    let input = input();
    let mut profile = launch::parse(&input.launch_options, &input.environment);
    profile.runner.origin = Origin::Manual;
    rules::assess(&Registration {
        id: GameId::try_from(input.id).unwrap(),
        profile_id: GameId::try_from("default".to_owned()).unwrap(),
        installation: PrivatePath::new(input.path.into()).unwrap(),
        profile,
    })
    .unwrap()
}
```

This existing factory returns a **manual** report; it cannot be used as an automatic report without a new builder. Add typed automatic/discovery factories, fake service request recording, and controlled clock/progress delivery for both pure and native tests. All required report fields are public; raw `Game` construction is not public. Keep helper sharing test-only (for example, explicit `#[path]` imports); `#[cfg(test)]` library helpers are not available to an integration executable. No fake guard bypass should become a production UI capability.

### `tests/fixtures/desktop/README.md` (fixture documentation, transform)

**Analog:** `tests/fixtures/README.md:3-5,16-18`: original invented test data, no copied user configs/proprietary files, intentional secret sentinels must not export. Document scenario intent, synthetic provenance, zero/one/many and long-text data, status/guard combinations, deliberate impossible combinations, and which cases are pure versus native/real-process. Synthetic review records must never imply production source approval.

### `tests/fixtures/desktop/scenarios.json` (test data, transform)

**Analog:** `tests/fixtures/phase1/manual.json:1-6`:

```json
{
  "id": "synthetic-game",
  "path": "/synthetic/library/game",
  "launch_options": "PROTON_USE_WINED3D=0 %command%",
  "environment": ["STEAM_COMPAT_CONFIG=wined3d"]
}
```

Copy invented identities and deterministic authored inputs, **not this manual-input schema**. The desktop scenario schema is new; a typed Rust factory may instead hold report variants if that is clearer. Keep full duplicate-title installation keys, secret/path/account/command sentinels, missing/unsupported values, gap variants, long safe citations and empty/many lists. Reuse checked-in synthetic PE fixtures for process tests rather than real game files. `scripts/generate_pe_fixtures.py:70-83` separates explicit generation from `--check`; tests must not silently rewrite expected fixtures/goldens.

### `tests/desktop_gui.rs` (test, event-driven)

**No native harness analog.** Existing `#[test]` contracts are not evidence of GTK initialization/focus/accessibility coverage. Add a feature-required `harness = false` target that initializes GTK once and runs ordered native scenarios on one thread. Drive actual widgets via the fake workspace service, not screenshots alone or browser tooling.

Test native actions/list wiring, global sensitivity, five groups, wrapping at 1200×800 / 960×720 / 480×480 and 200% text, selection/scroll/focus across breakpoints and theme changes, disclosures, appearance fallback/high contrast, and all widget/tooltip/accessibility strings. Provide an explicit display/D-Bus environment and fail clearly when a mandatory harness cannot run. Native screen-reader/menu/Wayland acceptance and UI-SPEC's four `verification: backstop` truths still require recorded native/human evidence; widget assertions cannot declare them passed.

### `tests/desktop_worker_contract.rs` (test, request-response/file-I/O)

**Analog:** `tests/cli_contract.rs:1-13,44-54`; copy executable addressing and child-only environment isolation:

```rust
const BINARIES: [&str; 2] = [
    env!("CARGO_BIN_EXE_gamesetupadvisor"),
    env!("CARGO_BIN_EXE_gsadvisor"),
];
```

```rust
fn run(binary: &str, sandbox: &TempDir, args: &[&str]) -> Output {
    Command::new(binary)
        .args(args)
        .env_clear()
        .env("HOME", sandbox.path().join("home"))
        .env("XDG_CONFIG_HOME", sandbox.path().join("config"))
        .env("PATH", "")
        .current_dir(sandbox.path())
        .output()
        .unwrap()
}
```

Add the desktop executable's Cargo-provided path under its required feature. Test both CLI aliases and desktop early dispatch, malformed/non-Unicode arguments, valid read-only descriptor packets, cleared display/Wayland/D-Bus/PATH environment, and unrelated cwd. Error-only smoke tests are insufficient: require accepted synthetic PE evidence with original limits.

**Important harness trap:** calling `collection::analyze` from an ordinary Rust integration-test process makes `current_exe()` the **test executable**, not the desktop binary. Directly invoking hidden mode proves dispatch, but not the production self-reexec supervisor path. Plan a separately exercised actual-desktop collection scenario through its production job path, plus the staged installed executable. Do not add a public arbitrary-worker-path override or claim the fake backend tests that seam.

### `src/inspection/worker/tests.rs` (test, request-response/file-I/O)

**Analog:** itself. Imports use `super::*` (1). Table-driven faults at 4-25 cover hang/crash/output flood, and 26-41 cancellation/no later admitted opens. Hardening is tested in an isolated child (118-153), not by applying limits to the test runner. Preserve these tests while adding dispatch coverage in the appropriate owning module.

Concrete accepted synthetic packet pattern, lines 45-53:

```rust
fn worker_checks_regular_files_limits_and_hashes() {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(include_bytes!("../../../tests/fixtures/pe/pe64.bin"))
        .unwrap();
    let packet = collect(&mut file).unwrap();
    assert!(packet.sha256.is_some());
    assert_eq!(packet.evidence.unwrap().format, PeFormat::Pe32Plus);
    file.set_len(MAX_FILE_BYTES + 1).unwrap();
    assert!(matches!(collect(&mut file), Err(FileIssue::TooLarge)));
```

This tests private worker collection, not actual desktop re-exec. Keep that claim separate. Process-group descendant cleanup is already checked at 155-190. The new desktop basename is not currently in guard exemptions (`src/guard/mod.rs:348-374`); test genuine self/worker behavior and hostile lookalikes rather than automatically broadening exclusions.

### `scripts/check_desktop.py` (test, event-driven/file-I/O)

**Analog:** `scripts/check_collection.py:40-55` for isolated environment/process driving; `scripts/check_inspection.py:20-65` for PID/start identity, worker observation, cleanup and fingerprints. Environment pattern:

```python
env = {'HOME': str(sandbox / 'home'), 'XDG_CONFIG_HOME': str(sandbox / 'config'),
       'XDG_DATA_HOME': str(sandbox / 'data'),
       'XDG_STATE_HOME': str(sandbox / 'state'), 'PATH': ''}

def run(*args):
    return subprocess.run([str(BINARY), *args], env=env, cwd=sandbox,
                          capture_output=True, text=True, timeout=30)
```

The GUI parent needs an explicitly provisioned native display/session; its inspection child must still receive the production-cleared environment. New native driving/lifecycle coordination is required. Reuse `wait_worker` semantics (inspection script 30-45), cancellation/no-later-open checks (collection script 225-257), and supervisor-death checks (inspection script 267-282). Do not weaken guard host visibility to make headless/container CI appear to pass.

The existing host-visibility branch at `scripts/check_collection.py:124-129` returns early and labels live scenarios unavailable. New summaries must separately count exercised, failed and unavailable scenarios. A successful fail-closed check does not establish positive PE/native-close behavior.

### `scripts/check_desktop_install.py` (test, batch/file-I/O)

**Analog:** isolated fixture environment and fingerprint invariants in `scripts/check_collection.py:40-63,117-165`; no existing staged installer test. Copy process deadlines, explicit return-code assertions, and `finally` cleanup rather than the hard-coded CLI binary.

From `scripts/check_inspection.py:54-60`:

```python
def fingerprint(root):
    result = {}
    for path in sorted(root.rglob('*')):
        stat = path.lstat()
        digest = file_digest(path) if path.is_file() and not path.is_symlink() else None
        result[str(path.relative_to(root))] = (stat.st_mode, stat.st_mtime_ns, stat.st_size, digest)
    return result
```

Stage into temporary HOME/data paths including spaces and literal `%`, validate/resolve the desktop entry, launch its installed target outside the checkout with no PATH dependency, and repeat positive worker verification. Check both CLI names remain available, unrelated files are not overwritten, uninstall removes only owned installation assets, and synthetic registrations/history survive byte/mode/time checks. The existing fingerprint does not include ctime; add any stronger timestamp assertions explicitly rather than claiming it already does. Test menu integration separately on the actual desktop.

### `scripts/install_desktop.py` (utility, batch/file-I/O)

**No installer/uninstaller analog.** `scripts/validate.py:4-17,65-79` supplies only standard-library CLI/process/error organization (see Shared Patterns), not safe installation ownership or Exec escaping.

Implement the researched explicit host-native local install, after dependency approval: locked release build of desktop plus both CLI names; absolute HOME/XDG inputs; native/build/desktop-file-validator preflight; installed icon/menu entry; no silent system-package installation or privilege escalation. Generate correctly escaped absolute Desktop Entry Exec syntax (not shell quoting); protect unrelated destinations and uninstall only owned assets, never registrations/history. Runtime resources must be embedded or installed, never referenced from a source checkout. Do not package the advisor in a container/Flatpak that defeats guard visibility.

### `packaging/io.github.p1tcode.GameSetupAdvisor.desktop.in` (config, transform)

**No desktop-entry analog.** Follow RESEARCH's packaging contract: matching native application ID, `Type=Application`, `Name=GameSetupAdvisor`, `Terminal=false`, icon identifier, installer-substituted absolute escaped executable. No `~`, `$HOME`, shell expansion, file/URL field codes or D-Bus activation unless actually implemented. Desktop-entry validation and spaces/percent tests belong to the installer check, not manual string concatenation assumptions.

### `packaging/io.github.p1tcode.GameSetupAdvisor.svg` (component asset, transform)

**No icon analog.** Supply an original small app icon and install it under the matching hicolor application identifier. UI-SPEC explicitly requires no generated imagery, game artwork, downloaded fonts or remote decorative assets. Icon absence must not erase control/status meaning in the application.

### `Cargo.toml` (config, batch)

**Analog:** existing explicit binary targets at 28-34:

```toml
[[bin]]
name = "gamesetupadvisor"
path = "src/main.rs"

[[bin]]
name = "gsadvisor"
path = "src/bin/gsadvisor.rs"
```

Preserve `default-run`, edition/Rust version, `unsafe_code = "forbid"` (36-37), and the SHA-256 debug optimization (42-46). After approval only, implement RESEARCH's optional `desktop` feature with GTK 0.11.5/Adwaita 0.9.2 and API features `v4_12`/`v1_5`, a feature-required desktop bin, and explicit feature-required native test targets. The native harness additionally needs `harness = false`. There is no existing optional UI feature or custom native test target to copy verbatim.

### `Cargo.lock` (config, batch)

**Analog:** existing package resolution at 263-278. It currently lists the core/dev graph only; no GTK/libadwaita/target-lexicon package was found. Let Cargo update the lockfile from approved manifest changes; do not hand-author packages/checksums or copy scratch resolution. Review the resulting actual graph and rerun both dependency gates after approval.

### `deny.toml` (config, batch)

**Analog:** current policy at 1-29, especially:

```toml
[graph]
all-features = true

[advisories]
yanked = "deny"

[licenses]
include-dev = true
confidence-threshold = 0.95
```

The allowlist at 12-21 includes plain Apache-2.0, **not** the LLVM-exception expression. No adoption approval is recorded by this map. Only an authorized narrowly version-scoped decision may justify an exception; do not globally add permissive-sounding substitutes, relabel the license, disable checks, or confuse legitimacy with policy compliance. Preserve dev/all-feature coverage, wildcard/source bans and the separate fuzz graph check.

### `scripts/validate.py` (utility, batch)

**Analog:** current shared code gate at 44-64. It already checks all features, runs tests before building smoke-test binaries, then invokes Python checks:

```python
run(["cargo", "check-all"])
run(["cargo", "lint"])
run(["cargo", "test-all"])
```

```python
run(["cargo", "build", "--locked", "--workspace", "--all-features", "--bins"])
run([sys.executable, str(ROOT / "scripts/check_unprivileged.py")])
run([sys.executable, str(ROOT / "scripts/generate_pe_fixtures.py"), "--check"])
run([sys.executable, str(ROOT / "scripts/check_settings.py")])
run([sys.executable, str(ROOT / "scripts/check_inspection.py")])
run([sys.executable, str(ROOT / "scripts/check_collection.py")])
```

These excerpts are lines 47-49 and 55-60. Native tests will be reached by existing `cargo test-all`, so provision/wrap a display **there**, not only in a later smoke command. Add GUI/installed/lifecycle checks explicitly and a separate CLI-only no-default-features build/test path so a prior all-features build cannot conceal unwanted GUI coupling. Preserve strict formatting/Clippy/rustdoc, fixture checks, existing contracts, first-failure behavior, and both `cargo deny --locked` invocations at 62-64. Missing mandatory native prerequisites are errors, not silent skips.

### `.github/workflows/ci.yml` (config, batch)

**Analog:** the quality job at 11-20:

```yaml
quality:
  runs-on: ubuntu-24.04
  timeout-minutes: 20
  steps:
    - uses: actions/checkout@d23441a48e516b6c34aea4fa41551a30e30af803 # v6
    - uses: dtolnay/rust-toolchain@b725eda525362e7cf34af9a7243cac1e3f01a7ec
      with:
        toolchain: 1.99.1
        components: rustfmt, clippy, rust-analyzer, rust-src
    - run: python3 scripts/validate.py --group code
```

Keep pinned actions/toolchain and delegation to the shared script. Add explicit Ubuntu native development libraries, desktop-entry validation and chosen display/D-Bus utilities. Build/test the declared runtime floor, not just the newer local host. Preserve the separate dependencies job (22-31). Neither Xvfb nor successful guard-blocking tests establishes Wayland/menu/Orca acceptance or live positive worker coverage.

### `docs/usage.md` (documentation, transform)

**Analog:** current workflow/identity explanation at 6-31 and outcome/evidence glossary at 152-178. Example wording at 8-10:

> `GAME` below is the exact key shown by `discover`; replace the placeholder with that key. It is not a path or bare Steam App ID. `--json` selects structured output.

Add installed menu launch, explicit Assess/Retry, five groups/detail/Back, session-only appearance/continuity, reason-specific recovery and uninstall behavior. Preserve separate CLI workflows and the fact that manual registrations supply paths, not automatically collected assertions. Distinguish partial assessment from completed monitoring; do not claim whole-setup advice is now implemented.

### `docs/development.md` (documentation, transform)

**Analog:** toolchain commands (3-18), Validation section (92-139), check table and non-skip policy. Current wording, lines 113-116:

> The script uses the project root even when called from another working directory, stops at the first failed check, and returns a nonzero exit code. It does not install tools or rewrite source files. A missing cargo-deny produces an actionable error rather than silently skipping dependency checks.

Extend with actual desktop feature/native prerequisites, CLI-only versus native commands, display setup, native harness/install checks and human acceptance procedures. Retain the corrected declared-network permission wording; no network feature is added in this phase. Document unavailable native environments honestly.

### `docs/decisions.md` (documentation, transform)

**Analog:** dated scoped implementation entries, especially 42-62 and 96-126. Current tool-gate decision, lines 54-55:

> Keep dependency installation explicit. Missing tools or failed checks produce nonzero exits; no check is silently skipped by the default validation command.

Record the actual authorized dependency decision separately from the approved UI design, then implemented toolkit/runtime floor, dispatch, service/projection/state, installation and verification choices. Preserve recommendation withdrawal and pending source review (373-405). Do not record research probes or a new test count as native acceptance or useful-advice approval.

## Shared Patterns

### Guard admission is the safety gate; there is no login/auth middleware

**Sources:** `src/guard/mod.rs:195-209`; `src/collection/io.rs:35-39,66-78`. **Apply to:** collection/progress integration, jobs and all production native assessment paths.

```rust
pub(crate) fn permit<T>(
    &self,
    _level: CollectionLevel,
    action: impl FnOnce() -> std::io::Result<T>,
) -> Result<T, PermitError> {
    let mut state = self.state.lock().expect("guard lock");
    fresh(&mut state);
    if let Some(reason) = state.summary.reason {
        return Err(PermitError::Guard(reason));
    }
    if self.stop.load(Ordering::Acquire) {
        return Err(PermitError::Guard(GuardReason::MissingInsight));
    }
    transition(&mut state, GuardState::Inspecting);
    action().map_err(|_| PermitError::Io)
}
```

Reuse this through collection, not by duplicating it in widgets. `Host` has only read/list/resolve-root capabilities; every guarded read is admitted through this shared boundary. Serial file collection remains at `src/collection/selection.rs:248-274`. Root/elevated/container/nested-namespace checks are at `src/guard/procfs.rs:34-85`; no packaging or GUI bypass. Polling/admission limits do not promise interruption of a stuck kernel I/O call.

### Preserve facts, absence and review as typed data

**Sources:** `src/model.rs:198-204,370-387`; `src/advice/model.rs:101-118`. **Apply to:** display models, projection, fixtures and native details.

```rust
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Fact<T> {
    pub value: Option<T>,
    pub origin: Origin,
    pub kind: FactKind,
}
```

Do not flatten the three fields into a value string that loses its meaning. `None`, `SettingValue::Unknown`, explicit false, default, runtime unknown and unavailable assessment are different. The GUI's groups are presentation categories, not new evaluation status. `SourceVerified` labels a rule review, not every source/the whole report.

**Action withholding order**, `src/advice/mod.rs:388-403`:

```rust
if r.guard.state != GuardState::Completed {
    f.status = Status::CollectionIncomplete;
    f.missing.push("Completed collection guard.".into());
} else if !f.missing.is_empty() {
    f.status = Status::NeedsEvidence;
} else if rule.review.is_none() {
    if preview {
        f.proposed_action = candidate;
    }
} else if let Some(action) = candidate {
    f.status = if action.conditions.is_empty() {
        Status::Recommended
    } else {
        Status::Conditional
    };
    f.action = Some(action);
}
```

This is existing evaluator behavior to preserve, **not code to copy into a frontend evaluator**. Ordinary desktop collection remains unpreviewed. In particular, do not copy `action.or(proposed_action)` from the CLI preview-capable renderer (`src/advice/presentation.rs:32`) into an ordinary UI action display. The UI may disclose returned rationale/limits for draft findings without promoting a proposal.

### Private inputs stay outside display and diagnostics

**Sources:** `src/privacy.rs:23-42`, `src/versions.rs:117-144`, `src/collection/model.rs:97-112,332-343`. **Apply to:** job messages, DTOs, widget properties, clipboard, accessible names, errors and logs.

```rust
impl std::fmt::Debug for PrivatePath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("$GAME")
    }
}

impl Serialize for PrivatePath {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str("$GAME")
    }
}
```

Existing game-title filtering, `src/collection/model.rs:332-343`:

```rust
pub(crate) fn title(value: &str) -> String {
    if value.is_empty()
        || value.len() > 160
        || value
            .chars()
            .any(|c| c.is_control() || "/\\@$=".contains(c))
    {
        "Unnamed game".into()
    } else {
        value.to_owned()
    }
}
```

This is a specific title policy, **not a generic sanitizer for every report string or URL**. Public struct fields can be constructed with arbitrary strings in tests; serde/Debug does not itself make a display DTO safe. Project allowlisted scalars/identities and safe text once, then reuse those same values for visible text, tooltips, accessibility, navigation and copy. Never stringify an entire `Game`, raw command, panic payload or arbitrary I/O error. No new runtime logging framework is required; preserve structured diagnostics instead of printing from evaluation.

### Python integration scripts use explicit argv and fail on missing tools

**Source:** `scripts/validate.py:12-17,65-70`. **Apply to:** installer and desktop/native/installed checks.

```python
ROOT = Path(__file__).resolve().parent.parent


def run(arguments, *, environment=None, directory=ROOT):
    print("+ " + shlex.join(arguments), flush=True)
    subprocess.run(arguments, cwd=directory, env=environment, check=True)
```

```python
except FileNotFoundError as error:
    print(f"Required development tool is unavailable: {error.filename}", file=sys.stderr)
    return 1
except subprocess.CalledProcessError as error:
    print(f"Validation failed: {shlex.join(error.cmd)}", file=sys.stderr)
    return error.returncode if error.returncode > 0 else 1
```

`shlex.join` here is for diagnostic display, not an instruction to feed strings to a shell or escape Desktop Entry Exec fields with shell syntax. Runtime smoke checks add subprocess timeouts and `finally` cleanup. Mandatory display/install checks must not silently become skips; separately report live-host or human acceptance that remains unavailable.

### Deterministic fixtures and contracts, not automatic golden repair

**Sources:** `tests/report_contract.rs:7-24,55-74`; `tests/collection_contract.rs:5-20`; `tests/cli_contract.rs:131-175`. **Apply to:** workspace, native privacy, worker and installed tests.

Compare against the **same captured facts**; preserve stable enum meaning, rule identity, order and source fields. Use child `Command::env`/`env_clear` for fixture HOME/XDG changes, not process-global unsafe environment mutation in threaded tests. Assert private sentinels are absent from DTOs and actual widget properties, and verify untouched fixture trees. Do not regenerate schemas/goldens for adding progress, selection, appearance, or attempt timestamps; those belong outside serialized domain reports.

## No Analog Found

The following 12 destinations need explicitly new design/implementation based on RESEARCH and the approved native UI contract. Structural/module/process snippets elsewhere in this map do not establish these missing behaviors.

| File | Role | Data Flow | Reason |
|---|---|---|---|
| `src/workspace/session.rs` | store | event-driven | No installation-keyed in-memory attempt/previous-report reducer or view-state store |
| `src/desktop/mod.rs` | component | event-driven | No native UI subsystem |
| `src/desktop/application.rs` | controller | event-driven | No GTK main-loop/actions/close lifecycle |
| `src/desktop/library_view.rs` | component | event-driven | No native list/focus/selection widgets |
| `src/desktop/workspace_view.rs` | component | event-driven | No adaptive split/report continuity widgets |
| `src/desktop/detail_view.rs` | component | event-driven | No disclosure, safe-link or detail-focus component |
| `src/desktop/theme.rs` | service | event-driven | No System/Light/Dark/high-contrast integration |
| `src/desktop/style.css` | config | transform | No application CSS/design tokens |
| `packaging/io.github.p1tcode.GameSetupAdvisor.desktop.in` | config | transform | No menu-launch template or Exec escaping implementation |
| `packaging/io.github.p1tcode.GameSetupAdvisor.svg` | component (asset) | transform | No application icon |
| `scripts/install_desktop.py` | utility | batch, file-I/O | No ownership-safe native installer/uninstaller |
| `tests/desktop_gui.rs` | test | event-driven | No one-initialization/thread native harness or native accessibility acceptance |

Additional **partial-match gaps** remain in otherwise assigned files: progress observer API, single-job channel/lifecycle protocol, automatic report fixture factory, staged installed verification, and real-desktop production worker driving. Their proposed APIs are not current public symbols. Establish these test seams early; do not substitute registry examples or research scratch probes for tracked application patterns.

## Metadata

**Analog search scope:** tracked `src/`, `tests/`, `scripts/`, root Cargo/policy/toolchain files, `.cargo/`, `.github/workflows/`, `docs/`; checked for native UI/packaging assets and project instructions/skills.  
**Files scanned:** 128 tracked paths inventoried in the implementation/docs search; 50 repository artifacts read wholly or in relevant ranges, plus 10 planning/context inputs.  
**Search stopping:** five strong pattern families established (guarded orchestration, typed/redacted presentation, early worker dispatch, synthetic contracts, shared validation); remaining reads verified named integration boundaries rather than searching for speculative UI analogs.  
**Pattern extraction date:** 2026-11-02. All line numbers refer to current tracked source read in this session.  
**Planning gates still open:** authorized dependency-policy decision; implementation of native/service/test/install gaps; actual native/human and installed-worker acceptance. No source implementation or test pass is asserted by this artifact.
