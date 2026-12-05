//! Unprivileged process visibility and serialized admission for collection.

mod insight;
mod procfs;
pub use insight::{InsightDetail, InsightIssue, InsightStage, InsightState};
#[cfg(test)]
mod tests;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::{Component, Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

pub const POLL_MS: u64 = 100;
pub const STALE_MS: u64 = 250;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq)]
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

#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Transition {
    pub state: GuardState,
    pub elapsed_ms: u64,
}
#[derive(Clone, Debug, Deserialize, Serialize, JsonSchema)]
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
trait Scanner: Send {
    fn scan(&mut self) -> Result<Snapshot, GuardReason>;
    fn failure_detail(&self) -> Option<InsightDetail> {
        None
    }
}

#[cfg(test)]
pub(crate) fn test_guard(abort_after: Option<Duration>) -> Guard {
    struct TestScanner {
        start: Instant,
        abort_after: Option<Duration>,
    }
    impl Scanner for TestScanner {
        fn scan(&mut self) -> Result<Snapshot, GuardReason> {
            if self
                .abort_after
                .is_some_and(|after| self.start.elapsed() > after)
            {
                return Err(GuardReason::TargetRunning);
            }
            Ok(Snapshot { processes: vec![] })
        }
    }
    Guard::with_scanner(
        "/synthetic/game".into(),
        Box::new(TestScanner {
            start: Instant::now(),
            abort_after,
        }),
    )
}

struct Shared {
    summary: GuardSummary,
    heartbeat: Instant,
    origin: Instant,
    tracked: BTreeSet<(u32, u64)>,
}
pub struct Guard {
    state: Arc<Mutex<Shared>>,
    stop: Arc<AtomicBool>,
}

impl Guard {
    pub fn start(root: &Path) -> Self {
        Self::with_scanner(root.to_owned(), Box::new(procfs::ProcFs::real()))
    }

    fn with_scanner(root: PathBuf, mut scanner: Box<dyn Scanner>) -> Self {
        let origin = Instant::now();
        let guard = Self {
            state: Arc::new(Mutex::new(Shared {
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
                heartbeat: origin,
                origin,
                tracked: BTreeSet::new(),
            })),
            stop: Arc::new(AtomicBool::new(false)),
        };
        {
            let mut state = guard.state.lock().expect("guard lock");
            transition(&mut state, GuardState::Preflight);
            if !physical_syntax(&root) || root == Path::new("/") {
                trip(&mut state, GuardReason::InvalidTarget);
                drop(state);
                return guard;
            }
        }
        for _ in 0..2 {
            let started = Instant::now();
            let scan = scanner.scan();
            let mut state = guard.state.lock().expect("guard lock");
            record(
                &mut state,
                scan,
                &root,
                started.elapsed(),
                scanner.failure_detail(),
            );
            if state.summary.reason.is_some() {
                drop(state);
                return guard;
            }
        }
        transition(
            &mut guard.state.lock().expect("guard lock"),
            GuardState::Monitoring,
        );
        let state = guard.state.clone();
        let stop = guard.stop.clone();
        thread::spawn(move || {
            while !stop.load(Ordering::Acquire) {
                let started = Instant::now();
                let scan = scanner.scan();
                if stop.load(Ordering::Acquire) {
                    break;
                }
                let mut shared = state.lock().expect("guard lock");
                record(
                    &mut shared,
                    scan,
                    &root,
                    started.elapsed(),
                    scanner.failure_detail(),
                );
                if shared.summary.reason.is_some() {
                    break;
                }
                drop(shared);
                thread::sleep(Duration::from_millis(POLL_MS));
            }
        });
        guard
    }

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

    pub fn reason(&self) -> Option<GuardReason> {
        let mut state = self.state.lock().expect("guard lock");
        fresh(&mut state);
        state.summary.reason
    }

    pub fn summary(&self) -> GuardSummary {
        self.state.lock().expect("guard lock").summary.clone()
    }

    pub(crate) fn finish(&self, failed: bool) -> GuardSummary {
        self.stop.store(true, Ordering::Release);
        let mut state = self.state.lock().expect("guard lock");
        fresh(&mut state);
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

impl Drop for Guard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

#[derive(Debug)]
pub(crate) enum PermitError {
    Guard(GuardReason),
    Io,
}

fn fresh(state: &mut Shared) {
    if !matches!(
        state.summary.state,
        GuardState::Completed | GuardState::Failed | GuardState::Blocked | GuardState::Aborted
    ) && state.summary.reason.is_none()
        && state.heartbeat.elapsed() > Duration::from_millis(STALE_MS)
    {
        trip(state, GuardReason::MonitorStale);
    }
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
    scan: Result<Snapshot, GuardReason>,
    root: &Path,
    elapsed: Duration,
    detail: Option<InsightDetail>,
) {
    if matches!(
        state.summary.state,
        GuardState::Completed | GuardState::Failed | GuardState::Blocked | GuardState::Aborted
    ) {
        return;
    }
    fresh(state);
    state.summary.maximum_scan_ms = state
        .summary
        .maximum_scan_ms
        .max(elapsed.as_millis() as u64);
    if elapsed > Duration::from_millis(STALE_MS) {
        trip(state, GuardReason::MonitorStale);
        return;
    }
    let snapshot = match scan {
        Ok(snapshot) => snapshot,
        Err(reason) => {
            if state.summary.reason.is_none() && reason == GuardReason::MissingInsight {
                state.summary.insight = detail;
            }
            trip(state, reason);
            return;
        }
    };
    state.summary.partial_insight_processes =
        snapshot.processes.iter().filter(|p| p.partial).count();
    let current: BTreeSet<_> = snapshot
        .processes
        .iter()
        .map(|p| (p.pid, p.start))
        .collect();
    state.tracked.retain(|key| current.contains(key));
    for process in &snapshot.processes {
        if process.pid != std::process::id() && matches_target(process, root) {
            state.tracked.insert((process.pid, process.start));
        }
    }
    let mut children = BTreeMap::<u32, Vec<(u32, u64)>>::new();
    for process in &snapshot.processes {
        children
            .entry(process.parent)
            .or_default()
            .push((process.pid, process.start));
    }
    let mut pending: VecDeque<_> = state.tracked.iter().map(|(pid, _)| *pid).collect();
    while let Some(parent) = pending.pop_front() {
        if let Some(children) = children.get(&parent) {
            for child in children {
                if state.tracked.insert(*child) {
                    pending.push_back(child.0);
                }
            }
        }
    }
    if !state.tracked.is_empty() {
        trip(state, GuardReason::TargetRunning);
    }
    state.heartbeat = Instant::now();
}

pub(crate) fn physical_syntax(path: &Path) -> bool {
    path.is_absolute()
        && path
            .components()
            .all(|c| matches!(c, Component::RootDir | Component::Normal(_)))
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
