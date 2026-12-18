//! Automatic identity discovery and bounded collection under one selected-game guard.
#[doc(hidden)]
pub mod adapters;
#[doc(hidden)]
pub mod appinfo;
#[cfg(feature = "desktop")]
pub mod artwork;
pub mod binary_comparison;
#[doc(hidden)]
pub mod bodycam;
pub mod capabilities;
pub mod chain;
pub use chain::{
    ASSIGNMENT_FIX, ASSIGNMENT_REASON, launch_assignment_issue, safe_trailing_arg,
    unresolved_launch_setting,
};
pub mod controllers;
pub mod crash_logs;
#[doc(hidden)]
pub mod cs2;
pub mod cyberpunk;
#[doc(hidden)]
pub mod discovery;
pub mod environment;
#[doc(hidden)]
pub mod fgmod;
pub mod flatpak_overrides;
#[doc(hidden)]
pub mod formats;
pub mod frame_limits;
#[doc(hidden)]
pub mod game_tree;
#[doc(hidden)]
pub mod gamescope;
pub use gamescope::safe_flags as safe_gamescope_flags;
#[doc(hidden)]
pub mod gpu_names;
pub mod graphics;
pub mod graphics_config;
pub mod host_health;
pub mod host_snapshot;
pub use host_snapshot::HostSnapshot;
#[doc(hidden)]
pub mod io;
pub mod low_latency;
#[doc(hidden)]
pub mod lutris_library;
#[doc(hidden)]
pub mod lutris_wine;
pub mod mod_hygiene;
pub(crate) mod model;
#[doc(hidden)]
pub mod nvapi;
pub mod pacing;
pub use nvapi::{
    NvapiCopy, NvapiDeclaration, NvapiFeatureContext, NvapiMatch, NvapiReport, NvapiValue,
};
pub mod launcher_config;
pub mod policy;
pub mod prefix_integrity;
pub mod presentation;
mod progress;
pub mod proton_config;
pub mod protonfixes;
pub use progress::{AnalysisObserver, AnalysisStage};
pub mod renderer;
#[doc(hidden)]
pub mod runner;
pub use runner::proton_defaults_source;
#[doc(hidden)]
pub mod selection;
pub mod session_log;
#[doc(hidden)]
pub mod space_marine_2;
pub(crate) mod sqlite;
#[doc(hidden)]
pub mod steam;
#[doc(hidden)]
pub mod steam_execution;
#[doc(hidden)]
pub mod system;
#[doc(hidden)]
pub mod tools;
pub mod vulkan_probe;
pub mod wrappers;
pub use discovery::{INSTANCE_IDS, Policies};
pub use model::*;
#[cfg(any(test, feature = "test-fixtures"))]
#[doc(hidden)]
pub mod test_fixtures;

/// Result of running the legacy rules engine (supplied by `gsa-advice`).
#[derive(Clone, Debug, Default)]
pub struct RulesAssessment {
    pub settings: Vec<gsa_core::model::SettingReport>,
    pub sources: Vec<gsa_core::model::Source>,
    pub knowledge_version: String,
    pub knowledge_sha256: String,
}

/// Pluggable rule/advice evaluation hook supplied by `gsa-advice`.
pub trait AssessmentEngine: Sync {
    fn assess_rules(
        &self,
        registration: &gsa_core::model::Registration,
        interrupted: bool,
    ) -> Result<RulesAssessment, &'static str>;

    fn assess_advice(
        &self,
        report: &AutomaticReport,
    ) -> Result<Option<gsa_core::advice_model::Report>, &'static str>;
}

/// Default no-op engine for collection-only callers/tests without `gsa-advice`.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoopAssessmentEngine;

impl AssessmentEngine for NoopAssessmentEngine {
    fn assess_rules(
        &self,
        _registration: &gsa_core::model::Registration,
        _interrupted: bool,
    ) -> Result<RulesAssessment, &'static str> {
        Ok(RulesAssessment::default())
    }

    fn assess_advice(
        &self,
        _report: &AutomaticReport,
    ) -> Result<Option<gsa_core::advice_model::Report>, &'static str> {
        Ok(None)
    }
}

/// Cooperative cancellation token shared across discovery and batch assessments.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(
            false,
        )))
    }

    pub fn cancel(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }

    pub fn reset(&self) {
        self.0.store(false, std::sync::atomic::Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Acquire)
    }
}

/// Public build context is numeric Steam manifest metadata, never an imported-log identity.
pub fn current_build(report: &AutomaticReport) -> Option<&str> {
    report.game.build.as_deref().filter(|s| {
        report.integration.launcher == Launcher::Steam
            && !s.is_empty()
            && s.len() <= 20
            && s.bytes().all(|b| b.is_ascii_digit())
            && report
                .evidence
                .observations
                .iter()
                .any(|o| o.source == "steam.manifest")
            && !report.evidence.coverage.iter().any(|g| {
                matches!(
                    g.source.as_str(),
                    "steam.manifest" | "selected_configuration" | "installation.identity"
                )
            })
    })
}

