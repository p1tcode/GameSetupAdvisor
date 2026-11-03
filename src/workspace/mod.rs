//! Toolkit-independent, single-operation desktop service and safe display projection.
//! Private game handles never leave the worker; captured reports are not widget text.
mod session;
use crate::{
    collection::{
        self, AnalysisStage, Area, AutomaticReport, CollectionIssue, Game, GameSummary,
        InstallationKind, Instance, Launcher,
    },
    guard::{GuardReason, GuardState},
    inspection::PeFormat,
    model::{AnalysisStatus, Origin, ReviewStatus, SettingId, SettingValue},
    reports::code,
};
pub use session::{DiscoveryState, SessionIntent, ViewAnchor, WorkspaceSession};
use std::{
    panic::AssertUnwindSafe,
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttemptToken(pub u64);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobProgress {
    pub token: AttemptToken,
    pub key: Option<String>,
    pub stage: AnalysisStage,
}

#[derive(Clone, Default)]
struct ProgressSlot(Arc<Mutex<Option<JobProgress>>>);
impl ProgressSlot {
    fn publish(&self, progress: JobProgress) {
        // Best effort: a stalled/poisoned UI slot cannot hold up guarded work.
        if let Ok(mut latest) = self.0.try_lock() {
            *latest = Some(progress);
        }
    }
    fn take(&self) -> Option<JobProgress> {
        self.0.try_lock().ok()?.take()
    }
}

/// Session-only progress/clock state. No report fields or inferred stages.
pub struct AttemptProgress {
    token: AttemptToken,
    key: Option<String>,
    stage: Option<AnalysisStage>,
    started: Instant,
    finished: Option<Duration>,
    last_tick: Instant,
}
impl AttemptProgress {
    pub fn new(token: AttemptToken, key: Option<String>, started: Instant) -> Self {
        Self {
            token,
            key,
            stage: None,
            started,
            finished: None,
            last_tick: started,
        }
    }
    pub fn apply(&mut self, event: JobProgress) -> bool {
        if self.finished.is_some()
            || self.token != event.token
            || self.key != event.key
            || (self.key.is_none() != (event.stage == AnalysisStage::DiscoveringGames))
            || self.stage == Some(event.stage)
        {
            return false;
        }
        self.stage = Some(event.stage);
        true
    }
    pub fn stage_label(&self) -> &'static str {
        match self.stage {
            None if self.key.is_none() => "Starting discovery…",
            None => "Starting assessment…",
            Some(AnalysisStage::DiscoveringGames) => "Discovering games…",
            Some(AnalysisStage::CheckingInstallation) => "Checking installation…",
            Some(AnalysisStage::CheckingGame) => "Checking game…",
            Some(AnalysisStage::CollectingEvidence) => "Collecting evidence…",
            Some(AnalysisStage::AssessingResults) => "Assessing results…",
        }
    }
    pub fn tick(&mut self, now: Instant) -> Option<String> {
        if self.finished.is_some()
            || now.saturating_duration_since(self.last_tick) < Duration::from_secs(1)
        {
            return None;
        }
        self.last_tick = now;
        Some(elapsed_text(now.saturating_duration_since(self.started)))
    }
    pub fn finish(&mut self, now: Instant) -> String {
        // Freeze the last eligible clock sample; terminal delivery must not cause
        // a second display update inside one second. The readout has 1s precision.
        let _ = self.tick(now);
        let elapsed = *self
            .finished
            .get_or_insert_with(|| self.last_tick.saturating_duration_since(self.started));
        elapsed_text(elapsed)
    }
}

