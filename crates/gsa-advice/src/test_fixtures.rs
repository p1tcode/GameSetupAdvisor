//! Assessed `AutomaticReport` test fixtures shared by `gsa-advice`, `gsa-snapshots`,
//! `gsa-workspace`, and `gsa-desktop`.
#![cfg_attr(
    any(test, feature = "test-fixtures"),
    allow(clippy::unwrap_used, clippy::expect_used)
)]

use crate::{advice, rules};
use gsa_collect::{
    catalog::Catalog,
    collection::{
        AssessmentReport, AutomaticEnvelope, AutomaticReport, AutomaticSchemaVersion,
        ComparisonGoal, ConfigurationReport, EvidenceReport, GameSummary, InspectionReport,
        InstallationKind, Instance, IntegrationPolicy, KnowledgeReport, LaunchChain, LaunchReport,
        Launcher, Method, Observation, RunnerReport, RunnerSelection, System,
        environment::{Layer, Source},
        nvapi, test_fixtures as col_fx,
    },
    guard::{GuardState, GuardSummary},
};
use gsa_core::{
    model::{
        AnalysisStatus, ComponentFamily, ComponentIdentity, EnvironmentKey, Fact, FactKind,
        LaunchProfile, Origin, RunningPolicy, SettingValue, Tool,
    },
    versions::Revision,
};
use std::collections::BTreeMap;

pub fn low_latency_example() -> AutomaticReport {
    let mut report = col_fx::low_latency_example_unassessed();
    let catalog = Catalog::builtin().unwrap();
    report.assessment.settings = rules::assess_settings(&report.launch.facts, &catalog);
    report
}

pub fn artifacts_example() -> AutomaticReport {
    let mut report = col_fx::artifacts_example_unassessed();
    let catalog = Catalog::builtin().unwrap();
    report.assessment.settings = rules::assess_settings(&report.launch.facts, &catalog);
    report
}

