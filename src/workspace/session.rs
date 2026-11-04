//! Pure library navigation; no collection or toolkit calls.
use super::{
    AttemptProgress, AttemptToken, DiscoveryView, InstallationView, JobEvent, JobProgress,
    JobRequest, ReportView, ServiceError,
};
use crate::collection::AnalysisStage;
use std::{
    collections::{BTreeMap, BTreeSet},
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
    pub fn explanation(&self) -> &'static str {
        match &self.outcome {
            Some(AttemptOutcome::Returned(report)) => report.recovery.unwrap_or(report.explanation),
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
    pub latest_attempt: Option<AttemptRecord>,
    pub last_finalized: Option<Arc<AttemptRecord>>,
    pub viewed_result: Option<ViewedResult>,
    pub view_anchor: ResultAnchor,
    following: Option<AttemptToken>,
    anchors: BTreeMap<AttemptToken, ResultAnchor>,
}
impl InstallationSession {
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
                if let Some(JobRequest::Assess { token, key }) = &self.active
                    && let Some(state) = self.installations.get_mut(key)
                    && let Some(attempt) = &state.latest_attempt
                {
                    self.selected = Some(attempt.installation.clone());
                    self.library_visible = false;
                    state.following = Some(*token);
                    if let Some(viewed) = &state.viewed_result {
                        state
                            .anchors
                            .insert(viewed.attempt().token, state.view_anchor.clone());
                    }
                    state.viewed_result = None;
                    state.view_anchor = ResultAnchor::default();
                    state.prune_anchors();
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
                    state.following = None;
                }
            }
            SessionIntent::Refresh | SessionIntent::Assess | SessionIntent::Retry => {
                if self.busy() {
                    return None;
                }
                let key = if matches!(intent, SessionIntent::Assess | SessionIntent::Retry) {
                    if !self.can_assess() {
                        return None;
                    }
                    if matches!(intent, SessionIntent::Retry) && !self.retryable() {
                        return None;
                    }
                    Some(self.selected.as_ref()?.key.clone())
                } else {
                    None
                };
                self.next = self.next.checked_add(1)?;
                let token = AttemptToken(self.next);
                let request = if let Some(key) = key {
                    self.attempts = self.attempts.checked_add(1)?;
                    let state = self.installations.entry(key.clone()).or_default();
                    state.latest_attempt = Some(AttemptRecord {
                        token,
                        number: self.attempts,
                        owner_key: key.clone(),
                        installation: self.selected.clone()?,
                        started_wall: wall,
                        started_monotonic: now,
                        stage: None,
                        duration: None,
                        elapsed: "Elapsed 00:00".into(),
                        outcome: None,
                    });
                    // Previous report remains the default; no automatic jump at retry.
                    if let Some(prior) = &state.last_finalized {
                        state.view(ViewedResult::Finalized(prior.clone()));
                    } else {
                        state.viewed_result = None;
                        state.view_anchor = ResultAnchor::default();
                        state.following = Some(token);
                    }
                    self.progress = Some(AttemptProgress::new(token, Some(key.clone()), now));
                    JobRequest::Assess { token, key }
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
                if self.active
                    != Some(JobRequest::Assess {
                        token,
                        key: key.clone(),
                    })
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
                let following = state.following == Some(token)
                    && !self.library_visible
                    && self.selected.as_ref().is_some_and(|row| row.key == key);
                if following {
                    if finalized {
                        state.view(ViewedResult::Finalized(record));
                    } else if let Some(prior) = &state.last_finalized {
                        state.view(ViewedResult::Finalized(prior.clone()));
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
            JobRequest::Assess { token, key } => JobEvent::Finished {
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
            DiscoveryState::Ready => match self.installations().len() {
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
            DiscoveryState::Ready => {
                "Choose an installation to prepare its workspace. Assessment starts only when you choose Assess."
            }
        }
    }
}