fn elapsed_text(elapsed: Duration) -> String {
    let seconds = elapsed.as_secs();
    if seconds >= 3600 {
        format!(
            "Elapsed {:02}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("Elapsed {:02}:{:02}", seconds / 60, seconds % 60)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobRequest {
    Discover { token: AttemptToken },
    Assess { token: AttemptToken, key: String },
}
pub enum JobEvent {
    Discovered {
        token: AttemptToken,
        result: Result<DiscoveryView, ServiceError>,
    },
    Finished {
        token: AttemptToken,
        key: String,
        result: Result<Box<ReportView>, ServiceError>,
    },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceError {
    Busy,
    Unavailable,
    Failed,
}
impl ServiceError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Busy => "Wait for this operation to finish before starting another.",
            Self::Unavailable => {
                "Installation unavailable. Choose Refresh library and select the installation again."
            }
            Self::Failed => {
                "The assessment could not finish. Try again. If it fails again, restart the application."
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallationView {
    pub key: String,
    pub title: String,
    pub launcher: &'static str,
    pub kind: &'static str,
}
impl InstallationView {
    pub fn from_summary(game: &GameSummary, instance: &Instance) -> Option<Self> {
        let prefix = match (instance.launcher, instance.installation) {
            (Launcher::Steam, InstallationKind::Native) => "steam-native",
            (Launcher::Steam, InstallationKind::Flatpak) => "steam-flatpak",
            (Launcher::Faugus, InstallationKind::Native) => "faugus-native",
            (Launcher::Faugus, InstallationKind::Flatpak) => "faugus-flatpak",
            (Launcher::Lutris, InstallationKind::Native) => "lutris-native",
            (Launcher::Lutris, InstallationKind::Flatpak) => "lutris-flatpak",
            (Launcher::Heroic, InstallationKind::Native) => "heroic-native",
            (Launcher::Heroic, InstallationKind::Flatpak) => "heroic-flatpak",
            (Launcher::Manual, InstallationKind::Manual) => "manual",
            _ => return None,
        };
        if instance.id != prefix || game.instance != instance.id {
            return None;
        }
        let tail = game.key.strip_prefix(&format!("{prefix}-"))?;
        let hash = if instance.launcher == Launcher::Steam {
            let (id, hash) = tail.split_once('-')?;
            if id.is_empty() || id.len() > 12 || !id.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            hash
        } else {
            tail
        };
        if hash.len() != 12
            || !hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return None;
        }
        let title = collection::title(&game.title);
        Some(Self {
            key: game.key.clone(),
            title,
            launcher: match instance.launcher {
                Launcher::Steam => "Steam",
                Launcher::Faugus => "Faugus",
                Launcher::Lutris => "Lutris",
                Launcher::Heroic => "Heroic",
                Launcher::Manual => "Manual",
            },
            kind: match instance.installation {
                InstallationKind::Native => "Native",
                InstallationKind::Flatpak => "Flatpak",
                InstallationKind::Manual => "Manual",
            },
        })
    }
    pub fn label(&self) -> String {
        format!(
            "{} · {} · {} · {}",
            self.title, self.launcher, self.kind, self.key
        )
    }
    pub fn assess_description(&self) -> String {
        format!(
            "Assess {}, {}, installation {}",
            self.title, self.launcher, self.key
        )
    }
}
pub struct DiscoveryView {
    pub installations: Vec<InstallationView>,
    pub limits: Vec<String>,
    pub gaps: Vec<GapView>,
    pub integrations: Vec<IntegrationView>,
    pub excluded_support_tools: usize,
    pub withheld_installations: usize,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IntegrationView {
    pub label: String,
    pub policy: collection::IntegrationPolicy,
    pub detected: bool,
}
impl DiscoveryView {
    pub fn project(report: &collection::DiscoveryReport) -> Self {
        let mut installations: Vec<_> = report
            .games
            .iter()
            .filter_map(|game| {
                let instance = report
                    .instances
                    .iter()
                    .find(|instance| instance.id == game.instance)?;
                InstallationView::from_summary(game, instance)
            })
            .collect();
        installations.sort_by(|a, b| {
            (&a.title, a.launcher, a.kind, &a.key).cmp(&(&b.title, b.launcher, b.kind, &b.key))
        });
        let limits = report
            .coverage
            .iter()
            .map(|gap| format!("{:?}: {}", gap.area, issue_text(gap.issue)))
            .collect();
        Self {
            installations,
            limits,
            gaps: Vec::new(),
            integrations: Vec::new(),
            excluded_support_tools: 0,
            withheld_installations: 0,
        }
    }
}
#[derive(Clone, Debug)]
pub struct EvidenceRow {
    pub id: String,
    pub title: String,
    pub facts: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupArea {
    Game,
    Launcher,
    Runner,
    Graphics,
    System,
}
impl SetupArea {
    pub const ALL: [Self; 5] = [
        Self::Game,
        Self::Launcher,
        Self::Runner,
        Self::Graphics,
        Self::System,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Game => "Game settings",
            Self::Launcher => "Launcher",
            Self::Runner => "Runner / compatibility",
            Self::Graphics => "Graphics components",
            Self::System => "System / display",
        }
    }
}
#[derive(Debug)]
pub struct GroupView {
    pub area: SetupArea,
    pub title: &'static str,
    pub findings: Vec<EvidenceRow>,
    pub evidence: Vec<EvidenceRow>,
    pub gaps: Vec<GapView>,
}
#[derive(Debug)]
pub struct GapView {
    pub index: usize,
    pub area: Area,
    pub source: String,
    pub issue: CollectionIssue,
}
impl GapView {
    pub fn row(&self, installation: &InstallationView, token: AttemptToken) -> EvidenceRow {
        EvidenceRow {
            id: format!("{}:{}:gap:{}", installation.key, token.0, self.index),
            title: format!("{} — {}", self.source, issue_text(self.issue)),
            facts: vec![
                format!("Collection area: {}", code(&self.area)),
                format!("Source: {}", self.source),
                format!("Issue: {}", issue_text(self.issue)),
            ],
        }
    }
}
pub const EMPTY_FINDINGS: &str = "No assessment findings returned";
pub const FINDING_LIMIT: &str =
    "Available evidence and recorded gaps are shown below. No findings does not mean no issues.";
pub const EMPTY_EVIDENCE: &str = "No evidence collected for this area";
pub const EVIDENCE_LIMIT: &str = "This result cannot establish the area's setup state.";
pub const EMPTY_GAPS: &str = "No recorded collection gaps";
pub const GAP_LIMIT: &str =
    "The gap list is not a complete inventory of supported or unsupported checks.";

pub struct ReportView {
    pub installation: InstallationView,
    pub token: AttemptToken,
    pub status: &'static str,
    pub explanation: &'static str,
    pub guard: &'static str,
    pub recovery: Option<&'static str>,
    pub groups: Vec<GroupView>,
    pub report_wide: Vec<GapView>,
    pub binaries: Vec<EvidenceRow>,
    // Kept for same-capture parity and later drill-down, never passed as widget input.
    _captured: Box<AutomaticReport>,
}
impl ReportView {
    pub fn project(report: AutomaticReport, token: AttemptToken) -> Result<Self, ServiceError> {
        let installation = InstallationView::from_summary(&report.game, &report.integration)
            .ok_or(ServiceError::Unavailable)?;
        let (status, explanation) = match report.status {
            AnalysisStatus::Partial => (
                "Partial result",
                "Some evidence or assessment coverage is unavailable. Review the gaps in each setup area.",
            ),
            AnalysisStatus::Completed => (
                "Assessment finished",
                "This result contains the assessment returned for this installation. Review its evidence and limits.",
            ),
            AnalysisStatus::Blocked => ("Assessment blocked", "Collection could not start safely."),
            AnalysisStatus::Aborted => (
                "Assessment aborted",
                "Collection stopped before it could finish safely. Advice from this attempt is withheld.",
            ),
            AnalysisStatus::Failed => (
                "Assessment failed",
                "The assessment could not finish. Try again. If it fails again, restart the application.",
            ),
        };
        let guard = match report.guard.state {
            GuardState::Ready => "Guard: Ready",
            GuardState::Preflight => "Guard: Preflight",
            GuardState::Monitoring => "Guard: Monitoring",
            GuardState::Inspecting => "Guard: Inspecting",
            GuardState::Completed => "Guard: Monitoring completed",
            GuardState::Blocked => "Guard: Blocked",
            GuardState::Aborted => "Guard: Aborted",
            GuardState::Failed => "Guard: Failed",
        };
        let recovery = report.guard.reason.map(|reason| match reason {
            GuardReason::TargetRunning => "The selected game is running. Close the game, then try again.",
            GuardReason::MissingInsight => "Process visibility is incomplete, so collection cannot safely continue. Check that the application can inspect processes for your user, then try again.",
            GuardReason::HostVisibility => "Collection is unavailable in this launch environment. Open the installed application directly as your normal user, outside a container, then try again.",
            GuardReason::MonitorStale => "Game monitoring stopped updating, so collection stopped. Start a new guarded attempt. Advice from this attempt is withheld.",
            GuardReason::InvalidTarget => "The selected installation could not be validated. Choose Refresh library and select it again.",
        });
        let binaries: Vec<_> = report
            .binaries
            .iter()
            .map(|binary| {
                let result = &binary.result;
                let mut facts = Vec::new();
                if result.issue.is_none()
                    && let (Some(evidence), Some(digest)) = (&result.evidence, &result.sha256)
                {
                    facts.push(format!(
                        "Format: {}",
                        match evidence.format {
                            PeFormat::Pe32 => "PE32",
                            PeFormat::Pe32Plus => "PE32+",
                        }
                    ));
                    facts.push(format!("SHA-256: {}", digest.as_str()));
                    facts.push("Evidence: Included · Origin: Binary inspection".into());
                    facts.push("Actual runtime use: Unknown".into());
                    facts
                        .push("Configured use: Unknown · Exact component identity: Unknown".into());
                } else {
                    facts.push("Static evidence unavailable for this file.".into());
                    if let Some(issue) = result.issue {
                        facts.push(crate::inspection::file_issue_text(issue));
                    }
                }
                EvidenceRow {
                    id: format!("{}:{}:binary:{}", installation.key, token.0, result.slot),
                    title: format!("Static binary · file {}", result.slot),
                    facts,
                }
            })
            .collect();
        let mut groups: Vec<_> = SetupArea::ALL
            .into_iter()
            .map(|area| GroupView {
                area,
                title: area.title(),
                findings: Vec::new(),
                evidence: Vec::new(),
                gaps: Vec::new(),
            })
            .collect();
        let mut report_wide = Vec::new();
        for (index, gap) in report.coverage.iter().enumerate() {
            let source = known_source(&gap.source);
            let projected = GapView {
                index,
                area: gap.area,
                source: source
                    .unwrap_or("Unmapped source (private label withheld)")
                    .into(),
                issue: gap.issue,
            };
            let owner = source.and_then(|source| gap_owner(gap.area, source));
            if let Some(owner) = owner {
                groups[owner as usize].gaps.push(projected);
            } else {
                report_wide.push(projected);
            }
        }
        let row = |id: &str, title: String, facts| EvidenceRow {
            id: format!("{}:{}:{id}", installation.key, token.0),
            title,
            facts,
        };
        groups[SetupArea::Launcher as usize].evidence.push(row(
            "installation",
            "Discovered installation".into(),
            vec![
                installation.label(),
                "Identity metadata, not proof of runtime use.".into(),
            ],
        ));
        if report.launch_chain.status != collection::ChainStatus::NotCollected {
            groups[SetupArea::Launcher as usize].evidence.push(row(
                "launch-chain",
                "Launch-chain declarations".into(),
                vec![
                    format!("Syntax: {}", code(&report.launch_chain.status)),
                    format!(
                        "Wrappers: {}",
                        report
                            .launch_chain
                            .wrappers
                            .iter()
                            .map(code)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    "Declarations do not establish runtime use.".into(),
                ],
            ));
        }
        for (area, values) in [
            (SetupArea::Game, &report.game_declarations),
            (SetupArea::Launcher, &report.configured_tools),
        ] {
            for (index, (key, value)) in values.iter().enumerate() {
                groups[area as usize].evidence.push(row(&format!("{area:?}:declaration:{index}"), declaration_name(key).into(), vec![format!("Value: {}", setting_value(Some(value))), "Evidence: Configured · Collected declaration, not effective runtime state.".into()]));
            }
        }
        if report.facts.runner.origin != Origin::Unavailable || report.runner_selection.is_some() {
            groups[SetupArea::Runner as usize].evidence.push(row(
                "runner",
                "Runner declaration".into(),
                vec![
                    format!("Family: {}", code(&report.facts.runner.family)),
                    format!(
                        "Version: {}",
                        String::from(report.facts.runner.version.clone())
                    ),
                    format!("Origin: {}", code(&report.facts.runner.origin)),
                    "A version label is not an authenticated revision or runtime selection.".into(),
                ],
            ));
        }
        if let Some(execution) = &report.execution {
            let mut facts = vec![
                format!("Declared platform: {}", code(&execution.platform)),
                format!("Compatibility: {}", code(&execution.compatibility)),
            ];
            if let Some(runtime) = &execution.steam_runtime {
                facts.push(format!(
                    "Runtime declaration: {} · installation found: {}",
                    runtime.runtime.name(),
                    runtime.installation_found
                ));
            }
            groups[SetupArea::Runner as usize].evidence.push(row(
                "execution",
                "Platform and compatibility declarations".into(),
                facts,
            ));
        }
        for (index, setting) in report.settings.iter().enumerate() {
            let (area, title) = match setting.setting {
                SettingId::ProtonUseWined3d => (SetupArea::Runner, "PROTON_USE_WINED3D"),
                SettingId::ProtonVkd3dLowLatency => {
                    (SetupArea::Graphics, "PROTON_VKD3D_LOWLATENCY")
                }
                SettingId::Vkd3dLowLatencyOffset => {
                    (SetupArea::Graphics, "VKD3D_LOW_LATENCY_OFFSET")
                }
            };
            // Never expose a raw rule label; ordinal identity preserves duplicate rules.
            let review = match setting.review_status {
                ReviewStatus::Draft => "Draft — no published action",
                ReviewStatus::SourceVerified => "Rule review: source verified",
            };
            let mut facts = vec![
                review.into(),
                format!("Assessment: {}", code(&setting.assessment)),
                format!(
                    "Configured value: {}",
                    setting_value(setting.configured.value.as_ref())
                ),
                format!(
                    "Origin: {} · Evidence: {}",
                    code(&setting.configured.origin),
                    code(&setting.configured.kind)
                ),
                format!("Recommendation: {}", code(&setting.recommendation)),
            ];
            facts.extend(
                setting
                    .reasons
                    .iter()
                    .map(|reason| crate::reports::reason_text(*reason).into()),
            );
            groups[area as usize].findings.push(row(
                &format!("setting:{index}"),
                title.into(),
                facts,
            ));
        }
        groups[SetupArea::Graphics as usize]
            .evidence
            .extend(binaries.iter().cloned());
        let system = &mut groups[SetupArea::System as usize].evidence;
        if let Some(kernel) = &report.system.kernel {
            system.push(row(
                "kernel",
                "Kernel declaration".into(),
                vec![numeric_version(kernel)],
            ));
        }
        if let Some(session) = &report.system.session {
            system.push(row(
                "session",
                "Collected session declaration".into(),
                vec![
                    match session.as_str() {
                        "wayland" => "Wayland",
                        "x11" => "X11",
                        _ => "Unknown",
                    }
                    .into(),
                    "This is collected system evidence, not the advisor's GDK display backend."
                        .into(),
                ],
            ));
        }
        for (index, gpu) in report.system.gpus.iter().enumerate() {
            system.push(row(
                &format!("gpu:{index}"),
                "Detected graphics device".into(),
                vec![
                    format!("Vendor: {}", code(&gpu.vendor)),
                    "Evidence: Included · Origin: System detection".into(),
                    "The active game GPU and runtime capabilities are unknown.".into(),
                ],
            ));
        }
        for (index, version) in report
            .system
            .vulkan_manifest_api_versions
            .iter()
            .enumerate()
        {
            system.push(row(
                &format!("vulkan:{index}"),
                "Vulkan manifest declaration".into(),
                vec![
                    numeric_version(version),
                    "A manifest declaration is not a runtime capability probe.".into(),
                ],
            ));
        }
        Ok(Self {
            installation,
            token,
            status,
            explanation,
            guard,
            recovery,
            groups,
            report_wide,
            binaries,
            _captured: Box::new(report),
        })
    }
}

fn setting_value(value: Option<&SettingValue>) -> String {
    match value {
        None => "Unspecified — no value collected".into(),
        Some(SettingValue::Unknown) => "Unknown — unsupported value".into(),
        Some(SettingValue::Boolean(value)) => value.to_string(),
        Some(SettingValue::Integer(value)) => value.to_string(),
        Some(SettingValue::CompatFlags(flags)) if flags.is_empty() => "No recognized flags".into(),
        Some(SettingValue::CompatFlags(flags)) => {
            flags.iter().map(code).collect::<Vec<_>>().join(", ")
        }
    }
}
fn numeric_version(value: &str) -> String {
    if value.len() <= 32
        && value.split('.').count() >= 2
        && value
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    {
        value.into()
    } else {
        "Unknown".into()
    }
}
fn declaration_name(key: &str) -> &'static str {
    const KNOWN: &[&str] = &[
        "dxvk.dxgi.maxFrameLatency",
        "dxvk.d3d9.maxFrameLatency",
        "dxvk.dxgi.syncInterval",
        "dxvk.dxgi.maxFrameRate",
        "mangohud.fps_limit",
        "mangohud.vsync",
        "mangohud.gl_vsync",
        "mangohud.launcher_requested",
        "gamemode.launcher_requested",
        "unreal.default.bUseVSync",
        "unreal.default.FrameRateLimit",
        "unreal.saved_windows.bUseVSync",
        "unreal.saved_windows.FrameRateLimit",
        "unreal.saved_windows_no_editor.bUseVSync",
        "unreal.saved_windows_no_editor.FrameRateLimit",
        "unreal.saved_linux.bUseVSync",
        "unreal.saved_linux.FrameRateLimit",
    ];
    KNOWN
        .iter()
        .copied()
        .find(|name| *name == key)
        .unwrap_or("Unmapped declaration (private label withheld)")
}
fn known_source(source: &str) -> Option<&'static str> {
    const KNOWN: &[&str] = &[
        "game_settings",
        "runtime_use",
        "delayed_imports_and_dynamic_loading",
        "partial_process_insight",
        "installation.identity",
        "native_elf_and_script_inspection",
        "real_launch_chains",
        "manual_path_only_saved_facts_not_imported",
        "manual.registry",
        "manual.registration",
        "runner.version",
        "runner.entry_script",
        "runner.compatibilitytool",
        "prefix",
        "binary_search",
        "component_root",
        "component_directory",
        "runtime_display",
        "pci.devices",
        "pci.class",
        "gpu.device",
        "gpu.vendor",
        "gpu.device_id",
        "gpu.driver_version",
        "kernel.release",
        "XDG_SESSION_TYPE",
        "vulkan.icd_manifest",
        "dxvk",
        "goverlay",
        "mangohud.explicit_config",
        "unreal.default",
        "unreal.saved_windows",
        "unreal.saved_windows_no_editor",
        "unreal.saved_linux",
        "selected_configuration",
        "steam.manifest",
        "steam.accounts",
        "steam.launch_options",
        "steam.account_selection",
        "steam.compatibility_mapping",
        "faugus.game",
        "faugus.global",
        "faugus.environment",
        "faugus.launch_arguments",
        "faugus.named_runner_choice",
        "lutris.library_index",
        "lutris.library_membership",
        "lutris.game",
        "lutris.system",
        "lutris.runner",
    ];
    KNOWN.iter().copied().find(|known| *known == source)
}
fn gap_owner(area: Area, source: &str) -> Option<SetupArea> {
    if matches!(
        source,
        "binary_search"
            | "component_root"
            | "component_directory"
            | "runtime_use"
            | "delayed_imports_and_dynamic_loading"
    ) {
        return Some(SetupArea::Graphics);
    }
    match area {
        Area::Discovery => None,
        Area::Game => Some(SetupArea::Game),
        Area::Launcher | Area::Tools => Some(SetupArea::Launcher),
        Area::Runner | Area::Prefix => Some(SetupArea::Runner),
        Area::System => Some(SetupArea::System),
    }
}
pub fn issue_text(issue: CollectionIssue) -> &'static str {
    match issue {
        CollectionIssue::Missing => "Source not present",
        CollectionIssue::Unreadable => "Source could not be read",
        CollectionIssue::UnsafePath => "Source did not meet read-only boundary requirements",
        CollectionIssue::Changed => "Source changed during collection",
        CollectionIssue::TooLarge => "Source exceeds the size limit",
        CollectionIssue::Limit => "Collection limit reached",
        CollectionIssue::SelectionLimit => "File-selection limit reached",
        CollectionIssue::UnsupportedFormat => "Format is outside the supported parser subset",
        CollectionIssue::Cancelled => "Collection stopped by the process guard",
        CollectionIssue::Ambiguous => "Sources are conflicting or ambiguous",
        CollectionIssue::UnknownVersion => "Version could not be established",
        CollectionIssue::UnsupportedChain => "Launch chain could not be fully interpreted",
        CollectionIssue::NotCollected => "Not collected in the current scope",
        CollectionIssue::RuntimeUnknown => "Actual runtime use is unknown",
        CollectionIssue::ComponentIdentityUnknown => {
            "Exact component family or revision is unknown"
        }
        CollectionIssue::LauncherChainsUnverified => {
            "Real launcher startup detection still needs validation"
        }
    }
}

/// Admission stays occupied until terminal delivery, not just until queue removal.
pub struct WorkspaceService {
    requests: mpsc::SyncSender<JobRequest>,
    events: mpsc::Receiver<JobEvent>,
    progress: ProgressSlot,
    busy: bool,
}
pub trait Backend: Send {
    fn discover(
        &mut self,
        observer: &mut collection::AnalysisObserver<'_>,
    ) -> Result<collection::DiscoveryReport, ServiceError>;
    fn assess(
        &mut self,
        key: &str,
        observer: &mut collection::AnalysisObserver<'_>,
    ) -> Result<AutomaticReport, ServiceError>;
}
impl WorkspaceService {
    pub fn with_backend(_backend: impl Backend + 'static) -> Result<Self, ServiceError> {
        Err(ServiceError::Failed)
    }
    pub fn spawn() -> Result<Self, ServiceError> {
        let (requests, receiver) = mpsc::sync_channel(1);
        let (sender, events) = mpsc::sync_channel(1);
        let progress = ProgressSlot::default();
        let publisher = progress.clone();
        thread::Builder::new()
            .name("workspace".into())
            .spawn(move || {
                let mut games: Vec<Game> = Vec::new();
                while let Ok(request) = receiver.recv() {
                    let event = match request {
                        JobRequest::Discover { token } => {
                            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                                let (found, report) =
                                    collection::discover_with_observer(&mut |stage| {
                                        publisher.publish(JobProgress {
                                            token,
                                            key: None,
                                            stage,
                                        });
                                    })
                                    .map_err(|_| ServiceError::Failed)?;
                                let view = DiscoveryView::project(&report);
                                games = found;
                                Ok(view)
                            }))
                            .unwrap_or(Err(ServiceError::Failed));
                            JobEvent::Discovered { token, result }
                        }
                        JobRequest::Assess { token, key } => {
                            let result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                                let game = games
                                    .iter()
                                    .find(|game| game.key == key)
                                    .ok_or(ServiceError::Unavailable)?;
                                let report =
                                    collection::analyze_with_observer(game, &mut |stage| {
                                        publisher.publish(JobProgress {
                                            token,
                                            key: Some(key.clone()),
                                            stage,
                                        });
                                    })
                                    .map_err(|error| {
                                        match error {
                                            "selected installation is unavailable"
                                            | "invalid installation root" => {
                                                ServiceError::Unavailable
                                            }
                                            _ => ServiceError::Failed,
                                        }
                                    })?;
                                if report.game.key != key {
                                    return Err(ServiceError::Failed);
                                }
                                ReportView::project(report, token).map(Box::new)
                            }))
                            .unwrap_or(Err(ServiceError::Failed));
                            JobEvent::Finished { token, key, result }
                        }
                    };
                    // Separate bounded reliable channel: progress cannot occupy it.
                    // There is at most one admitted job until its terminal is drained.
                    if sender.send(event).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| ServiceError::Failed)?;
        Ok(Self {
            requests,
            events,
            progress,
            busy: false,
        })
    }
    pub fn try_submit(&mut self, request: JobRequest) -> Result<(), ServiceError> {
        if self.busy {
            return Err(ServiceError::Busy);
        }
        let _ = self.progress.take();
        self.requests
            .try_send(request)
            .map_err(|_| ServiceError::Failed)?;
        self.busy = true;
        Ok(())
    }
    pub fn try_recv(&mut self) -> Result<Option<JobEvent>, ServiceError> {
        match self.events.try_recv() {
            Ok(event) => {
                self.busy = false;
                let _ = self.progress.take();
                Ok(Some(event))
            }
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => {
                self.busy = false;
                Err(ServiceError::Failed)
            }
        }
    }
    /// Coalesced work events only; stale ownership must still be checked by the view.
    pub fn take_progress(&self) -> Option<JobProgress> {
        let progress = self.progress.take();
        if self.busy { progress } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{collection::*, guard::GuardSummary, model::*};

    fn capture() -> AutomaticReport {
        AutomaticReport {
            schema_version: AutomaticSchemaVersion::V2,
            envelope: AutomaticEnvelope::AutomaticAssessment,
            tool: Tool::Gamesetupadvisor,
            tool_version: crate::VERSION.into(),
            status: AnalysisStatus::Partial,
            game: GameSummary { key: "steam-native-900000001-0123456789ab".into(), title: "Synthetic Observatory Ω".into(), instance: "steam-native".into(), build: None },
            integration: Instance { id: "steam-native".into(), launcher: Launcher::Steam, installation: InstallationKind::Native, policy: IntegrationPolicy::Auto, detected: true, format: "keyvalues".into() },
            level1_while_running: RunningPolicy::Block,
            guard: GuardSummary { state: GuardState::Completed, reason: None, transitions: Vec::new(), partial_insight_processes: 0, poll_ms: 100, stale_ms: 250, maximum_scan_ms: 1 },
            facts: LaunchProfile::default(), launch_chain: LaunchChain::default(), runner_selection: None,
            execution: None, setting_sources: Default::default(), system: System::default(),
            configured_tools: Default::default(), game_declarations: Default::default(),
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

    #[test]
    fn five_groups_remain_ordered_without_findings() {
        let view = ReportView::project(capture(), AttemptToken(7)).unwrap();
        assert_eq!(
            view.groups.iter().map(|g| g.title).collect::<Vec<_>>(),
            [
                "Game settings",
                "Launcher",
                "Runner / compatibility",
                "Graphics components",
                "System / display"
            ],
            "five setup areas must exist even with zero findings"
        );
        assert!(view.groups.iter().all(|g| g.findings.is_empty()));
        assert_eq!(view.status, "Partial result");
        assert_eq!(view.guard, "Guard: Monitoring completed");
        // No test invokes live discovery: exercise admission with owned channels only.
        let (requests, receiver) = mpsc::sync_channel(1);
        let (sender, events) = mpsc::sync_channel(1);
        let mut service = WorkspaceService {
            requests,
            events,
            progress: ProgressSlot::default(),
            busy: false,
        };
        service
            .try_submit(JobRequest::Discover {
                token: AttemptToken(1),
            })
            .unwrap();
        receiver.try_recv().unwrap();
        assert_eq!(
            service.try_submit(JobRequest::Discover {
                token: AttemptToken(2)
            }),
            Err(ServiceError::Busy)
        );
        sender
            .try_send(JobEvent::Discovered {
                token: AttemptToken(1),
                result: Err(ServiceError::Failed),
            })
            .ok()
            .unwrap();
        assert!(service.try_recv().unwrap().is_some());
        assert!(
            service
                .try_submit(JobRequest::Discover {
                    token: AttemptToken(2)
                })
                .is_ok()
        );
    }

    #[test]
    fn every_gap_has_exactly_one_visible_owner() {
        let mut report = capture();
        let sources = [
            (Area::Game, "game_settings"),
            (Area::Launcher, "real_launch_chains"),
            (Area::Runner, "runner.version"),
            (Area::Prefix, "prefix"),
            (Area::Game, "binary_search"),
            (Area::System, "runtime_display"),
            (Area::Tools, "dxvk"),
            (Area::Discovery, "manual.registry"),
            (Area::Game, "unmapped.future.source"),
        ];
        report.coverage = sources
            .iter()
            .map(|(area, source)| Gap {
                area: *area,
                source: (*source).into(),
                issue: CollectionIssue::NotCollected,
            })
            .collect();
        let view = ReportView::project(report, AttemptToken(7)).unwrap();
        let gaps: Vec<_> = view
            .groups
            .iter()
            .flat_map(|g| &g.gaps)
            .chain(&view.report_wide)
            .collect();
        assert_eq!(
            gaps.len(),
            sources.len(),
            "every original gap must be visible exactly once"
        );
        for (index, (area, _)) in sources.iter().enumerate() {
            let matches: Vec<_> = gaps.iter().filter(|g| g.index == index).collect();
            assert_eq!(matches.len(), 1);
            assert_eq!(matches[0].area, *area);
            assert_eq!(matches[0].issue, CollectionIssue::NotCollected);
            assert!(!matches[0].source.is_empty());
        }
        assert!(
            view.report_wide
                .iter()
                .any(|g| g.index == 8 && g.source.contains("Unmapped source"))
        );
        assert!(
            view.groups
                .iter()
                .find(|g| g.title == "Graphics components")
                .unwrap()
                .gaps
                .iter()
                .any(|g| g.index == 4)
        );
    }

    #[test]
    fn display_omits_private_labels_and_projection_preserves_capture() {
        let secret = "/PRIVATE-INSTALL/SYNTHETIC_SECRET_DO_NOT_EXPORT";
        let mut report = capture();
        report.game.title = secret.into();
        report.integration.format = secret.into();
        report.coverage.push(Gap {
            area: Area::Game,
            source: secret.into(),
            issue: CollectionIssue::Unreadable,
        });
        report.facts.runner.version = crate::versions::VersionLabel::new(secret).unwrap();
        report
            .configured_tools
            .insert(secret.into(), SettingValue::Boolean(true));
        report.system.session = Some(secret.into());
        let before = serde_json::to_vec(&report).unwrap();
        let view = ReportView::project(report, AttemptToken(8)).unwrap();
        assert_eq!(serde_json::to_vec(&view._captured).unwrap(), before);
        assert_eq!(view.installation.title, "Unnamed game");
        let visible = format!(
            "{:?}{:?}{:?}{:?}",
            view.installation, view.groups, view.report_wide, view.binaries
        );
        assert!(!visible.contains("PRIVATE-INSTALL") && !visible.contains("SYNTHETIC_SECRET"));
        assert_eq!(
            view.report_wide.len(),
            1,
            "unknown private source must remain a visible safe diagnostic"
        );
        assert_eq!(setting_value(None), "Unspecified — no value collected");
        assert_eq!(
            setting_value(Some(&SettingValue::Unknown)),
            "Unknown — unsupported value"
        );
        assert_eq!(setting_value(Some(&SettingValue::Boolean(false))), "false");
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    fn event(stage: AnalysisStage) -> JobProgress {
        JobProgress {
            token: AttemptToken(7),
            key: Some("steam-native-900000001-0123456789ab".into()),
            stage,
        }
    }

    #[test]
    fn progress_is_coalesced_nonblocking_and_terminal_is_independent() {
        let slot = ProgressSlot::default();
        for _ in 0..1000 {
            slot.publish(event(AnalysisStage::CollectingEvidence));
        }
        slot.publish(event(AnalysisStage::AssessingResults));
        assert_eq!(slot.take(), Some(event(AnalysisStage::AssessingResults)));
        assert!(slot.take().is_none());

        let held = slot.0.lock().unwrap();
        assert!(slot.take().is_none(), "UI drain must also be nonblocking");
        let publisher = slot.clone();
        let (terminal, receiver) = mpsc::sync_channel(1);
        let worker = thread::spawn(move || {
            publisher.publish(event(AnalysisStage::CollectingEvidence));
            terminal
                .send(JobEvent::Finished {
                    token: AttemptToken(7),
                    key: event(AnalysisStage::CheckingGame).key.unwrap(),
                    result: Err(ServiceError::Failed),
                })
                .ok()
                .unwrap();
        });
        assert!(matches!(
            receiver.recv_timeout(Duration::from_secs(1)),
            Ok(JobEvent::Finished {
                token: AttemptToken(7),
                ..
            })
        ));
        drop(held);
        worker.join().unwrap();
    }

    #[test]
    fn elapsed_and_stage_are_event_driven_and_freeze_on_terminal_delivery() {
        let now = Instant::now();
        let mut progress =
            AttemptProgress::new(AttemptToken(7), event(AnalysisStage::CheckingGame).key, now);
        assert_eq!(progress.stage_label(), "Starting assessment…");
        assert!(progress.tick(now + Duration::from_millis(999)).is_none());
        assert_eq!(
            progress.tick(now + Duration::from_secs(1)),
            Some("Elapsed 00:01".into())
        );
        assert!(progress.tick(now + Duration::from_millis(1999)).is_none());
        assert_eq!(
            progress.stage_label(),
            "Starting assessment…",
            "a clock cannot invent a stage"
        );
        let mut stale = event(AnalysisStage::CollectingEvidence);
        stale.token = AttemptToken(6);
        assert!(!progress.apply(stale));
        let mut foreign = event(AnalysisStage::CollectingEvidence);
        foreign.key = Some("another-full-key".into());
        assert!(!progress.apply(foreign));
        assert!(progress.apply(event(AnalysisStage::CheckingGame)));
        assert_eq!(progress.stage_label(), "Checking game…");
        assert_eq!(
            progress.tick(now + Duration::from_secs(3601)),
            Some("Elapsed 01:00:01".into())
        );
        assert_eq!(progress.stage_label(), "Checking game…");
        assert_eq!(
            progress.finish(now + Duration::from_secs(3602)),
            "Elapsed 01:00:02"
        );
        assert!(progress.tick(now + Duration::from_secs(4000)).is_none());
        assert_eq!(
            progress.finish(now + Duration::from_secs(5000)),
            "Elapsed 01:00:02"
        );
        assert!(!progress.apply(event(AnalysisStage::AssessingResults)));
    }

    #[test]
    fn all_stage_labels_and_terminal_clock_rate_are_exact() {
        let now = Instant::now();
        let mut progress =
            AttemptProgress::new(AttemptToken(7), event(AnalysisStage::CheckingGame).key, now);
        for (stage, text) in [
            (
                AnalysisStage::CheckingInstallation,
                "Checking installation…",
            ),
            (AnalysisStage::CheckingGame, "Checking game…"),
            (AnalysisStage::CollectingEvidence, "Collecting evidence…"),
            (AnalysisStage::AssessingResults, "Assessing results…"),
        ] {
            assert!(progress.apply(event(stage)));
            assert_eq!(progress.stage_label(), text);
        }
        assert_eq!(
            progress.tick(now + Duration::from_millis(1050)),
            Some("Elapsed 00:01".into())
        );
        assert_eq!(
            progress.finish(now + Duration::from_millis(2020)),
            "Elapsed 00:01",
            "terminal delivery must not bypass the one-second display rate"
        );
        assert!(progress.tick(now + Duration::from_secs(3)).is_none());
        let mut discovery = AttemptProgress::new(AttemptToken(8), None, now);
        assert_eq!(discovery.stage_label(), "Starting discovery…");
        assert!(discovery.apply(JobProgress {
            token: AttemptToken(8),
            key: None,
            stage: AnalysisStage::DiscoveringGames
        }));
        assert_eq!(discovery.stage_label(), "Discovering games…");
    }

    #[test]
    fn service_delivers_terminal_with_full_or_locked_progress_and_discards_late_stage() {
        let (requests, receiver) = mpsc::sync_channel(1);
        let (sender, events) = mpsc::sync_channel(1);
        let slot = ProgressSlot::default();
        let mut service = WorkspaceService {
            requests,
            events,
            progress: slot.clone(),
            busy: false,
        };
        service
            .try_submit(JobRequest::Assess {
                token: AttemptToken(7),
                key: event(AnalysisStage::CheckingGame).key.unwrap(),
            })
            .unwrap();
        receiver.try_recv().unwrap();
        slot.publish(event(AnalysisStage::CollectingEvidence));
        assert_eq!(
            service.take_progress(),
            Some(event(AnalysisStage::CollectingEvidence))
        );
        slot.publish(event(AnalysisStage::AssessingResults));
        let held = slot.0.lock().unwrap();
        let publisher = slot.clone();
        let worker = thread::spawn(move || {
            publisher.publish(event(AnalysisStage::AssessingResults));
            sender
                .send(JobEvent::Finished {
                    token: AttemptToken(7),
                    key: event(AnalysisStage::CheckingGame).key.unwrap(),
                    result: Err(ServiceError::Failed),
                })
                .ok()
                .unwrap();
        });
        let started = Instant::now();
        loop {
            if let Some(event) = service.try_recv().unwrap() {
                assert!(matches!(
                    event,
                    JobEvent::Finished {
                        token: AttemptToken(7),
                        result: Err(ServiceError::Failed),
                        ..
                    }
                ));
                break;
            }
            assert!(
                started.elapsed() < Duration::from_secs(1),
                "terminal held behind progress"
            );
            thread::yield_now();
        }
        assert!(!service.busy);
        drop(held);
        worker.join().unwrap();
        assert!(
            service.take_progress().is_none(),
            "terminal cannot be followed by a stale stage"
        );
    }
}
