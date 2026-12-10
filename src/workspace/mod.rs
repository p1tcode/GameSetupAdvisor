//! Toolkit-independent, single-operation desktop service and safe display projection.
//! Private game handles never leave the worker; captured reports are not widget text.
mod cards;
mod graphics;
pub mod history;
mod jobs;
pub mod launch_builder;
mod launcher;
pub mod links;
mod proton;
mod recheck;
pub use cards::{CardSummary, ControlView};
pub use launch_builder::{ProfileAction, ProfileItem, ProfileScopeAdvice, SuggestedLaunch};
pub use links::{WorkspaceLinks, build_links};
pub use recheck::RecheckStatus;
mod overview;
pub use overview::{
    BinaryComponentDiagnostic, ComponentSummary, DiagnosticsOverview, GameDiagnostics,
    GpuDiagnostic, HostWrappersDiagnostic, RunnerDiagnostics, SessionCoverage,
    SettingsSummaryDiagnostic, SystemDiagnostics,
};
mod session;
mod settings;
use crate::{
    collection::{
        self, AnalysisStage, Area, AutomaticReport, CollectionIssue, GameSummary, InstallationKind,
        Instance, Launcher,
    },
    guard::{GuardReason, GuardState},
    inspection::PeFormat,
    model::{AnalysisStatus, Origin, ReviewStatus, SettingId, SettingValue},
    reports::code,
};
pub use jobs::{Backend, JobEvent, JobRequest, ProductionBackend, ServiceError, WorkspaceService};
pub use session::{
    AttemptOutcome, AttemptRecord, BatchAssess, BatchProgress, BatchStep, BatchSummary,
    BatchTarget, DiscoveryState, InstallationSession, ResultAnchor, SessionIntent, ViewAnchor,
    ViewedResult, WorkspaceSession,
};
#[cfg(test)]
pub(crate) use settings::tests::{
    gamescope_example, goverlay_profile_example, overlap_example, pacing_example,
};
#[cfg(all(test, feature = "desktop"))]
pub(crate) use settings::tests::{
    launch_assignment_example, priority_examples, session_log_example,
};
pub use settings::{
    DraftPreview, FindingPriority, FindingState, ManualSteps, SettingView, SuggestedChange,
};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
#[derive(Clone)]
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
            || self
                .stage
                .is_some_and(|stage| stage_order(event.stage) <= stage_order(stage))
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
    pub fn stage(&self) -> Option<AnalysisStage> {
        self.stage
    }
    pub fn elapsed_label(&self) -> String {
        elapsed_text(
            self.finished
                .unwrap_or_else(|| self.last_tick.saturating_duration_since(self.started)),
        )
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

fn stage_order(stage: AnalysisStage) -> u8 {
    match stage {
        AnalysisStage::DiscoveringGames => 0,
        AnalysisStage::CheckingInstallation => 1,
        AnalysisStage::CheckingGame => 2,
        AnalysisStage::CollectingEvidence => 3,
        AnalysisStage::AssessingResults => 4,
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
pub struct InstallationView {
    pub key: String,
    pub title: String,
    pub launcher: &'static str,
    pub kind: &'static str,
    pub manual_profile: Option<String>,
    #[cfg(feature = "desktop")]
    pub(crate) cover: Option<collection::artwork::CoverSource>,
}
impl InstallationView {
    pub fn from_summary(game: &GameSummary, instance: &Instance) -> Option<Self> {
        let prefix = instance_prefix(instance)?;
        if game.instance != instance.id {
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
        let mut title = collection::title(&game.title);
        let mut manual_profile = None;
        if instance.launcher == Launcher::Manual
            && let Some((id, profile)) = title.strip_suffix(')').and_then(|s| s.split_once(" ("))
            && crate::model::GameId::try_from(id.to_owned()).is_ok()
            && crate::model::GameId::try_from(profile.to_owned()).is_ok()
        {
            manual_profile = Some(readable_id(profile));
            title = readable_id(id);
        }
        Some(Self {
            key: game.key.clone(),
            title,
            launcher: launcher_label(instance.launcher),
            kind: installation_label(instance.installation),
            manual_profile,
            #[cfg(feature = "desktop")]
            cover: None,
        })
    }
    pub fn is_manual(&self) -> bool {
        self.kind == "Manual"
    }
    pub fn subtitle(&self) -> String {
        if self.is_manual() {
            self.manual_profile.as_ref().map_or_else(
                || "Saved manual registration".into(),
                |profile| format!("Saved manual profile · {profile}"),
            )
        } else if self.kind == "Flatpak" {
            format!("{} (Flatpak)", self.launcher)
        } else {
            self.launcher.into()
        }
    }
    pub fn label(&self) -> String {
        let source = if self.kind == "Native" {
            format!("{} (native launcher)", self.launcher)
        } else {
            self.subtitle()
        };
        format!("{} · {source} · {}", self.title, self.key)
    }
    pub fn assess_description(&self) -> String {
        format!(
            "Assess {}, {}, installation {}",
            self.title, self.launcher, self.key
        )
    }
    pub fn retry_description(&self) -> String {
        format!(
            "Retry assessment for {}, installation {}",
            self.title, self.key
        )
    }
    pub fn steam_app_id(&self) -> Option<u32> {
        if self.launcher != "Steam" {
            return None;
        }
        let tail = self
            .key
            .strip_prefix("steam-native-")
            .or_else(|| self.key.strip_prefix("steam-flatpak-"))?;
        let (app_id, _) = tail.split_once('-')?;
        app_id.parse::<u32>().ok().filter(|&id| id > 0)
    }
    pub fn links(&self) -> WorkspaceLinks {
        links::build_links(self.steam_app_id(), &self.title)
    }
}
fn readable_id(id: &str) -> String {
    id.split(['-', '_'])
        .filter(|word| !word.is_empty())
        .map(|word| format!("{}{}", word[..1].to_ascii_uppercase(), &word[1..]))
        .collect::<Vec<_>>()
        .join(" ")
}
fn instance_prefix(instance: &Instance) -> Option<&'static str> {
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
    (instance.id == prefix).then_some(prefix)
}
pub(crate) fn launcher_label(launcher: Launcher) -> &'static str {
    match launcher {
        Launcher::Steam => "Steam",
        Launcher::Faugus => "Faugus",
        Launcher::Lutris => "Lutris",
        Launcher::Heroic => "Heroic",
        Launcher::Manual => "Manual",
    }
}
fn installation_label(kind: InstallationKind) -> &'static str {
    match kind {
        InstallationKind::Native => "Native",
        InstallationKind::Flatpak => "Flatpak",
        InstallationKind::Manual => "Manual",
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiscoveryView {
    pub installations: Vec<InstallationView>,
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
impl IntegrationView {
    pub fn policy_label(&self) -> &'static str {
        match self.policy {
            collection::IntegrationPolicy::Auto => "Auto",
            collection::IntegrationPolicy::Enabled => "Enabled",
            collection::IntegrationPolicy::Disabled => "Disabled",
        }
    }
    pub fn detection_label(&self) -> &'static str {
        if self.policy == collection::IntegrationPolicy::Disabled {
            "Not checked (disabled)"
        } else if self.detected {
            "Detected"
        } else {
            "Not detected"
        }
    }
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
        let gaps = report
            .coverage
            .iter()
            .enumerate()
            .map(|(index, gap)| GapView {
                index,
                area: gap.area,
                issue: gap.issue,
                source: discovery_source(&gap.source)
                    .unwrap_or("Unmapped source (private label withheld)")
                    .into(),
            })
            .collect();
        let integrations = report
            .instances
            .iter()
            .map(|instance| {
                let label = if instance_prefix(instance).is_some() {
                    format!(
                        "{} · {}",
                        launcher_label(instance.launcher),
                        installation_label(instance.installation)
                    )
                } else {
                    "Unmapped integration (private label withheld)".into()
                };
                IntegrationView {
                    label,
                    policy: instance.policy,
                    detected: instance.detected,
                }
            })
            .collect();
        let withheld_installations = report.games.len() - installations.len();
        Self {
            installations,
            gaps,
            integrations,
            excluded_support_tools: report.support_tools.len(),
            withheld_installations,
        }
    }
}
fn discovery_source(source: &str) -> Option<&'static str> {
    const SOURCES: &[&str] = &[
        "game_index",
        "steam.library",
        "steam.libraries",
        "steam.manifests",
        "steam.application_types",
        "lutris.library_index_unavailable_config_fallback",
        "lutris.library_game_configuration",
    ];
    collection::INSTANCE_IDS
        .iter()
        .copied()
        .chain(SOURCES.iter().copied())
        .find(|known| *known == source)
        .or_else(|| known_source(source))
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
#[derive(Clone, Debug, PartialEq, Eq)]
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
    pub explanation: String,
    pub guard: &'static str,
    pub recovery: Option<&'static str>,
    pub groups: Vec<GroupView>,
    pub report_wide: Vec<GapView>,
    pub binaries: Vec<EvidenceRow>,
    pub settings: Vec<SettingView>,
    pub components: Vec<ComponentSummary>,
    pub frame_limits: Vec<collection::frame_limits::Limit>,
    pub frame_goal: collection::frame_limits::Goal,
    pub session_coverage: Option<SessionCoverage>,
    pub suggested_launch: Option<SuggestedLaunch>,
    pub diagnostics: DiagnosticsOverview,
    pub links: WorkspaceLinks,
    pub local_protonfixes: Vec<collection::LocalProtonfix>,
    // Kept for same-capture parity and later drill-down, never passed as widget input.
    _captured: Box<AutomaticReport>,
}
impl ReportView {
    /// A usable envelope is a successfully projected full-key report, not a count
    /// of findings or gaps. Contradictory terminal guard reasons cannot finalize.
    pub fn finalizable(&self) -> bool {
        finalizable(&self._captured)
    }

