//! Toolkit-independent, single-operation desktop service and safe display projection.
//! Private game handles never leave the worker; captured reports are not widget text.
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]
mod cards;
mod graphics;
pub mod history;
pub mod ignored_rules;
mod jobs;
pub mod launch_builder;
mod launcher;
pub mod links;
pub mod profile_changes;

pub fn report_text(report: &gsa_collect::collection::AutomaticReport) -> String {
    let build_launch = |r: &gsa_collect::collection::AutomaticReport| {
        launch_builder::build(r).map(
            |l| gsa_collect::collection::presentation::LaunchOptionsText {
                steam_command: l.steam_command,
                launcher_command: l.launcher_command,
                launcher_label: l.launcher_label,
                goverlay_env: l.goverlay_env,
                changes: l.changes,
            },
        )
    };
    let cyberpunk_coverage = |r: &gsa_collect::collection::AutomaticReport| {
        gsa_advice::advice::cyberpunk::coverage(r).to_owned()
    };
    let hooks = gsa_collect::collection::presentation::PresentationHooks {
        cyberpunk_coverage: Some(&cyberpunk_coverage),
        launch_options: Some(&build_launch),
    };
    gsa_collect::collection::presentation::text_with_hooks(report, &hooks)
}

pub fn snapshot_text(snapshot: &snapshots::Snapshot) -> String {
    snapshots::text_with_renderer(snapshot, report_text)
}
mod proton;
mod recheck;
pub use cards::{CardSummary, ControlSource, ControlView};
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
#[cfg(any(test, feature = "test-fixtures"))]
pub(crate) use crate as workspace;
use gsa_actions::launcher_setup;
use gsa_advice::advice;
use gsa_collect::{
    collection::{
        self, AnalysisStage, Area, AutomaticReport, CollectionIssue, GameSummary, InstallationKind,
        Instance, Launcher,
    },
    guard::{GuardReason, GuardState},
    inspection::PeFormat,
};
#[cfg(any(test, feature = "test-fixtures"))]
pub(crate) use gsa_collect::{guard, inspection};
#[cfg(any(test, feature = "test-fixtures"))]
#[allow(unused_imports)]
pub(crate) use gsa_core::versions;
use gsa_core::{
    model::{self, AnalysisStatus, Origin, ReviewStatus, SettingId, SettingValue},
    reports::code,
};
use gsa_launch::launch_profile;
use gsa_snapshots as snapshots;
pub use jobs::{
    Backend, JobEvent, JobRequest, ProductionBackend, ServiceError, SteamBulkExecutor,
    SteamLauncherCandidate, WorkspaceService,
};
pub use session::{
    AttemptOutcome, AttemptRecord, BatchAssess, BatchProgress, BatchStep, BatchSummary,
    BatchTarget, DiscoveryState, InstallationSession, ResultAnchor, SessionIntent, ViewAnchor,
    ViewedResult, WorkspaceSession,
};
#[cfg(any(test, feature = "test-fixtures"))]
#[allow(unused_imports)]
#[doc(hidden)]
pub use settings::tests::{
    gamescope_example, goverlay_profile_example, overlap_example, pacing_example,
};
#[cfg(all(any(test, feature = "test-fixtures"), feature = "desktop"))]
#[allow(unused_imports)]
#[doc(hidden)]
pub use settings::tests::{launch_assignment_example, priority_examples, session_log_example};
pub use settings::{
    AdviceCardKind, CardKind, DeclarationCardKind, DraftPreview, FindingPriority, FindingState,
    ManualSteps, SettingView, SuggestedChange,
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
    pub cover: Option<collection::artwork::CoverSource>,
}
impl InstallationView {
    pub fn from_summary(game: &GameSummary, instance: &Instance) -> Option<Self> {
        let prefix = instance_prefix(instance)?;
        if game.instance != instance.id {
            return None;
        }
        let tail = game.key.strip_prefix(&format!("{prefix}-"))?;
        let hash = if instance.launcher == Launcher::Steam {
            if let Some(rest) = tail.strip_prefix("shortcut-") {
                rest.rsplit_once('-')
                    .filter(|(sc, _)| {
                        !sc.is_empty()
                            && sc.len() <= 24
                            && sc.bytes().all(|b| {
                                b.is_ascii_lowercase()
                                    || b.is_ascii_digit()
                                    || matches!(b, b'-' | b'_')
                            })
                    })
                    .map(|(_, h)| h)?
            } else {
                let (id, hash) = tail.split_once('-')?;
                if id.is_empty() || id.len() > 12 || !id.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                hash
            }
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
            && gsa_core::model::GameId::try_from(id.to_owned()).is_ok()
            && gsa_core::model::GameId::try_from(profile.to_owned()).is_ok()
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
        } else if matches!(self.kind, "Flatpak" | "Snap") {
            format!("{} ({})", self.launcher, self.kind)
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
            .or_else(|| self.key.strip_prefix("steam-flatpak-"))
            .or_else(|| self.key.strip_prefix("steam-snap-"))?;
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
        (Launcher::Steam, InstallationKind::Snap) => "steam-snap",
        (Launcher::Faugus, InstallationKind::Native) => "faugus-native",
        (Launcher::Faugus, InstallationKind::Flatpak) => "faugus-flatpak",
        (Launcher::Lutris, InstallationKind::Native) => "lutris-native",
        (Launcher::Lutris, InstallationKind::Flatpak) => "lutris-flatpak",
        (Launcher::Heroic, InstallationKind::Native) => "heroic-native",
        (Launcher::Heroic, InstallationKind::Flatpak) => "heroic-flatpak",
        (Launcher::Bottles, InstallationKind::Native) => "bottles-native",
        (Launcher::Bottles, InstallationKind::Flatpak) => "bottles-flatpak",
        (Launcher::Itch, InstallationKind::Native) => "itch-native",
        (Launcher::Itch, InstallationKind::Flatpak) => "itch-flatpak",
        (Launcher::Manual, InstallationKind::Manual) => "manual",
        _ => return None,
    };
    (instance.id == prefix).then_some(prefix)
}
#[doc(hidden)]
pub fn launcher_label(launcher: Launcher) -> &'static str {
    match launcher {
        Launcher::Steam => "Steam",
        Launcher::Faugus => "Faugus",
        Launcher::Lutris => "Lutris",
        Launcher::Heroic => "Heroic",
        Launcher::Bottles => "Bottles",
        Launcher::Itch => "itch.io",
        Launcher::Manual => "Manual",
    }
}
fn installation_label(kind: InstallationKind) -> &'static str {
    match kind {
        InstallationKind::Native => "Native",
        InstallationKind::Flatpak => "Flatpak",
        InstallationKind::Snap => "Snap",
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
            .launch
            .chain
            .wrappers
            .contains(&collection::Wrapper::Goverlay)
    }

    /// True when the collected Gamescope invocation originates from GSA's own
    /// Global or per-game launch profile (`gsa.global` / `gsa.game`) rather than
    /// hand-written external launcher options.
    pub fn gsa_managed_gamescope(&self) -> bool {
        self._captured
            .launch
            .chain
            .gamescope
            .iter()
            .any(|inv| matches!(inv.source.as_str(), "gsa.game" | "gsa.global"))
    }

    /// Returns deduplicated external configuration sources (outside GSA's own profiles)
    /// that actively affect this game's launch (e.g., GOverlay or launcher env vars).
    pub fn active_external_config_sources(&self) -> Vec<&'static str> {
        use collection::{
            environment::Source as EnvSource,
            pacing::{Origin, Selection},
        };

        if !self.finalizable() {
            return Vec::new();
        }
        let report = &self._captured;
        let mut out: Vec<&'static str> = Vec::new();
        let mut push = |label: &'static str| {
            if !out.contains(&label) {
                out.push(label);
            }
        };

        if self.goverlay_wrapper_active() {
            push(cards::goverlay_location_label(report));
        }

        let origin_label = |origin: Origin| -> Option<&'static str> {
            match origin {
                Origin::GsaGlobal | Origin::GsaGame => None,
                Origin::GoverlayConfig => Some(cards::goverlay_location_label(report)),
                Origin::SteamLaunchOptions => Some("Steam launch options"),
                Origin::LutrisSystem | Origin::LutrisRunner | Origin::LutrisGame => {
                    Some("Lutris configuration")
                }
                Origin::HeroicGlobal | Origin::HeroicGame => Some("Heroic configuration"),
                Origin::FaugusEnvironment
                | Origin::FaugusArguments
                | Origin::FaugusGlobalSettings
                | Origin::FaugusGameSettings => Some("Faugus configuration"),
                Origin::BottlesEnvironment | Origin::BottlesBottle => Some("Bottles configuration"),
            }
        };

        for d in &report.configuration.proton {
            if !matches!(d.selection, Selection::Disabled | Selection::Bypassed)
                && let Some(label) = d.origin.and_then(origin_label)
            {
                push(label);
            }
        }
        for d in &report.configuration.graphics {
            if !matches!(d.selection, Selection::Disabled | Selection::Bypassed)
                && let Some(label) = d.origin.and_then(origin_label)
            {
                push(label);
            }
        }
        for layer in &report.configuration.pacing {
            if !layer.declarations.is_empty()
                && !matches!(layer.selection, Selection::Disabled | Selection::Bypassed)
                && let Some(label) = layer.origin.and_then(origin_label)
            {
                push(label);
            }
        }
        for layer in &report.launch.environment_layers {
            if layer.values.is_empty() {
                continue;
            }
            let label = match layer.source {
                EnvSource::GsaGlobal | EnvSource::GsaGame => None,
                EnvSource::GoverlayConfig => Some(cards::goverlay_location_label(report)),
                EnvSource::SteamLaunchOptions => Some("Steam launch options"),
                EnvSource::LutrisSystem | EnvSource::LutrisRunner | EnvSource::LutrisGame => {
                    Some("Lutris configuration")
                }
                EnvSource::HeroicGlobal | EnvSource::HeroicGame => Some("Heroic configuration"),
                EnvSource::FaugusEnvironment
                | EnvSource::FaugusArguments
                | EnvSource::FaugusGlobalSettings
                | EnvSource::FaugusGameSettings => Some("Faugus configuration"),
                EnvSource::BottlesEnvironment => Some("Bottles configuration"),
            };
            if let Some(label) = label {
                push(label);
            }
        }

        out
    }

    /// Returns detected anti-cheat mod/proxy conflict details when assessment finalized.
    pub fn mod_hygiene(&self) -> Option<&collection::ModHygieneReport> {
        self._captured
            .inspection
            .mod_hygiene
            .as_ref()
            .filter(|h| h.conflict_detected && self.finalizable())
    }

    /// Returns a typed `GsaGamescopeConfig` imported from an outer Steam `gamescope`
    /// invocation when present in the captured launch chain (never from GSA's own profile).
    pub fn external_steam_gamescope(
        &self,
    ) -> Option<gsa_launch::gamescope_profile::GsaGamescopeConfig> {
        self._captured
            .launch
            .chain
            .gamescope
            .iter()
            .find(|inv| inv.source == "steam.launch_options")
            .map(gsa_launch::gamescope_profile::GsaGamescopeConfig::from_invocation)
    }

    /// Returns the active GOverlay profile scope when a single `bgmod` profile was captured.
    pub fn goverlay_active_scope(&self) -> Option<collection::environment::GoverlayScope> {
        if self.goverlay_wrapper_active() && self._captured.launch.goverlay_profiles.len() == 1 {
            Some(self._captured.launch.goverlay_profiles[0].scope)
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
            .runner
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

    pub fn unmatched_advice(&self) -> (&'static str, &'static str) {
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
                    .configuration
                    .graphics
                    .iter()
                    .any(|d| d.issue.is_some())
            {
                "GSA could not verify the Lutris profiles for this GPU selection check. Open Evidence for the collection details."
            } else if report
                .configuration
                .graphics
                .iter()
                .any(|d| matches!(d.key, Key::DriPrime | Key::MesaDevice))
            {
                "Open Settings to see the saved Mesa GPU selection and where it comes from."
            } else if report
                .launch
                .launcher_configuration
                .as_ref()
                .and_then(|p| p.wine.as_ref())
                .is_some_and(|wine| wine.layout == collection::lutris_wine::Layout::Proton)
                && report
                    .runner
                    .selection
                    .as_ref()
                    .is_some_and(|s| s.installation_found)
            {
                if report
                    .configuration
                    .proton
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
            .runner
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
            .inspection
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
                        facts.push(gsa_collect::inspection::file_issue_text(issue));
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
        for (index, gap) in report.evidence.coverage.iter().enumerate() {
            let parsed = GapSource::parse(&gap.source);
            let source = parsed.map(GapSource::id);
            let projected = GapView {
                index,
                area: gap.area,
                source: source
                    .unwrap_or("Unmapped source (private label withheld)")
                    .into(),
                issue: gap.issue,
            };
            let owner = parsed.and_then(|source| gap_owner(gap.area, source));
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
        if report.launch.chain.status != collection::ChainStatus::NotCollected {
            groups[SetupArea::Launcher as usize].evidence.push(row(
                "launch-chain",
                "Launch-chain declarations".into(),
                vec![
                    format!("Syntax: {}", code(&report.launch.chain.status)),
                    format!(
                        "Wrappers: {}",
                        report
                            .launch
                            .chain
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
            (SetupArea::Game, &report.configuration.game_declarations),
            (SetupArea::Launcher, &report.configuration.tools),
        ] {
            for (index, (key, value)) in values.iter().enumerate() {
                if key.starts_with("launch.misplaced.") {
                    continue;
                }
                groups[area as usize].evidence.push(row(&format!("{area:?}:declaration:{index}"), declaration_name(key).into(), vec![format!("Value: {}", setting_value(Some(value))), "Evidence: Configured · Collected declaration, not effective runtime state.".into()]));
            }
        }
        if report.launch.facts.runner.origin != Origin::Unavailable
            || report.runner.selection.is_some()
        {
            groups[SetupArea::Runner as usize].evidence.push(row(
                "runner",
                "Runner declaration".into(),
                vec![
                    format!("Family: {}", code(&report.launch.facts.runner.family)),
                    format!(
                        "Version: {}",
                        String::from(report.launch.facts.runner.version.clone())
                    ),
                    format!("Origin: {}", code(&report.launch.facts.runner.origin)),
                    "A version label is not an authenticated revision or runtime selection.".into(),
                ],
            ));
        }
        if let Some(execution) = &report.runner.execution {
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
        for (index, setting) in report.assessment.settings.iter().enumerate() {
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
            for profile in &report.launch.goverlay_profiles {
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
                let source = report.launch.setting_sources.get(&key).map(String::as_str);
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
                    .map(|reason| gsa_core::reports::reason_text(*reason).into()),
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
            .assessment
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

pub fn finalizable(report: &AutomaticReport) -> bool {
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
fn known_declaration_name(key: &str) -> Option<&'static str> {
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
        "pacing.fps_cleanup_eligible",
        "heroic.eacRuntime",
        "heroic.battlEyeRuntime",
        "heroic.autoInstallDxvk",
        "heroic.autoInstallVkd3d",
        "heroic.autoInstallNvapi",
        "heroic.enableFSR",
        "bottles.dxvk",
        "bottles.vkd3d",
        "bottles.nvapi",
        "bottles.fsr",
        "bottles.arch",
        "bottles.arch_win32",
        "umu.runtime_present",
        "umu.gameid_declared",
        "umu.store_declared",
        "lutris.wine.dxvk",
        "lutris.wine.vkd3d",
        "lutris.wine.esync",
        "lutris.wine.fsync",
        "lutris.wine.nvapi",
        "lutris.wine.eac",
        "lutris.wine.battleye",
        "lutris.wine.wayland",
        "lutris.wine.hdr",
        "prefix.proton_major",
        "unreal.default.bUseVSync",
        "unreal.default.FrameRateLimit",
        "unreal.saved_windows.bUseVSync",
        "unreal.saved_windows.FrameRateLimit",
        "unreal.saved_windows_no_editor.bUseVSync",
        "unreal.saved_windows_no_editor.FrameRateLimit",
        "unreal.saved_linux.bUseVSync",
        "unreal.saved_linux.FrameRateLimit",
    ];
    KNOWN.iter().copied().find(|name| *name == key)
}
fn declaration_name(key: &str) -> &'static str {
    known_declaration_name(key).unwrap_or("Unmapped declaration (private label withheld)")
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LauncherToolSource {
    SteamLaunchOptions,
    LutrisGame,
    LutrisSystem,
    LutrisRunner,
    HeroicGame,
    HeroicGlobal,
    FaugusLaunchArguments,
    FaugusEnvironment,
    FaugusGlobalSettings,
    FaugusGameSettings,
    GoverlaySelectedConfig,
    Launch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolPathKey {
    WinePrefix,
    ProtonPath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FixedGapSource {
    GameSettings,
    GameSpecificRendererAndFrameGenerationSettings,
    RuntimeUse,
    DelayedImportsAndDynamicLoading,
    PartialProcessInsight,
    InstallationIdentity,
    NativeElfAndScriptInspection,
    RealLaunchChains,
    LaunchChain,
    LaunchAssignmentAfterWrapper,
    LaunchLiteralSyntax,
    LaunchUnsupportedWrapperOrArguments,
    InheritedProcessEnvironment,
    InstalledLauncherBuild,
    GsaLaunchProfile,
    GoverlaySelectedConfig,
    GoverlayGlobalComparison,
    GoverlayFgmodScript,
    GoverlayFgmodControlFlowAndRuntimeEffects,
    GoverlayFgmodDynamicExportsOmitted,
    GoverlayWrapperBuildAndRuntimeRewrites,
    DlssSwapperCommandResolutionAndEffects,
    GamePerformanceCommandResolutionAndEffects,
    WrapperParticipationConfigPrecedenceAndVersions,
    ManualPathOnlySavedFactsNotImported,
    ManualRegistry,
    ManualRegistration,
    RunnerVersion,
    RunnerDxvkVersion,
    RunnerVkd3dVersion,
    RunnerNvapiVersion,
    RunnerEntryScript,
    RunnerHelperScript,
    RunnerProtonfixes,
    RunnerCompatibilitytool,
    RunnerRoot,
    RunnerRuntimeDependency,
    RunnerWholeBuildAndEffectivePrefixCopies,
    SelectedRunner,
    LutrisWineInstallation,
    LutrisRunnerDefaults,
    Prefix,
    BinarySearch,
    BinaryCandidates,
    BinaryCollectionDeadline,
    BinaryRevisionAndEffectiveCopy,
    BinarySearchDepth,
    ModHygiene,
    ComponentRoot,
    ComponentDirectory,
    RuntimeDisplay,
    PciDevices,
    PciClass,
    Gpu,
    GpuDevice,
    GpuVendor,
    GpuDeviceId,
    GpuDriverVersion,
    GpuModelName,
    GpuNamesHwdata,
    GpuNamesMisc,
    GpuNamesShare,
    GpuRuntimeSelection,
    GpuUserSpaceDriverAndRuntimeSelection,
    KernelRelease,
    ControllersAnanicyAlternative,
    ControllersAnanicyConfig,
    ControllersAnanicyGameFiles,
    ControllersAnanicyRules,
    ControllersFalcondConfig,
    ControllersGamemodeDistribution,
    ControllersGamemodeSystem,
    ControllersGamemodeUser,
    ControllersProcessScan,
    XdgSessionType,
    VulkanIcdManifest,
    VulkanDevices,
    Dxvk,
    Goverlay,
    MangohudExplicitConfig,
    GamescopeVersionAndRuntimeLimits,
    MangohudEnvironment,
    MangohudFpsEnvironment,
    MangohudUserCandidate,
    MangohudSystemCandidate,
    MangohudApplicationCandidate,
    MangohudExecutableDirectoryCandidate,
    MangohudExplicitPresets,
    MangohudUserPresetsCandidate,
    DxvkEnvironment,
    DxvkFpsEnvironment,
    DxvkExplicitConfig,
    DxvkInstallationCandidate,
    Vkd3dFpsEnvironment,
    PacingVersionsRendererPresetsAndRuntime,
    PacingVersionsRendererAndRuntime,
    PacingContainerFileVisibility,
    UnrealDefault,
    UnrealSavedWindows,
    UnrealSavedWindowsNoEditor,
    UnrealSavedLinux,
    Cs2SavedVideo,
    CyberpunkUserSettings,
    SpaceMarine2PlatformUserSettings,
    BodycamEngineIni,
    SessionLogImport,
    SelectedConfiguration,
    SteamManifest,
    SteamAccounts,
    SteamLaunchOptions,
    SteamShortcuts,
    SteamShortcutsLaunchOptions,
    SteamAccountSelection,
    SteamCompatibilityMapping,
    SteamCompatibilityResolution,
    FaugusGame,
    FaugusGlobal,
    FaugusEnvironment,
    FaugusLaunchArguments,
    FaugusNamedRunnerChoice,
    LutrisLibraryIndex,
    LutrisLibraryMembership,
    LutrisGame,
    LutrisSystem,
    LutrisRunner,
    HeroicGame,
    HeroicGog,
    HeroicGogLibrary,
    HeroicLegendary,
    HeroicNile,
    HeroicNileLibrary,
    HeroicRunnerDefaults,
    HeroicSideload,
    BottlesBottle,
    BottlesEnvironment,
    ItchDb,
    ItchManifest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GapSource {
    Fixed(FixedGapSource),
    WrapperHostFile(gsa_collect::collection::Wrapper),
    LauncherToolPath(LauncherToolSource, ToolPathKey),
}

impl FixedGapSource {
    const fn id(self) -> &'static str {
        match self {
            Self::GameSettings => "game_settings",
            Self::GameSpecificRendererAndFrameGenerationSettings => {
                "game_specific_renderer_and_frame_generation_settings"
            }
            Self::RuntimeUse => "runtime_use",
            Self::DelayedImportsAndDynamicLoading => "delayed_imports_and_dynamic_loading",
            Self::PartialProcessInsight => "partial_process_insight",
            Self::InstallationIdentity => "installation.identity",
            Self::NativeElfAndScriptInspection => "native_elf_and_script_inspection",
            Self::RealLaunchChains => "real_launch_chains",
            Self::LaunchChain => "launch_chain",
            Self::LaunchAssignmentAfterWrapper => "launch.assignment_after_wrapper",
            Self::LaunchLiteralSyntax => "launch.literal_syntax",
            Self::LaunchUnsupportedWrapperOrArguments => "launch.unsupported_wrapper_or_arguments",
            Self::InheritedProcessEnvironment => "inherited_process_environment",
            Self::InstalledLauncherBuild => "installed_launcher_build",
            Self::GsaLaunchProfile => "gsa.launch_profile",
            Self::GoverlaySelectedConfig => "goverlay.selected_config",
            Self::GoverlayGlobalComparison => "goverlay.global_comparison",
            Self::GoverlayFgmodScript => "goverlay.fgmod.script",
            Self::GoverlayFgmodControlFlowAndRuntimeEffects => {
                "goverlay.fgmod.control_flow_and_runtime_effects"
            }
            Self::GoverlayFgmodDynamicExportsOmitted => "goverlay.fgmod.dynamic_exports_omitted",
            Self::GoverlayWrapperBuildAndRuntimeRewrites => {
                "goverlay.wrapper_build_and_runtime_rewrites"
            }
            Self::DlssSwapperCommandResolutionAndEffects => {
                "dlss_swapper.command_resolution_and_effects"
            }
            Self::GamePerformanceCommandResolutionAndEffects => {
                "game_performance.command_resolution_and_effects"
            }
            Self::WrapperParticipationConfigPrecedenceAndVersions => {
                "wrapper_participation_config_precedence_and_versions"
            }
            Self::ManualPathOnlySavedFactsNotImported => {
                "manual_path_only_saved_facts_not_imported"
            }
            Self::ManualRegistry => "manual.registry",
            Self::ManualRegistration => "manual.registration",
            Self::RunnerVersion => "runner.version",
            Self::RunnerDxvkVersion => "runner.dxvk_version",
            Self::RunnerVkd3dVersion => "runner.vkd3d_version",
            Self::RunnerNvapiVersion => "runner.nvapi_version",
            Self::RunnerEntryScript => "runner.entry_script",
            Self::RunnerHelperScript => "runner.helper_script",
            Self::RunnerProtonfixes => "runner.protonfixes",
            Self::RunnerCompatibilitytool => "runner.compatibilitytool",
            Self::RunnerRoot => "runner.root",
            Self::RunnerRuntimeDependency => "runner.runtime_dependency",
            Self::RunnerWholeBuildAndEffectivePrefixCopies => {
                "runner.whole_build_and_effective_prefix_copies"
            }
            Self::SelectedRunner => "selected_runner",
            Self::LutrisWineInstallation => "lutris.wine.installation",
            Self::LutrisRunnerDefaults => "lutris.runner_defaults",
            Self::Prefix => "prefix",
            Self::BinarySearch => "binary_search",
            Self::BinaryCandidates => "binary_candidates",
            Self::BinaryCollectionDeadline => "binary_collection_deadline",
            Self::BinaryRevisionAndEffectiveCopy => "binary_revision_and_effective_copy",
            Self::BinarySearchDepth => "binary_search_depth",
            Self::ModHygiene => "mod_hygiene",
            Self::ComponentRoot => "component_root",
            Self::ComponentDirectory => "component_directory",
            Self::RuntimeDisplay => "runtime_display",
            Self::PciDevices => "pci.devices",
            Self::PciClass => "pci.class",
            Self::Gpu => "gpu",
            Self::GpuDevice => "gpu.device",
            Self::GpuVendor => "gpu.vendor",
            Self::GpuDeviceId => "gpu.device_id",
            Self::GpuDriverVersion => "gpu.driver_version",
            Self::GpuModelName => "gpu.model_name",
            Self::GpuNamesHwdata => "gpu.names.hwdata",
            Self::GpuNamesMisc => "gpu.names.misc",
            Self::GpuNamesShare => "gpu.names.share",
            Self::GpuRuntimeSelection => "gpu_runtime_selection",
            Self::GpuUserSpaceDriverAndRuntimeSelection => {
                "gpu_user_space_driver_and_runtime_selection"
            }
            Self::KernelRelease => "kernel.release",
            Self::ControllersAnanicyAlternative => "controllers.ananicy_alternative",
            Self::ControllersAnanicyConfig => "controllers.ananicy_config",
            Self::ControllersAnanicyGameFiles => "controllers.ananicy_game_files",
            Self::ControllersAnanicyRules => "controllers.ananicy_rules",
            Self::ControllersFalcondConfig => "controllers.falcond.config",
            Self::ControllersGamemodeDistribution => "controllers.gamemode_distribution",
            Self::ControllersGamemodeSystem => "controllers.gamemode_system",
            Self::ControllersGamemodeUser => "controllers.gamemode_user",
            Self::ControllersProcessScan => "controllers.process_scan",
            Self::XdgSessionType => "XDG_SESSION_TYPE",
            Self::VulkanIcdManifest => "vulkan.icd_manifest",
            Self::VulkanDevices => "vulkan.devices",
            Self::Dxvk => "dxvk",
            Self::Goverlay => "goverlay",
            Self::MangohudExplicitConfig => "mangohud.explicit_config",
            Self::GamescopeVersionAndRuntimeLimits => "gamescope.version_and_runtime_limits",
            Self::MangohudEnvironment => "mangohud.environment",
            Self::MangohudFpsEnvironment => "mangohud.fps_environment",
            Self::MangohudUserCandidate => "mangohud.user_candidate",
            Self::MangohudSystemCandidate => "mangohud.system_candidate",
            Self::MangohudApplicationCandidate => "mangohud.application_candidate",
            Self::MangohudExecutableDirectoryCandidate => "mangohud.executable_directory_candidate",
            Self::MangohudExplicitPresets => "mangohud.explicit_presets",
            Self::MangohudUserPresetsCandidate => "mangohud.user_presets_candidate",
            Self::DxvkEnvironment => "dxvk.environment",
            Self::DxvkFpsEnvironment => "dxvk.fps_environment",
            Self::DxvkExplicitConfig => "dxvk.explicit_config",
            Self::DxvkInstallationCandidate => "dxvk.installation_candidate",
            Self::Vkd3dFpsEnvironment => "vkd3d.fps_environment",
            Self::PacingVersionsRendererPresetsAndRuntime => {
                "pacing.versions_renderer_presets_and_runtime"
            }
            Self::PacingVersionsRendererAndRuntime => "pacing.versions_renderer_and_runtime",
            Self::PacingContainerFileVisibility => "pacing.container_file_visibility",
            Self::UnrealDefault => "unreal.default",
            Self::UnrealSavedWindows => "unreal.saved_windows",
            Self::UnrealSavedWindowsNoEditor => "unreal.saved_windows_no_editor",
            Self::UnrealSavedLinux => "unreal.saved_linux",
            Self::Cs2SavedVideo => "cs2.saved_video",
            Self::CyberpunkUserSettings => "cyberpunk.user_settings",
            Self::SpaceMarine2PlatformUserSettings => "space_marine_2.platform_user_settings",
            Self::BodycamEngineIni => "bodycam.engine_ini",
            Self::SessionLogImport => "session_log.import",
            Self::SelectedConfiguration => "selected_configuration",
            Self::SteamManifest => "steam.manifest",
            Self::SteamAccounts => "steam.accounts",
            Self::SteamLaunchOptions => "steam.launch_options",
            Self::SteamShortcuts => "steam.shortcuts",
            Self::SteamShortcutsLaunchOptions => "steam.shortcuts_launch_options",
            Self::SteamAccountSelection => "steam.account_selection",
            Self::SteamCompatibilityMapping => "steam.compatibility_mapping",
            Self::SteamCompatibilityResolution => "steam.compatibility_resolution",
            Self::FaugusGame => "faugus.game",
            Self::FaugusGlobal => "faugus.global",
            Self::FaugusEnvironment => "faugus.environment",
            Self::FaugusLaunchArguments => "faugus.launch_arguments",
            Self::FaugusNamedRunnerChoice => "faugus.named_runner_choice",
            Self::LutrisLibraryIndex => "lutris.library_index",
            Self::LutrisLibraryMembership => "lutris.library_membership",
            Self::LutrisGame => "lutris.game",
            Self::LutrisSystem => "lutris.system",
            Self::LutrisRunner => "lutris.runner",
            Self::HeroicGame => "heroic.game",
            Self::HeroicGog => "heroic.gog",
            Self::HeroicGogLibrary => "heroic.gog_library",
            Self::HeroicLegendary => "heroic.legendary",
            Self::HeroicNile => "heroic.nile",
            Self::HeroicNileLibrary => "heroic.nile_library",
            Self::HeroicRunnerDefaults => "heroic.runner_defaults",
            Self::HeroicSideload => "heroic.sideload",
            Self::BottlesBottle => "bottles.bottle",
            Self::BottlesEnvironment => "bottles.environment",
            Self::ItchDb => "itch.db",
            Self::ItchManifest => "itch.manifest",
        }
    }

    fn parse(source: &str) -> Option<Self> {
        match source {
            "game_settings" => Some(Self::GameSettings),
            "game_specific_renderer_and_frame_generation_settings" => {
                Some(Self::GameSpecificRendererAndFrameGenerationSettings)
            }
            "runtime_use" => Some(Self::RuntimeUse),
            "delayed_imports_and_dynamic_loading" => Some(Self::DelayedImportsAndDynamicLoading),
            "partial_process_insight" => Some(Self::PartialProcessInsight),
            "installation.identity" => Some(Self::InstallationIdentity),
            "native_elf_and_script_inspection" => Some(Self::NativeElfAndScriptInspection),
            "real_launch_chains" => Some(Self::RealLaunchChains),
            "launch_chain" => Some(Self::LaunchChain),
            "launch.assignment_after_wrapper" => Some(Self::LaunchAssignmentAfterWrapper),
            "launch.literal_syntax" => Some(Self::LaunchLiteralSyntax),
            "launch.unsupported_wrapper_or_arguments" => {
                Some(Self::LaunchUnsupportedWrapperOrArguments)
            }
            "inherited_process_environment" => Some(Self::InheritedProcessEnvironment),
            "installed_launcher_build" => Some(Self::InstalledLauncherBuild),
            "gsa.launch_profile" => Some(Self::GsaLaunchProfile),
            "goverlay.selected_config" => Some(Self::GoverlaySelectedConfig),
            "goverlay.global_comparison" => Some(Self::GoverlayGlobalComparison),
            "goverlay.fgmod.script" => Some(Self::GoverlayFgmodScript),
            "goverlay.fgmod.control_flow_and_runtime_effects" => {
                Some(Self::GoverlayFgmodControlFlowAndRuntimeEffects)
            }
            "goverlay.fgmod.dynamic_exports_omitted" => {
                Some(Self::GoverlayFgmodDynamicExportsOmitted)
            }
            "goverlay.wrapper_build_and_runtime_rewrites" => {
                Some(Self::GoverlayWrapperBuildAndRuntimeRewrites)
            }
            "dlss_swapper.command_resolution_and_effects" => {
                Some(Self::DlssSwapperCommandResolutionAndEffects)
            }
            "game_performance.command_resolution_and_effects" => {
                Some(Self::GamePerformanceCommandResolutionAndEffects)
            }
            "wrapper_participation_config_precedence_and_versions" => {
                Some(Self::WrapperParticipationConfigPrecedenceAndVersions)
            }
            "manual_path_only_saved_facts_not_imported" => {
                Some(Self::ManualPathOnlySavedFactsNotImported)
            }
            "manual.registry" => Some(Self::ManualRegistry),
            "manual.registration" => Some(Self::ManualRegistration),
            "runner.version" => Some(Self::RunnerVersion),
            "runner.dxvk_version" => Some(Self::RunnerDxvkVersion),
            "runner.vkd3d_version" => Some(Self::RunnerVkd3dVersion),
            "runner.nvapi_version" => Some(Self::RunnerNvapiVersion),
            "runner.entry_script" => Some(Self::RunnerEntryScript),
            "runner.helper_script" => Some(Self::RunnerHelperScript),
            "runner.protonfixes" => Some(Self::RunnerProtonfixes),
            "runner.compatibilitytool" => Some(Self::RunnerCompatibilitytool),
            "runner.root" => Some(Self::RunnerRoot),
            "runner.runtime_dependency" => Some(Self::RunnerRuntimeDependency),
            "runner.whole_build_and_effective_prefix_copies" => {
                Some(Self::RunnerWholeBuildAndEffectivePrefixCopies)
            }
            "selected_runner" => Some(Self::SelectedRunner),
            "lutris.wine.installation" => Some(Self::LutrisWineInstallation),
            "lutris.runner_defaults" => Some(Self::LutrisRunnerDefaults),
            "prefix" => Some(Self::Prefix),
            "binary_search" => Some(Self::BinarySearch),
            "binary_candidates" => Some(Self::BinaryCandidates),
            "binary_collection_deadline" => Some(Self::BinaryCollectionDeadline),
            "binary_revision_and_effective_copy" => Some(Self::BinaryRevisionAndEffectiveCopy),
            "binary_search_depth" => Some(Self::BinarySearchDepth),
            "mod_hygiene" => Some(Self::ModHygiene),
            "component_root" => Some(Self::ComponentRoot),
            "component_directory" => Some(Self::ComponentDirectory),
            "runtime_display" => Some(Self::RuntimeDisplay),
            "pci.devices" => Some(Self::PciDevices),
            "pci.class" => Some(Self::PciClass),
            "gpu" => Some(Self::Gpu),
            "gpu.device" => Some(Self::GpuDevice),
            "gpu.vendor" => Some(Self::GpuVendor),
            "gpu.device_id" => Some(Self::GpuDeviceId),
            "gpu.driver_version" => Some(Self::GpuDriverVersion),
            "gpu.model_name" => Some(Self::GpuModelName),
            "gpu.names.hwdata" => Some(Self::GpuNamesHwdata),
            "gpu.names.misc" => Some(Self::GpuNamesMisc),
            "gpu.names.share" => Some(Self::GpuNamesShare),
            "gpu_runtime_selection" => Some(Self::GpuRuntimeSelection),
            "gpu_user_space_driver_and_runtime_selection" => {
                Some(Self::GpuUserSpaceDriverAndRuntimeSelection)
            }
            "kernel.release" => Some(Self::KernelRelease),
            "controllers.ananicy_alternative" => Some(Self::ControllersAnanicyAlternative),
            "controllers.ananicy_config" => Some(Self::ControllersAnanicyConfig),
            "controllers.ananicy_game_files" => Some(Self::ControllersAnanicyGameFiles),
            "controllers.ananicy_rules" => Some(Self::ControllersAnanicyRules),
            "controllers.falcond.config" => Some(Self::ControllersFalcondConfig),
            "controllers.gamemode_distribution" => Some(Self::ControllersGamemodeDistribution),
            "controllers.gamemode_system" => Some(Self::ControllersGamemodeSystem),
            "controllers.gamemode_user" => Some(Self::ControllersGamemodeUser),
            "controllers.process_scan" => Some(Self::ControllersProcessScan),
            "XDG_SESSION_TYPE" => Some(Self::XdgSessionType),
            "vulkan.icd_manifest" => Some(Self::VulkanIcdManifest),
            "vulkan.devices" => Some(Self::VulkanDevices),
            "dxvk" => Some(Self::Dxvk),
            "goverlay" => Some(Self::Goverlay),
            "mangohud.explicit_config" => Some(Self::MangohudExplicitConfig),
            "gamescope.version_and_runtime_limits" => Some(Self::GamescopeVersionAndRuntimeLimits),
            "mangohud.environment" => Some(Self::MangohudEnvironment),
            "mangohud.fps_environment" => Some(Self::MangohudFpsEnvironment),
            "mangohud.user_candidate" => Some(Self::MangohudUserCandidate),
            "mangohud.system_candidate" => Some(Self::MangohudSystemCandidate),
            "mangohud.application_candidate" => Some(Self::MangohudApplicationCandidate),
            "mangohud.executable_directory_candidate" => {
                Some(Self::MangohudExecutableDirectoryCandidate)
            }
            "mangohud.explicit_presets" => Some(Self::MangohudExplicitPresets),
            "mangohud.user_presets_candidate" => Some(Self::MangohudUserPresetsCandidate),
            "dxvk.environment" => Some(Self::DxvkEnvironment),
            "dxvk.fps_environment" => Some(Self::DxvkFpsEnvironment),
            "dxvk.explicit_config" => Some(Self::DxvkExplicitConfig),
            "dxvk.installation_candidate" => Some(Self::DxvkInstallationCandidate),
            "vkd3d.fps_environment" => Some(Self::Vkd3dFpsEnvironment),
            "pacing.versions_renderer_presets_and_runtime" => {
                Some(Self::PacingVersionsRendererPresetsAndRuntime)
            }
            "pacing.versions_renderer_and_runtime" => Some(Self::PacingVersionsRendererAndRuntime),
            "pacing.container_file_visibility" => Some(Self::PacingContainerFileVisibility),
            "unreal.default" => Some(Self::UnrealDefault),
            "unreal.saved_windows" => Some(Self::UnrealSavedWindows),
            "unreal.saved_windows_no_editor" => Some(Self::UnrealSavedWindowsNoEditor),
            "unreal.saved_linux" => Some(Self::UnrealSavedLinux),
            "cs2.saved_video" => Some(Self::Cs2SavedVideo),
            "cyberpunk.user_settings" => Some(Self::CyberpunkUserSettings),
            "space_marine_2.platform_user_settings" => Some(Self::SpaceMarine2PlatformUserSettings),
            "bodycam.engine_ini" => Some(Self::BodycamEngineIni),
            "session_log.import" => Some(Self::SessionLogImport),
            "selected_configuration" => Some(Self::SelectedConfiguration),
            "steam.manifest" => Some(Self::SteamManifest),
            "steam.accounts" => Some(Self::SteamAccounts),
            "steam.launch_options" => Some(Self::SteamLaunchOptions),
            "steam.shortcuts" => Some(Self::SteamShortcuts),
            "steam.shortcuts_launch_options" => Some(Self::SteamShortcutsLaunchOptions),
            "steam.account_selection" => Some(Self::SteamAccountSelection),
            "steam.compatibility_mapping" => Some(Self::SteamCompatibilityMapping),
            "steam.compatibility_resolution" => Some(Self::SteamCompatibilityResolution),
            "faugus.game" => Some(Self::FaugusGame),
            "faugus.global" => Some(Self::FaugusGlobal),
            "faugus.environment" => Some(Self::FaugusEnvironment),
            "faugus.launch_arguments" => Some(Self::FaugusLaunchArguments),
            "faugus.named_runner_choice" => Some(Self::FaugusNamedRunnerChoice),
            "lutris.library_index" => Some(Self::LutrisLibraryIndex),
            "lutris.library_membership" => Some(Self::LutrisLibraryMembership),
            "lutris.game" => Some(Self::LutrisGame),
            "lutris.system" => Some(Self::LutrisSystem),
            "lutris.runner" => Some(Self::LutrisRunner),
            "heroic.game" => Some(Self::HeroicGame),
            "heroic.gog" => Some(Self::HeroicGog),
            "heroic.gog_library" => Some(Self::HeroicGogLibrary),
            "heroic.legendary" => Some(Self::HeroicLegendary),
            "heroic.nile" => Some(Self::HeroicNile),
            "heroic.nile_library" => Some(Self::HeroicNileLibrary),
            "heroic.runner_defaults" => Some(Self::HeroicRunnerDefaults),
            "heroic.sideload" => Some(Self::HeroicSideload),
            "bottles.bottle" => Some(Self::BottlesBottle),
            "bottles.environment" => Some(Self::BottlesEnvironment),
            "itch.db" => Some(Self::ItchDb),
            "itch.manifest" => Some(Self::ItchManifest),
            _ => None,
        }
    }
}

impl GapSource {
    const fn id(self) -> &'static str {
        use gsa_collect::collection::Wrapper;
        match self {
            Self::Fixed(fixed) => fixed.id(),
            Self::WrapperHostFile(Wrapper::Env) => "wrapper.env.host_file",
            Self::WrapperHostFile(Wrapper::Gamemode) => "wrapper.gamemoderun.host_file",
            Self::WrapperHostFile(Wrapper::Mangohud) => "wrapper.mangohud.host_file",
            Self::WrapperHostFile(Wrapper::Gamescope) => "wrapper.gamescope.host_file",
            Self::WrapperHostFile(Wrapper::Goverlay) => "wrapper.bgmod.host_file",
            Self::WrapperHostFile(Wrapper::GoverlayFgmod) => "wrapper.fgmod.host_file",
            Self::WrapperHostFile(Wrapper::DlssSwapper) => "wrapper.dlss-swapper.host_file",
            Self::WrapperHostFile(Wrapper::GamePerformance) => "wrapper.game-performance.host_file",
            Self::WrapperHostFile(Wrapper::GsaRun) => "wrapper.gsa-run.host_file",
            Self::LauncherToolPath(
                LauncherToolSource::SteamLaunchOptions,
                ToolPathKey::WinePrefix,
            ) => "steam.launch_options.WINEPREFIX",
            Self::LauncherToolPath(
                LauncherToolSource::SteamLaunchOptions,
                ToolPathKey::ProtonPath,
            ) => "steam.launch_options.PROTONPATH",
            Self::LauncherToolPath(LauncherToolSource::LutrisGame, ToolPathKey::WinePrefix) => {
                "lutris.game.WINEPREFIX"
            }
            Self::LauncherToolPath(LauncherToolSource::LutrisGame, ToolPathKey::ProtonPath) => {
                "lutris.game.PROTONPATH"
            }
            Self::LauncherToolPath(LauncherToolSource::LutrisSystem, ToolPathKey::WinePrefix) => {
                "lutris.system.WINEPREFIX"
            }
            Self::LauncherToolPath(LauncherToolSource::LutrisSystem, ToolPathKey::ProtonPath) => {
                "lutris.system.PROTONPATH"
            }
            Self::LauncherToolPath(LauncherToolSource::LutrisRunner, ToolPathKey::WinePrefix) => {
                "lutris.runner.WINEPREFIX"
            }
            Self::LauncherToolPath(LauncherToolSource::LutrisRunner, ToolPathKey::ProtonPath) => {
                "lutris.runner.PROTONPATH"
            }
            Self::LauncherToolPath(LauncherToolSource::HeroicGame, ToolPathKey::WinePrefix) => {
                "heroic.game.WINEPREFIX"
            }
            Self::LauncherToolPath(LauncherToolSource::HeroicGame, ToolPathKey::ProtonPath) => {
                "heroic.game.PROTONPATH"
            }
            Self::LauncherToolPath(LauncherToolSource::HeroicGlobal, ToolPathKey::WinePrefix) => {
                "heroic.global.WINEPREFIX"
            }
            Self::LauncherToolPath(LauncherToolSource::HeroicGlobal, ToolPathKey::ProtonPath) => {
                "heroic.global.PROTONPATH"
            }
            Self::LauncherToolPath(
                LauncherToolSource::FaugusLaunchArguments,
                ToolPathKey::WinePrefix,
            ) => "faugus.launch_arguments.WINEPREFIX",
            Self::LauncherToolPath(
                LauncherToolSource::FaugusLaunchArguments,
                ToolPathKey::ProtonPath,
            ) => "faugus.launch_arguments.PROTONPATH",
            Self::LauncherToolPath(
                LauncherToolSource::FaugusEnvironment,
                ToolPathKey::WinePrefix,
            ) => "faugus.environment.WINEPREFIX",
            Self::LauncherToolPath(
                LauncherToolSource::FaugusEnvironment,
                ToolPathKey::ProtonPath,
            ) => "faugus.environment.PROTONPATH",
            Self::LauncherToolPath(
                LauncherToolSource::FaugusGlobalSettings,
                ToolPathKey::WinePrefix,
            ) => "faugus.global_settings.WINEPREFIX",
            Self::LauncherToolPath(
                LauncherToolSource::FaugusGlobalSettings,
                ToolPathKey::ProtonPath,
            ) => "faugus.global_settings.PROTONPATH",
            Self::LauncherToolPath(
                LauncherToolSource::FaugusGameSettings,
                ToolPathKey::WinePrefix,
            ) => "faugus.game_settings.WINEPREFIX",
            Self::LauncherToolPath(
                LauncherToolSource::FaugusGameSettings,
                ToolPathKey::ProtonPath,
            ) => "faugus.game_settings.PROTONPATH",
            Self::LauncherToolPath(
                LauncherToolSource::GoverlaySelectedConfig,
                ToolPathKey::WinePrefix,
            ) => "goverlay.selected_config.WINEPREFIX",
            Self::LauncherToolPath(
                LauncherToolSource::GoverlaySelectedConfig,
                ToolPathKey::ProtonPath,
            ) => "goverlay.selected_config.PROTONPATH",
            Self::LauncherToolPath(LauncherToolSource::Launch, ToolPathKey::WinePrefix) => {
                "launch.WINEPREFIX"
            }
            Self::LauncherToolPath(LauncherToolSource::Launch, ToolPathKey::ProtonPath) => {
                "launch.PROTONPATH"
            }
        }
    }

    fn parse(source: &str) -> Option<Self> {
        use gsa_collect::collection::Wrapper;
        if let Some(fixed) = FixedGapSource::parse(source) {
            return Some(Self::Fixed(fixed));
        }
        if let Some(name) = source
            .strip_prefix("wrapper.")
            .and_then(|rest| rest.strip_suffix(".host_file"))
        {
            let wrapper = match name {
                "env" => Wrapper::Env,
                "gamemoderun" => Wrapper::Gamemode,
                "mangohud" => Wrapper::Mangohud,
                "gamescope" => Wrapper::Gamescope,
                "bgmod" => Wrapper::Goverlay,
                "fgmod" => Wrapper::GoverlayFgmod,
                "dlss-swapper" => Wrapper::DlssSwapper,
                "game-performance" => Wrapper::GamePerformance,
                "gsa-run" => Wrapper::GsaRun,
                _ => return None,
            };
            return Some(Self::WrapperHostFile(wrapper));
        }
        if let Some((prefix, key)) = source.rsplit_once('.') {
            let key = match key {
                "WINEPREFIX" => ToolPathKey::WinePrefix,
                "PROTONPATH" => ToolPathKey::ProtonPath,
                _ => return None,
            };
            let tool_source = match prefix {
                "steam.launch_options" => LauncherToolSource::SteamLaunchOptions,
                "lutris.game" => LauncherToolSource::LutrisGame,
                "lutris.system" => LauncherToolSource::LutrisSystem,
                "lutris.runner" => LauncherToolSource::LutrisRunner,
                "heroic.game" => LauncherToolSource::HeroicGame,
                "heroic.global" => LauncherToolSource::HeroicGlobal,
                "faugus.launch_arguments" => LauncherToolSource::FaugusLaunchArguments,
                "faugus.environment" => LauncherToolSource::FaugusEnvironment,
                "faugus.global_settings" => LauncherToolSource::FaugusGlobalSettings,
                "faugus.game_settings" => LauncherToolSource::FaugusGameSettings,
                "goverlay.selected_config" => LauncherToolSource::GoverlaySelectedConfig,
                "launch" => LauncherToolSource::Launch,
                _ => return None,
            };
            return Some(Self::LauncherToolPath(tool_source, key));
        }
        None
    }
}

fn known_source(source: &str) -> Option<&'static str> {
    GapSource::parse(source).map(GapSource::id)
}
fn gap_owner(area: Area, source: GapSource) -> Option<SetupArea> {
    if matches!(
        source,
        GapSource::Fixed(
            FixedGapSource::BinarySearch
                | FixedGapSource::BinaryCandidates
                | FixedGapSource::BinaryCollectionDeadline
                | FixedGapSource::BinaryRevisionAndEffectiveCopy
                | FixedGapSource::BinarySearchDepth
                | FixedGapSource::RunnerDxvkVersion
                | FixedGapSource::RunnerVkd3dVersion
                | FixedGapSource::RunnerNvapiVersion
                | FixedGapSource::ComponentRoot
                | FixedGapSource::ComponentDirectory
                | FixedGapSource::RuntimeUse
                | FixedGapSource::DelayedImportsAndDynamicLoading
                | FixedGapSource::GameSpecificRendererAndFrameGenerationSettings
        )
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

#[cfg(any(test, feature = "test-fixtures"))]
#[cfg_attr(
    not(test),
    allow(dead_code, unused_imports, clippy::unwrap_used, clippy::expect_used)
)]
#[doc(hidden)]
pub mod tests {
    use super::*;
    use crate::{collection::*, guard::GuardSummary, model::*};
    use std::sync::mpsc;

    pub fn capture() -> AutomaticReport {
        AutomaticReport {
            schema_version: AutomaticSchemaVersion::V3,
            envelope: AutomaticEnvelope::AutomaticAssessment,
            tool: Tool::Gamesetupadvisor,
            tool_version: gsa_core::VERSION.into(),
            status: AnalysisStatus::Partial,
            game: GameSummary { key: "steam-native-900000001-0123456789ab".into(), title: "Synthetic Observatory Ω".into(), instance: "steam-native".into(), build: None },
            integration: Instance { id: "steam-native".into(), launcher: Launcher::Steam, installation: InstallationKind::Native, policy: IntegrationPolicy::Auto, detected: true, format: "keyvalues".into() },
            level1_while_running: RunningPolicy::Block,
            guard: GuardSummary { state: GuardState::Completed, reason: None, transitions: Vec::new(), partial_insight_processes: 0, poll_ms: 100, stale_ms: 250, maximum_scan_ms: 1, insight: None },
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
        let (sender, events) = async_channel::unbounded();
        let mut service = WorkspaceService::from_test_channels(
            requests,
            events,
            ProgressSlot::default(),
            Default::default(),
        );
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
        report.evidence.coverage = sources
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
        report.evidence.coverage.push(Gap {
            area: Area::Game,
            source: secret.into(),
            issue: CollectionIssue::Unreadable,
        });
        report.launch.facts.runner.version = gsa_core::versions::VersionLabel::new(secret).unwrap();
        report
            .configuration
            .tools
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
        fgmod_only.launch.chain.wrappers = vec![Wrapper::Gamemode, Wrapper::GoverlayFgmod];
        let view = ReportView::project(fgmod_only, AttemptToken(10)).unwrap();
        assert!(!view.goverlay_wrapper_active());

        let secret = "/PRIVATE-HOME/SYNTHETIC_SECRET_DO_NOT_EXPORT";
        let mut bgmod = capture();
        bgmod.game.title = secret.into();
        bgmod
            .configuration
            .tools
            .insert(secret.into(), SettingValue::Boolean(true));
        bgmod.launch.chain.wrappers = vec![Wrapper::Gamemode, Wrapper::Goverlay];
        let view = ReportView::project(bgmod, AttemptToken(11)).unwrap();
        assert!(view.goverlay_wrapper_active());
        let visible = format!(
            "{:?}{:?}{:?}",
            view.installation, view.groups, view.settings
        );
        assert!(!visible.contains("PRIVATE-HOME") && !visible.contains("SYNTHETIC_SECRET"));
    }

    #[test]
    fn active_external_config_sources_lists_goverlay_and_launcher_sources_excluding_gsa() {
        use collection::{environment::GoverlayScope, pacing::Selection, proton_config};

        // GSA-only declarations produce no external sources
        let mut gsa_only = gsa_advice::test_fixtures::defaults_clean();
        gsa_only.launch.chain.wrappers = vec![Wrapper::GsaRun];
        proton_config::record(
            &mut gsa_only.configuration.proton,
            "PROTON_LOCAL_SHADER_CACHE",
            "1",
            "gsa.global",
            Selection::Configured,
        );
        let view = ReportView::project(gsa_only, AttemptToken(12)).unwrap();
        assert!(view.active_external_config_sources().is_empty());

        // GOverlay wrapper (global profile) + Steam launch options env var
        let mut combined = gsa_advice::test_fixtures::defaults_clean();
        combined.launch.chain.wrappers = vec![Wrapper::Goverlay, Wrapper::GsaRun];
        combined.launch.goverlay_profiles = crate::settings::tests::goverlay_profile_example()
            .launch
            .goverlay_profiles;
        combined.launch.goverlay_profiles[0].scope = GoverlayScope::Global;
        proton_config::record(
            &mut combined.configuration.proton,
            "PROTON_LOG",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
        let view = ReportView::project(combined, AttemptToken(13)).unwrap();
        assert_eq!(
            view.active_external_config_sources(),
            vec!["GOverlay · Global profile", "Steam launch options"]
        );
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
        let (sender, events) = async_channel::unbounded();
        let slot = ProgressSlot::default();
        let mut service = WorkspaceService::from_test_channels(
            requests,
            events,
            slot.clone(),
            [event(AnalysisStage::CheckingGame).key.unwrap()].into(),
        );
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
                .try_send(JobEvent::Finished {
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

#[cfg(test)]
mod gap_source_tests {
    use super::*;

    #[test]
    fn all_heroic_and_collection_gap_sources_map_without_withheld_fallback() {
        for src in [
            "heroic.game",
            "heroic.gog",
            "heroic.gog_library",
            "heroic.legendary",
            "heroic.nile",
            "heroic.nile_library",
            "heroic.runner_defaults",
            "heroic.sideload",
            "lutris.runner_defaults",
            "steam.compatibility_resolution",
            "selected_runner",
            "launch_chain",
            "inherited_process_environment",
            "installed_launcher_build",
            "gsa.launch_profile",
            "goverlay.fgmod.script",
            "goverlay.fgmod.control_flow_and_runtime_effects",
            "goverlay.fgmod.dynamic_exports_omitted",
            "goverlay.wrapper_build_and_runtime_rewrites",
            "dlss_swapper.command_resolution_and_effects",
            "game_performance.command_resolution_and_effects",
            "wrapper_participation_config_precedence_and_versions",
            "game_specific_renderer_and_frame_generation_settings",
            "binary_candidates",
            "binary_collection_deadline",
            "binary_revision_and_effective_copy",
            "binary_search_depth",
            "gpu",
            "gpu_runtime_selection",
            "vulkan.devices",
            "runner.root",
            "runner.runtime_dependency",
            "runner.whole_build_and_effective_prefix_copies",
            "session_log.import",
            "cs2.saved_video",
            "cyberpunk.user_settings",
            "space_marine_2.platform_user_settings",
            "bodycam.engine_ini",
            "dxvk.fps_environment",
            "vkd3d.fps_environment",
            "controllers.ananicy_alternative",
            "controllers.ananicy_config",
            "controllers.ananicy_game_files",
            "controllers.ananicy_rules",
            "controllers.falcond.config",
            "wrapper.gamescope.host_file",
            "steam.launch_options.WINEPREFIX",
            "heroic.game.PROTONPATH",
        ] {
            assert_eq!(known_source(src), Some(src), "missing source: {src}");
        }
        assert!(known_source("/home/private/secret.txt").is_none());
    }

    #[test]
    fn steam_non_steam_shortcut_discovery_projects_without_withholding() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let steam_root = home.join(".local/share/Steam");
        std::fs::create_dir_all(steam_root.join("steamapps")).unwrap();
        std::fs::write(
            steam_root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"0\" {{ \"path\" \"{}\" }} }}",
                steam_root.display()
            ),
        )
        .unwrap();

        let shortcut_dir = home.join("games/custom-shortcut");
        let shortcut_exe = shortcut_dir.join("game.exe");
        std::fs::create_dir_all(&shortcut_dir).unwrap();
        std::fs::write(&shortcut_exe, b"MZ").unwrap();

        let mut sc = Vec::new();
        sc.push(0x00);
        sc.extend_from_slice(b"shortcuts\0");
        sc.push(0x00);
        sc.extend_from_slice(b"0\0");
        sc.push(0x02);
        sc.extend_from_slice(b"appid\0");
        sc.extend_from_slice(&314_159_265u32.to_le_bytes());
        sc.push(0x01);
        sc.extend_from_slice(b"AppName\0Non-Steam Shortcut Game\0");
        sc.push(0x01);
        sc.extend_from_slice(b"Exe\0");
        sc.extend_from_slice(format!("\"{}\"\0", shortcut_exe.display()).as_bytes());
        sc.push(0x01);
        sc.extend_from_slice(b"StartDir\0");
        sc.extend_from_slice(format!("{}\0", shortcut_dir.display()).as_bytes());
        sc.push(0x08);
        // Second shortcut without appid (falls back to shortcut:idx-1)
        sc.push(0x00);
        sc.extend_from_slice(b"1\0");
        sc.push(0x01);
        sc.extend_from_slice(b"AppName\0Index Slot Shortcut\0");
        sc.push(0x01);
        sc.extend_from_slice(b"Exe\0");
        sc.extend_from_slice(format!("\"{}\"\0", shortcut_exe.display()).as_bytes());
        sc.push(0x01);
        sc.extend_from_slice(b"StartDir\0");
        sc.extend_from_slice(format!("{}\0", shortcut_dir.display()).as_bytes());
        sc.push(0x08);
        sc.push(0x08);
        sc.push(0x08);

        let shortcuts_path = steam_root.join("userdata/1001/config/shortcuts.vdf");
        std::fs::create_dir_all(shortcuts_path.parent().unwrap()).unwrap();
        std::fs::write(&shortcuts_path, &sc).unwrap();

        let paths = collection::discovery::Paths {
            home: home.to_path_buf(),
            config: home.join(".config"),
            data: home.join(".local/share"),
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/usr/share".into(),
            etc: "/etc".into(),
        };
        let policies: collection::Policies = [(
            "steam-native".into(),
            collection::IntegrationPolicy::Enabled,
        )]
        .into_iter()
        .collect();
        let (games, report) = collection::discovery::discover(
            &collection::io::ReadOnly::new(None),
            &paths,
            &policies,
        );
        assert_eq!(
            games.len(),
            2,
            "expected both shortcuts discovered: {:?}",
            report.games
        );

        let view = DiscoveryView::project(&report);
        assert_eq!(view.withheld_installations, 0);
        assert_eq!(view.installations.len(), 2);
        for inst in &view.installations {
            assert!(
                inst.key.contains("-shortcut-"),
                "projected key should contain -shortcut-: {}",
                inst.key
            );
            assert_eq!(inst.steam_app_id(), None);
            assert!(gsa_core::model::GameId::try_from(inst.key.clone()).is_ok());
        }

        // Malformed empty shortcut id must still be rejected.
        let malformed_inst = Instance {
            id: "steam-native".into(),
            launcher: Launcher::Steam,
            installation: InstallationKind::Native,
            policy: collection::IntegrationPolicy::Enabled,
            detected: true,
            format: "keyvalues".into(),
        };
        let malformed_summary = GameSummary {
            key: "steam-native-shortcut--0123456789ab".into(),
            title: "Malformed".into(),
            instance: "steam-native".into(),
            build: None,
        };
        assert!(InstallationView::from_summary(&malformed_summary, &malformed_inst).is_none());
    }
}

#[cfg(any(test, feature = "test-fixtures"))]
#[cfg_attr(
    not(test),
    allow(dead_code, unused_imports, clippy::unwrap_used, clippy::expect_used)
)]
#[doc(hidden)]
pub mod advice_cross_tests;
#[cfg(any(test, feature = "test-fixtures"))]
#[cfg_attr(
    not(test),
    allow(dead_code, unused_imports, clippy::unwrap_used, clippy::expect_used)
)]
#[doc(hidden)]
pub mod collection_cross_tests;
