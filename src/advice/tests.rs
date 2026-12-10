use super::*;
use crate::{
    collection::*,
    guard::GuardSummary,
    model::{self, *},
    snapshots,
};
use std::collections::BTreeMap;

mod catalog_checks;
mod proactive_rules;

pub(crate) fn report(app: u32, native: bool) -> AutomaticReport {
    let (nvapi, sources) = crate::collection::nvapi::assess(&[], BTreeMap::new()).unwrap();
    AutomaticReport {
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
        game: GameSummary {
            key: "steam-native-fixture".into(),
            title: "Fixture".into(),
            instance: "steam-native".into(),
            build: Some("100".into()),
        },
        integration: Instance {
            id: "steam-native".into(),
            launcher: Launcher::Steam,
            installation: InstallationKind::Native,
            policy: IntegrationPolicy::Auto,
            detected: true,
            format: "fixture".into(),
        },
        level1_while_running: RunningPolicy::Block,
        guard: GuardSummary {
            state: GuardState::Completed,
            reason: None,
            transitions: vec![],
            partial_insight_processes: 0,
            poll_ms: 100,
            stale_ms: 250,
            maximum_scan_ms: 1,
            insight: None,
        },
        facts: LaunchProfile {
            runner_script: Some(ComponentIdentity {
                family: ComponentFamily::CachyosProton,
                revision: Some(crate::versions::Revision::try_from(RUNNER.to_owned()).unwrap()),
                ..Default::default()
            }),
            ..Default::default()
        },
        launch_chain: LaunchChain::default(),
        runner_selection: None,
        execution: Some(Execution {
            platform: if native {
                LaunchPlatform::NativeLinux
            } else {
                LaunchPlatform::Windows
            },
            ..Default::default()
        }),
        setting_sources: BTreeMap::new(),
        environment_layers: Vec::new(),
        goverlay_profiles: Vec::new(),
        system: System::default(),
        pacing: Vec::new(),
        graphics_configuration: Vec::new(),
        proton_configuration: Vec::new(),
        launcher_configuration: None,
        wrapper_files: Vec::new(),
        session_log: None,
        controllers: None,
        target_fps: None,
        maximum_fps: false,
        configured_tools: BTreeMap::new(),
        cyberpunk: None,
        game_declarations: BTreeMap::new(),
        observations: vec![],
        binaries: vec![],
        nvapi,
        coverage: vec![],
        settings: vec![],
        sources,
        knowledge_version: "0.2.1".into(),
        knowledge_sha256: crate::catalog::Catalog::builtin_hash(),
        advice_context: Some(Context {
            steam_app_id: Some(app),
            ..Default::default()
        }),
        advice: None,
    }
}
pub(crate) fn cs2() -> AutomaticReport {
    let mut r = report(730, true);
    for (k, v) in [
        ("vendorid", 0x10de),
        ("deviceid", 0x2c02),
        ("setting.r_low_latency", 2),
    ] {
        r.game_declarations
            .insert(format!("cs2.saved.{k}"), SettingValue::Integer(v));
    }
    r.system.gpus.push(Gpu {
        vendor: GpuVendor::Nvidia,
        pci_device: "2c02".into(),
        name: None,
        driver: Some("nvidia".into()),
        driver_version: None,
    });
    r
}
fn declaration(r: &mut AutomaticReport, key: &str, value: &str) {
    r.advice_context.as_mut().unwrap().environment.insert(
        key.into(),
        parse(key, value, "fixture.launch_options").unwrap(),
    );
}
// Synthetic approval exercises publication semantics; never approves catalog claims.
fn approved() -> Catalog {
    let mut c = Catalog::builtin().unwrap();
    for r in &mut c.rules {
        r.review = Some(super::Review {
            reviewer: "synthetic-fixture-only".into(),
            date: "2026-11-01".into(),
            source_revisions: c
                .sources
                .iter()
                .filter(|s| r.sources.contains(&s.id))
                .map(|s| (s.id.clone(), s.revision.clone()))
                .collect(),
        });
    }
    c.validate().unwrap();
    c
}