    /// Returns `true` when the captured launch chain includes GOverlay's `bgmod` wrapper.
    pub fn goverlay_wrapper_active(&self) -> bool {
        self._captured
            .launch_chain
            .wrappers
            .contains(&collection::Wrapper::Goverlay)
    }

    /// Returns detected anti-cheat mod/proxy conflict details when assessment finalized.
    pub fn mod_hygiene(&self) -> Option<&collection::ModHygieneReport> {
        self._captured
            .mod_hygiene
            .as_ref()
            .filter(|h| h.conflict_detected && self.finalizable())
    }

    /// Returns a typed `GsaGamescopeConfig` imported from an outer Steam `gamescope`
    /// invocation when present in the captured launch chain (never from GSA's own profile).
    pub fn external_steam_gamescope(&self) -> Option<crate::gamescope_profile::GsaGamescopeConfig> {
        self._captured
            .launch_chain
            .gamescope
            .iter()
            .find(|inv| inv.source == "steam.launch_options")
            .map(crate::gamescope_profile::GsaGamescopeConfig::from_invocation)
    }

    /// Returns the active GOverlay profile scope when a single `bgmod` profile was captured.
    pub fn goverlay_active_scope(&self) -> Option<collection::environment::GoverlayScope> {
        if self.goverlay_wrapper_active() && self._captured.goverlay_profiles.len() == 1 {
            Some(self._captured.goverlay_profiles[0].scope)
        } else {
            None
        }
    }

