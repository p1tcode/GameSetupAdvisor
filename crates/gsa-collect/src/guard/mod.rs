//! Unprivileged process visibility and serialized admission for collection.

mod insight;
mod procfs;
pub use gsa_storage::physical_syntax;
pub use insight::{InsightDetail, InsightIssue, InsightStage, InsightState};
#[cfg(test)]
mod tests;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

pub const POLL_MS: u64 = 0;
pub const STALE_MS: u64 = 250;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GuardState {
    Ready,
    Preflight,
    Monitoring,
    Inspecting,
    Completed,
    Aborted,
    Blocked,
    Failed,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GuardReason {
    TargetRunning,
    MissingInsight,
    HostVisibility,
    MonitorStale,
    InvalidTarget,
}
#[derive(Clone, Copy)]
pub enum CollectionLevel {
    Configuration,
    Files,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub state: GuardState,
    pub elapsed_ms: u64,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GuardSummary {
    pub state: GuardState,
    pub reason: Option<GuardReason>,
    pub transitions: Vec<Transition>,
    pub partial_insight_processes: usize,
    pub poll_ms: u64,
    pub stale_ms: u64,
    pub maximum_scan_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insight: Option<InsightDetail>,
}

// Intentionally no Debug/Serialize: these contain private process metadata.
#[derive(Clone)]
struct Process {
    pid: u32,
    parent: u32,
    start: u64,
    executable: Option<PathBuf>,
    cwd: Option<PathBuf>,
    arguments: Vec<Vec<u8>>,
    partial: bool,
}
#[derive(Clone)]
struct Snapshot {
    processes: Vec<Process>,
}
struct ScanOutcome {
    snapshot: Snapshot,
    container_isolated: bool,
}

#[cfg(any(test, feature = "test-fixtures"))]
trait Scanner: Send {
    fn scan(&mut self) -> Result<Snapshot, GuardReason>;
    fn failure_detail(&self) -> Option<InsightDetail> {
        None
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
pub fn test_guard(abort_after: Option<Duration>) -> Guard {
    let origin = Instant::now();
    let guard = Guard {
        root: PathBuf::from("/synthetic/game"),
        backend: CheckBackend::Test {
            start: origin,
            abort_after,
        },
        state: Mutex::new(Shared::new(origin)),
    };
    guard.preflight();
    guard
}

enum CheckBackend {
    ProcFs(procfs::ProcFsConfig),
    #[cfg(any(test, feature = "test-fixtures"))]
    Test {
        start: Instant,
        abort_after: Option<Duration>,
    },
    #[cfg(any(test, feature = "test-fixtures"))]
    #[allow(dead_code)]
    Custom(Mutex<Box<dyn Scanner>>),
}

struct Shared {
    summary: GuardSummary,
    origin: Instant,
    finished: bool,
}

impl Shared {
    fn new(origin: Instant) -> Self {
        Self {
            summary: GuardSummary {
                state: GuardState::Ready,
                reason: None,
                transitions: vec![Transition {
                    state: GuardState::Ready,
                    elapsed_ms: 0,
                }],
                partial_insight_processes: 0,
                poll_ms: POLL_MS,
                stale_ms: STALE_MS,
                maximum_scan_ms: 0,
                insight: None,
            },
            origin,
            finished: false,
        }
    }
}

/// Pre/post snapshot `/proc` process scanner (`RunningGameCheck`).
///
/// Never spawns a background polling thread and never holds a mutex across syscalls.
pub struct RunningGameCheck {
    root: PathBuf,
    backend: CheckBackend,
    state: Mutex<Shared>,
}

pub type Guard = RunningGameCheck;

impl RunningGameCheck {
    /// Start an assessment/inspection guard.
    ///
    /// When `/proc` is readable and the target game is not running, this proceeds cleanly
    /// (`GuardState::Ready`) and records container/namespace visibility via
    /// `partial_insight_processes` instead of failing closed with `GuardReason::HostVisibility`.
    pub fn start(root: &Path) -> Self {
        Self::start_with_mode(root, false)
    }

    /// Start a strict mutation guard (used by destructive file remediation).
    ///
    /// Fails closed with `GuardReason::HostVisibility` inside containers or restricted
    /// namespaces where host processes may be hidden.
    pub fn start_strict(root: &Path) -> Self {
        Self::start_with_mode(root, true)
    }

    fn start_with_mode(root: &Path, strict: bool) -> Self {
        let origin = Instant::now();
        let guard = Self {
            root: root.to_owned(),
            backend: CheckBackend::ProcFs(procfs::ProcFsConfig::real(strict)),
            state: Mutex::new(Shared::new(origin)),
        };
        guard.preflight();
        guard
    }

    #[cfg(test)]
    fn with_scanner(root: PathBuf, scanner: Box<dyn Scanner>) -> Self {
        let origin = Instant::now();
        let guard = Self {
            root,
            backend: CheckBackend::Custom(Mutex::new(scanner)),
            state: Mutex::new(Shared::new(origin)),
        };
        guard.preflight();
        guard
    }

    fn lock_shared(&self) -> MutexGuard<'_, Shared> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn preflight(&self) {
        {
            let mut state = self.lock_shared();
            transition(&mut state, GuardState::Preflight);
            if !physical_syntax(&self.root) || self.root == Path::new("/") {
                trip(&mut state, GuardReason::InvalidTarget);
                return;
            }
        }
        if self.run_scan_and_record().is_ok() {
            let mut state = self.lock_shared();
            if state.summary.reason.is_none() && !state.finished {
                transition(&mut state, GuardState::Ready);
            }
        }
    }

    fn execute_scan(&self) -> Result<ScanOutcome, (GuardReason, Option<InsightDetail>)> {
        match &self.backend {
            CheckBackend::ProcFs(config) => config.scan_once(),
            #[cfg(any(test, feature = "test-fixtures"))]
            CheckBackend::Test { start, abort_after } => {
                if abort_after.is_some_and(|after| after.is_zero() || start.elapsed() >= after) {
                    Err((GuardReason::TargetRunning, None))
                } else {
                    Ok(ScanOutcome {
                        snapshot: Snapshot {
                            processes: Vec::new(),
                        },
                        container_isolated: false,
                    })
                }
            }
            #[cfg(any(test, feature = "test-fixtures"))]
            CheckBackend::Custom(scanner) => {
                let mut guard = scanner.lock().unwrap_or_else(|e| e.into_inner());
                match guard.scan() {
                    Ok(snapshot) => Ok(ScanOutcome {
                        snapshot,
                        container_isolated: false,
                    }),
                    Err(reason) => Err((reason, guard.failure_detail())),
                }
            }
        }
    }

    fn run_scan_and_record(&self) -> Result<(), GuardReason> {
        let started = Instant::now();
        // Perform all /proc syscalls before acquiring the state lock.
        let outcome = self.execute_scan();
        let elapsed = started.elapsed();
        let mut state = self.lock_shared();
        record(&mut state, outcome, &self.root, elapsed);
        match state.summary.reason {
            Some(reason) => Err(reason),
            None => Ok(()),
        }
    }

    fn refresh_if_timer_test(&self) {
        #[cfg(test)]
        if let CheckBackend::Test { start, abort_after } = &self.backend
            && abort_after.is_some_and(|after| after.is_zero() || start.elapsed() >= after)
        {
            let mut state = self.lock_shared();
            if !state.finished && state.summary.reason.is_none() {
                trip(&mut state, GuardReason::TargetRunning);
            }
        }
    }

    /// Perform an on-demand `/proc` snapshot check without holding any mutex across syscalls.
    #[doc(hidden)]
    pub fn recheck(&self) -> Option<GuardReason> {
        {
            let state = self.lock_shared();
            if state.finished || state.summary.reason.is_some() {
                return state.summary.reason;
            }
        }
        let _ = self.run_scan_and_record();
        self.lock_shared().summary.reason
    }

    pub(crate) fn permit<T>(
        &self,
        _level: CollectionLevel,
        action: impl FnOnce() -> std::io::Result<T>,
    ) -> Result<T, PermitError> {
        self.refresh_if_timer_test();
        {
            let mut state = self.lock_shared();
            if let Some(reason) = state.summary.reason {
                return Err(PermitError::Guard(reason));
            }
            if state.finished {
                return Err(PermitError::Guard(GuardReason::MissingInsight));
            }
            transition(&mut state, GuardState::Inspecting);
        }
        // Mutex is dropped before invoking the I/O action.
        action().map_err(|_| PermitError::Io)
    }

    pub fn reason(&self) -> Option<GuardReason> {
        self.refresh_if_timer_test();
        self.lock_shared().summary.reason
    }

    pub fn summary(&self) -> GuardSummary {
        self.lock_shared().summary.clone()
    }

    #[doc(hidden)]
    pub fn finish(&self, failed: bool) -> GuardSummary {
        let should_post_check = {
            let state = self.lock_shared();
            !state.finished && state.summary.reason.is_none()
        };
        if should_post_check {
            let _ = self.run_scan_and_record();
        }
        let mut state = self.lock_shared();
        state.finished = true;
        if state.summary.reason.is_none() {
            transition(
                &mut state,
                if failed {
                    GuardState::Failed
                } else {
                    GuardState::Completed
                },
            );
        }
        state.summary.clone()
    }
}

#[derive(Debug)]
pub(crate) enum PermitError {
    Guard(GuardReason),
    Io,
}

fn transition(state: &mut Shared, next: GuardState) {
    if state.summary.state != next {
        state.summary.state = next;
        state.summary.transitions.push(Transition {
            state: next,
            elapsed_ms: state.origin.elapsed().as_millis() as u64,
        });
    }
}
fn trip(state: &mut Shared, reason: GuardReason) {
    if state.summary.reason.is_none() {
        state.summary.reason = Some(reason);
        let terminal = if state.summary.state == GuardState::Preflight {
            GuardState::Blocked
        } else {
            GuardState::Aborted
        };
        transition(state, terminal);
    }
}
fn record(
    state: &mut Shared,
    scan: Result<ScanOutcome, (GuardReason, Option<InsightDetail>)>,
    root: &Path,
    elapsed: Duration,
) {
    if state.finished
        || matches!(
            state.summary.state,
            GuardState::Completed | GuardState::Failed | GuardState::Blocked | GuardState::Aborted
        )
    {
        return;
    }
    state.summary.maximum_scan_ms = state
        .summary
        .maximum_scan_ms
        .max(elapsed.as_millis() as u64);
    let outcome = match scan {
        Ok(outcome) => outcome,
        Err((reason, detail)) => {
            if state.summary.reason.is_none() && reason == GuardReason::MissingInsight {
                state.summary.insight = detail;
            }
            trip(state, reason);
            return;
        }
    };
    let partial_count = outcome
        .snapshot
        .processes
        .iter()
        .filter(|p| p.partial)
        .count()
        + usize::from(outcome.container_isolated);
    state.summary.partial_insight_processes =
        state.summary.partial_insight_processes.max(partial_count);

    let mut tracked = BTreeSet::new();
    for process in &outcome.snapshot.processes {
        if process.pid != std::process::id() && matches_target(process, root) {
            tracked.insert((process.pid, process.start));
        }
    }
    let mut children = BTreeMap::<u32, Vec<(u32, u64)>>::new();
    for process in &outcome.snapshot.processes {
        children
            .entry(process.parent)
            .or_default()
            .push((process.pid, process.start));
    }
    let mut pending: VecDeque<_> = tracked.iter().map(|(pid, _)| *pid).collect();
    while let Some(parent) = pending.pop_front() {
        if let Some(children) = children.get(&parent) {
            for child in children {
                if tracked.insert(*child) {
                    pending.push_back(child.0);
                }
            }
        }
    }
    if !tracked.is_empty() {
        trip(state, GuardReason::TargetRunning);
    }
}

fn matches_target(process: &Process, root: &Path) -> bool {
    let client = process
        .executable
        .as_ref()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str());
    if matches!(
        client,
        Some(
            "steam"
                | "steamwebhelper"
                | "faugus-launcher"
                | "lutris"
                | "heroic"
                | "gamesetupadvisor"
                | "gsadvisor"
        )
    ) {
        return false;
    }
    if process
        .executable
        .as_ref()
        .is_some_and(|p| p.starts_with(root))
    {
        return true;
    }
    for arg in &process.arguments {
        let Ok(text) = std::str::from_utf8(arg) else {
            continue;
        };
        if !text.to_ascii_lowercase().ends_with(".exe") {
            continue;
        }
        let path = if text.len() > 3
            && text.as_bytes()[..2].eq_ignore_ascii_case(b"z:")
            && matches!(text.as_bytes()[2], b'\\' | b'/')
        {
            PathBuf::from(text[2..].replace('\\', "/"))
        } else {
            PathBuf::from(text)
        };
        let full = if path.is_absolute() {
            path
        } else if let Some(cwd) = &process.cwd {
            cwd.join(path)
        } else if process.partial {
            // Non-dumpable process (/proc/<pid>/cwd unreadable): fail closed on relative .exe
            // arguments since we cannot prove its working directory is outside `root`.
            return true;
        } else {
            continue;
        };
        if physical_syntax(&full) && full.starts_with(root) {
            return true;
        }
    }
    false
}

pub(crate) struct Stat {
    parent: u32,
    pub(crate) start: u64,
    state: u8,
    flags: u64,
    threads: u32,
}
pub(crate) fn parse_stat(bytes: &[u8]) -> Result<Stat, GuardReason> {
    let end = bytes
        .iter()
        .rposition(|b| *b == b')')
        .ok_or(GuardReason::MissingInsight)?;
    let fields: Vec<_> = bytes[end + 1..]
        .split(|b| b.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .collect();
    let number = |index: usize| -> Result<u64, GuardReason> {
        std::str::from_utf8(fields.get(index).ok_or(GuardReason::MissingInsight)?)
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or(GuardReason::MissingInsight)
    };
    Ok(Stat {
        state: *fields
            .first()
            .and_then(|s| s.first())
            .ok_or(GuardReason::MissingInsight)?,
        parent: u32::try_from(number(1)?).map_err(|_| GuardReason::MissingInsight)?,
        flags: number(6)?,
        threads: u32::try_from(number(17)?).map_err(|_| GuardReason::MissingInsight)?,
        start: number(19)?,
    })
}