use crate::guard::{Guard, GuardState};
use adapters::Collector;
use discovery::Paths;
use gsa_core::{model::*, privacy::PrivatePath, registry::Registry};
use io::{Host, ReadOnly};
pub use presentation::{discovery_text, text};
use std::path::PathBuf;

pub fn discover() -> Result<(Vec<Game>, DiscoveryReport), &'static str> {
    discover_with_observer(&mut |_| {})
}

/// Discover identities with best-effort, synchronous work notifications.
pub fn discover_with_observer(
    observer: &mut AnalysisObserver<'_>,
) -> Result<(Vec<Game>, DiscoveryReport), &'static str> {
    observer(AnalysisStage::DiscoveringGames);
    let paths = Paths::environment()?;
    let policies = policy::load()?;
    let host = ReadOnly::new(None);
    let (mut games, mut report) = discovery::discover(&host, &paths, &policies);
    let registry = Registry::from_environment()?;
    let instance = Instance {
        id: "manual".into(),
        launcher: Launcher::Manual,
        installation: InstallationKind::Manual,
        policy: IntegrationPolicy::Enabled,
        detected: true,
        format: "registration-v1".into(),
    };
    let registrations = match registry.list() {
        Ok(keys) => keys,
        Err(_) => {
            gap(
                &mut report.coverage,
                Area::Discovery,
                "manual.registry",
                CollectionIssue::Unreadable,
            );
            Vec::new()
        }
    };
    if registrations.len() > 4096 {
        gap(
            &mut report.coverage,
            Area::Discovery,
            "manual.registry",
            CollectionIssue::Limit,
        );
    }
    for key in registrations.into_iter().take(4096) {
        match registry.load(&key.game_id, &key.profile_id) {
            Ok(registration) => {
                let local_id = format!("{}.{}", key.game_id, key.profile_id);
                let installation = registration.installation.for_guard().to_owned();
                let key = discovery::key(&instance, &local_id, &installation);
                games.push(Game {
                    key,
                    title: format!("{} ({})", registration.id, registration.profile_id),
                    instance: instance.clone(),
                    installation,
                    launcher_root: PathBuf::new(),
                    config_root: PathBuf::new(),
                    index: PathBuf::new(),
                    local_id,
                    executable: None,
                    build: None,
                    support_tool: false,
                    library_index: None,
                });
            }
            Err(_) => gap(
                &mut report.coverage,
                Area::Discovery,
                "manual.registration",
                CollectionIssue::Unreadable,
            ),
        }
    }
    report.instances.push(instance);
    games.sort_by(|a, b| a.key.cmp(&b.key));
    report.games = games.iter().map(GameSummary::from).collect();
    Ok((games, report))
}

pub fn analyze_with_engine(
    game: &Game,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    analyze_with_observer_and_engine(game, &mut |_| {}, engine)
}

/// Read-only check for launcher-level OptiScaler/fgmod indicators used when
/// user-triggered remediation resolves targets without `--file`.
pub fn launcher_mod_indicator_for_game(game: &Game) -> bool {
    let Ok(paths) = Paths::environment() else {
        return false;
    };
    let host = ReadOnly::new(None);
    let mut c = Collector::with_paths(&host, &paths, &game.key);
    let config = adapters::collect(&mut c, &paths, game);
    mod_hygiene::has_optiscaler_or_fgmod_indicator(&config)
}

/// Observe actual work without changing collection ownership or report semantics.
pub fn analyze_with_observer_and_engine(
    game: &Game,
    observer: &mut AnalysisObserver<'_>,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    analyze_observed_with_guard(game, observer, Guard::start, engine)
}

/// Import one explicit local Proton log during the same guarded assessment.
pub fn analyze_with_log_and_engine(
    game: &Game,
    log: &PrivatePath,
    observer: &mut AnalysisObserver<'_>,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    analyze_observed_with_log(game, observer, Guard::start, Some(log.for_guard()), engine)
}

/// Analyze one game while optionally reusing a precomputed [`HostSnapshot`]
/// and cooperative [`CancelToken`].
pub fn analyze_with_snapshot_and_log_and_engine(
    game: &Game,
    snapshot: Option<&HostSnapshot>,
    log: Option<&PrivatePath>,
    cancel: Option<&CancelToken>,
    observer: &mut AnalysisObserver<'_>,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err("assessment cancelled");
    }
    observer(AnalysisStage::CheckingInstallation);
    let paths = Paths::environment()?;
    let root = ReadOnly::new(None)
        .resolve_root(&game.installation)
        .map_err(|_| "selected installation is unavailable")?;
    if root == std::path::Path::new("/") {
        return Err("invalid installation root");
    }
    if cancel.is_some_and(CancelToken::is_cancelled) {
        return Err("assessment cancelled");
    }
    observer(AnalysisStage::CheckingGame);
    let guard = Guard::start(&root);
    analyze_guarded_with_snapshot_and_log(
        game,
        &paths,
        &root,
        &guard,
        &ReadOnly::new(Some(&guard)),
        observer,
        log.map(PrivatePath::for_guard),
        snapshot,
        cancel,
        engine,
    )
}