    pub fn suggested_changes(&self) -> impl Iterator<Item = &SettingView> {
        self.settings.iter().filter(|s| {
            self.finalizable() && s.state != FindingState::Keep && s.reviewed_change().is_some()
        })
    }

    pub fn game_subtitle(&self) -> String {
        use collection::{CompatibilityKind, LaunchPlatform};
        let launcher = self.installation.subtitle();
        let Some(execution) = self
            ._captured
            .execution
            .as_ref()
            .filter(|_| self.finalizable() && !self.installation.is_manual())
        else {
            return launcher;
        };
        let platform = match execution.platform {
            LaunchPlatform::NativeLinux => "Native Linux game",
            LaunchPlatform::Windows
                if self._captured.integration.launcher == Launcher::Lutris
                    && execution.compatibility == CompatibilityKind::WindowsCompatibility
                    && matches!(
                        execution.source.as_deref(),
                        Some("lutris.library.runner" | "lutris.game.runner")
                    ) =>
            {
                "Windows via Wine"
            }
            LaunchPlatform::Windows => "Windows game",
            LaunchPlatform::Unknown => return launcher,
        };
        format!("{launcher} · {platform}")
    }

    pub fn unmatched_advice_summary(&self) -> &'static str {
        self.unmatched_advice().1
    }

    pub(crate) fn unmatched_advice(&self) -> (&'static str, &'static str) {
        use collection::LaunchPlatform;
        const NO_MATCH: &str = "No matching recommendation";
        let report = &self._captured;
        if report.integration.launcher == Launcher::Lutris {
            use collection::{graphics_config::Key, launcher_config};
            let detail = if report.integration.installation != InstallationKind::Native {
                "The GPU selection check currently covers the native Lutris launcher. Open Settings for the values collected here."
            } else if !launcher_config::indexed_lutris_profile(report)
                || !launcher_config::saved_order_known(report)
                || report
                    .graphics_configuration
                    .iter()
                    .any(|d| d.issue.is_some())
            {
                "GSA could not verify the Lutris profiles for this GPU selection check. Open Evidence for the collection details."
            } else if report
                .graphics_configuration
                .iter()
                .any(|d| matches!(d.key, Key::DriPrime | Key::MesaDevice))
            {
                "Open Settings to see the saved Mesa GPU selection and where it comes from."
            } else if report
                .launcher_configuration
                .as_ref()
                .and_then(|p| p.wine.as_ref())
                .is_some_and(|wine| wine.layout == collection::lutris_wine::Layout::Proton)
                && report
                    .runner_selection
                    .as_ref()
                    .is_some_and(|s| s.installation_found)
            {
                if report
                    .proton_configuration
                    .iter()
                    .any(|d| d.key == collection::proton_config::Key::UseWined3d)
                {
                    "A Proton installation matches the Lutris selection. Open Settings to see the WineD3D request and any saved DXVK choice."
                } else {
                    return (
                        "No renderer or GPU change suggested",
                        "A Proton installation matches the Lutris selection. The profiles read for this game leave PROTON_USE_WINED3D, DRI_PRIME and MESA_VK_DEVICE_SELECT unset.",
                    );
                }
            } else {
                return (
                    "No GPU selection change suggested",
                    "The saved Lutris profiles leave DRI_PRIME and MESA_VK_DEVICE_SELECT unset for this game.",
                );
            };
            return (NO_MATCH, detail);
        }
        if report.integration.launcher != Launcher::Steam {
            return (
                NO_MATCH,
                "None of the reviewed checks for this setup matched the saved launcher settings. Open Evidence for collection details.",
            );
        }
        let detail = match report
            .execution
            .as_ref()
            .map(|e| e.platform)
            .unwrap_or_default()
        {
            LaunchPlatform::NativeLinux => {
                "Steam selects the native Linux version. None of the reviewed checks for this setup matched its saved settings."
            }
            LaunchPlatform::Unknown => {
                "GSA could not confirm whether Steam selects the Windows or Linux version. Open Evidence for the launch details."
            }
            LaunchPlatform::Windows
                if !collection::environment::selected_steam_sources_read(report) =>
            {
                "GSA needs a complete view of the selected launch options for its Proton default checks. Open Evidence for collection details."
            }
            LaunchPlatform::Windows if collection::proton_defaults_source(report).is_none() => {
                "GSA could not match the selected Proton script to a reviewed build. Open Evidence for the runner details."
            }
            LaunchPlatform::Windows => {
                "None of the reviewed recommendations matched the settings GSA could verify for this game."
            }
        };
        (NO_MATCH, detail)
    }
    pub fn analysis_status(&self) -> AnalysisStatus {
        self._captured.status
    }
    pub fn guard_state(&self) -> GuardState {
        self._captured.guard.state
    }
    pub fn guard_reason(&self) -> Option<GuardReason> {
        self._captured.guard.reason
    }
    pub fn insight_detail(&self) -> Option<String> {
        self._captured
            .guard
            .insight
            .filter(|_| self.guard_reason() == Some(GuardReason::MissingInsight))
            .map(|detail| detail.text())
    }
    pub fn consistent(&self) -> bool {
        match self.analysis_status() {
            AnalysisStatus::Completed | AnalysisStatus::Partial => self.finalizable(),
            AnalysisStatus::Blocked => self.guard_state() == GuardState::Blocked,
            AnalysisStatus::Aborted => self.guard_state() == GuardState::Aborted,
            AnalysisStatus::Failed => self.guard_state() == GuardState::Failed,
        }
    }
    fn installation_unavailable(&self) -> bool {
        self._captured.guard.reason == Some(GuardReason::InvalidTarget)
    }
    pub fn project(report: AutomaticReport, token: AttemptToken) -> Result<Self, ServiceError> {
        let installation = InstallationView::from_summary(&report.game, &report.integration)
            .ok_or(ServiceError::Unavailable)?;
        let (status, explanation) = match report.status {
            AnalysisStatus::Partial | AnalysisStatus::Completed if !finalizable(&report) => (
                "Assessment incomplete",
                "Collection did not finish successfully. Saved values may be available, but setup verification and advice are withheld. Review the collection reason before retrying.",
            ),
            AnalysisStatus::Partial => (
                "Partial result",
                "Collection finished. Some checks are unavailable; collected settings and supported guidance are shown.",
            ),
            AnalysisStatus::Completed => (
                "Assessment finished",
                "This result contains the assessment returned for this installation. Review its evidence and limits.",
            ),
            AnalysisStatus::Blocked => ("Assessment blocked", "Collection could not start safely."),
            AnalysisStatus::Aborted => (
                "Assessment aborted",
                "Collection stopped before it could finish safely. Advice from this attempt is withheld. Review the available evidence, then choose Retry.",
            ),
            AnalysisStatus::Failed => (
                "Assessment failed",
                "The assessment could not finish. Choose Retry. If it fails again, restart the application.",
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
        let recovery = assessment_recovery(&report);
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
                if key.starts_with("launch.misplaced.") {
                    continue;
                }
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
            if execution.source.as_deref() == Some("lutris.library.runner") {
                facts.push(format!(
                    "Selected in the installed Lutris library entry: {}.",
                    if execution.platform == collection::LaunchPlatform::Windows {
                        "Windows via Wine"
                    } else {
                        "native Linux"
                    }
                ));
            }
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
            let key = collection::environment::setting_key(setting.setting);
            let unset = setting.configured.value.is_none()
                && collection::environment::unset_in_selected_sources(&report, key);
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
                format!("Check: {}", collection::environment::check_label(setting)),
                format!("Option: {}", collection::environment::name(key)),
                review.into(),
                format!("Assessment: {}", code(&setting.assessment)),
                format!(
                    "Configured value: {}",
                    if collection::unresolved_launch_setting(&report, setting) {
                        "Not resolved — launch options could not be interpreted".into()
                    } else if unset {
                        format!(
                            "{} in collected sources",
                            collection::environment::unset_label(&report, key)
                        )
                    } else {
                        setting_value(setting.configured.value.as_ref())
                    }
                ),
                if unset {
                    "Collection: Selected configuration read · No enabled override found".into()
                } else {
                    format!(
                        "Origin: {} · Evidence: {}",
                        code(&setting.configured.origin),
                        code(&setting.configured.kind)
                    )
                },
                if finalizable(&report) {
                    format!("Recommendation: {}", code(&setting.recommendation))
                } else {
                    "Advice from this attempt is withheld.".into()
                },
            ];
            if !finalizable(&report) {
                facts.insert(0, incomplete_detail(&report));
            }
            if unset {
                facts.push(collection::environment::unset_detail(&report).into());
            }
            for profile in &report.goverlay_profiles {
                facts.extend(profile.facts(Some(key)));
            }
            if collection::unresolved_launch_setting(&report, setting) {
                facts.push("The launch environment is unresolved. Saved declarations below do not establish runtime use. Recommendation review is a separate step.".into());
                for (source, value) in collection::environment::declarations(
                    &report,
                    collection::environment::setting_key(setting.setting),
                ) {
                    facts.push(format!(
                        "Saved declaration from {}: {}",
                        source.label(),
                        collection::environment::value(value)
                    ));
                }
            } else {
                let source = report.setting_sources.get(&key).map(String::as_str);
                if let Some(source) = source.and_then(|source| match source {
                    "steam.launch_options" => Some("Steam launch options"),
                    "goverlay.selected_config" => Some("GOverlay selected config"),
                    "faugus.environment" => Some("Faugus environment"),
                    "faugus.launch_arguments" => Some("Faugus launch arguments"),
                    "lutris.game" => Some("Lutris game configuration"),
                    "lutris.system" => Some("Lutris system configuration"),
                    _ => None,
                }) {
                    facts.push(format!("Collected from: {source}. Saved configuration does not establish runtime use."));
                }
            }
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
        for (index, gpu) in collection::graphics_config::inventory(&report)
            .into_iter()
            .enumerate()
        {
            system.push(row(&format!("gpu:{index}"), gpu.title, gpu.facts));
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
        let settings = settings::project(&report, &installation, token, &groups);
        let components = overview::components(&report, &installation, token);
        let frame_limits = if finalizable(&report) {
            collection::frame_limits::limits(&report)
        } else {
            Vec::new()
        };
        let session_coverage = overview::session(&report, &installation, token);
        let suggested_launch = launch_builder::build(&report);
        let diagnostics = overview::diagnostics(&report, &settings);
        let steam_app_id = report
            .advice_context
            .as_ref()
            .and_then(|c| c.steam_app_id)
            .filter(|&id| id > 0)
            .or_else(|| installation.steam_app_id());
        let links = links::build_links(steam_app_id, &installation.title);
        let local_protonfixes = diagnostics.runner.local_protonfixes.clone();
        Ok(Self {
            installation,
            token,
            status,
            explanation: report
                .partial_summary()
                .unwrap_or_else(|| explanation.into()),
            guard,
            recovery,
            groups,
            report_wide,
            binaries,
            settings,
            components,
            frame_limits,
            frame_goal: collection::frame_limits::Goal::from_report(&report),
            session_coverage,
            suggested_launch,
            diagnostics,
            links,
            local_protonfixes,
            _captured: Box::new(report),
        })
    }
}

fn finalizable(report: &AutomaticReport) -> bool {
    matches!(
        report.status,
        AnalysisStatus::Partial | AnalysisStatus::Completed
    ) && report.guard.state == GuardState::Completed
        && report.guard.reason.is_none()
}

fn assessment_recovery(report: &AutomaticReport) -> Option<&'static str> {
    report.guard.reason.map(|reason| match reason {
        GuardReason::TargetRunning if report.status == AnalysisStatus::Blocked && report.guard.state == GuardState::Blocked => "The selected game is running. Close the game, then choose Retry.",
        GuardReason::TargetRunning => "A game process was detected during collection. Close the game, then choose Retry. Advice from this attempt is withheld.",
        GuardReason::MissingInsight => "A process could not be read consistently, so collection stopped. Choose Retry; if it repeats, copy Assessment details.",
        GuardReason::HostVisibility => "Collection is unavailable in this launch environment. Open the installed application directly as your normal user, outside a container, then choose Retry.",
        GuardReason::MonitorStale => "Game monitoring stopped updating, so collection stopped. Choose Retry to start a new guarded attempt. Advice from this attempt is withheld.",
        GuardReason::InvalidTarget => "The selected installation could not be validated. Choose Refresh library and select it again.",
    })
}

