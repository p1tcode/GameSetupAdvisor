//! Pure library navigation; no collection or toolkit calls.
use super::{
    AttemptProgress, AttemptToken, DiscoveryView, InstallationView, JobEvent, JobProgress,
    JobRequest, ReportView, ServiceError,
};
use crate::collection::AnalysisStage;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant, SystemTime},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscoveryState {
    Pending,
    Ready,
    Refreshing,
    Failed,
    RefreshFailed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ViewAnchor {
    pub focused_key: Option<String>,
    pub scroll_y: f64,
}

/// Reading context is local to an immutable result, never the selected title.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResultAnchor {
    pub item: Option<String>,
    pub scroll_y: f64,
}

#[derive(Clone)]
pub enum AttemptOutcome {
    Returned(Arc<ReportView>),
    ServiceFailure(ServiceError),
}

#[derive(Clone)]
pub struct AttemptRecord {
    pub token: AttemptToken,
    pub number: u64,
    pub owner_key: String,
    pub installation: InstallationView,
    pub started_wall: SystemTime,
    pub started_monotonic: Instant,
    pub stage: Option<AnalysisStage>,
    pub duration: Option<Duration>,
    pub elapsed: String,
    pub outcome: Option<AttemptOutcome>,
}
impl AttemptRecord {
    pub fn report(&self) -> Option<&Arc<ReportView>> {
        match &self.outcome {
            Some(AttemptOutcome::Returned(report)) => Some(report),
            _ => None,
        }
    }
    pub fn heading(&self) -> &'static str {
        match &self.outcome {
            Some(AttemptOutcome::Returned(report)) => report.status,
            Some(AttemptOutcome::ServiceFailure(ServiceError::Unavailable)) => {
                "Installation unavailable"
            }
            Some(AttemptOutcome::ServiceFailure(_)) => "Assessment failed",
            None => "Starting assessment…",
        }
    }
    pub fn explanation(&self) -> &str {
        match &self.outcome {
            Some(AttemptOutcome::Returned(report)) => {
                report.recovery.unwrap_or(&report.explanation)
            }
            Some(AttemptOutcome::ServiceFailure(ServiceError::Unavailable)) => {
                "Choose Refresh library and select the installation again. Your earlier result, if shown, is unchanged."
            }
            Some(AttemptOutcome::ServiceFailure(_)) => ServiceError::Failed.message(),
            None => "",
        }
    }
}

/// At most one reading reference plus the latest finalized slot, not an archive.
/// An older reference is retained only while the user is actually reading it.
#[derive(Clone)]
pub enum ViewedResult {
    Finalized(Arc<AttemptRecord>),
    AttemptEvidence(Arc<AttemptRecord>),
}
impl ViewedResult {
    pub fn attempt(&self) -> &Arc<AttemptRecord> {
        match self {
            Self::Finalized(attempt) | Self::AttemptEvidence(attempt) => attempt,
        }
    }
}

