use super::*;
use gsa_collect::collection::launcher_config::{self, EnvironmentOrder, LauncherControl};
use gsa_collect::collection::test_fixtures::*;
use gsa_collect::collection::{graphics_config, proton_config};

fn report(host: &Memory, launcher: &str) -> AutomaticReport {
    let game = selected(host, launcher);
    let mut collector = Collector::new(host);
    let config = adapters::collect(&mut collector, &paths(), &game);
    let mut report = crate::tests::capture();
    report.game = GameSummary::from(&game);
    report.integration = game.instance;
    report.launch.facts = config.profile;
    report.runner.selection = config.runner_selection;
    report.runner.components = config.runner_components;
    report.runner.execution = Some(config.execution);
    report.launch.setting_sources = config.sources;
    report.launch.environment_layers = config.environment_layers;
    report.configuration.graphics = config.graphics_configuration;
    report.configuration.proton = config.proton_configuration;
    report.launch.launcher_configuration = config.launcher_configuration;
    report.configuration.tools = config.tools;
    report.launch.chain = config.chain;
    report.launch.wrapper_files = config.wrapper_files;
    report.evidence.observations = collector.observations;
    report.evidence.coverage = collector.gaps;
    report.assessment.settings = gsa_advice::rules::assess_settings(
        &report.launch.facts,
        &gsa_collect::catalog::Catalog::builtin().unwrap(),
    );
    report
}

#[allow(dead_code)]
pub(crate) fn steam_wrapper_report(options: &str) -> AutomaticReport {
    let mut host = Memory::default();
    steam(&mut host);
    let vdf = include_str!("../../../../tests/fixtures/steam/localconfig.vdf").replace(
        "PROTON_VKD3D_LOWLATENCY=1 %command%",
        &options.replace('\\', "\\\\").replace('"', "\\\""),
    );
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        vdf,
    );
    let mut r = report(&host, "steam-native");
    r.assessment.advice_context = Some(gsa_advice::advice::Context {
        steam_app_id: Some(900000001),
        ..Default::default()
    });
    r.assessment.advice = Some(gsa_advice::advice::assess(&r, false).unwrap());
    r
}

#[test]
fn faugus_global_last_and_generated_switches_keep_each_source() {
    let mut host = Memory::default();
    let root = "/fixture/data/faugus-launcher";
    let cfg = "/fixture/config/faugus-launcher";
    faugus(&mut host, root, cfg, "2.5.5");
    host.put(
        format!("{cfg}/config.json"),
        r#"{"wayland-driver":"True","wow64-enabled":"True","gamemode":"True"}"#,
    );
    host.put(format!("{root}/games.json"), r#"[{"gameid":"synthetic-id","title":"Synthetic Game","path":"/fixture/game/game.exe","runner":"Default","sdl_enabled":"sdl_enabled","launch_arguments":"PROTON_ENABLE_WAYLAND=0 PROTON_NO_FSYNC=0","gamemode":"","mangohud":"mangohud"}]"#);
    host.put(
        format!("{cfg}/envar.json"),
        r#"["PROTON_ENABLE_WAYLAND=1","PROTON_NO_FSYNC=false","PRIVATE=DO_NOT_EXPORT"]"#,
    );
    let report = report(&host, "faugus-native");
    let profile = report.launch.launcher_configuration.as_ref().unwrap();
    assert!(profile.complete);
    assert_eq!(
        profile.environment_order,
        EnvironmentOrder::FaugusGlobalLast
    );
    assert_eq!(
        profile
            .controls
            .iter()
            .find(|c| c.key == LauncherControl::GameMode)
            .unwrap()
            .value,
        Some(false)
    );
    let values = proton_config::settings(&report);
    let wayland = values
        .iter()
        .find(|c| c.key == proton_config::Key::EnableWayland)
        .unwrap();
    assert_eq!(wayland.value.as_deref(), Some("1"));
    assert_eq!(wayland.origin, Some(pacing::Origin::FaugusEnvironment));
    assert!(wayland.resolved && wayland.repeated && wayland.different);
    assert!(
        !wayland.recognized,
        "saved source order is not launch-chain verification"
    );
    assert_eq!(
        report
            .configuration
            .proton
            .iter()
            .filter(|d| d.key == proton_config::Key::EnableWayland)
            .count(),
        3
    );
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("DO_NOT_EXPORT")
    );
    assert!(!environment::resolved(&report));
}