/// Analyze multiple games in parallel across `min(4, available_parallelism)` threads,
/// sharing one [`HostSnapshot`] and respecting [`CancelToken`].
pub fn analyze_batch_with_engine<F>(
    games: &[Game],
    snapshot: Option<&HostSnapshot>,
    cancel: &CancelToken,
    engine: &dyn AssessmentEngine,
    mut on_progress: F,
) -> Vec<(String, Result<AutomaticReport, &'static str>)>
where
    F: FnMut(usize, usize, &str) + Send,
{
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};

    if games.is_empty() {
        return Vec::new();
    }
    let owned_snapshot;
    let effective_snapshot = if let Some(s) = snapshot {
        Some(s)
    } else {
        owned_snapshot = HostSnapshot::collect_for_games(games, cancel);
        owned_snapshot.as_ref()
    };

    let worker_count = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .clamp(1, 4)
        .min(games.len());
    type BatchSlot = Mutex<Option<(String, Result<AutomaticReport, &'static str>)>>;
    let slots: Vec<BatchSlot> = (0..games.len()).map(|_| Mutex::new(None)).collect();
    let next_index = AtomicUsize::new(0);
    let completed = AtomicUsize::new(0);
    let progress_lock = Mutex::new(&mut on_progress);

    std::thread::scope(|scope| {
        for _ in 0..worker_count {
            scope.spawn(|| {
                loop {
                    if cancel.is_cancelled() {
                        break;
                    }
                    let idx = next_index.fetch_add(1, Ordering::Relaxed);
                    if idx >= games.len() {
                        break;
                    }
                    let game = &games[idx];
                    let result = analyze_with_snapshot_and_log_and_engine(
                        game,
                        effective_snapshot,
                        None,
                        Some(cancel),
                        &mut |_| {},
                        engine,
                    );
                    *slots[idx].lock().unwrap_or_else(|e| e.into_inner()) =
                        Some((game.key.clone(), result));
                    let done = completed.fetch_add(1, Ordering::Relaxed) + 1;
                    if let Ok(mut cb) = progress_lock.lock() {
                        cb(done, games.len(), &game.title);
                    }
                }
            });
        }
    });

    let mut out = Vec::with_capacity(games.len());
    for (idx, slot) in slots.into_iter().enumerate() {
        if let Some(item) = slot.into_inner().unwrap_or_else(|e| e.into_inner()) {
            out.push(item);
        } else {
            out.push((games[idx].key.clone(), Err("assessment cancelled")));
        }
    }
    out
}

// Keep construction private: public entry points always use the real process guard.
// Observer-ordering tests can supply a guard without depending on host visibility.
pub fn analyze_observed_with_guard(
    game: &Game,
    observer: &mut AnalysisObserver<'_>,
    start_guard: impl FnOnce(&std::path::Path) -> Guard,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    analyze_observed_with_log(game, observer, start_guard, None, engine)
}

fn analyze_observed_with_log(
    game: &Game,
    observer: &mut AnalysisObserver<'_>,
    start_guard: impl FnOnce(&std::path::Path) -> Guard,
    log: Option<&std::path::Path>,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    observer(AnalysisStage::CheckingInstallation);
    let paths = Paths::environment()?;
    // Root resolution is identity discovery, before any settings or binary reads.
    let root = ReadOnly::new(None)
        .resolve_root(&game.installation)
        .map_err(|_| "selected installation is unavailable")?;
    if root == std::path::Path::new("/") {
        return Err("invalid installation root");
    }
    observer(AnalysisStage::CheckingGame);
    let guard = start_guard(&root);
    analyze_guarded_with_log(
        game,
        &paths,
        &root,
        &guard,
        &ReadOnly::new(Some(&guard)),
        observer,
        log,
        engine,
    )
}

#[cfg(any(test, feature = "test-fixtures"))]
pub fn analyze_guarded(
    game: &Game,
    paths: &Paths,
    root: &std::path::Path,
    guard: &Guard,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    analyze_guarded_observed(
        game,
        paths,
        root,
        guard,
        &ReadOnly::new(Some(guard)),
        &mut |_| {},
        engine,
    )
}

#[cfg(any(test, feature = "test-fixtures"))]
pub fn analyze_guarded_observed(
    game: &Game,
    paths: &Paths,
    root: &std::path::Path,
    guard: &Guard,
    host: &impl Host,
    observer: &mut AnalysisObserver<'_>,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    analyze_guarded_with_log(game, paths, root, guard, host, observer, None, engine)
}

#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn analyze_guarded_with_log(
    game: &Game,
    paths: &Paths,
    root: &std::path::Path,
    guard: &Guard,
    host: &impl Host,
    observer: &mut AnalysisObserver<'_>,
    log: Option<&std::path::Path>,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    analyze_guarded_with_snapshot_and_log(
        game, paths, root, guard, host, observer, log, None, None, engine,
    )
}

