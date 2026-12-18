//! Shared mock host and synthetic `AutomaticReport` fixtures for tests across workspace crates.
#![cfg_attr(
    any(test, feature = "test-fixtures"),
    allow(clippy::unwrap_used, clippy::expect_used)
)]

use super::{
    Area, AssessmentReport, AutomaticEnvelope, AutomaticReport, AutomaticSchemaVersion, Binary,
    ChainStatus, CollectionIssue, ConfigurationReport, EvidenceReport, Execution, Game,
    GameSummary, GpuNameSource, InspectionReport, InstallationKind, Instance, IntegrationPolicy,
    KnowledgeReport, LaunchPlatform, LaunchReport, Launcher, Method, NvapiReport, Observation,
    RunnerReport, System, Wrapper, adapters, appinfo,
    capabilities::runner_artifacts,
    discovery::{self, INSTANCE_IDS, Paths, Policies},
    environment::{GoverlayProfile, GoverlaySaved, GoverlayScope, Layer, Source},
    graphics::{Checkout, Metadata},
    graphics_config,
    io::{Data, Entry, FileInfo, Host, Kind},
    pacing::Selection,
    proton_config,
    vulkan_probe::{VulkanDevice, VulkanDriverId},
};
use crate::{
    guard::{GuardState, GuardSummary},
    inspection::{Architecture, EvidenceKind, FileIdentity, PeEvidence, PeFormat, Unknown},
};
use gsa_core::{
    model::{
        AnalysisStatus, ComponentFamily, ComponentIdentity, EnvironmentKey, Fact, FactKind,
        GpuVendor, Origin, Recommendation, RunningPolicy, SettingValue, Tool,
    },
    versions::Revision,
};
use serde_json::json;
use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Memory {
    pub files: BTreeMap<PathBuf, Vec<u8>>,
    pub executable_modes: BTreeMap<PathBuf, bool>,
    pub aliases: BTreeMap<PathBuf, PathBuf>,
    pub fs_free_bytes: BTreeMap<PathBuf, u64>,
    pub opened: RefCell<Vec<PathBuf>>,
}

impl Memory {
    pub fn put(&mut self, path: impl Into<PathBuf>, text: impl AsRef<[u8]>) {
        self.files.insert(path.into(), text.as_ref().to_vec());
    }
}

impl Host for Memory {
    fn file_info(&self, path: &Path) -> Result<FileInfo, CollectionIssue> {
        let executable_bits = *self
            .executable_modes
            .get(path)
            .ok_or(CollectionIssue::NotCollected)?;
        self.opened.borrow_mut().push(path.into());
        Ok(FileInfo {
            bytes: self.files.get(path).ok_or(CollectionIssue::Missing)?.len() as u64,
            executable_bits,
        })
    }

    fn stream(
        &self,
        path: &Path,
        consume: &mut super::io::Consumer<'_>,
    ) -> Result<super::io::StreamData, CollectionIssue> {
        self.opened.borrow_mut().push(path.into());
        let bytes = self.files.get(path).ok_or(CollectionIssue::Missing)?;
        for chunk in bytes.chunks(31) {
            consume(chunk)?;
        }
        use sha2::{Digest, Sha256};
        Ok(super::io::StreamData {
            bytes: bytes.len() as u64,
            hash: format!("{:x}", Sha256::digest(bytes)),
            modified_unix_ms: Some(1_800_000_000_000),
        })
    }

    fn read(&self, path: &Path, limit: u64) -> Result<Data, CollectionIssue> {
        self.opened.borrow_mut().push(path.into());
        let bytes = self.files.get(path).ok_or(CollectionIssue::Missing)?;
        if bytes.len() as u64 > limit {
            return Err(CollectionIssue::TooLarge);
        }
        use sha2::{Digest, Sha256};
        Ok(Data {
            bytes: bytes.clone(),
            hash: format!("{:x}", Sha256::digest(bytes)),
        })
    }