#[test]
fn lutris_checkboxes_cascade_and_empty_game_hook_clears_saved_command() {
    let mut host = Memory::default();
    host.put("/fixture/config/lutris/games/synthetic.yml", "name: Synthetic Game\nrunner: wine\ngame:\n  exe: /fixture/game/game.exe\nsystem:\n  gamemode: false\n  prelaunch_command: ''\n  env:\n    PROTON_NO_FSYNC: '0'\n");
    host.put("/fixture/config/lutris/system.yml", "system:\n  gamemode: true\n  prelaunch_command: PRIVATE_COMMAND\n  env:\n    PROTON_NO_FSYNC: '1'\n    PROTON_HEAP_DELAY_FREE: '1'\n");
    host.put(
        "/fixture/config/lutris/runners/wine.yml",
        "system:\n  mangohud: true\n  gamescope: true\n",
    );
    let report = report(&host, "lutris-native");
    let profile = report.launch.launcher_configuration.as_ref().unwrap();
    assert!(profile.complete && !profile.launch_unresolved);
    assert_eq!(
        report.configuration.tools["gamemode.launcher_requested"],
        SettingValue::Boolean(false)
    );
    assert_eq!(
        report.configuration.tools["mangohud.launcher_requested"],
        SettingValue::Boolean(true)
    );
    assert_eq!(
        report.runner.execution.as_ref().unwrap().platform,
        LaunchPlatform::Windows
    );
    let values = proton_config::settings(&report);
    let fsync = values
        .iter()
        .find(|v| v.key == proton_config::Key::NoFsync)
        .unwrap();
    assert!(fsync.resolved && fsync.different);
    assert_eq!(fsync.value.as_deref(), Some("0"));
    assert!(
        values
            .iter()
            .any(|v| v.key == proton_config::Key::HeapDelayFree)
    );
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("PRIVATE_COMMAND")
    );
}

#[cfg(feature = "sqlite")]
#[test]
fn lutris_results_name_the_game_platform_and_scope_the_empty_gpu_check() {
    use crate::{AttemptToken, ReportView};
    let mut host = Memory::default();
    let db = "/fixture/data/lutris/pga.db";
    host.put(db, lutris_runner_database("wine"));
    host.put(
        "/fixture/data/lutris/games/active.yml",
        "game:\n  exe: /fixture/game/Example.exe\n",
    );
    let view = |r| ReportView::project(r, AttemptToken(1)).unwrap();
    let capture = report(&host, "lutris-native");
    let checked = view(capture.clone());
    assert_eq!(checked.installation.subtitle(), "Lutris");
    assert_eq!(checked.game_subtitle(), "Lutris · Windows via Wine");
    assert_eq!(
        checked.unmatched_advice().0,
        "No GPU selection change suggested"
    );
    assert!(
        checked
            .unmatched_advice_summary()
            .contains("DRI_PRIME and MESA_VK_DEVICE_SELECT unset")
    );

    for (name, value) in [("DRI_PRIME", "1"), ("MESA_VK_DEVICE_SELECT", "1002:744c!")] {
        host.put(
            "/fixture/data/lutris/system.yml",
            format!("system:\n  env:\n    {name}: '{value}'\n"),
        );
        assert!(
            !view(report(&host, "lutris-native"))
                .unmatched_advice_summary()
                .contains("unset")
        );
    }
    for case in 0..4 {
        let mut r = capture.clone();
        match case {
            0 => r
                .evidence
                .observations
                .retain(|o| o.source != "lutris.game"),
            1 => r.launch.launcher_configuration.as_mut().unwrap().complete = false,
            2 => {
                r.launch
                    .facts
                    .diagnostics
                    .insert(gsa_core::model::Diagnostic::InputTooLarge);
            }
            _ => {
                graphics_config::record(
                    &mut r.configuration.graphics,
                    "VKD3D_CONFIG",
                    "descriptor_heap",
                    "lutris.game",
                    pacing::Selection::Configured,
                );
                r.configuration.graphics[0].issue = Some(CollectionIssue::Limit);
            }
        }
        assert!(
            !view(r).unmatched_advice_summary().contains("unset"),
            "case {case}"
        );
    }
    let mut interrupted = capture;
    interrupted.guard.state = gsa_collect::guard::GuardState::Aborted;
    assert_eq!(view(interrupted).game_subtitle(), "Lutris");
    host.put(db, lutris_runner_database("linux"));
    assert_eq!(
        view(report(&host, "lutris-native")).game_subtitle(),
        "Lutris · Native Linux game"
    );
    host.put(db, lutris_runner_database("unrecognized"));
    assert_eq!(
        view(report(&host, "lutris-native")).game_subtitle(),
        "Lutris"
    );
}