#[derive(Clone, Default)]
pub struct InstallationSession {
    recheck: Option<(AttemptToken, super::recheck::Recheck)>,
    pub latest_attempt: Option<AttemptRecord>,
    pub last_finalized: Option<Arc<AttemptRecord>>,
    pub viewed_result: Option<ViewedResult>,
    pub view_anchor: ResultAnchor,
    following: Option<AttemptToken>,
    anchors: BTreeMap<AttemptToken, ResultAnchor>,
}
impl InstallationSession {
    pub fn recheck_result(&self) -> Option<(super::RecheckStatus, String)> {
        let (token, target) = self.recheck.as_ref()?;
        let attempt = self
            .latest_attempt
            .as_ref()
            .filter(|a| a.token == *token && a.outcome.is_some())?;
        Some(target.verify(attempt.report().map(Arc::as_ref)))
    }
    pub fn can_view_previous(&self) -> bool {
        self.last_finalized.as_ref().is_some_and(|prior| {
            self.latest_attempt
                .as_ref()
                .is_some_and(|latest| latest.token != prior.token)
        })
    }
    pub fn can_view_new(&self) -> bool {
        self.last_finalized.as_ref().is_some_and(|new| {
            self.latest_attempt
                .as_ref()
                .is_some_and(|latest| latest.token == new.token)
                && self
                    .viewed_result
                    .as_ref()
                    .is_none_or(|view| view.attempt().token != new.token)
        })
    }
    pub fn can_view_evidence(&self) -> bool {
        self.latest_attempt
            .as_ref()
            .and_then(AttemptRecord::report)
            .is_some_and(|report| !report.finalizable())
    }
    fn follow(&mut self, token: AttemptToken) {
        if let Some(viewed) = self.viewed_result.take() {
            self.anchors.insert(
                viewed.attempt().token,
                std::mem::take(&mut self.view_anchor),
            );
        }
        self.following = Some(token);
        self.prune_anchors();
    }
    fn view(&mut self, result: ViewedResult) {
        if self
            .viewed_result
            .as_ref()
            .is_none_or(|view| view.attempt().token != result.attempt().token)
        {
            if let Some(viewed) = &self.viewed_result {
                self.anchors
                    .insert(viewed.attempt().token, self.view_anchor.clone());
            }
            self.view_anchor = self
                .anchors
                .get(&result.attempt().token)
                .cloned()
                .unwrap_or_default();
        }
        self.following = None;
        self.viewed_result = Some(result);
        self.prune_anchors();
    }
    fn prune_anchors(&mut self) {
        self.anchors.retain(|token, _| {
            self.latest_attempt
                .as_ref()
                .is_some_and(|a| a.token == *token)
                || self
                    .last_finalized
                    .as_ref()
                    .is_some_and(|a| a.token == *token)
                || self
                    .viewed_result
                    .as_ref()
                    .is_some_and(|v| v.attempt().token == *token)
        });
    }
}

#[derive(Clone)]
pub enum SessionIntent {
    Refresh,
    Focus(String),
    Activate(String),
    RememberLibrary(ViewAnchor),
    Library,
    Assess,
    AssessKey(String),
    Recheck {
        token: AttemptToken,
        card: String,
    },
    ImportLog(crate::privacy::PrivatePath),
    Retry,
    ViewAttempt,
    ViewPreviousResult,
    ViewAttemptEvidence,
    ViewNewResult,
    RememberResult {
        token: AttemptToken,
        anchor: ResultAnchor,
    },
}