#[allow(clippy::too_many_arguments)]
fn analyze_guarded_with_snapshot_and_log(
    game: &Game,
    paths: &Paths,
    root: &std::path::Path,
    guard: &Guard,
    host: &impl Host,
    observer: &mut AnalysisObserver<'_>,
    log: Option<&std::path::Path>,
    snapshot: Option<&HostSnapshot>,
    cancel: Option<&CancelToken>,
    engine: &dyn AssessmentEngine,
) -> Result<AutomaticReport, &'static str> {
    let mut c = Collector::with_paths(host, paths, &game.key);
    let mut config = adapters::Configuration::default();
    let mut system = System::default();
    let mut binaries = Vec::new();
    let mut imported_log = None;
    let mut controllers = None;
    if guard.reason().is_none() && !cancel.is_some_and(CancelToken::is_cancelled) {
        // Discovery aliases must still identify the same installation.
        if host.resolve_root(&game.installation).ok().as_deref() != Some(root) {
            gap(
                &mut c.gaps,
                Area::Game,
                "installation.identity",
                CollectionIssue::Changed,
            );
        } else if guard.reason().is_none() && !cancel.is_some_and(CancelToken::is_cancelled) {
            // Root revalidation was admitted; evidence work now actually begins.
            // Observing this boundary is never a permit for the subsequent reads.
            observer(AnalysisStage::CollectingEvidence);
            config = adapters::collect_with_snapshot(&mut c, paths, game, snapshot);
            if guard.reason().is_none() && !config.identity_changed && !config.native_scope() {
                if let Some(app_id) = game.steam_app_id() {
                    if let Some(runner_root) = config.runner.clone() {
                        runner::collect_app_defaults(&mut c, &runner_root, app_id, &mut config);
                    }
                    protonfixes::collect(&mut c, paths, game, &mut config, app_id);
                } else if matches!(
                    game.instance.launcher,
                    Launcher::Lutris
                        | Launcher::Heroic
                        | Launcher::Faugus
                        | Launcher::Bottles
                        | Launcher::Itch
                ) || (matches!(
                    game.instance.launcher,
                    Launcher::Steam | Launcher::Manual
                ) && (config.chain.umu_requested
                    || config.tool_paths.contains_key("PROTONPATH")
                    || config.runner.is_some()))
                {
                    protonfixes::collect_non_steam(&mut c, paths, game, &mut config);
                }
            }
            if guard.reason().is_none() && !config.identity_changed {
                if let Some(snap) = snapshot {
                    system = snap.system_report.clone();
                    c.observations
                        .extend(snap.system_observations.iter().cloned());
                    c.gaps.extend(snap.system_gaps.iter().cloned());
                } else {
                    system = system::collect(
                        &mut c,
                        paths,
                        std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
                    );
                }
                if system.gpus.len() == 1 {
                    config.profile.system.gpu_vendor = Fact {
                        value: Some(system.gpus[0].vendor),
                        origin: Origin::SystemDetection,
                        kind: FactKind::Included,
                    };
                }
            }
            if guard.reason().is_none() && !config.identity_changed {
                let mut selected = game.clone();
                selected.installation = root.to_owned();
                selected.executable = game.executable.as_deref().and_then(|exe| {
                    if let Ok(rel) = exe.strip_prefix(&game.installation) {
                        Some(root.join(rel))
                    } else if exe.starts_with(root) {
                        Some(exe.to_owned())
                    } else {
                        host.resolve_root(exe)
                            .ok()
                            .filter(|resolved| resolved.starts_with(root))
                    }
                });
                let game_fs_type = system::probe_filesystem_type(&selected.installation);
                let prefix_fs_type = config
                    .prefix
                    .as_deref()
                    .and_then(system::probe_filesystem_type);
                let game_free_bytes = host_health::probe_free_bytes(c.host, &selected.installation);
                let prefix_free_bytes = config
                    .prefix
                    .as_deref()
                    .and_then(|p| host_health::probe_free_bytes(c.host, p));
                let flatpak_overrides =
                    flatpak_overrides::collect(&mut c, paths, &selected, &config);
                let prefix_integrity = prefix_integrity::collect(&mut c, &config);
                if game_fs_type.is_some()
                    || prefix_fs_type.is_some()
                    || game_free_bytes.is_some()
                    || prefix_free_bytes.is_some()
                    || flatpak_overrides.is_some()
                    || prefix_integrity.is_some()
                {
                    let telemetry = system.telemetry.get_or_insert_with(Default::default);
                    if game_fs_type.is_some() {
                        telemetry.game_fs_type = game_fs_type;
                    }
                    if prefix_fs_type.is_some() {
                        telemetry.prefix_fs_type = prefix_fs_type;
                    }
                    if game_free_bytes.is_some() || prefix_free_bytes.is_some() {
                        let disk = telemetry.disk_free.get_or_insert_with(Default::default);
                        if game_free_bytes.is_some() {
                            disk.game_free_bytes = game_free_bytes;
                        }
                        if prefix_free_bytes.is_some() {
                            disk.prefix_free_bytes = prefix_free_bytes;
                        }
                    }
                    if flatpak_overrides.is_some() {
                        telemetry.flatpak_overrides = flatpak_overrides;
                    }
                    if prefix_integrity.is_some() {
                        telemetry.prefix_integrity = prefix_integrity;
                    }
                }
                tools::collect(&mut c, &selected, &mut config);
                pacing::collect(&mut c, paths, &selected, &mut config);
                bodycam::collect(&mut c, &selected, &mut config);
                space_marine_2::collect(&mut c, &selected, &mut config);
                cyberpunk::collect(&mut c, &selected, &mut config);
                cs2::collect(&mut c, &selected, &mut config);

                let game_tree = game_tree::GameTreeIndex::build(
                    c.host,
                    &selected.installation,
                    Some(guard),
                    cancel,
                );
                let mut runner_get = |resolved_root: &std::path::Path, rev: Option<&str>| {
                    snapshot.and_then(|s| s.cached_runner(resolved_root, rev))
                };
                let mut runner_put =
                    |resolved_root: &std::path::Path,
                     rev: Option<&str>,
                     entry: selection::CachedRunnerBinaries| {
                        if let Some(s) = snapshot {
                            s.store_runner(resolved_root, rev, entry);
                        }
                    };
                let mut runner_put_opt: Option<selection::RunnerCachePut<'_>> =
                    if snapshot.is_some() {
                        Some(&mut runner_put)
                    } else {
                        None
                    };
                binaries = selection::collect_with_index_and_store(
                    &mut c,
                    &selected,
                    &mut config,
                    guard,
                    &game_tree,
                    if snapshot.is_some() {
                        Some(&mut runner_get)
                    } else {
                        None
                    },
                    &mut runner_put_opt,
                );
                mod_hygiene::collect_with_index(&mut c, &selected, &mut config, guard, &game_tree);
                crash_logs::collect(&mut c, &mut config, guard);
                runner::identify_bundled(&mut config, &binaries);
                if guard.reason().is_none()
                    && let Some(path) = log
                {
                    imported_log = session_log::collect(&mut c, game, path);
                }
                if guard.reason().is_none() {
                    controllers = Some(
                        if let Some(snap) = snapshot
                            && let Some(indices) = snap.controllers_indices.as_ref()
                        {
                            controllers::collect_game_from_base_with_index(
                                &mut c,
                                &selected,
                                &snap.controllers_base,
                                &snap.controllers_observations,
                                &snap.controllers_gaps,
                                indices,
                                &game_tree,
                            )
                        } else {
                            controllers::collect_game_with_index(
                                &mut c, paths, &selected, &game_tree,
                            )
                        },
                    );
                }
            }
        }
    }
    let summary = guard.finish(false);
    if summary.state != GuardState::Completed {
        imported_log = None;
    }
    let status = match summary.state {
        GuardState::Blocked => AnalysisStatus::Blocked,
        GuardState::Aborted => AnalysisStatus::Aborted,
        GuardState::Failed => AnalysisStatus::Failed,
        _ => AnalysisStatus::Partial,
    };
    gap(
        &mut c.gaps,
        Area::Game,
        "runtime_use",
        CollectionIssue::RuntimeUnknown,
    );
    let native = config.native_scope();
    if !native {
        gap(
            &mut c.gaps,
            Area::Game,
            "delayed_imports_and_dynamic_loading",
            CollectionIssue::NotCollected,
        );
    }
    gap(
        &mut c.gaps,
        Area::Launcher,
        "real_launch_chains",
        CollectionIssue::LauncherChainsUnverified,
    );
    if game.instance.launcher == Launcher::Manual {
        gap(
            &mut c.gaps,
            Area::Launcher,
            "manual_path_only_saved_facts_not_imported",
            CollectionIssue::NotCollected,
        );
    }
    if summary.partial_insight_processes > 0 {
        gap(
            &mut c.gaps,
            Area::Game,
            "partial_process_insight",
            CollectionIssue::NotCollected,
        );
    }
    observer(AnalysisStage::AssessingResults);
    let registration = Registration {
        id: GameId::try_from(game.key.clone())?,
        profile_id: GameId::try_from("automatic".to_owned())?,
        installation: PrivatePath::new(root.to_owned())?,
        profile: config.profile.clone(),
    };
    let mut assessed =
        engine.assess_rules(&registration, summary.state != GuardState::Completed)?;
    let (nvapi, sources) = nvapi::assess_scoped(&binaries, config.nvapi_declarations, native)?;
    if native {
        assessed.settings.clear();
    }
    assessed.sources.extend(collection_sources());
    assessed.sources.extend(sources);
    let proton_options_checked = game.instance.launcher == Launcher::Steam
        && config.execution.platform == LaunchPlatform::Windows
        && config.chain.status == ChainStatus::Supported;
    let mut report = AutomaticReport {
        schema_version: AutomaticSchemaVersion::V3,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor,
        tool_version: gsa_core::VERSION.into(),
        status,
        game: game.into(),
        integration: game.instance.clone(),
        level1_while_running: RunningPolicy::Block,
        guard: summary,
        runner: RunnerReport {
            selection: config.runner_selection,
            execution: Some(config.execution),
            components: config.runner_components,
            app_defaults: config.runner_app_defaults,
            local_protonfixes: config.local_protonfixes,
            capabilities: config.runner_capabilities,
        },
        launch: LaunchReport {
            facts: config.profile,
            chain: config.chain,
            setting_sources: config.sources,
            environment_layers: config.environment_layers,
            goverlay_profiles: config.goverlay_profiles,
            launcher_configuration: config.launcher_configuration,
            wrapper_files: config.wrapper_files,
        },
        configuration: ConfigurationReport {
            graphics: config.graphics_configuration,
            proton: config.proton_configuration,
            pacing: config.pacing,
            tools: config.tools,
            game_declarations: config.game_declarations,
            nvapi,
        },
        system,
        inspection: InspectionReport {
            binaries,
            anti_cheat_hints: config.anti_cheat_hints,
            mod_hygiene: config.mod_hygiene,
            d3d12_crash_evidence: config.d3d12_crash_evidence,
            controllers,
            session_log: imported_log,
            game_probes: config.game_probes,
            goal: ComparisonGoal::default(),
        },
        evidence: EvidenceReport {
            observations: c.observations,
            coverage: c.gaps,
        },
        knowledge: KnowledgeReport {
            version: assessed.knowledge_version,
            sha256: assessed.knowledge_sha256,
            sources: assessed.sources,
        },
        assessment: AssessmentReport {
            settings: assessed.settings,
            advice_context: Some(gsa_core::advice_model::Context {
                steam_app_id: game.steam_app_id(),
                environment: config.tuning_declarations,
                proton_options_checked,
            }),
            advice: None,
        },
    };
    report.assessment.advice = engine.assess_advice(&report)?;
    Ok(report)
}

