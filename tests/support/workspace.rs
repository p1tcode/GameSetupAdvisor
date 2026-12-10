//! Invented public DTOs and a bounded, request-recording backend. No Game/Host access.
use gamesetupadvisor::{
    collection::*,
    guard::{GuardState, GuardSummary},
    model::*,
    workspace::{Backend, ServiceError},
};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

pub const A: &str = "steam-native-900000001-0123456789ab";
pub const B: &str = "steam-native-900000001-0123456789ac";

pub fn discovery(keys: &[&str]) -> DiscoveryReport {
    DiscoveryReport {
        schema_version: SchemaVersion::V1,
        envelope: DiscoveryEnvelope::Discovery,
        tool: Tool::Gamesetupadvisor,
        tool_version: "synthetic".into(),
        instances: vec![Instance {
            id: "steam-native".into(),
            launcher: Launcher::Steam,
            installation: InstallationKind::Native,
            policy: IntegrationPolicy::Auto,
            detected: true,
            format: "steam-keyvalues1-subset".into(),
        }],
        games: keys
            .iter()
            .map(|key| GameSummary {
                key: (*key).into(),
                title: "Synthetic Observatory Ω".into(),
                instance: "steam-native".into(),
                build: None,
            })
            .collect(),
        support_tools: Vec::new(),
        coverage: Vec::new(),
    }
}

pub fn automatic_report(key: &str) -> AutomaticReport {
    let discovery = discovery(&[key]);
    AutomaticReport {
        cyberpunk: None,
        runner_components: Vec::new(),
        runner_app_defaults: None,
        local_protonfixes: Vec::new(),
        runner_capabilities: None,
        anti_cheat_hints: Vec::new(),
        mod_hygiene: None,
        d3d12_crash_evidence: None,
        schema_version: AutomaticSchemaVersion::V2,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor, tool_version: "synthetic".into(),
        status: AnalysisStatus::Partial,
        game: discovery.games[0].clone(), integration: discovery.instances[0].clone(),
        level1_while_running: RunningPolicy::Block,
        guard: GuardSummary { state: GuardState::Completed, reason: None, transitions: Vec::new(),
            partial_insight_processes: 0, poll_ms: 100, stale_ms: 250, maximum_scan_ms: 1, insight: None },
        facts: LaunchProfile::default(), launch_chain: LaunchChain::default(), runner_selection: None,
        execution: None, setting_sources: Default::default(), environment_layers: Vec::new(), goverlay_profiles: Vec::new(), system: System::default(),
        pacing: Vec::new(), graphics_configuration: Vec::new(), proton_configuration: Vec::new(),
            launcher_configuration: None, wrapper_files: Vec::new(), session_log: None, controllers: None, target_fps: None, maximum_fps: false, configured_tools: Default::default(), game_declarations: Default::default(),
        observations: Vec::new(), binaries: Vec::new(),
        nvapi: serde_json::from_value(serde_json::json!({
            "catalog_version":"synthetic", "catalog_sha256":"0".repeat(64),
            "reference_release":"0.9.3", "copies":[], "declarations":{}, "features":[],
            "effective_copy":"unknown", "runtime_use":"unknown", "recommendation":"insufficient_basis"
        })).unwrap(),
        coverage: Vec::new(), settings: Vec::new(), sources: Vec::new(),
        knowledge_version: "synthetic".into(), knowledge_sha256: "0".repeat(64),
        advice_context: None, advice: None,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum BackendCall {
    Discover,
    Assess(String),
}
pub enum BackendReply {
    Discovery(Result<DiscoveryReport, ServiceError>),
    Assessment(Result<Box<AutomaticReport>, ServiceError>),
}
pub struct FakeBackend {
    calls: mpsc::SyncSender<BackendCall>,
    replies: mpsc::Receiver<BackendReply>,
}
pub struct FakeControl {
    calls: mpsc::Receiver<BackendCall>,
    replies: mpsc::SyncSender<BackendReply>,
}
impl FakeBackend {
    pub fn new() -> (Self, FakeControl) {
        let (calls, recorded) = mpsc::sync_channel(1);
        let (replies, responses) = mpsc::sync_channel(1);
        (
            Self {
                calls,
                replies: responses,
            },
            FakeControl {
                calls: recorded,
                replies,
            },
        )
    }
}
impl FakeControl {
    pub fn next_call(&self) -> BackendCall {
        self.calls
            .recv_timeout(Duration::from_secs(3))
            .expect("backend call deadline")
    }
    pub fn has_call(&self) -> bool {
        self.calls.try_recv().is_ok()
    }
    pub fn respond(&self, reply: BackendReply) {
        assert!(self.replies.try_send(reply).is_ok());
    }
}
impl Backend for FakeBackend {
    fn discover(
        &mut self,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<DiscoveryReport, ServiceError> {
        self.calls
            .send(BackendCall::Discover)
            .map_err(|_| ServiceError::Failed)?;
        observer(AnalysisStage::DiscoveringGames);
        match self.replies.recv_timeout(Duration::from_secs(3)) {
            Ok(BackendReply::Discovery(result)) => result,
            _ => Err(ServiceError::Failed),
        }
    }
    fn assess(
        &mut self,
        key: &str,
        observer: &mut AnalysisObserver<'_>,
    ) -> Result<AutomaticReport, ServiceError> {
        self.calls
            .send(BackendCall::Assess(key.into()))
            .map_err(|_| ServiceError::Failed)?;
        observer(AnalysisStage::CheckingInstallation);
        match self.replies.recv_timeout(Duration::from_secs(3)) {
            Ok(BackendReply::Assessment(result)) => result.map(|report| *report),
            _ => Err(ServiceError::Failed),
        }
    }
}

pub struct ManualClock {
    now: Instant,
}
impl Default for ManualClock {
    fn default() -> Self {
        Self {
            now: Instant::now(),
        }
    }
}
impl ManualClock {
    pub fn now(&self) -> Instant {
        self.now
    }
    pub fn advance(&mut self, duration: Duration) {
        self.now += duration;
    }
}