#[derive(Clone)]
pub struct WorkspaceSession {
    discovery_state: DiscoveryState,
    discovery: Option<DiscoveryView>,
    selected: Option<InstallationView>,
    anchor: ViewAnchor,
    library_visible: bool,
    active: Option<JobRequest>,
    next: u64,
    discovery_generation: Option<AttemptToken>,
    installations: BTreeMap<String, InstallationSession>,
    attempts: u64,
    progress: Option<AttemptProgress>,
    unavailable: BTreeSet<String>,
}
impl Default for WorkspaceSession {
    fn default() -> Self {
        Self {
            discovery_state: DiscoveryState::Pending,
            discovery: None,
            selected: None,
            anchor: ViewAnchor::default(),
            library_visible: true,
            active: None,
            next: 0,
            discovery_generation: None,
            installations: BTreeMap::new(),
            attempts: 0,
            progress: None,
            unavailable: BTreeSet::new(),
        }
    }
}
impl WorkspaceSession {
    pub fn report(&self, key: &str) -> Option<Arc<ReportView>> {
        self.installation(key)?
            .last_finalized
            .as_ref()?
            .report()
            .cloned()
    }
    pub fn installation(&self, key: &str) -> Option<&InstallationSession> {
        self.installations.get(key)
    }
    pub fn progress(&self) -> Option<&AttemptProgress> {
        self.progress.as_ref()
    }
    pub fn tick(&mut self, now: Instant) -> Option<String> {
        let elapsed = self.progress.as_mut()?.tick(now)?;
        if let Some(JobRequest::Assess { key, .. }) = &self.active
            && let Some(attempt) = self
                .installations
                .get_mut(key)
                .and_then(|state| state.latest_attempt.as_mut())
        {
            attempt.elapsed = elapsed.clone();
        }
        Some(elapsed)
    }
    pub fn apply_progress(&mut self, event: JobProgress) -> bool {
        if !self
            .progress
            .as_mut()
            .is_some_and(|progress| progress.apply(event.clone()))
        {
            return false;
        }
        if let Some(key) = event.key
            && let Some(attempt) = self
                .installations
                .get_mut(&key)
                .and_then(|state| state.latest_attempt.as_mut())
        {
            attempt.stage = Some(event.stage);
        }
        true
    }
    pub fn discovery_generation(&self) -> Option<AttemptToken> {
        self.discovery_generation
    }
    pub fn intent(&mut self, intent: SessionIntent) -> Option<JobRequest> {
        self.intent_at(intent, SystemTime::now(), Instant::now())
    }
    pub fn intent_at(
        &mut self,
        intent: SessionIntent,
        wall: SystemTime,
        now: Instant,
    ) -> Option<JobRequest> {
        match intent {
            SessionIntent::Focus(key) => {
                if self.available(&key) {
                    self.anchor.focused_key = Some(key);
                }
            }
            SessionIntent::Activate(key) => {
                if let Some(row) = self
                    .installations()
                    .iter()
                    .find(|row| row.key == key)
                    .cloned()
                    .or_else(|| {
                        self.installation(&key)?
                            .latest_attempt
                            .as_ref()
                            .map(|attempt| attempt.installation.clone())
                    })
                {
                    self.selected = Some(row);
                    self.anchor.focused_key = Some(key);
                    self.library_visible = false;
                }
            }
            SessionIntent::RememberLibrary(anchor) => {
                self.anchor.scroll_y = if anchor.scroll_y.is_finite() {
                    anchor.scroll_y.max(0.0)
                } else {
                    0.0
                };
                if let Some(key) = anchor.focused_key
                    && self.available(&key)
                {
                    self.anchor.focused_key = Some(key);
                }
            }
            SessionIntent::Library => self.library_visible = true,
            SessionIntent::ViewAttempt => {
                if let Some(JobRequest::Assess { token, key, .. }) = &self.active
                    && let Some(state) = self.installations.get_mut(key)
                    && let Some(attempt) = &state.latest_attempt
                {
                    self.selected = Some(attempt.installation.clone());
                    self.library_visible = false;
                    state.follow(*token);
                }
            }
            SessionIntent::ViewPreviousResult
            | SessionIntent::ViewNewResult
            | SessionIntent::ViewAttemptEvidence => {
                let key = &self.selected.as_ref()?.key;
                let state = self.installations.get_mut(key)?;
                match intent {
                    SessionIntent::ViewPreviousResult if state.can_view_previous() => {
                        state.view(ViewedResult::Finalized(state.last_finalized.clone()?))
                    }
                    SessionIntent::ViewNewResult if state.can_view_new() => {
                        state.view(ViewedResult::Finalized(state.last_finalized.clone()?))
                    }
                    SessionIntent::ViewAttemptEvidence if state.can_view_evidence() => state.view(
                        ViewedResult::AttemptEvidence(Arc::new(state.latest_attempt.clone()?)),
                    ),
                    _ => {}
                }
            }
            SessionIntent::RememberResult { token, mut anchor } => {
                let state = self.installations.get_mut(&self.selected.as_ref()?.key)?;
                if state
                    .viewed_result
                    .as_ref()
                    .is_some_and(|view| view.attempt().token == token)
                {
                    anchor.scroll_y = if anchor.scroll_y.is_finite() {
                        anchor.scroll_y.max(0.0)
                    } else {
                        0.0
                    };
                    state.view_anchor = anchor;
                }
            }
            SessionIntent::Refresh
            | SessionIntent::Assess
            | SessionIntent::AssessKey(_)
            | SessionIntent::Recheck { .. }
            | SessionIntent::Retry
            | SessionIntent::ImportLog(_) => {
                if self.busy() {
                    return None;
                }
                let recheck = match &intent {
                    SessionIntent::Recheck { token, card } => {
                        let viewed = self
                            .installation(&self.selected.as_ref()?.key)?
                            .viewed_result
                            .as_ref()?
                            .attempt();
                        if viewed.token != *token {
                            return None;
                        }
                        Some(viewed.report()?.recheck_for(card)?)
                    }
                    SessionIntent::Retry => self
                        .installation(&self.selected.as_ref()?.key)?
                        .recheck
                        .as_ref()
                        .map(|(_, r)| r.clone()),
                    _ => None,
                };
                let target = match &intent {
                    SessionIntent::AssessKey(key) => {
                        if !self.available(key) {
                            return None;
                        }
                        let row = self
                            .installations()
                            .iter()
                            .find(|row| row.key == *key)?
                            .clone();
                        Some(row)
                    }
                    SessionIntent::Assess
                    | SessionIntent::Recheck { .. }
                    | SessionIntent::Retry
                    | SessionIntent::ImportLog(_) => {
                        if !self.can_assess() {
                            return None;
                        }
                        if matches!(intent, SessionIntent::Retry) && !self.retryable() {
                            return None;
                        }
                        Some(self.selected.clone()?)
                    }
                    _ => None,
                };
                self.next = self.next.checked_add(1)?;
                let token = AttemptToken(self.next);
                let request = if let Some(installation) = target {
                    let key = installation.key.clone();
                    self.attempts = self.attempts.checked_add(1)?;
                    let state = self.installations.entry(key.clone()).or_default();
                    state.recheck = recheck.map(|r| (token, r));
                    state.latest_attempt = Some(AttemptRecord {
                        token,
                        number: self.attempts,
                        owner_key: key.clone(),
                        installation,
                        started_wall: wall,
                        started_monotonic: now,
                        stage: None,
                        duration: None,
                        elapsed: "Elapsed 00:00".into(),
                        outcome: None,
                    });
                    state.follow(token);
                    self.progress = Some(AttemptProgress::new(token, Some(key.clone()), now));
                    let log = if let SessionIntent::ImportLog(path) = intent {
                        Some(path)
                    } else {
                        None
                    };
                    JobRequest::Assess { token, key, log }
                } else {
                    self.discovery_state = if self.discovery.is_some() {
                        DiscoveryState::Refreshing
                    } else {
                        DiscoveryState::Pending
                    };
                    self.progress = Some(AttemptProgress::new(token, None, now));
                    JobRequest::Discover { token }
                };
                self.active = Some(request.clone());
                return Some(request);
            }
        }
        None
    }
    pub fn apply(&mut self, event: JobEvent) -> bool {
        self.apply_at(event, Instant::now())
    }
    pub fn apply_at(&mut self, event: JobEvent, now: Instant) -> bool {
        match event {
            JobEvent::Discovered { token, result } => {
                if self.active != Some(JobRequest::Discover { token }) {
                    return false;
                }
                match result {
                    Ok(view) => {
                        self.discovery = Some(view);
                        self.discovery_state = DiscoveryState::Ready;
                        self.discovery_generation = Some(token);
                        self.unavailable.clear();
                        // Update the live header only by the same full key; captures stay unchanged.
                        if let Some(selected) = &self.selected
                            && let Some(row) = self
                                .installations()
                                .iter()
                                .find(|row| row.key == selected.key)
                        {
                            self.selected = Some(row.clone());
                        }
                    }
                    Err(_) => {
                        self.discovery_state = if self.discovery.is_some() {
                            DiscoveryState::RefreshFailed
                        } else {
                            DiscoveryState::Failed
                        }
                    }
                }
            }
            JobEvent::Finished { token, key, result } => {
                if !matches!(&self.active, Some(JobRequest::Assess { token: active_token, key: active_key, .. }) if *active_token == token && active_key == &key)
                {
                    return false;
                }
                if result
                    .as_ref()
                    .is_ok_and(|view| view.installation.key != key || view.token != token)
                {
                    return false;
                }
                let elapsed = self
                    .progress
                    .as_mut()
                    .expect("admitted progress")
                    .finish(now);
                let state = self
                    .installations
                    .get_mut(&key)
                    .expect("admitted attempt owner");
                let attempt = state.latest_attempt.as_mut().expect("admitted attempt");
                attempt.duration = Some(now.saturating_duration_since(attempt.started_monotonic));
                attempt.elapsed = elapsed;
                attempt.outcome = Some(match result {
                    Ok(view) => {
                        if view.installation_unavailable() {
                            self.unavailable.insert(key.clone());
                        }
                        AttemptOutcome::Returned(Arc::from(view))
                    }
                    Err(error) => {
                        if error == ServiceError::Unavailable {
                            self.unavailable.insert(key.clone());
                        }
                        AttemptOutcome::ServiceFailure(error)
                    }
                });
                let record = Arc::new(attempt.clone());
                let finalized = record.report().is_some_and(|report| report.finalizable());
                if finalized {
                    state.last_finalized = Some(record.clone());
                }
                if state.following.take() == Some(token) {
                    if finalized {
                        state.view(ViewedResult::Finalized(record));
                    } else if record.report().is_some() {
                        state.view(ViewedResult::AttemptEvidence(record));
                    }
                }
            }
        }
        if let Some(progress) = &mut self.progress {
            progress.finish(now);
        }
        self.active = None;
        true
    }
    pub fn fail_active(&mut self, error: ServiceError) -> bool {
        let Some(request) = self.active.clone() else {
            return false;
        };
        self.apply(match request {
            JobRequest::Discover { token } => JobEvent::Discovered {
                token,
                result: Err(error),
            },
            JobRequest::Assess { token, key, .. } => JobEvent::Finished {
                token,
                key,
                result: Err(error),
            },
        })
    }
    pub fn discovery_state(&self) -> DiscoveryState {
        self.discovery_state
    }
    pub fn discovery(&self) -> Option<&DiscoveryView> {
        self.discovery.as_ref()
    }
    pub fn installations(&self) -> &[InstallationView] {
        self.discovery
            .as_ref()
            .map_or(&[], |view| &view.installations)
    }
    pub fn selected(&self) -> Option<&InstallationView> {
        self.selected.as_ref()
    }
    pub fn library_visible(&self) -> bool {
        self.library_visible
    }
    pub fn library_anchor(&self) -> ViewAnchor {
        self.anchor.clone()
    }
    pub fn can_assess(&self) -> bool {
        !self.busy()
            && self
                .selected
                .as_ref()
                .is_some_and(|row| self.available(&row.key))
    }
    pub fn can_assess_any(&self) -> bool {
        !self.busy()
            && self
                .installations()
                .iter()
                .any(|row| self.available(&row.key))
    }
    pub fn batch_targets(&self) -> Vec<BatchTarget> {
        let mut automatic = Vec::new();
        let mut manual = Vec::new();
        for row in self.installations() {
            if !self.available(&row.key) {
                continue;
            }
            let target = BatchTarget {
                key: row.key.clone(),
                title: row.title.clone(),
            };
            if row.is_manual() {
                manual.push(target);
            } else {
                automatic.push(target);
            }
        }
        automatic.extend(manual);
        automatic
    }
    pub fn retryable(&self) -> bool {
        self.selected
            .as_ref()
            .and_then(|row| self.installation(&row.key))
            .and_then(|state| state.latest_attempt.as_ref())
            .is_some_and(|attempt| {
                attempt.outcome.is_some()
                    && attempt.report().is_none_or(|report| !report.finalizable())
            })
    }
    pub fn available(&self, key: &str) -> bool {
        !self.unavailable.contains(key) && self.installations().iter().any(|row| row.key == key)
    }
    pub fn active(&self) -> Option<&JobRequest> {
        self.active.as_ref()
    }
    pub fn retained_unavailable(&self) -> Vec<InstallationView> {
        self.installations
            .values()
            .filter_map(|state| {
                state.last_finalized.as_deref().or_else(|| {
                    state
                        .latest_attempt
                        .as_ref()
                        .filter(|attempt| attempt.report().is_some())
                })
            })
            .filter(|attempt| !self.available(&attempt.owner_key))
            .map(|attempt| attempt.installation.clone())
            .collect()
    }
    pub fn busy(&self) -> bool {
        self.active.is_some()
    }
    pub fn heading(&self) -> String {
        match self.discovery_state {
            DiscoveryState::Pending => "Discovering games…".into(),
            DiscoveryState::Failed => "Could not load the game library".into(),
            DiscoveryState::Refreshing => "Refreshing library…".into(),
            DiscoveryState::RefreshFailed => "Library refresh failed".into(),
            DiscoveryState::Ready => match self
                .installations()
                .iter()
                .filter(|row| !row.is_manual())
                .count()
            {
                0 if !self.installations().is_empty() => "Only saved manual profiles found".into(),
                0 => "No games discovered".into(),
                1 => "1 installation".into(),
                n => format!("{n} installations"),
            },
        }
    }
    pub fn explanation(&self) -> &'static str {
        match self.discovery_state {
            DiscoveryState::Pending => "Looking for installations through supported launchers.",
            DiscoveryState::Failed => {
                "Choose Refresh library to try again. If this continues, restart the application."
            }
            DiscoveryState::Refreshing => {
                "Showing the previous discovery results while looking for installations through supported launchers."
            }
            DiscoveryState::RefreshFailed => {
                "Showing the previous discovery results. An installation may no longer be available. Choose Refresh library to try again."
            }
            DiscoveryState::Ready if self.installations().is_empty() => {
                "No selectable installations were found through the supported discovery methods. Open your launcher and check that the game is installed, then choose Refresh library."
            }
            DiscoveryState::Ready
                if self.installations().iter().all(InstallationView::is_manual) =>
            {
                "Only manual CLI profiles are registered. Run `gsadvisor list` / `gsadvisor analyze <key>` in a terminal, or refresh after installing games in Steam, Lutris, Heroic, or Faugus."
            }
            DiscoveryState::Ready => {
                "Choose an installation to prepare its workspace. Assessment starts only when you choose Assess."
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchTarget {
    pub key: String,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchProgress {
    pub current_index: usize,
    pub total: usize,
    pub completed: usize,
    pub with_changes: usize,
    pub interrupted: usize,
    pub current_title: String,
    pub stopping: bool,
}
impl BatchProgress {
    pub fn fraction(&self) -> f64 {
        (self.completed as f64 / self.total.max(1) as f64).clamp(0.0, 1.0)
    }
    pub fn heading(&self) -> String {
        if self.stopping {
            format!("Stopping after {}…", self.current_title)
        } else {
            format!(
                "Assessing {} of {} · {}",
                self.current_index, self.total, self.current_title
            )
        }
    }
    pub fn detail(&self, stage: Option<&str>) -> String {
        let mut parts = Vec::new();
        if let Some(stage) = stage.filter(|s| !s.is_empty()) {
            parts.push(stage.to_owned());
        }
        parts.push(format!("{} of {} done", self.completed, self.total));
        if self.with_changes > 0 {
            parts.push(format!("{} with suggested changes", self.with_changes));
        }
        if self.interrupted > 0 {
            parts.push(format!("{} skipped", self.interrupted));
        }
        parts.join(" · ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchSummary {
    pub total: usize,
    pub completed: usize,
    pub with_changes: usize,
    pub interrupted: usize,
    pub stopped: bool,
}
impl BatchSummary {
    pub fn message(&self) -> String {
        let mut parts = vec![if self.stopped {
            format!(
                "Stopped after {} of {} {}",
                self.completed,
                self.total,
                game_word(self.total)
            )
        } else {
            format!("Assessed {} {}", self.completed, game_word(self.completed))
        }];
        if self.with_changes == 1 {
            parts.push("1 has suggested changes".into());
        } else if self.with_changes > 1 {
            parts.push(format!("{} have suggested changes", self.with_changes));
        } else if self.completed > self.interrupted {
            parts.push("No suggested changes".into());
        }
        if self.interrupted > 0 {
            parts.push(format!("{} skipped", self.interrupted));
        }
        parts.join(" · ")
    }
}

fn game_word(count: usize) -> &'static str {
    if count == 1 { "game" } else { "games" }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BatchStep {
    Next(BatchTarget),
    Done(BatchSummary),
}

/// Sequential controller-side coordinator for assessing discovered installations one by one
/// through the single-operation workspace service.
#[derive(Clone, Debug)]
pub struct BatchAssess {
    total: usize,
    completed: usize,
    with_changes: usize,
    interrupted: usize,
    stopping: bool,
    current: BatchTarget,
    queue: VecDeque<BatchTarget>,
}
impl BatchAssess {
    pub fn start(targets: Vec<BatchTarget>) -> Option<(Self, BatchTarget)> {
        let mut queue = VecDeque::from(targets);
        let current = queue.pop_front()?;
        let total = queue.len() + 1;
        let first = current.clone();
        Some((
            Self {
                total,
                completed: 0,
                with_changes: 0,
                interrupted: 0,
                stopping: false,
                current,
                queue,
            },
            first,
        ))
    }
    pub fn current(&self) -> &BatchTarget {
        &self.current
    }
    pub fn total(&self) -> usize {
        self.total
    }
    pub fn stopping(&self) -> bool {
        self.stopping
    }
    pub fn request_stop(&mut self) {
        self.stopping = true;
    }
    pub fn progress(&self) -> BatchProgress {
        BatchProgress {
            current_index: (self.completed + 1).min(self.total),
            total: self.total,
            completed: self.completed,
            with_changes: self.with_changes,
            interrupted: self.interrupted,
            current_title: self.current.title.clone(),
            stopping: self.stopping,
        }
    }
    pub fn finish_current(
        &mut self,
        finalized: bool,
        has_changes: bool,
        available: impl Fn(&str) -> bool,
    ) -> BatchStep {
        self.completed += 1;
        if finalized {
            if has_changes {
                self.with_changes += 1;
            }
        } else {
            self.interrupted += 1;
        }
        if self.stopping {
            return BatchStep::Done(self.summary(self.completed < self.total));
        }
        while let Some(next) = self.queue.pop_front() {
            if available(&next.key) {
                self.current = next.clone();
                return BatchStep::Next(next);
            }
            self.completed += 1;
            self.interrupted += 1;
        }
        BatchStep::Done(self.summary(false))
    }
    pub fn abort_on_service_error(&mut self) -> BatchSummary {
        self.completed += 1;
        self.interrupted += 1;
        self.summary(true)
    }
    fn summary(&self, stopped: bool) -> BatchSummary {
        BatchSummary {
            total: self.total,
            completed: self.completed,
            with_changes: self.with_changes,
            interrupted: self.interrupted,
            stopped,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(key: &str, title: &str) -> BatchTarget {
        BatchTarget {
            key: key.into(),
            title: title.into(),
        }
    }

    #[test]
    fn batch_assess_advances_counts_changes_and_skips_interrupted_games() {
        assert!(BatchAssess::start(Vec::new()).is_none());
        let (mut batch, first) = BatchAssess::start(vec![
            target("g1", "Space Marine 2"),
            target("g2", "Cyberpunk 2077"),
            target("g3", "Alan Wake 2"),
        ])
        .unwrap();
        assert_eq!(first.key, "g1");
        let p0 = batch.progress();
        assert_eq!(p0.heading(), "Assessing 1 of 3 · Space Marine 2");
        assert_eq!(
            p0.detail(Some("Checking game…")),
            "Checking game… · 0 of 3 done"
        );
        assert_eq!(p0.fraction(), 0.0);

        let BatchStep::Next(second) = batch.finish_current(true, true, |_| true) else {
            panic!("expected second game");
        };
        assert_eq!(second.key, "g2");
        let p1 = batch.progress();
        assert_eq!(p1.heading(), "Assessing 2 of 3 · Cyberpunk 2077");
        assert_eq!(
            p1.detail(Some("Collecting evidence…")),
            "Collecting evidence… · 1 of 3 done · 1 with suggested changes"
        );

        // Simulate a running game blocked by the guard (not finalizable) -> skipped, batch continues
        let BatchStep::Next(third) = batch.finish_current(false, false, |_| true) else {
            panic!("expected third game");
        };
        assert_eq!(third.key, "g3");
        let p2 = batch.progress();
        assert_eq!(
            p2.detail(None),
            "2 of 3 done · 1 with suggested changes · 1 skipped"
        );

        let BatchStep::Done(summary) = batch.finish_current(true, false, |_| true) else {
            panic!("expected completion");
        };
        assert!(!summary.stopped);
        assert_eq!(summary.completed, 3);
        assert_eq!(summary.with_changes, 1);
        assert_eq!(summary.interrupted, 1);
        assert_eq!(
            summary.message(),
            "Assessed 3 games · 1 has suggested changes · 1 skipped"
        );
    }

    #[test]
    fn batch_assess_stop_finishes_after_current_game() {
        let (mut batch, _) = BatchAssess::start(vec![
            target("g1", "Game One"),
            target("g2", "Game Two"),
            target("g3", "Game Three"),
        ])
        .unwrap();
        batch.request_stop();
        assert!(batch.stopping());
        assert_eq!(batch.progress().heading(), "Stopping after Game One…");
        let BatchStep::Done(summary) = batch.finish_current(true, true, |_| true) else {
            panic!("stop must end batch after current game");
        };
        assert!(summary.stopped);
        assert_eq!(summary.completed, 1);
        assert_eq!(summary.total, 3);
        assert_eq!(
            summary.message(),
            "Stopped after 1 of 3 games · 1 has suggested changes"
        );
    }

    #[test]
    fn batch_assess_skips_newly_unavailable_queued_targets() {
        let (mut batch, _) = BatchAssess::start(vec![
            target("g1", "Game One"),
            target("g2", "Removed Game"),
            target("g3", "Game Three"),
        ])
        .unwrap();
        let BatchStep::Next(next) = batch.finish_current(true, false, |key| key != "g2") else {
            panic!("expected g3 after skipping unavailable g2");
        };
        assert_eq!(next.key, "g3");
        let BatchStep::Done(summary) = batch.finish_current(true, false, |_| true) else {
            panic!("expected completion");
        };
        assert_eq!(summary.completed, 3);
        assert_eq!(summary.interrupted, 1);
        assert_eq!(
            summary.message(),
            "Assessed 3 games · No suggested changes · 1 skipped"
        );
    }

    #[test]
    fn manual_only_discovery_explanation_guides_cli_or_launcher_refresh() {
        let mut session = WorkspaceSession::default();
        session.intent(SessionIntent::Refresh);
        let manual = InstallationView::from_summary(
            &crate::collection::GameSummary {
                key: "manual-0123456789ab".into(),
                title: "synthetic-game (default)".into(),
                instance: "manual".into(),
                build: None,
            },
            &crate::collection::Instance {
                id: "manual".into(),
                launcher: crate::collection::Launcher::Manual,
                installation: crate::collection::InstallationKind::Manual,
                policy: crate::collection::IntegrationPolicy::Enabled,
                detected: true,
                format: "registration-v1".into(),
            },
        )
        .unwrap();
        assert!(session.apply(JobEvent::Discovered {
            token: AttemptToken(1),
            result: Ok(DiscoveryView {
                installations: vec![manual],
                integrations: Vec::new(),
                gaps: Vec::new(),
                excluded_support_tools: 0,
                withheld_installations: 0,
            }),
        }));
        assert_eq!(session.heading(), "Only saved manual profiles found");
        assert_eq!(
            session.explanation(),
            "Only manual CLI profiles are registered. Run `gsadvisor list` / `gsadvisor analyze <key>` in a terminal, or refresh after installing games in Steam, Lutris, Heroic, or Faugus."
        );
        assert!(!session.explanation().contains("Open Saved manual profiles"));
        assert!(!session.explanation().contains("Saved manual profiles"));
    }
}