pub fn collection_sources() -> Vec<Source> {
    [
        ("C001","https://github.com/Matoking/protontricks","aa8f1b1337e9c2c1bbd79f1d1d1537d22374036e","src/protontricks/steam.py (1.13.0); Steam build unknown"),
        ("C002","https://github.com/Faugus/faugus-launcher","bc87d336bb76804c1d747e95a33274e67058be23","faugus/{path_manager,runner,config_manager}.py (2.5.4)"),
        ("C003","https://github.com/Faugus/faugus-launcher","e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb","faugus/runner.py (2.5.5)"),
        ("C004","https://github.com/lutris/lutris","159d7a21e5f171b815328e7e85aa40cfc3125ac8","lutris/{config,settings,database/{games,schema,categories},gui/lutriswindow}.py (0.5.22); library visibility and mapping-only YAML"),
        ("C005","https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher","59fd6cc39418415dec5c99339d63fd4d62f1d584","src/backend/{game_config,config,constants/paths}.ts (2.22.4); Legendary only"),
        ("C006","https://github.com/benjamimgois/goverlay","1e7284a695bc3e6097b37f4d10edc52515f72d27","bgmod.lpr (1.9.4); declarations only"),
        ("C007","https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Runtime/Engine/UGameUserSettings?application_version=5.6","5.6","GameUserSettings config; VSync and integral frame-limit declarations only"),
        ("C008","https://github.com/ValvePython/vdf/blob/v3.4/vdf/__init__.py","3.4","Binary KeyValues tag constants; bounded appinfo v28/v29 subset"),
        ("C009","https://github.com/ValveSoftware/steam-runtime/blob/63a2b0050a4466a92b5c314eef1e0de93c5f53f4/README.md","63a2b0050a4466a92b5c314eef1e0de93c5f53f4","Native Linux runtimes and Proton runtime dependencies; official runtime app IDs"),
        ("C010","https://wiki.archlinux.org/index.php?title=Steam&oldid=887938#Launch_options","887938","Literal argument-only launch options versus %command% substitution; no shell evaluation"),
        ("C011","https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/compatibilitytool.vdf.template","bc896217ffcd67f892f952b010f898fe7bd0f0a1","Configured custom-tool from_oslist/to_oslist; independent of runtime dependency"),
        ("C012","https://github.com/benjamimgois/goverlay/blob/a78db94c1fdd2dd9b6c4e9eb2f19904f03fdf20d/overlayunit.pas","a78db94c1fdd2dd9b6c4e9eb2f19904f03fdf20d","Legacy fgmod export insertion after Execute the original command; literal declarations only, not script identity or evaluated effects"),
        ("C013","https://github.com/CachyOS/CachyOS-Settings/tree/f79b237defab24c45c1d49ad570abd9d3dc03609/usr/bin","f79b237defab24c45c1d49ad570abd9d3dc03609","dlss-swapper and game-performance wrapper names; launcher requests, not local executable identity"),
        ("C014","https://github.com/SteamDatabase/GameTracking-CS2/blob/00037586b57e4f3efabf50076a15ce2a6c2f3004/DumpSource2/convars.txt#L8319-L8320","00037586b57e4f3efabf50076a15ce2a6c2f3004","Mirrored game convar description: r_low_latency 0 off, 1 on, 2 NVIDIA-only on + boost; saved-value label, not runtime support or tuning advice"),
        ("C015","https://github.com/ValveSoftware/gamescope/blob/309eee74f967d458cf71836619132010f88ee796/src/main.cpp","309eee74f967d458cf71836619132010f88ee796","src/main.cpp and src/steamcompmgr.cpp: ordered foreground/background and refresh-divisor arguments, mangoapp request; installed version and runtime participation unknown"),
        ("C016","https://github.com/flightlessmango/MangoHud/tree/992103e4fb744897826de04ea00a2f71e7018214","992103e4fb744897826de04ea00a2f71e7018214","README, data/MangoHud.conf, src/config.cpp and src/overlay_params.cpp (0.8.4): explicit file/environment precedence, selectable caps and initial override; auto-discovered files remain candidates"),
        ("C017","https://github.com/doitsujin/dxvk/tree/b1a1c99ab52b687cf950d62c88bc2fa316b41663","b1a1c99ab52b687cf950d62c88bc2fa316b41663","README, dxvk.conf and src/util/config/config.cpp (3.1.1): ordered file/environment declarations and executable sections; no installed version, renderer or runtime identity"),
        ("C018","https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/proton","bc896217ffcd67f892f952b010f898fe7bd0f0a1","Proton log header and SteamGameId; imported historical statements, not current setup identity"),
        ("C019","https://github.com/jp7677/dxvk-nvapi/tree/9c0f214cb66b543ed6604ef04c29fde98832dc77/src","9c0f214cb66b543ed6604ef04c29fde98832dc77","nvapi.cpp, nvapi_d3d.cpp, util/util_statuscode.h: build-supplied banner, sleep/mode/marker outcomes, ignored markers and suppressed repeated info results; no downstream success inference"),
        ("C020","https://github.com/CachyOS/proton-cachyos/blob/26827b131c93a1ef9e29f27e0260f1051fccbff5/utilities.py","26827b131c93a1ef9e29f27e0260f1051fccbff5","log_environment: bounded inherited-environment subsection in Proton logs; values discarded, never runtime evidence"),
        ("C021","https://github.com/wine-mirror/wine/blob/db11d0fe6a169c457e23d007e20404643d067aa8/dlls/ntdll/loader.c","db11d0fe6a169c457e23d007e20404643d067aa8","Wine 11.0 build_module loaddll trace: allowlisted module names and native/builtin load type; no path export, loaded-byte or process identity"),
        ("C022","https://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/libs/vkd3d/swapchain.c","0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506","README frame-rate limit: VKD3D_FRAME_RATE positive cap and zero uncapped; swapchain.c waitable handle creation, mode and tagged-present messages, VKD3D_SWAPCHAIN_DEBUG_LATENCY capture flag; not runtime proof"),
        ("C023","https://github.com/netborg-afps/vkd3d-low-latency/tree/f4e0518cdd35fee0629e25367422bcbc17cbc122/libs/vkd3d","f4e0518cdd35fee0629e25367422bcbc17cbc122","framepacer/framepacer.cpp, framepacer/util/util_log.h and swapchain.c: software-pacer initialization/fallback, independent of NV_low_latency2; standard mode diagnostics omitted"),
        ("C024","https://github.com/FeralInteractive/gamemode/tree/c54d6d4243b0dd0afcb49f2c9836d432da171a2b","c54d6d4243b0dd0afcb49f2c9836d432da171a2b","README configuration layering and example/gamemode.ini: literal renice declarations only; daemon working-directory overrides, installed version and active policy ownership unresolved"),
        ("C025","https://github.com/doitsujin/dxvk/releases/tag/v3.0","97fe0c66f89d3c8977578e1b500907306d4af536","Frame rate limiter: DXVK_FRAME_RATE removed in upstream 3.0; older releases and forks unverified; saved declaration only, not an active cap"),
        ("C026","https://github.com/ValveSoftware/Proton/blob/bc896217ffcd67f892f952b010f898fe7bd0f0a1/Makefile.in","bc896217ffcd67f892f952b010f898fe7bd0f0a1","dxvk, dxvk-nvapi and vkd3d-proton post-source rules: packaged submodule status in files/lib/wine/*/version; reported source metadata, not authenticated or loaded DLL identity"),
    ].into_iter().map(|(id,url,revision,location)|Source {id:id.into(),url:url.into(),revision:revision.into(),location:location.into(),checked:if matches!(id,"C022" | "C025" | "C026") { "2026-11-09".into() } else if id == "C024" { "2026-11-08".into() } else if matches!(id,"C016" | "C017" | "C018" | "C019" | "C020" | "C021" | "C022" | "C023") { "2026-11-07".into() } else if id == "C015" { "2026-11-06".into() } else if matches!(id,"C009" | "C010" | "C011" | "C012" | "C013" | "C014") {"2026-11-01".into()} else {"2026-10-31".into()},strength:EvidenceStrength::B}).collect()
}

