//! Automatic identity discovery and bounded collection under one selected-game guard.
mod adapters;
mod appinfo;
mod chain;
mod cs2;
mod discovery;
mod fgmod;
mod formats;
mod io;
mod lutris_library;
mod model;
pub(crate) mod nvapi;
pub use nvapi::{
    NvapiCopy, NvapiDeclaration, NvapiFeatureContext, NvapiMatch, NvapiReport, NvapiValue,
};
pub mod policy;
mod presentation;
mod progress;
pub use progress::{AnalysisObserver, AnalysisStage};
mod runner;
mod selection;
mod space_marine_2;
mod steam;
mod steam_execution;
mod system;
mod tools;
pub use discovery::{INSTANCE_IDS, Policies};
pub use model::*;

use crate::{
    guard::{Guard, GuardState},
    model::*,
    privacy::PrivatePath,
    storage::Registry,
};
use adapters::Collector;
use discovery::Paths;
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

pub fn analyze(game: &Game) -> Result<AutomaticReport, &'static str> {
    analyze_with_observer(game, &mut |_| {})
}

/// Observe actual work without changing collection ownership or report semantics.
pub fn analyze_with_observer(
    game: &Game,
    observer: &mut AnalysisObserver<'_>,
) -> Result<AutomaticReport, &'static str> {
    analyze_observed_with_guard(game, observer, Guard::start)
}

// Keep construction private: public entry points always use the real process guard.
// Observer-ordering tests can supply a guard without depending on host visibility.
fn analyze_observed_with_guard(
    game: &Game,
    observer: &mut AnalysisObserver<'_>,
    start_guard: impl FnOnce(&std::path::Path) -> Guard,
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
    analyze_guarded_observed(
        game,
        &paths,
        &root,
        &guard,
        &ReadOnly::new(Some(&guard)),
        observer,
    )
}

#[cfg(test)]
fn analyze_guarded(
    game: &Game,
    paths: &Paths,
    root: &std::path::Path,
    guard: &Guard,
) -> Result<AutomaticReport, &'static str> {
    analyze_guarded_observed(
        game,
        paths,
        root,
        guard,
        &ReadOnly::new(Some(guard)),
        &mut |_| {},
    )
}

fn analyze_guarded_observed(
    game: &Game,
    paths: &Paths,
    root: &std::path::Path,
    guard: &Guard,
    host: &impl Host,
    observer: &mut AnalysisObserver<'_>,
) -> Result<AutomaticReport, &'static str> {
    let mut c = Collector::new(host);
    let mut config = adapters::Configuration::default();
    let mut system = System::default();
    let mut binaries = Vec::new();
    if guard.reason().is_none() {
        // Discovery aliases must still identify the same installation.
        if host.resolve_root(&game.installation).ok().as_deref() != Some(root) {
            gap(
                &mut c.gaps,
                Area::Game,
                "installation.identity",
                CollectionIssue::Changed,
            );
        } else if guard.reason().is_none() {
            // Root revalidation was admitted; evidence work now actually begins.
            // Observing this boundary is never a permit for the subsequent reads.
            observer(AnalysisStage::CollectingEvidence);
            config = adapters::collect(&mut c, paths, game);
            if guard.reason().is_none() && !config.identity_changed {
                system = system::collect(
                    &mut c,
                    paths,
                    std::env::var("XDG_SESSION_TYPE").ok().as_deref(),
                );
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
                tools::collect(&mut c, &selected, &mut config);
                space_marine_2::collect(&mut c, &selected, &mut config);
                cs2::collect(&mut c, &selected, &mut config);
                binaries = selection::collect(&mut c, &selected, &config, guard);
                runner::identify_bundled(&mut config, &binaries);
            }
        }
    }
    let summary = guard.finish(false);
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
    let mut assessed = crate::rules::assess(&Registration {
        id: GameId::try_from(game.key.clone())?,
        profile_id: GameId::try_from("automatic".to_owned())?,
        installation: PrivatePath::new(root.to_owned())?,
        profile: config.profile.clone(),
    })?;
    let (nvapi, sources) = nvapi::assess_scoped(&binaries, config.nvapi_declarations, native)?;
    if native {
        assessed.settings.clear();
    }
    if summary.state != GuardState::Completed {
        crate::rules::withhold_interrupted(&mut assessed.settings);
    }
    assessed.sources.extend(collection_sources());
    assessed.sources.extend(sources);
    let mut report = AutomaticReport {
        schema_version: AutomaticSchemaVersion::V2,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor,
        tool_version: crate::VERSION.into(),
        status,
        game: game.into(),
        integration: game.instance.clone(),
        level1_while_running: RunningPolicy::Block,
        guard: summary,
        facts: config.profile,
        launch_chain: config.chain,
        runner_selection: config.runner_selection,
        execution: Some(config.execution),
        setting_sources: config.sources,
        system,
        configured_tools: config.tools,
        game_declarations: config.game_declarations,
        observations: c.observations,
        binaries,
        nvapi,
        coverage: c.gaps,
        settings: assessed.settings,
        sources: assessed.sources,
        knowledge_version: assessed.knowledge_version,
        knowledge_sha256: assessed.knowledge_sha256,
        advice_context: Some(crate::advice::Context {
            steam_app_id: (game.instance.launcher == Launcher::Steam)
                .then(|| game.local_id.parse::<u32>().ok())
                .flatten(),
            environment: config.tuning_declarations,
        }),
        advice: None,
    };
    report.advice = Some(crate::advice::assess(&report, false)?);
    Ok(report)
}

pub(crate) fn collection_sources() -> Vec<Source> {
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
    ].into_iter().map(|(id,url,revision,location)|Source {id:id.into(),url:url.into(),revision:revision.into(),location:location.into(),checked:if matches!(id,"C009" | "C010" | "C011" | "C012" | "C013" | "C014") {"2026-11-01".into()} else {"2026-10-31".into()},strength:EvidenceStrength::B}).collect()
}

pub fn schema() -> schemars::Schema {
    schemars::schema_for!(AutomaticReport)
}
pub fn discovery_schema() -> schemars::Schema {
    schemars::schema_for!(DiscoveryReport)
}
#[cfg(test)]
mod appinfo_tests;
#[cfg(test)]
mod tests;