    fn list(&self, path: &Path) -> Result<Vec<Entry>, CollectionIssue> {
        self.opened.borrow_mut().push(path.into());
        let mut entries = BTreeMap::new();
        for key in self.files.keys().chain(self.aliases.keys()) {
            if let Ok(relative) = key.strip_prefix(path)
                && let Some(name) = relative.components().next()
            {
                entries.insert(
                    name.as_os_str().to_owned(),
                    if relative.components().count() > 1 {
                        Kind::Directory
                    } else if self.aliases.contains_key(key) {
                        Kind::Symlink
                    } else {
                        Kind::File
                    },
                );
            }
        }
        if entries.is_empty() {
            return Err(CollectionIssue::Missing);
        }
        Ok(entries
            .into_iter()
            .map(|(name, kind)| Entry { name, kind })
            .collect())
    }

    fn resolve_root(&self, path: &Path) -> Result<PathBuf, CollectionIssue> {
        self.opened.borrow_mut().push(path.into());
        if let Some(root) = self.aliases.get(path) {
            return Ok(root.clone());
        }
        self.files
            .keys()
            .any(|p| p.starts_with(path))
            .then(|| path.into())
            .ok_or(CollectionIssue::Missing)
    }

    fn statvfs(&self, path: &Path) -> Result<u64, CollectionIssue> {
        if let Some(&bytes) = self.fs_free_bytes.get(path) {
            return Ok(bytes);
        }
        self.fs_free_bytes
            .iter()
            .filter(|(prefix, _)| path.starts_with(prefix))
            .max_by_key(|(prefix, _)| prefix.as_os_str().len())
            .map(|(_, &bytes)| bytes)
            .ok_or(CollectionIssue::NotCollected)
    }
}

pub fn paths() -> Paths {
    Paths {
        home: "/fixture/home".into(),
        config: "/fixture/config".into(),
        data: "/fixture/data".into(),
        sys: "/fixture/sys".into(),
        proc: "/fixture/proc".into(),
        share: "/fixture/share".into(),
        etc: "/fixture/etc".into(),
    }
}

pub fn enabled(id: &str) -> Policies {
    INSTANCE_IDS
        .into_iter()
        .map(|key| {
            (
                key.into(),
                if key == id {
                    IntegrationPolicy::Enabled
                } else {
                    IntegrationPolicy::Disabled
                },
            )
        })
        .collect()
}

pub fn selected(host: &Memory, id: &str) -> Game {
    let (mut games, report) = discovery::discover(host, &paths(), &enabled(id));
    assert_eq!(games.len(), 1, "{:?}", report.coverage);
    games.remove(0)
}

pub fn value(config: &adapters::Configuration, key: EnvironmentKey) -> Option<SettingValue> {
    config
        .profile
        .environment
        .get(&key)
        .and_then(|f| f.value.clone())
}

pub fn faugus(host: &mut Memory, root: &str, config: &str, version: &str) {
    host.put(
        format!("{root}/games.json"),
        include_str!("../../../../tests/fixtures/faugus/2.5.5/games.json")
            .replace("/fixtures/game", "/fixture/game"),
    );
    host.put(
        format!("{config}/config.json"),
        match version {
            "2.5.4" => include_str!("../../../../tests/fixtures/faugus/2.5.4/config.json"),
            _ => include_str!("../../../../tests/fixtures/faugus/2.5.5/config.json"),
        },
    );
    host.put(
        format!("{config}/envar.json"),
        br#"["PROTON_VKD3D_LOWLATENCY=1", "VKD3D_LOW_LATENCY_OFFSET=3", "TOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT"]"#,
    );
}

pub fn steam(host: &mut Memory) {
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_900000001.acf",
        include_bytes!("../../../../tests/fixtures/steam/appmanifest_900000001.acf"),
    );
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        include_bytes!("../../../../tests/fixtures/steam/localconfig.vdf"),
    );
    host.put(
        "/fixture/data/Steam/config/config.vdf",
        br#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "0" { "name" "wrong-default" } } } } } }"#,
    );
}

