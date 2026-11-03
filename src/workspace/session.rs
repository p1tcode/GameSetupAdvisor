//! Pure library navigation; no collection or toolkit calls.
use super::{
    AttemptToken, DiscoveryView, InstallationView, JobEvent, JobRequest, ReportView, ServiceError,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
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

pub enum SessionIntent {
    Refresh,
    Focus(String),
    Activate(String),
    RememberLibrary(ViewAnchor),
    Library,
    Assess,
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
    reports: BTreeMap<String, Arc<ReportView>>,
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
            reports: BTreeMap::new(),
            unavailable: BTreeSet::new(),
        }
    }
}
impl WorkspaceSession {
    pub fn report(&self, key: &str) -> Option<Arc<ReportView>> {
        self.reports.get(key).cloned()
    }
    pub fn discovery_generation(&self) -> Option<AttemptToken> {
        self.discovery_generation
    }
    pub fn intent(&mut self, intent: SessionIntent) -> Option<JobRequest> {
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
                        self.reports
                            .get(&key)
                            .map(|report| report.installation.clone())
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
            SessionIntent::Refresh | SessionIntent::Assess => {
                if self.busy() {
                    return None;
                }
                let key = if matches!(intent, SessionIntent::Assess) {
                    if !self.can_assess() {
                        return None;
                    }
                    Some(self.selected.as_ref()?.key.clone())
                } else {
                    None
                };
                self.next = self.next.checked_add(1)?;
                let token = AttemptToken(self.next);
                let request = if let Some(key) = key {
                    JobRequest::Assess { token, key }
                } else {
                    self.discovery_state = if self.discovery.is_some() {
                        DiscoveryState::Refreshing
                    } else {
                        DiscoveryState::Pending
                    };
                    JobRequest::Discover { token }
                };
                self.active = Some(request.clone());
                return Some(request);
            }
        }
        None
    }
    pub fn apply(&mut self, event: JobEvent) -> bool {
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
                match result {
                    Ok(view) if view.installation.key == key && view.token == token => {
                        if view.installation_unavailable() {
                            self.unavailable.insert(key.clone());
                        }
                        self.reports.insert(key, Arc::from(view));
                    }
                    Err(ServiceError::Unavailable) => {
                        self.unavailable.insert(key);
                    }
                    _ => {}
                }
            }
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
    pub fn available(&self, key: &str) -> bool {
        !self.unavailable.contains(key) && self.installations().iter().any(|row| row.key == key)
    }
    pub fn active(&self) -> Option<&JobRequest> {
        self.active.as_ref()
    }
    pub fn retained_unavailable(&self) -> Vec<InstallationView> {
        self.reports
            .values()
            .filter(|report| !self.available(&report.installation.key))
            .map(|report| report.installation.clone())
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