/// An interrupted capture can retain a saved value without verifying its setup.
/// Keep this explanation beside the value and in copies, not only at page top.
fn incomplete_context(report: &AutomaticReport) -> (&'static str, &'static str) {
    match report.guard.reason {
        Some(GuardReason::TargetRunning) => (
            "Verification stopped · game detected",
            "Close the game, then choose Retry.",
        ),
        Some(GuardReason::MissingInsight) => (
            "Verification stopped · process visibility incomplete",
            "Retry; if it repeats, copy Assessment details.",
        ),
        Some(GuardReason::HostVisibility) => (
            "Verification unavailable in this launch environment",
            "Open the installed GSA directly, then choose Retry.",
        ),
        Some(GuardReason::MonitorStale) => (
            "Verification stopped · game monitoring timed out",
            "Retry the assessment.",
        ),
        Some(GuardReason::InvalidTarget) => (
            "Verification unavailable · installation not validated",
            "Refresh the library and select this installation again.",
        ),
        None => (
            "Verification unavailable · assessment unfinished",
            "Retry; if it repeats, copy Assessment details.",
        ),
    }
}

fn incomplete_detail(report: &AutomaticReport) -> String {
    let (summary, next) = incomplete_context(report);
    let mut text = format!(
        "Setup verification unavailable: {summary}.\nAssessment: {} · Collection guard: {} · Reason: {}.\n{}\nAny saved value below was read during this unfinished attempt. Completed setup verification and recommendations are unavailable. Do not change the option just to resolve this collection issue.",
        code(&report.status),
        code(&report.guard.state),
        report
            .guard
            .reason
            .as_ref()
            .map_or_else(|| "not recorded".into(), code),
        assessment_recovery(report).unwrap_or(next),
    );
    if report.guard.reason == Some(GuardReason::MissingInsight)
        && let Some(detail) = report.guard.insight
    {
        text.push('\n');
        text.push_str(&detail.text());
    }
    text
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
        "gamescope.launcher_requested",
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
        "launch.assignment_after_wrapper",
        "launch.literal_syntax",
        "launch.unsupported_wrapper_or_arguments",
        "goverlay.selected_config",
        "goverlay.global_comparison",
        "manual_path_only_saved_facts_not_imported",
        "manual.registry",
        "manual.registration",
        "runner.version",
        "runner.dxvk_version",
        "runner.vkd3d_version",
        "runner.nvapi_version",
        "runner.entry_script",
        "runner.helper_script",
        "runner.protonfixes",
        "runner.compatibilitytool",
        "lutris.wine.installation",
        "prefix",
        "binary_search",
        "mod_hygiene",
        "component_root",
        "component_directory",
        "runtime_display",
        "pci.devices",
        "pci.class",
        "gpu.device",
        "gpu.vendor",
        "gpu.device_id",
        "gpu.driver_version",
        "gpu.model_name",
        "gpu.names.hwdata",
        "gpu.names.misc",
        "gpu.names.share",
        "gpu_user_space_driver_and_runtime_selection",
        "kernel.release",
        "controllers.gamemode_distribution",
        "controllers.gamemode_system",
        "controllers.gamemode_user",
        "controllers.process_scan",
        "XDG_SESSION_TYPE",
        "vulkan.icd_manifest",
        "dxvk",
        "goverlay",
        "mangohud.explicit_config",
        "gamescope.version_and_runtime_limits",
        "mangohud.environment",
        "mangohud.fps_environment",
        "mangohud.user_candidate",
        "mangohud.system_candidate",
        "mangohud.application_candidate",
        "mangohud.executable_directory_candidate",
        "mangohud.explicit_presets",
        "mangohud.user_presets_candidate",
        "dxvk.environment",
        "dxvk.explicit_config",
        "dxvk.installation_candidate",
        "pacing.versions_renderer_presets_and_runtime",
        "pacing.versions_renderer_and_runtime",
        "pacing.container_file_visibility",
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
            | "runner.dxvk_version"
            | "runner.vkd3d_version"
            | "runner.nvapi_version"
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
        CollectionIssue::GameMismatch => "Log belongs to a different game",
        CollectionIssue::UnexpectedLogHeader => "Unexpected or repeated log header",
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{collection::*, guard::GuardSummary, model::*};
    use std::sync::mpsc;

    pub(crate) fn capture() -> AutomaticReport {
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
            tool: Tool::Gamesetupadvisor,
            tool_version: crate::VERSION.into(),
            status: AnalysisStatus::Partial,
            game: GameSummary { key: "steam-native-900000001-0123456789ab".into(), title: "Synthetic Observatory Ω".into(), instance: "steam-native".into(), build: None },
            integration: Instance { id: "steam-native".into(), launcher: Launcher::Steam, installation: InstallationKind::Native, policy: IntegrationPolicy::Auto, detected: true, format: "keyvalues".into() },
            level1_while_running: RunningPolicy::Block,
            guard: GuardSummary { state: GuardState::Completed, reason: None, transitions: Vec::new(), partial_insight_processes: 0, poll_ms: 100, stale_ms: 250, maximum_scan_ms: 1, insight: None },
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
            available: Default::default(),
            worker: None,
            lookup_slot: Default::default(),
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
            "{:?}{:?}{:?}{:?}{:?}",
            view.installation, view.groups, view.report_wide, view.binaries, view.settings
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

    #[test]
    fn goverlay_wrapper_active_matches_only_bgmod_wrapper_and_leaks_nothing() {
        let view = ReportView::project(capture(), AttemptToken(9)).unwrap();
        assert!(!view.goverlay_wrapper_active());

        let mut fgmod_only = capture();
        fgmod_only.launch_chain.wrappers = vec![Wrapper::Gamemode, Wrapper::GoverlayFgmod];
        let view = ReportView::project(fgmod_only, AttemptToken(10)).unwrap();
        assert!(!view.goverlay_wrapper_active());

        let secret = "/PRIVATE-HOME/SYNTHETIC_SECRET_DO_NOT_EXPORT";
        let mut bgmod = capture();
        bgmod.game.title = secret.into();
        bgmod
            .configured_tools
            .insert(secret.into(), SettingValue::Boolean(true));
        bgmod.launch_chain.wrappers = vec![Wrapper::Gamemode, Wrapper::Goverlay];
        let view = ReportView::project(bgmod, AttemptToken(11)).unwrap();
        assert!(view.goverlay_wrapper_active());
        let visible = format!(
            "{:?}{:?}{:?}",
            view.installation, view.groups, view.settings
        );
        assert!(!visible.contains("PRIVATE-HOME") && !visible.contains("SYNTHETIC_SECRET"));
    }
}

#[cfg(test)]
mod progress_tests {
    use super::*;
    use std::{sync::mpsc, thread};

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
            available: [event(AnalysisStage::CheckingGame).key.unwrap()].into(),
            worker: None,
            lookup_slot: Default::default(),
        };
        service
            .try_submit(JobRequest::Assess {
                log: None,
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
