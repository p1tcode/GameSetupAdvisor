//! Automatic identity discovery and bounded collection under one selected-game guard.
mod adapters;
mod discovery;
mod formats;
mod io;
mod model;
pub mod policy;
mod selection;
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
use std::{fmt::Write, path::PathBuf};

pub fn discover() -> Result<(Vec<Game>, DiscoveryReport), &'static str> {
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
    let paths = Paths::environment()?;
    // Root resolution is identity discovery, before any settings or binary reads.
    let root = ReadOnly::new(None)
        .resolve_root(&game.installation)
        .map_err(|_| "selected installation is unavailable")?;
    if root == std::path::Path::new("/") {
        return Err("invalid installation root");
    }
    let guard = Guard::start(&root);
    analyze_guarded(game, &paths, &root, &guard)
}

fn analyze_guarded(
    game: &Game,
    paths: &Paths,
    root: &std::path::Path,
    guard: &Guard,
) -> Result<AutomaticReport, &'static str> {
    let host = ReadOnly::new(Some(guard));
    let mut c = Collector::new(&host);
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
        } else {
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
                binaries = selection::collect(&mut c, &selected, &config, guard);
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
    gap(
        &mut c.gaps,
        Area::Game,
        "delayed_imports_and_dynamic_loading",
        CollectionIssue::NotCollected,
    );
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
    let mut assessed = crate::rules::assess(&Registration {
        id: GameId::try_from(game.key.clone())?,
        profile_id: GameId::try_from("automatic".to_owned())?,
        installation: PrivatePath::new(root.to_owned())?,
        profile: config.profile.clone(),
    })?;
    assessed.sources.extend(collection_sources());
    Ok(AutomaticReport {
        schema_version: SchemaVersion::V1,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor,
        tool_version: crate::VERSION.into(),
        status,
        game: game.into(),
        integration: game.instance.clone(),
        level1_while_running: RunningPolicy::Block,
        guard: summary,
        facts: config.profile,
        setting_sources: config.sources,
        system,
        configured_tools: config.tools,
        game_declarations: config.game_declarations,
        observations: c.observations,
        binaries,
        coverage: c.gaps,
        settings: assessed.settings,
        sources: assessed.sources,
        knowledge_version: assessed.knowledge_version,
        knowledge_sha256: assessed.knowledge_sha256,
    })
}

fn collection_sources() -> Vec<Source> {
    [
        ("C001","https://github.com/Matoking/protontricks","aa8f1b1337e9c2c1bbd79f1d1d1537d22374036e","src/protontricks/steam.py (1.13.0); Steam build unknown"),
        ("C002","https://github.com/Faugus/faugus-launcher","bc87d336bb76804c1d747e95a33274e67058be23","faugus/{path_manager,runner,config_manager}.py (2.5.4)"),
        ("C003","https://github.com/Faugus/faugus-launcher","e69dd6b0835ec3dcfc719db52925f9bca4c5fdbb","faugus/runner.py (2.5.5)"),
        ("C004","https://github.com/lutris/lutris","159d7a21e5f171b815328e7e85aa40cfc3125ac8","lutris/config.py (0.5.22); mapping-only YAML subset"),
        ("C005","https://github.com/Heroic-Games-Launcher/HeroicGamesLauncher","59fd6cc39418415dec5c99339d63fd4d62f1d584","src/backend/{game_config,config,constants/paths}.ts (2.22.4); Legendary only"),
        ("C006","https://github.com/benjamimgois/goverlay","1e7284a695bc3e6097b37f4d10edc52515f72d27","bgmod.lpr (1.9.4); declarations only"),
        ("C007","https://dev.epicgames.com/documentation/en-us/unreal-engine/API/Runtime/Engine/UGameUserSettings?application_version=5.6","5.6","GameUserSettings config; VSync and integral frame-limit declarations only"),
    ].into_iter().map(|(id,url,revision,location)|Source {id:id.into(),url:url.into(),revision:revision.into(),location:location.into(),checked:"2026-10-31".into(),strength:EvidenceStrength::B}).collect()
}

