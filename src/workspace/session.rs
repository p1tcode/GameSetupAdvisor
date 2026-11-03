//! Pure library navigation; no collection or toolkit calls.
use super::{DiscoveryView, InstallationView, JobEvent, JobRequest};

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

#[derive(Default)]
pub struct WorkspaceSession;
impl WorkspaceSession {
    pub fn intent(&mut self, _intent: SessionIntent) -> Option<JobRequest> {
        None
    }
    pub fn apply(&mut self, _event: JobEvent) -> bool {
        false
    }
    pub fn discovery_state(&self) -> DiscoveryState {
        DiscoveryState::Pending
    }
    pub fn discovery(&self) -> Option<&DiscoveryView> {
        None
    }
    pub fn installations(&self) -> &[InstallationView] {
        &[]
    }
    pub fn selected(&self) -> Option<&InstallationView> {
        None
    }
    pub fn library_visible(&self) -> bool {
        true
    }
    pub fn library_anchor(&self) -> ViewAnchor {
        ViewAnchor::default()
    }
    pub fn can_assess(&self) -> bool {
        false
    }
    pub fn busy(&self) -> bool {
        false
    }
    pub fn heading(&self) -> String {
        "Discovering games…".into()
    }
    pub fn explanation(&self) -> &'static str {
        "Looking for installations through supported launchers."
    }
}