#[cfg(feature = "schema")]
pub fn schema() -> schemars::Schema {
    schemars::schema_for!(AutomaticReport)
}
#[cfg(feature = "schema")]
pub fn discovery_schema() -> schemars::Schema {
    schemars::schema_for!(DiscoveryReport)
}
#[cfg(test)]
mod appinfo_tests;
#[cfg(test)]
mod tests;

#[cfg(test)]
mod executable_rebase_tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::os::unix::fs::symlink;

    #[test]
    fn symlinked_game_root_rebases_selected_executable_for_prioritization() {
        let tmp = tempfile::tempdir().unwrap();
        let real_home = tmp.path().join("var_home/user");
        let real_game = real_home.join("games/demo");
        std::fs::create_dir_all(&real_game).unwrap();
        let sym_home = tmp.path().join("home");
        symlink(tmp.path().join("var_home"), &sym_home).unwrap();
        let sym_game = sym_home.join("user/games/demo");

        // Create >20 executables so alphabetical truncation would drop `z_selected.exe`
        // unless `selected.executable` is rebased onto the canonicalized `root`.
        for i in 0..24 {
            std::fs::write(real_game.join(format!("{i:02}.exe")), b"MZ_OTHER").unwrap();
        }
        // Minimal valid PE32+ image so in-process inspection returns sha256 + evidence.
        let mut pe = vec![0u8; 0x108];
        pe[0..2].copy_from_slice(b"MZ");
        pe[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        pe[0x80..0x84].copy_from_slice(b"PE\0\0");
        pe[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes()); // x86_64
        pe[0x94..0x96].copy_from_slice(&0x0070u16.to_le_bytes()); // SizeOfOptionalHeader
        pe[0x96..0x98].copy_from_slice(&0x0022u16.to_le_bytes()); // EXECUTABLE_IMAGE | LARGE_ADDRESS_AWARE
        pe[0x98..0x9a].copy_from_slice(&0x020bu16.to_le_bytes()); // PE32+ magic
        std::fs::write(real_game.join("z_selected.exe"), &pe).unwrap();
        let expected_sha = format!("{:x}", Sha256::digest(&pe));

        let lutris_game = tmp.path().join("data/lutris/games/demo.yml");
        std::fs::create_dir_all(lutris_game.parent().unwrap()).unwrap();
        std::fs::write(
            &lutris_game,
            format!(
                "runner: wine\ngame:\n  exe: {}\n",
                sym_game.join("z_selected.exe").display()
            ),
        )
        .unwrap();

        let paths = Paths {
            home: sym_home.join("user"),
            config: tmp.path().join("config"),
            data: tmp.path().join("data"),
            sys: "/sys".into(),
            proc: "/proc".into(),
            share: "/usr/share".into(),
            etc: "/etc".into(),
        };
        let policies: Policies = [("lutris-native".into(), IntegrationPolicy::Enabled)]
            .into_iter()
            .collect();
        let host = ReadOnly::new(None);
        let (games, _) = discovery::discover(&host, &paths, &policies);
        let game = games
            .into_iter()
            .find(|g| g.instance.id == "lutris-native")
            .expect("lutris demo game discovered");
        assert_eq!(game.installation, sym_game);
        assert_eq!(
            game.executable.as_deref(),
            Some(sym_game.join("z_selected.exe").as_path())
        );

        let guard = Guard::start(&real_game);
        let report = analyze_guarded_observed(
            &game,
            &paths,
            &real_game,
            &guard,
            &ReadOnly::new(Some(&guard)),
            &mut |_| {},
            &NoopAssessmentEngine,
        )
        .unwrap();
        assert_eq!(report.inspection.binaries.len(), 20);
        assert_eq!(report.inspection.binaries[0].role, "executable");
        assert_eq!(report.inspection.binaries[0].result.slot, 1);
        assert_eq!(
            report.inspection.binaries[0]
                .result
                .sha256
                .as_ref()
                .map(|d| d.as_str()),
            Some(expected_sha.as_str())
        );
    }
}