pub fn cache(host: &mut Memory, app: serde_json::Value, manifest: serde_json::Value) {
    host.put(
        "/fixture/data/Steam/appcache/appinfo.vdf",
        appinfo::fixture(
            0x29,
            &[
                (
                    900000001,
                    json!({"appinfo":{"appid":900000001,"common":app}}),
                ),
                (
                    appinfo::PLAY_MANIFEST,
                    json!({"appinfo":{"appid":appinfo::PLAY_MANIFEST,"extended":manifest}}),
                ),
            ],
        ),
    );
}

pub fn mapping(game: &str, global: &str) -> serde_json::Value {
    json!({"installconfigstore":{"software":{"valve":{"steam":{"compattoolmapping":{"900000001":{"name":game},"0":{"name":global}}}}}}})
}

pub fn custom(host: &mut Memory, directory: &str, name: &str) {
    host.put(
        format!("/fixture/data/Steam/compatibilitytools.d/{directory}/compatibilitytool.vdf"),
        format!(
            r#""compatibilitytools" {{ "compat_tools" {{ "{name}" {{ "install_path" "." }} }} }}"#
        ),
    );
    host.put(
        format!("/fixture/data/Steam/compatibilitytools.d/{directory}/version"),
        "proton-10.0-1",
    );
}