pub fn space_marine_with_frame_generation() -> AutomaticReport {
    let mut report = low_latency_example();
    report.assessment.advice_context = Some(advice::Context {
        steam_app_id: Some(2183900),
        ..Default::default()
    });
    report.launch.facts.features.saved_frame_generation_enabled = Some(Fact {
        value: Some(true),
        origin: Origin::GameConfig,
        kind: FactKind::Configured,
    });
    report.configuration.game_declarations.insert(
        "space_marine_2.saved.frame_generation_enabled".into(),
        SettingValue::Boolean(true),
    );
    report.launch.environment_layers = vec![Layer {
        source: Source::SteamLaunchOptions,
        values: [(EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(true))].into(),
    }];
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

pub fn defaults_clean() -> AutomaticReport {
    let mut r = artifacts_example();
    r.launch.facts.environment.clear();
    r.launch.setting_sources.clear();
    r.launch.environment_layers.clear();
    r.configuration.proton.clear();
    r.runner.selection = Some(RunnerSelection {
        name: "Reviewed runner".into(),
        source: "steam.global_mapping".into(),
        installation_found: true,
    });
    r.evidence.observations.push(Observation {
        source: "steam.launch_options".into(),
        method: Method::Configuration,
        kind: FactKind::Configured,
        sha256: Some("1".repeat(64)),
    });
    r.assessment.advice_context = Some(advice::Context {
        steam_app_id: Some(1091500),
        proton_options_checked: true,
        ..Default::default()
    });
    r.assessment.advice = Some(advice::assess(&r, false).unwrap());
    r
}

pub fn graphics_config_example() -> AutomaticReport {
    let mut report = col_fx::graphics_config_example_unassessed();
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

pub fn stale_selector_example() -> AutomaticReport {
    let mut report = col_fx::stale_selector_example_unassessed();
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

pub fn proton_config_example() -> AutomaticReport {
    let mut report = low_latency_example();
    let base = col_fx::proton_config_example_unassessed();
    report.configuration.proton = base.configuration.proton;
    report
}

pub fn renderer_example() -> AutomaticReport {
    let mut report = low_latency_example();
    report.launch.facts.environment.insert(
        EnvironmentKey::UseWined3d,
        Fact {
            value: Some(SettingValue::Boolean(true)),
            origin: Origin::LauncherConfig,
            kind: FactKind::Configured,
        },
    );
    report
        .launch
        .setting_sources
        .insert(EnvironmentKey::UseWined3d, "steam.launch_options".into());
    report.launch.environment_layers = vec![Layer {
        source: Source::SteamLaunchOptions,
        values: [(EnvironmentKey::UseWined3d, SettingValue::Boolean(true))].into(),
    }];
    report.assessment.advice_context = Some(advice::Context::default());
    let catalog = Catalog::builtin().unwrap();
    report.assessment.settings = rules::assess_settings(&report.launch.facts, &catalog);
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

pub fn goverlay_profile_example() -> AutomaticReport {
    let mut report = col_fx::goverlay_profile_example_unassessed();
    let catalog = Catalog::builtin().unwrap();
    report.assessment.settings = rules::assess_settings(&report.launch.facts, &catalog);
    report
}

pub fn controllers_overlap_example() -> AutomaticReport {
    let mut report = gsa_collect::collection::controllers::overlap_example_unassessed();
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

pub fn controllers_policy_example() -> AutomaticReport {
    let mut report = gsa_collect::collection::controllers::policy_example_unassessed();
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

pub fn gamemode_example() -> AutomaticReport {
    let mut report = gsa_collect::collection::controllers::gamemode::example_unassessed();
    report.assessment.advice = Some(advice::assess(&report, false).unwrap());
    report
}

pub fn steam_wrapper_report(options: &str) -> AutomaticReport {
    let mut host = col_fx::Memory::default();
    col_fx::steam(&mut host);
    let vdf = include_str!("../../../tests/fixtures/steam/localconfig.vdf").replace(
        "PROTON_VKD3D_LOWLATENCY=1 %command%",
        &options.replace('\\', "\\\\").replace('"', "\\\""),
    );
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        vdf,
    );
    let game = col_fx::selected(&host, "steam-native");
    let mut collector = gsa_collect::collection::adapters::Collector::new(&host);
    let config =
        gsa_collect::collection::adapters::collect(&mut collector, &col_fx::paths(), &game);
    let mut r = col_fx::capture();
    r.game = GameSummary::from(&game);
    r.integration = game.instance;
    r.launch.facts = config.profile;
    r.runner.selection = config.runner_selection;
    r.runner.components = config.runner_components;
    r.runner.execution = Some(config.execution);
    r.launch.setting_sources = config.sources;
    r.launch.environment_layers = config.environment_layers;
    r.configuration.graphics = config.graphics_configuration;
    r.configuration.proton = config.proton_configuration;
    r.launch.launcher_configuration = config.launcher_configuration;
    r.configuration.tools = config.tools;
    r.launch.chain = config.chain;
    r.launch.wrapper_files = config.wrapper_files;
    r.evidence.observations = collector.observations;
    r.evidence.coverage = collector.gaps;
    r.assessment.settings = rules::assess_settings(&r.launch.facts, &Catalog::builtin().unwrap());
    r.knowledge.version = "0.2.1".into();
    r.knowledge.sha256 = Catalog::builtin_hash();
    r.assessment.advice_context = Some(advice::Context {
        steam_app_id: Some(900000001),
        ..Default::default()
    });
    r.assessment.advice = Some(advice::assess(&r, false).unwrap());
    r
}

pub fn advice_report_fixture(app: u32, native: bool) -> AutomaticReport {
    let (nvapi, sources) = nvapi::assess(&[], BTreeMap::new()).unwrap();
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
            transitions: Vec::new(),
            partial_insight_processes: 0,
            poll_ms: 100,
            stale_ms: 250,
            maximum_scan_ms: 1,
            insight: None,
        },
        system: System::default(),
        runner: RunnerReport {
            selection: None,
            execution: Some(gsa_collect::collection::Execution {
                platform: if native {
                    gsa_collect::collection::LaunchPlatform::NativeLinux
                } else {
                    gsa_collect::collection::LaunchPlatform::Windows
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
                        Revision::try_from("26827b131c93a1ef9e29f27e0260f1051fccbff5".to_owned())
                            .unwrap(),
                    ),
                    ..Default::default()
                }),
                ..Default::default()
            },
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
            nvapi,
        },
        inspection: InspectionReport {
            binaries: Vec::new(),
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
            observations: Vec::new(),
            coverage: Vec::new(),
        },
        knowledge: KnowledgeReport {
            version: "0.2.1".into(),
            sha256: Catalog::builtin_hash(),
            sources,
        },
        assessment: AssessmentReport {
            settings: Vec::new(),
            advice_context: Some(advice::Context {
                steam_app_id: Some(app),
                ..Default::default()
            }),
            advice: None,
        },
    }
}

/// Shared fluent builder for positive/negative single-scenario advice tests.
pub struct ReportBuilder {
    report: AutomaticReport,
}

impl ReportBuilder {
    pub fn windows_steam(app_id: u32) -> Self {
        let mut r = advice_report_fixture(app_id, false);
        r.launch.chain.status = gsa_collect::collection::ChainStatus::Supported;
        r.evidence.observations.push(Observation {
            source: "steam.launch_options".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        Self { report: r }
    }

    pub fn native_launcher(launcher: Launcher, id: &str) -> Self {
        let mut r = advice_report_fixture(730, true);
        r.integration.launcher = launcher;
        r.integration.id = id.into();
        r.launch.chain.status = gsa_collect::collection::ChainStatus::Supported;
        r.launch.launcher_configuration = Some(
            gsa_collect::collection::launcher_config::LauncherConfiguration {
                wine: None,
                environment_order: match launcher {
                    Launcher::Heroic => {
                        gsa_collect::collection::launcher_config::EnvironmentOrder::HeroicGameList
                    }
                    Launcher::Faugus => {
                        gsa_collect::collection::launcher_config::EnvironmentOrder::FaugusGlobalLast
                    }
                    _ => gsa_collect::collection::launcher_config::EnvironmentOrder::LutrisCascade,
                },
                complete: true,
                launch_unresolved: false,
                controls: Vec::new(),
            },
        );
        if launcher == Launcher::Lutris {
            if let Some(exec) = r.runner.execution.as_mut() {
                exec.source = Some("lutris.library.runner".into());
            }
            r.evidence.observations.push(Observation {
                source: "lutris.library_index".into(),
                method: Method::Index,
                kind: FactKind::Configured,
                sha256: Some("0".repeat(64)),
            });
            r.evidence.observations.push(Observation {
                source: "lutris.game".into(),
                method: Method::Configuration,
                kind: FactKind::Configured,
                sha256: Some("0".repeat(64)),
            });
        }
        Self { report: r }
    }

    pub fn with_telemetry(
        mut self,
        telemetry: gsa_collect::collection::system::HostTelemetry,
    ) -> Self {
        self.report.system.telemetry = Some(telemetry);
        self
    }

    pub fn with_host_capabilities(
        mut self,
        caps: gsa_collect::collection::HostCapabilities,
    ) -> Self {
        self.report.system.host_capabilities = Some(caps);
        self
    }

    pub fn with_gpu(
        mut self,
        vendor: gsa_core::model::GpuVendor,
        pci_device: &str,
        driver: &str,
    ) -> Self {
        self.report.system.gpus.push(gsa_collect::collection::Gpu {
            vendor,
            pci_device: pci_device.into(),
            name: None,
            driver: Some(driver.into()),
            driver_version: None,
        });
        self
    }

    pub fn with_vulkan(
        mut self,
        vendor: gsa_core::model::GpuVendor,
        pci_device: &str,
        driver_id: gsa_collect::collection::vulkan_probe::VulkanDriverId,
    ) -> Self {
        self.report.system.vulkan_devices.push(
            gsa_collect::collection::vulkan_probe::VulkanDevice {
                vendor,
                pci_device: pci_device.into(),
                api_version: "1.4.357".into(),
                driver_id,
                driver_version: Some("25.0.0".into()),
                extensions: Vec::new(),
            },
        );
        self
    }

    pub fn with_graphics_env(mut self, key: &str, value: &str, source: &str) -> Self {
        gsa_collect::collection::graphics_config::record(
            &mut self.report.configuration.graphics,
            key,
            value,
            source,
            gsa_collect::collection::pacing::Selection::Configured,
        );
        self
    }

    pub fn with_proton_env(mut self, key: &str, value: &str, source: &str) -> Self {
        gsa_collect::collection::proton_config::record(
            &mut self.report.configuration.proton,
            key,
            value,
            source,
            gsa_collect::collection::pacing::Selection::Configured,
        );
        self
    }

    pub fn build(self) -> AutomaticReport {
        self.report
    }
}
