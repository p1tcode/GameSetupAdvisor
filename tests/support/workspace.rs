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
        schema_version: AutomaticSchemaVersion::V3,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor, tool_version: "synthetic".into(),
        status: AnalysisStatus::Partial,
        game: discovery.games[0].clone(), integration: discovery.instances[0].clone(),
        level1_while_running: RunningPolicy::Block,
        guard: GuardSummary { state: GuardState::Completed, reason: None, transitions: Vec::new(),
            partial_insight_processes: 0, poll_ms: 100, stale_ms: 250, maximum_scan_ms: 1, insight: None },
        system: System::default(),
        runner: RunnerReport {
            selection: None,
            execution: None,
            components: Vec::new(),
            app_defaults: None,
            local_protonfixes: Vec::new(),
            capabilities: None,
        },
        launch: LaunchReport {
            facts: LaunchProfile::default(),
            chain: LaunchChain::default(),
            setting_sources: Default::default(),
            environment_layers: Vec::new(),
            goverlay_profiles: Vec::new(),
            launcher_configuration: None,
            wrapper_files: Vec::new(),
        },
        configuration: ConfigurationReport {
            graphics: Vec::new(),
            proton: Vec::new(),
            pacing: Vec::new(),
            tools: Default::default(),
            game_declarations: Default::default(),
            nvapi: serde_json::from_value(serde_json::json!({
                "catalog_version":"synthetic", "catalog_sha256":"0".repeat(64),
                "reference_release":"0.9.3", "copies":[], "declarations":{}, "features":[],
                "effective_copy":"unknown", "runtime_use":"unknown", "recommendation":"insufficient_basis"
            })).unwrap(),
        },
        inspection: InspectionReport {
            binaries: Vec::new(),
            anti_cheat_hints: Vec::new(),
            mod_hygiene: None,
            d3d12_crash_evidence: None,
            controllers: None,
            session_log: None,
            game_probes: Default::default(),
            goal: ComparisonGoal { target_fps: None, maximum_fps: false },
        },
        evidence: EvidenceReport {
            observations: Vec::new(),
            coverage: Vec::new(),
        },
        knowledge: KnowledgeReport {
            version: "synthetic".into(),
            sha256: "0".repeat(64),
            sources: Vec::new(),
        },
        assessment: AssessmentReport {
            settings: Vec::new(),
            advice_context: None,
            advice: None,
        },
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