pub fn schema() -> schemars::Schema {
    schemars::schema_for!(AutomaticReport)
}
pub fn discovery_schema() -> schemars::Schema {
    schemars::schema_for!(DiscoveryReport)
}
pub fn discovery_text(report: &DiscoveryReport) -> String {
    let mut out = String::from("Discovered games (identity/index reads only):\n");
    for game in &report.games {
        let _ = writeln!(out, "  {}  {} [{}]", game.key, game.title, game.instance);
    }
    if report.games.is_empty() {
        out.push_str(
            "  No games discovered. Manual registration is available with register --help.\n",
        );
    }
    out.push_str("\nIntegrations:\n");
    for instance in &report.instances {
        let _ = writeln!(
            out,
            "  {}: {:?}; detected={} | {}",
            instance.id, instance.policy, instance.detected, instance.format
        );
    }
    for gap in &report.coverage {
        let _ = writeln!(out, "  Coverage: {} — {:?}", gap.source, gap.issue);
    }
    out.push_str("\nUse gsadvisor analyze GAME with a key above. No file selection is required.\n");
    out
}
pub fn text(report: &AutomaticReport) -> String {
    let mut out = format!(
        "GameSetupAdvisor — {}\nGame: {}\nStatus: {:?} | guard: {:?} {:?}\nBasis: guarded automatic collection; private paths hidden.\nIncluded files and configured declarations do not establish runtime use.\n\n",
        report.game.title, report.game.key, report.status, report.guard.state, report.guard.reason
    );
    let _ = writeln!(
        out,
        "System: kernel {:?}; session {:?}; GPUs {:?}\nVulkan manifest API declarations: {:?}\nRunner metadata: {:?} {:?}\n",
        report.system.kernel,
        report.system.session,
        report.system.gpus,
        report.system.vulkan_manifest_api_versions,
        report.facts.runner.family,
        report.facts.runner.version
    );
    for setting in &report.settings {
        let _ = writeln!(
            out,
            "{:?}: {:?} | origin: {:?}\n  Assessment: {:?}; recommendation: {:?}; rule: {} v{} ({:?})\n  Reasons: {:?}\n  Sources: {:?}",
            setting.setting,
            setting.configured.value,
            setting.configured.origin,
            setting.assessment,
            setting.recommendation,
            setting.rule_id,
            setting.rule_version,
            setting.review_status,
            setting.reasons,
            setting.sources
        );
    }
    let _ = writeln!(
        out,
        "\nSetting provenance: {:?}\nTool declarations (effectiveness unknown): {:?}\nGame config declarations (active profile unknown): {:?}\n\nStatic binaries: {} attempted",
        report.setting_sources,
        report.configured_tools,
        report.game_declarations,
        report.binaries.len()
    );
    for binary in &report.binaries {
        let _ = write!(
            out,
            "  {:?}/<file-{}> ({}): ",
            binary.area, binary.result.slot, binary.role
        );
        if let Some(e) = &binary.result.evidence {
            let _ = writeln!(
                out,
                "{:?}; {:?}; version {:?}; imports {} / exports {}; references {:?}",
                e.format,
                e.architecture,
                e.fixed_version,
                e.import_count,
                e.export_count,
                e.imported_libraries
            );
        } else {
            let _ = writeln!(out, "{:?}", binary.result.issue);
        }
    }
    out.push_str("\nCoverage:\n");
    for gap in &report.coverage {
        let _ = writeln!(out, "  {:?}: {} — {:?}", gap.area, gap.source, gap.issue);
    }
    out.push_str("\nSources:\n");
    for source in &report.sources {
        let _ = writeln!(out, "  {}: {} @ {}", source.id, source.url, source.revision);
    }
    out
}

#[cfg(test)]
mod tests;
