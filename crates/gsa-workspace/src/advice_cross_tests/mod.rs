use gsa_advice::advice::{self, *};
use gsa_collect::collection::*;
use gsa_collect::guard::{GuardState, GuardSummary};
use gsa_core::model::{self, *};
use gsa_snapshots as snapshots;
const RUNNER: &str = "26827b131c93a1ef9e29f27e0260f1051fccbff5";
mod defaults_tests;

use std::collections::BTreeMap;

#[path = "tests/catalog_checks.rs"]
mod catalog_checks;
#[path = "tests/proactive_rules.rs"]
mod proactive_rules;

pub fn report(app: u32, native: bool) -> AutomaticReport {
    let (nvapi, sources) = gsa_collect::collection::nvapi::assess(&[], BTreeMap::new()).unwrap();
    AutomaticReport {
        schema_version: AutomaticSchemaVersion::V3,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor,
        tool_version: gsa_core::VERSION.into(),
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
        system: System::default(),
        runner: RunnerReport {
            selection: None,
            execution: Some(Execution {
                platform: if native {
                    LaunchPlatform::NativeLinux
                } else {
                    LaunchPlatform::Windows
                },
                ..Default::default()
            }),
            components: Vec::new(),
            app_defaults: None,
            local_protonfixes: Vec::new(),
            capabilities: None,
        },
        launch: LaunchReport {
            facts: LaunchProfile {
                runner_script: Some(ComponentIdentity {
                    family: ComponentFamily::CachyosProton,
                    revision: Some(
                        gsa_core::versions::Revision::try_from(RUNNER.to_owned()).unwrap(),
                    ),
                    ..Default::default()
                }),
                ..Default::default()
            },
            chain: LaunchChain::default(),
            setting_sources: BTreeMap::new(),
            environment_layers: Vec::new(),
            goverlay_profiles: Vec::new(),
            launcher_configuration: None,
            wrapper_files: Vec::new(),
        },
        configuration: ConfigurationReport {
            graphics: Vec::new(),
            proton: Vec::new(),
            pacing: Vec::new(),
            tools: BTreeMap::new(),
            game_declarations: BTreeMap::new(),
            nvapi,
        },
        inspection: InspectionReport {
            binaries: vec![],
            anti_cheat_hints: Vec::new(),
            mod_hygiene: None,
            d3d12_crash_evidence: None,
            controllers: None,
            session_log: None,
            game_probes: Default::default(),
            goal: ComparisonGoal {
                target_fps: None,
                maximum_fps: false,
            },
        },
        evidence: EvidenceReport {
            observations: vec![],
            coverage: vec![],
        },
        knowledge: KnowledgeReport {
            version: "0.2.1".into(),
            sha256: gsa_collect::catalog::Catalog::builtin_hash(),
            sources,
        },
        assessment: AssessmentReport {
            settings: vec![],
            advice_context: Some(Context {
                steam_app_id: Some(app),
                ..Default::default()
            }),
            advice: None,
        },
    }
}
pub fn cs2() -> AutomaticReport {
    let mut r = report(730, true);
    for (k, v) in [
        ("vendorid", 0x10de),
        ("deviceid", 0x2c02),
        ("setting.r_low_latency", 2),
    ] {
        r.configuration
            .game_declarations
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
    r.assessment
        .advice_context
        .as_mut()
        .unwrap()
        .environment
        .insert(
            key.into(),
            parse(key, value, "fixture.launch_options").unwrap(),
        );
}
// Synthetic approval exercises publication semantics; never approves catalog claims.
fn approved() -> Catalog {
    let mut c = Catalog::builtin().unwrap();
    for r in &mut c.rules {
        r.review = Some(gsa_advice::advice::Review {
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