#[cfg(feature = "sqlite")]
pub fn lutris_runner_database(runner: &str) -> Vec<u8> {
    let mut db = rusqlite::Connection::open_in_memory().unwrap();
    db.execute_batch("CREATE TABLE games (id INTEGER PRIMARY KEY, name TEXT, configpath TEXT, installed INTEGER, runner TEXT);
            CREATE TABLE categories (id INTEGER PRIMARY KEY, name TEXT);
            CREATE TABLE games_categories (game_id INTEGER, category_id INTEGER);").unwrap();
    db.execute(
        "INSERT INTO games VALUES (1, 'Example', 'active', 1, ?1)",
        [runner],
    )
    .unwrap();
    db.serialize(rusqlite::MAIN_DB).unwrap().to_vec()
}

pub fn capture() -> AutomaticReport {
    AutomaticReport {
        schema_version: AutomaticSchemaVersion::V3,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor,
        tool_version: gsa_core::VERSION.into(),
        status: AnalysisStatus::Partial,
        game: GameSummary {
            key: "steam-native-900000001-0123456789ab".into(),
            title: "Synthetic Observatory Ω".into(),
            instance: "steam-native".into(),
            build: None,
        },
        integration: Instance {
            id: "steam-native".into(),
            launcher: Launcher::Steam,
            installation: InstallationKind::Native,
            policy: IntegrationPolicy::Auto,
            detected: true,
            format: "keyvalues".into(),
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
        runner: RunnerReport::default(),
        launch: LaunchReport::default(),
        configuration: ConfigurationReport {
            graphics: Vec::new(),
            proton: Vec::new(),
            pacing: Vec::new(),
            tools: Default::default(),
            game_declarations: Default::default(),
            nvapi: NvapiReport {
                catalog_version: "synthetic".into(),
                catalog_sha256: "0".repeat(64),
                reference_release: "0.9.3".into(),
                copies: Vec::new(),
                declarations: Default::default(),
                features: Vec::new(),
                effective_copy: crate::inspection::Unknown::Unknown,
                runtime_use: crate::inspection::Unknown::Unknown,
                recommendation: Recommendation::InsufficientBasis,
            },
        },
        system: System::default(),
        inspection: InspectionReport::default(),
        evidence: EvidenceReport::default(),
        knowledge: KnowledgeReport {
            version: "synthetic".into(),
            sha256: "0".repeat(64),
            sources: Vec::new(),
        },
        assessment: AssessmentReport::default(),
    }
}

pub fn overlap_example() -> AutomaticReport {
    let mut report = capture();
    report.launch.chain.status = ChainStatus::Supported;
    report.launch.environment_layers = vec![
        Layer {
            source: Source::SteamLaunchOptions,
            values: [
                (EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(true)),
                (EnvironmentKey::UseWined3d, SettingValue::Boolean(false)),
            ]
            .into(),
        },
        Layer {
            source: Source::GoverlayConfig,
            values: [
                (
                    EnvironmentKey::Vkd3dLowLatency,
                    SettingValue::Boolean(false),
                ),
                (EnvironmentKey::UseWined3d, SettingValue::Boolean(false)),
            ]
            .into(),
        },
    ];
    for key in [EnvironmentKey::Vkd3dLowLatency, EnvironmentKey::UseWined3d] {
        report.launch.facts.environment.insert(
            key,
            Fact {
                value: Some(SettingValue::Boolean(false)),
                origin: Origin::LauncherConfig,
                kind: FactKind::Configured,
            },
        );
        report
            .launch
            .setting_sources
            .insert(key, "goverlay.selected_config".into());
    }
    report
}

pub fn goverlay_profile_example_unassessed() -> AutomaticReport {
    let mut report = capture();
    report.launch.chain.status = ChainStatus::Supported;
    report.launch.chain.wrappers = vec![Wrapper::Goverlay];
    report.launch.facts.environment.clear();
    report.launch.setting_sources.clear();
    report.evidence.observations = ["steam.launch_options", "goverlay.selected_config"]
        .into_iter()
        .map(|source| Observation {
            source: source.into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        })
        .collect();
    report.launch.goverlay_profiles = vec![GoverlayProfile {
        scope: GoverlayScope::PerGame,
        selected: GoverlaySaved {
            tweaks_enabled: true,
            values: Default::default(),
            game_performance: None,
            gamemode: None,
        },
        unselected_global: Some(GoverlaySaved {
            tweaks_enabled: true,
            values: [(EnvironmentKey::Vkd3dLowLatency, SettingValue::Boolean(true))].into(),
            game_performance: None,
            gamemode: None,
        }),
    }];
    report
}

pub fn pacing_example() -> AutomaticReport {
    let mut report = capture();
    report.configuration.pacing = serde_json::from_value(serde_json::json!([
        {"source":"mango_explicit", "selection":"configured", "issue":null, "declarations":[
            {"option":"mango_fps_limit","value":{"type":"rates","value":[30.0]},"section":0,"scope":"global"},
            {"option":"mango_method","value":{"type":"choice","value":"early"},"section":0,"scope":"global"}
        ]},
        {"source":"mango_environment", "selection":"configured", "issue":null, "declarations":[
            {"option":"mango_fps_limit","value":{"type":"rates","value":[59.94,120.0,0.0]},"section":0,"scope":"global"}
        ]},
        {"source":"dxvk_explicit", "selection":"configured", "issue":null, "declarations":[
            {"option":"dxgi_max_frame_rate","value":{"type":"rates","value":[60.0]},"section":0,"scope":"global"},
            {"option":"dxgi_max_frame_rate","value":{"type":"rates","value":[90.0]},"section":1,"scope":"unknown_executable"}
        ]},
        {"source":"dxvk_environment", "selection":"configured", "issue":null, "declarations":[
            {"option":"dxvk_latency_sleep","value":{"type":"choice","value":"auto"},"section":0,"scope":"global"}
        ]},
        {"source":"vkd3d_fps_environment", "origin":"steam_launch_options", "selection":"configured", "issue":null, "declarations":[
            {"option":"vkd3d_fps_environment","value":{"type":"rates","value":[59.94]},"section":0,"scope":"global"}
        ]},
        {"source":"dxvk_fps_environment", "origin":"steam_launch_options", "selection":"configured", "issue":null, "declarations":[
            {"option":"dxvk_fps_environment","value":{"type":"rates","value":[120.0]},"section":0,"scope":"global"}
        ]}
    ]))
    .unwrap();
    report
}

pub fn gamescope_example() -> AutomaticReport {
    let mut report = capture();
    report.launch.chain = serde_json::from_value(serde_json::json!({
        "status": "supported",
        "wrappers": ["gamescope"],
        "gamescope": [{
            "wrapper_index": 0,
            "source": "steam.launch_options",
            "mangoapp_requested": true,
            "limits": [
                {"kind": "foreground", "value": 120},
                {"kind": "foreground", "value": 144},
                {"kind": "refresh_divisor", "value": 59}
            ]
        }]
    }))
    .unwrap();
    report
}

pub fn low_latency_example_unassessed() -> AutomaticReport {
    let mut report = capture();
    let artifacts = runner_artifacts().unwrap();
    let reference = &artifacts[0];
    report.launch.facts = gsa_core::launch::parse("PROTON_VKD3D_LOWLATENCY=1 %command%", &[]);
    report.launch.chain.status = ChainStatus::Supported;
    report.runner.execution = Some(Execution {
        platform: LaunchPlatform::Windows,
        ..Default::default()
    });
    report.launch.setting_sources.insert(
        EnvironmentKey::Vkd3dLowLatency,
        "steam.launch_options".into(),
    );
    report.launch.facts.runner_script = Some(ComponentIdentity {
        family: ComponentFamily::CachyosProton,
        origin: Origin::RunnerMetadata,
        revision: Some(reference.runner_revision.clone()),
        ..Default::default()
    });
    report.launch.facts.bundled_low_latency = Some(ComponentIdentity {
        family: ComponentFamily::Vkd3dLowLatency,
        origin: Origin::BinaryInspection,
        revision: Some(reference.component_revision.clone()),
        ..Default::default()
    });
    report.evidence.observations.push(Observation {
        source: "runner.entry_script".into(),
        method: Method::Configuration,
        kind: FactKind::Included,
        sha256: Some(reference.script_sha256.as_str().into()),
    });
    report.inspection.binaries = reference
        .files
        .iter()
        .enumerate()
        .map(|(index, file)| Binary {
            area: Area::Runner,
            role: if file.relative.ends_with("/d3d12core.dll") {
                "low_latency_d3d12core"
            } else {
                "low_latency_d3d12"
            }
            .into(),
            result: crate::inspection::FileReport {
                slot: index as u32 + 1,
                issue: None,
                sha256: Some(file.sha256.clone()),
                identity: Some(FileIdentity {
                    device: 1,
                    inode: index as u64 + 1,
                    size: file.size,
                    modified_seconds: 0,
                    modified_nanoseconds: 0,
                    changed_seconds: 0,
                    changed_nanoseconds: 0,
                }),
                evidence: Some(PeEvidence {
                    format: if file.architecture == Architecture::X86 {
                        PeFormat::Pe32
                    } else {
                        PeFormat::Pe32Plus
                    },
                    architecture: file.architecture,
                    kind: EvidenceKind::Included,
                    import_count: 0,
                    export_count: 0,
                    imported_libraries: Default::default(),
                    imported_symbols: Default::default(),
                    exported_symbols: Default::default(),
                    fixed_version: None,
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
            },
        })
        .collect();
    report
}

pub fn artifacts_example_unassessed() -> AutomaticReport {
    let mut report = low_latency_example_unassessed();
    let template = report.inspection.binaries[0].clone();
    let artifacts = runner_artifacts().unwrap();
    report.inspection.binaries.clear();
    report.runner.components.clear();
    for group in &artifacts[0].components {
        report.runner.components.push(Metadata {
            component: group.component,
            revision: group.revision.clone(),
            tag: None,
            checkout: Checkout::Recorded,
        });
        for file in &group.files {
            let mut binary = template.clone();
            binary.role = super::graphics::artifacts::role(group.component).into();
            binary.result.slot = report.inspection.binaries.len() as u32 + 1;
            binary.result.identity.as_mut().unwrap().size = file.size;
            binary.result.sha256 = Some(file.sha256.clone());
            let evidence = binary.result.evidence.as_mut().unwrap();
            evidence.architecture = file.architecture;
            evidence.format = if file.architecture == Architecture::X86 {
                PeFormat::Pe32
            } else {
                PeFormat::Pe32Plus
            };
            report.inspection.binaries.push(binary);
        }
    }
    report
        .launch
        .facts
        .environment
        .get_mut(&EnvironmentKey::Vkd3dLowLatency)
        .unwrap()
        .value = Some(SettingValue::Boolean(false));
    report
}

pub fn space_marine_with_frame_generation_unassessed() -> AutomaticReport {
    let mut report = low_latency_example_unassessed();
    report.assessment.advice_context = Some(gsa_core::advice_model::Context {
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
    report
}

pub fn graphics_config_example_unassessed() -> AutomaticReport {
    let mut report = capture();
    report.assessment.advice_context = Some(gsa_core::advice_model::Context {
        steam_app_id: Some(900000001),
        ..Default::default()
    });
    report.runner.execution = Some(Execution {
        platform: LaunchPlatform::NativeLinux,
        ..Default::default()
    });
    report.launch.chain.status = ChainStatus::Supported;
    report.launch.goverlay_profiles = vec![GoverlayProfile {
        scope: GoverlayScope::PerGame,
        selected: GoverlaySaved {
            tweaks_enabled: true,
            values: Default::default(),
            game_performance: None,
            gamemode: None,
        },
        unselected_global: None,
    }];
    report.system.gpus = vec![super::Gpu {
        vendor: GpuVendor::Amd,
        pci_device: "744c".into(),
        name: Some(super::GpuName {
            label: "Synthetic Chip [Radeon Fixture GPU]".into(),
            source: GpuNameSource::Hwdata,
        }),
        driver: Some("amdgpu".into()),
        driver_version: None,
    }];
    for (key, value, origin) in [
        ("DRI_PRIME", "1002:744c!", "steam.launch_options"),
        ("MESA_SHADER_CACHE_DISABLE", "false", "steam.launch_options"),
        (
            "MESA_SHADER_CACHE_DISABLE",
            "true",
            "goverlay.selected_config",
        ),
        ("LIBGL_ALWAYS_SOFTWARE", "true", "steam.launch_options"),
        ("__GLX_VENDOR_LIBRARY_NAME", "mesa", "steam.launch_options"),
    ] {
        graphics_config::record(
            &mut report.configuration.graphics,
            key,
            value,
            origin,
            Selection::Configured,
        );
    }
    report
}

pub fn stale_selector_example_unassessed() -> AutomaticReport {
    let mut report = graphics_config_example_unassessed();
    report.configuration.graphics.clear();
    report.launch.goverlay_profiles.clear();
    report.system.pci_inventory = Some(super::PciInventory {
        devices_checked: 2,
        complete: true,
    });
    graphics_config::record(
        &mut report.configuration.graphics,
        "DRI_PRIME",
        "1002:abcd!",
        "steam.launch_options",
        Selection::Configured,
    );
    report
}

pub fn proton_config_example_unassessed() -> AutomaticReport {
    let mut report = low_latency_example_unassessed();
    for (key, value) in [
        ("PROTON_NO_FSYNC", "false"),
        ("PROTON_HEAP_DELAY_FREE", "1"),
        ("PROTON_ENABLE_WAYLAND", "1"),
        ("PROTON_USE_WAYLAND", "0"),
        ("PROTON_NO_NTSYNC", "0"),
    ] {
        proton_config::record(
            &mut report.configuration.proton,
            key,
            value,
            "steam.launch_options",
            Selection::Configured,
        );
    }
    report
}

pub fn renderer_example_unassessed() -> AutomaticReport {
    let mut report = low_latency_example_unassessed();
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
    report.assessment.advice_context = Some(gsa_core::advice_model::Context::default());
    report
}

pub fn dummy_vk_device(
    vendor: GpuVendor,
    pci: &str,
    driver_id: VulkanDriverId,
    has_heap: bool,
) -> VulkanDevice {
    VulkanDevice {
        vendor,
        pci_device: pci.into(),
        driver_id,
        driver_version: None,
        api_version: "1.4.303".into(),
        extensions: if has_heap {
            vec![super::vulkan_probe::VulkanExtension::ExtDescriptorHeap]
        } else {
            Vec::new()
        },
    }
}

pub fn dummy_rev(ch: char) -> Revision {
    Revision::try_from(ch.to_string().repeat(40)).unwrap()
}