#[test]
fn native_lutris_and_faugus_skip_windows_component_selection() {
    for launcher in ["lutris-native", "faugus-native"] {
        let mut host = Memory::default();
        if launcher == "lutris-native" {
            host.put("/fixture/config/lutris/games/synthetic.yml", "name: Synthetic Game\nrunner: linux\ngame:\n  exe: /fixture/game/game\n  prefix: /fixture/OLD_PRIVATE_PREFIX\nwine:\n  custom_wine_path: /fixture/OLD_PRIVATE_RUNNER/bin/wine\n");
        } else {
            host.put("/fixture/data/faugus-launcher/games.json", r#"[{"gameid":"synthetic-id","title":"Synthetic Game","path":"/fixture/game/game","runner":"Linux-Native","prefix":"/fixture/OLD_PRIVATE_PREFIX"}]"#);
            host.put("/fixture/config/faugus-launcher/config.json", "{}");
        }
        let game = selected(&host, launcher);
        let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
        assert!(config.native_scope(), "{launcher}");
        assert!(config.runner.is_none() && config.prefix.is_none());
        let report = report(&host, launcher);
        assert_eq!(
            report.runner.execution.as_ref().unwrap().platform,
            LaunchPlatform::NativeLinux
        );
        assert!(
            !report
                .evidence
                .observations
                .iter()
                .any(|o| o.source.starts_with("runner."))
        );
    }
}

#[test]
fn heroic_empty_game_list_does_not_inherit_global_values_or_tool_switches() {
    for empty_override in [false, true] {
        let mut host = Memory::default();
        host.put(
            "/fixture/config/heroic/legendaryConfig/legendary/installed.json",
            include_bytes!("../../../../tests/fixtures/heroic/2.22.4/installed.json"),
        );
        host.put("/fixture/config/heroic/config.json", r#"{"version":"v0","defaultSettings":{"enviromentOptions":[{"key":"PROTON_NO_FSYNC","value":"1"}],"useGameMode":true,"showMangohud":true}}"#);
        host.put(
            "/fixture/config/heroic/GamesConfig/Synthetic.json",
            if empty_override {
                r#"{"version":"v0.1","Synthetic":{"enviromentOptions":[],"useGameMode":false}}"#
            } else {
                r#"{"version":"v0.1","Synthetic":{}}"#
            },
        );
        let report = report(&host, "heroic-native");
        let profile = report.launch.launcher_configuration.as_ref().unwrap();
        assert!(profile.complete);
        assert_eq!(
            profile.environment_order,
            if empty_override {
                EnvironmentOrder::HeroicGameList
            } else {
                EnvironmentOrder::HeroicGlobalList
            }
        );
        assert_eq!(report.configuration.proton.is_empty(), empty_override);
        assert_eq!(
            report.configuration.tools["gamemode.launcher_requested"],
            SettingValue::Boolean(!empty_override)
        );
        assert_eq!(
            report.configuration.tools["mangohud.launcher_requested"],
            SettingValue::Boolean(true)
        );
        assert!(!environment::resolved(&report));
    }
}

#[test]
fn lutris_custom_runner_requires_the_cascaded_custom_selection() {
    for game_override in ["", "wine:\n  version: system\n"] {
        let mut host = Memory::default();
        host.put("/fixture/config/lutris/games/synthetic.yml", format!("name: Synthetic Game\nrunner: wine\ngame:\n  exe: /fixture/game/game.exe\n{game_override}"));
        host.put(
            "/fixture/config/lutris/runners/wine.yml",
            "wine:\n  version: custom\n  custom_wine_path: /fixture/custom-wine/bin/wine\n",
        );
        host.put("/fixture/custom-wine/version", "synthetic version\n");
        host.put("/fixture/custom-wine/bin/wine", "fixture executable");
        let game = selected(&host, "lutris-native");
        let mut collector = Collector::new(&host);
        let config = adapters::collect(&mut collector, &paths(), &game);
        assert_eq!(config.runner.is_some(), game_override.is_empty());
        assert_eq!(
            collector
                .observations
                .iter()
                .any(|o| o.source == "runner.version"),
            game_override.is_empty()
        );
    }
}

#[test]
fn incomplete_profiles_cannot_establish_saved_precedence_or_publish_tuning_actions() {
    let mut host = Memory::default();
    host.put(
        "/fixture/config/lutris/games/synthetic.yml",
        include_bytes!("../../../../tests/fixtures/lutris/0.5.22/game.yml"),
    );
    host.put("/fixture/config/lutris/system.yml", "invalid\n");
    let report = report(&host, "lutris-native");
    assert!(
        !report
            .launch
            .launcher_configuration
            .as_ref()
            .unwrap()
            .complete
    );
    assert!(!launcher_config::saved_order_known(&report));
    let mut report = crate::collection_cross_tests::graphics_config::cache_tests::example();
    report.integration.launcher = Launcher::Faugus;
    report.integration.id = "faugus-native".into();
    report.game.instance = "faugus-native".into();
    report.game.key = "faugus-native-0123456789ab".into();
    report.launch.chain = LaunchChain::default();
    let mut profile =
        launcher_config::LauncherConfiguration::new(EnvironmentOrder::FaugusGlobalLast);
    profile.complete = true;
    report.launch.launcher_configuration = Some(profile);
    for value in &mut report.configuration.graphics {
        value.origin = Some(pacing::Origin::FaugusEnvironment);
    }
    let finding = graphics_config::settings(&report)
        .into_iter()
        .find(|v| v.key == graphics_config::Key::Vkd3dCache)
        .unwrap();
    assert!(
        finding.resolved,
        "saved precedence can be shown independently"
    );
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    let view = crate::ReportView::project(report, crate::AttemptToken(401)).unwrap();
    assert!(
        view.settings
            .iter()
            .filter(|r| r
                .control
                .as_ref()
                .is_some_and(|c| c.name == "VKD3D_SHADER_CACHE_PATH"))
            .all(|r| r.change.is_none())
    );
}

#[cfg(feature = "sqlite")]
fn wine_host(local: &str, runner: &str) -> Memory {
    let mut host = Memory::default();
    host.put(
        "/fixture/data/lutris/pga.db",
        lutris_runner_database("wine"),
    );
    host.put(
        "/fixture/data/lutris/games/active.yml",
        format!("game:\n  exe: /fixture/game/Example.exe\n{local}"),
    );
    host.put("/fixture/data/lutris/runners/wine.yml", runner);
    host
}
#[cfg(feature = "sqlite")]
fn proton_files(host: &mut Memory, root: &str) {
    host.put("/fixture/bin/umu-run", "fixture launcher");
    host.executable_modes
        .insert("/fixture/bin/umu-run".into(), true);
    host.put("/fixture/data/umu/steamrt3/run", "fixture steamrt3");
    host.put(format!("{root}/proton"), "fixture entry");
    host.put(format!("{root}/files/bin/wine"), "fixture Wine");
    host.put(
        format!("{root}/version"),
        "1792531047 cachyos-11.0-20261015-slr",
    );
}

#[cfg(feature = "sqlite")]
#[test]
fn named_lutris_runner_matches_an_installation_and_keeps_graphics_scope() {
    use gsa_collect::collection::lutris_wine::Layout;
    let mut host = wine_host(
        "wine:\n  version: Proton-CachyOS Latest-x86_64_v3\n  dxvk: false\n",
        "wine:\n  version: system\n  dxvk: true\n  vkd3d: true\n",
    );
    proton_files(
        &mut host,
        "/fixture/home/.local/share/Steam/compatibilitytools.d/Proton-CachyOS Latest-x86_64_v3",
    );
    let r = report(&host, "lutris-native");
    let selected = r.runner.selection.as_ref().unwrap();
    assert!(selected.installation_found);
    assert_eq!(selected.source, "lutris.game.wine_version");
    let wine = r
        .launch
        .launcher_configuration
        .as_ref()
        .unwrap()
        .wine
        .as_ref()
        .unwrap();
    assert_eq!(wine.layout, Layout::Proton);
    assert_eq!(wine.dxvk.as_ref().unwrap().value, Some(false));
    assert_eq!(
        wine.dxvk.as_ref().unwrap().source,
        launcher_config::ControlSource::LutrisGame
    );
    assert_eq!(
        wine.vkd3d.as_ref().unwrap().source,
        launcher_config::ControlSource::LutrisRunner
    );
    let view = crate::ReportView::project(r, crate::AttemptToken(1)).unwrap();
    assert!(
        view.explanation
            .contains("CachyOS Proton 11.0.20261015-slr found on disk"),
        "{}",
        view.explanation
    );
    assert!(view.settings.iter().any(|s| s.title == "VKD3D · Lutris graphics" && s.suggested.contains("Proton manages")));
}

#[cfg(feature = "sqlite")]
#[test]
fn inherited_custom_roots_private_names_and_dynamic_builds_are_distinct() {
    use gsa_collect::collection::lutris_wine::Layout;
    let mut host = wine_host(
        "wine:\n  version: ge-proton\n",
        "wine:\n  version: private-build-nickname\n",
    );
    host.put(
        "/fixture/data/lutris/lutris.conf",
        "[lutris]\nrunner_dir=/fixture/other/runners\n",
    );
    host.put(
        "/fixture/other/runners/wine/private-build-nickname/bin/wine",
        "fixture",
    );
    let r = report(&host, "lutris-native");
    let selection = r.runner.selection.as_ref().unwrap();
    assert_eq!(selection.source, "lutris.runner.wine_version");
    assert!(selection.installation_found);
    assert_eq!(
        r.launch
            .launcher_configuration
            .as_ref()
            .unwrap()
            .wine
            .as_ref()
            .unwrap()
            .layout,
        Layout::Wine
    );
    assert!(
        !serde_json::to_string(&r)
            .unwrap()
            .contains("private-build-nickname")
    );
    for (local, route) in [
        ("wine:\n  version: ge-proton\n", Layout::Dynamic),
        ("wine:\n  version: system\n", Layout::System),
        ("wine:\n  version: ../private-secret\n", Layout::Unresolved),
    ] {
        let r = report(&wine_host(local, "wine: {}\n"), "lutris-native");
        assert_eq!(
            r.launch
                .launcher_configuration
                .as_ref()
                .unwrap()
                .wine
                .as_ref()
                .unwrap()
                .layout,
            route
        );
        assert!(!r.runner.selection.unwrap().installation_found);
    }
}

#[cfg(feature = "sqlite")]
#[test]
fn steam_library_aliases_deduplicate_and_conflicting_lutris_installs_stay_unresolved() {
    use gsa_collect::collection::lutris_wine::Layout;
    let mut host = wine_host("wine:\n  version: GE-Proton10-4\n", "wine: {}\n");
    let steam = "/fixture/home/.local/share/Steam";
    host.put(format!("{steam}/steamapps/marker"), "fixture");
    host.put(format!("{steam}/config/libraryfolders.vdf"),r#""libraryfolders" { "0" { "path" "/fixture/extra" "mounted" "1" } "1" { "path" "/fixture/detached" "mounted" "0" } }"#);
    let root = "/fixture/extra/steamapps/common/GE-Proton10-4";
    proton_files(&mut host, root);
    proton_files(
        &mut host,
        "/fixture/detached/steamapps/common/GE-Proton10-4",
    );
    host.aliases.insert(
        format!("{steam}/compatibilitytools.d/GE-Proton10-4").into(),
        root.into(),
    );
    let r = report(&host, "lutris-native");
    assert_eq!(
        r.launch
            .launcher_configuration
            .unwrap()
            .wine
            .unwrap()
            .layout,
        Layout::Proton
    );
    proton_files(&mut host, "/fixture/data/lutris/runners/wine/GE-Proton10-4");
    let r = report(&host, "lutris-native");
    assert!(!r.runner.selection.unwrap().installation_found);
    assert_eq!(
        r.launch.launcher_configuration.unwrap().wine.unwrap().issue,
        Some(CollectionIssue::Ambiguous)
    );
}

#[cfg(feature = "sqlite")]
#[test]
fn lutris_renderer_advice_uses_saved_settings_and_a_reviewed_script_for_any_title() {
    use crate::{
        advice,
        workspace::{AttemptToken, ReportView},
    };
    let mut host = wine_host(
        "wine:\n  version: GE-Proton10-4\n  dxvk: true\nsystem:\n  env:\n    PROTON_USE_WINED3D: '1'\n",
        "wine: {}\n",
    );
    proton_files(&mut host, "/fixture/data/lutris/runners/wine/GE-Proton10-4");
    let mut r = report(&host, "lutris-native");
    r.assessment.advice_context = Some(advice::Context::default());
    r.system = gsa_advice::test_fixtures::stale_selector_example().system;
    r.system.vulkan_manifest_api_versions = vec!["1.3.0".into()];
    r.evidence
        .observations
        .iter_mut()
        .find(|o| o.source == "runner.entry_script")
        .unwrap()
        .sha256 = Some("a4f94c208355639c87877ba63e8faf1f26d8c0731db04f722dee66cdfcfbf478".into());
    let matches = |r: &AutomaticReport| {
        advice::assess(r, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == "proton.renderer_default")
            .and_then(|f| f.action)
    };
    for title in ["New fixture game", "Another publisher's game"] {
        r.game.title = title.into();
        let action = matches(&r).expect("conditional edit for either game");
        assert!(
            action.instruction.contains("Lutris")
                && action.rollback.unwrap().contains("PROTON_USE_WINED3D=1")
        );
    }
    r.assessment.advice = Some(advice::assess(&r, false).unwrap());
    let view = ReportView::project(r.clone(), AttemptToken(100)).unwrap();
    assert_eq!(view.suggested_changes().count(), 1);
    for scenario in 0..11 {
        let mut r = r.clone();
        let wine = r
            .launch
            .launcher_configuration
            .as_mut()
            .unwrap()
            .wine
            .as_mut()
            .unwrap();
        match scenario {
            0 => wine.dxvk = None,
            1 => wine.dxvk.as_mut().unwrap().value = Some(false),
            2 => wine.dll_overrides = true,
            3 => r.configuration.proton[0].origin = Some(pacing::Origin::LutrisRunner),
            4 => r
                .evidence
                .observations
                .retain(|o| o.source != "runner.entry_script"),
            5 => r
                .configuration
                .proton
                .push(r.configuration.proton[0].clone()),
            6 => r.guard.state = gsa_collect::guard::GuardState::Aborted,
            7 => r.integration.installation = InstallationKind::Flatpak,
            8 => {
                r.launch.facts.features.graphics_api.value =
                    Some(gsa_core::model::GraphicsApi::D3d12)
            }
            9 => wine.umu_found = false,
            _ => {
                r.launch
                    .launcher_configuration
                    .as_mut()
                    .unwrap()
                    .launch_unresolved = true
            }
        }
        if scenario == 8 {
            let action = matches(&r).expect("expected renderer edit for D3d12 fixture");
            assert!(
                action.instruction.contains("Lutris")
                    && action.rollback.unwrap().contains("PROTON_USE_WINED3D=1")
            );
        } else {
            assert!(
                matches(&r).is_none(),
                "unexpected renderer edit for fixture {scenario}"
            );
        }
    }
}
