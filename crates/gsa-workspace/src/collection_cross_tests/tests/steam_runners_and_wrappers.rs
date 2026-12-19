use super::*;
use gsa_collect::collection::test_fixtures::*;
use serde_json::json;

#[test]
fn steam_precedence_preserves_declarations_and_native_games_avoid_proton_defaults() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "global", "global");
    custom(&mut host, "app", "app");
    custom(&mut host, "explicit", "explicit");
    custom(&mut host, "deck", "deck");
    let game = selected(&host, "steam-native");
    for (os, deck, app, explicit, expected) in [
        ("windows", false, false, false, "steam.global_mapping"),
        ("windows", false, true, false, "steam.app_default"),
        ("windows", true, true, false, "steam.deck_recommendation"),
        ("linux,windows", true, true, true, "steam.per_game_mapping"),
        (
            "linux,windows",
            false,
            false,
            false,
            "steam.native_platform",
        ),
    ] {
        cache(
            &mut host,
            json!({"oslist":os,"steam_deck_compatibility":{"configuration":{"recommended_runtime":"deck"}}}),
            if app {
                json!({"app_mappings":{"900000001":{"tool":"app"}}})
            } else {
                json!({})
            },
        );
        host.put(
            "/fixture/etc/os-release",
            if deck {
                "ID=steamos\nVARIANT_ID=steamdeck\n"
            } else {
                "ID=testlinux\n"
            },
        );
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration {
            prefix: Some("/fixture/prefix".into()),
            ..Default::default()
        };
        gsa_collect::collection::steam::resolve(
            &mut c,
            &paths(),
            &game,
            &mut config,
            &mapping(if explicit { "explicit" } else { "" }, "global"),
        );
        let selection = config.runner_selection.unwrap();
        assert_eq!(selection.source, expected, "{:?}", c.gaps);
        assert_eq!(
            selection.installation_found,
            expected != "steam.native_platform"
        );
        if expected == "steam.native_platform" {
            assert!(config.prefix.is_none());
            assert!(config.runner.is_none());
        }
    }
}

#[test]
fn steam_unknown_higher_priority_sources_never_become_global_defaults() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "global", "global");
    let game = selected(&host, "steam-native");
    for kind in [
        "missing_cache",
        "missing_deck_os",
        "missing_platform",
        "corrupt_cache",
    ] {
        cache(
            &mut host,
            match kind {
                "missing_deck_os" => {
                    json!({"oslist":"windows","steam_deck_compatibility":{"configuration":{"recommended_runtime":"deck"}}})
                }
                "missing_platform" => json!({}),
                _ => json!({"oslist":"windows"}),
            },
            json!({}),
        );
        if kind == "missing_cache" {
            host.files
                .remove(Path::new("/fixture/data/Steam/appcache/appinfo.vdf"));
        }
        if kind == "corrupt_cache" {
            host.put("/fixture/data/Steam/appcache/appinfo.vdf", b"bad");
        }
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        gsa_collect::collection::steam::resolve(
            &mut c,
            &paths(),
            &game,
            &mut config,
            &mapping("", "global"),
        );
        assert!(config.runner_selection.is_none(), "{kind}");
        assert!(config.runner.is_none());
        assert!(
            c.gaps
                .iter()
                .any(|g| g.source == "steam.compatibility_resolution")
        );
    }
}

#[test]
fn explicit_custom_runner_needs_no_cache_and_ambiguous_installations_fail_closed() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "one", "custom");
    let game = selected(&host, "steam-native");
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    host.opened.borrow_mut().clear();
    gsa_collect::collection::steam::resolve(
        &mut c,
        &paths(),
        &game,
        &mut config,
        &mapping("custom", ""),
    );
    assert!(config.runner_selection.unwrap().installation_found);
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("appinfo.vdf"))
    );
    custom(&mut host, "two", "custom");
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    gsa_collect::collection::steam::resolve(
        &mut c,
        &paths(),
        &game,
        &mut config,
        &mapping("custom", ""),
    );
    assert!(config.runner.is_none());
    assert!(!config.runner_selection.unwrap().installation_found);
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Ambiguous));
}

#[test]
fn built_in_alias_resolves_across_libraries_but_duplicates_and_corruption_do_not() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    cache(
        &mut host,
        json!({"oslist":"windows"}),
        json!({"compat_tools":{"proton_test":{"appid":"100","aliases":"proton-stable,test-alias"}}}),
    );
    host.put(
        "/fixture/data/Steam/steamapps/libraryfolders.vdf",
        br#""libraryfolders" { "0" { "path" "/fixture/other" } }"#,
    );
    host.put(
        "/fixture/other/steamapps/appmanifest_100.acf",
        br#""appstate" { "appid" "100" "installdir" "Proton Test" }"#,
    );
    host.put(
        "/fixture/other/steamapps/common/Proton Test/version",
        "proton-10.0-1",
    );
    for settings in [mapping("test-alias", ""), mapping("", "")] {
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        gsa_collect::collection::steam::resolve(&mut c, &paths(), &game, &mut config, &settings);
        assert_eq!(
            config.runner,
            Some("/fixture/other/steamapps/common/Proton Test".into()),
            "{:?}",
            c.gaps
        );
        assert!(config.runner_selection.unwrap().installation_found);
    }
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_100.acf",
        br#""appstate" { "appid" "100" "installdir" "Proton Test" }"#,
    );
    host.put(
        "/fixture/data/Steam/steamapps/common/Proton Test/version",
        "proton-10.0-1",
    );
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    gsa_collect::collection::steam::resolve(
        &mut c,
        &paths(),
        &game,
        &mut config,
        &mapping("test-alias", ""),
    );
    assert!(config.runner.is_none());
    assert!(!config.runner_selection.unwrap().installation_found);
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Ambiguous));
    host.put(
        "/fixture/data/Steam/steamapps/libraryfolders.vdf",
        b"broken {",
    );
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    gsa_collect::collection::steam::resolve(
        &mut c,
        &paths(),
        &game,
        &mut config,
        &mapping("test-alias", ""),
    );
    assert!(config.runner.is_none());
    assert!(!config.runner_selection.unwrap().installation_found);
}

#[test]
fn quoted_wrapper_sidecars_and_environment_order_are_source_labelled() {
    for (wrapper, directory) in [
        ("/fixture/wrapper path/bgmod", "/fixture/wrapper path"),
        (
            "/fixture/goverlay/bgmod/bgmod",
            "/fixture/goverlay/gameconfig/global",
        ),
    ] {
        let mut host = Memory::default();
        host.put(format!("{directory}/bgmod.conf"),"[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\nMANGOHUD_CONFIGFILE=/fixture/hud.conf\nTOKEN=SECRET\ngame-performance=1\nother-wrapper-control=1\n");
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        gsa_collect::collection::chain::collect(
            &mut c,
            &mut config,
            &format!(
                "PROTON_VKD3D_LOWLATENCY=0 gamemoderun \"{wrapper}\" env VKD3D_LOW_LATENCY_OFFSET=7 mangohud gamescope -W 1920 -f -- %command% --literal"
            ),
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Supported);
        assert!(
            !config
                .profile
                .diagnostics
                .contains(&Diagnostic::UnsupportedLaunchSyntax)
        );
        assert_eq!(
            config.chain.wrappers,
            vec![
                Wrapper::Gamemode,
                Wrapper::Goverlay,
                Wrapper::Env,
                Wrapper::Mangohud,
                Wrapper::Gamescope
            ]
        );
        assert_eq!(
            value(&config, EnvironmentKey::Vkd3dLowLatency),
            Some(SettingValue::Boolean(true))
        );
        assert_eq!(
            config.sources[&EnvironmentKey::Vkd3dLowLatency],
            "goverlay.selected_config"
        );
        assert_eq!(
            value(&config, EnvironmentKey::LowLatencyOffset),
            Some(SettingValue::Integer(7))
        );
        assert_eq!(
            config.sources[&EnvironmentKey::LowLatencyOffset],
            "steam.launch_options"
        );
        assert_eq!(
            config.tool_paths["MANGOHUD_CONFIGFILE"],
            Path::new("/fixture/hud.conf")
        );
        assert!(
            !serde_json::to_string(&config.profile)
                .unwrap()
                .contains("SECRET")
        );
        assert!(!host.opened.borrow().iter().any(|p| p == Path::new(wrapper)));
    }
    for (cmd, expected) in [
        ("./fgmod %command%", FgmodInvocation::LocalRelative),
        (
            "/home/private/fgmod %command%",
            FgmodInvocation::ExplicitPathRedacted,
        ),
    ] {
        let host = Memory::default();
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        gsa_collect::collection::chain::collect(
            &mut c,
            &mut config,
            cmd,
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.fgmod_invocation, Some(expected));
        assert!(
            !serde_json::to_string(&config.chain)
                .unwrap()
                .contains("private")
        );
    }
}

#[test]
fn proton_default_checks_receive_literal_steam_assignments_in_launch_order() {
    let host = Memory::default();
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    gsa_collect::collection::chain::collect(
        &mut c,
        &mut config,
        "PROTON_LOG=1 PROTON_USE_WINED3D11=0 PROTON_NO_FSYNC=1 %command%",
        Path::new("/fixture/game"),
        "steam.launch_options",
    );
    assert_eq!(config.chain.status, ChainStatus::Supported);
    let saved: Vec<_> = config
        .proton_configuration
        .iter()
        .map(|d| {
            assert_eq!(d.origin, Some(pacing::Origin::SteamLaunchOptions));
            assert_eq!(d.selection, pacing::Selection::Configured);
            (d.key.name(), d.value.as_deref())
        })
        .collect();
    assert_eq!(
        saved,
        [
            ("PROTON_LOG", Some("1")),
            ("PROTON_USE_WINED3D11", Some("0")),
            ("PROTON_NO_FSYNC", Some("1"))
        ]
    );
}

#[test]
fn goverlay_tweaks_gate_exports_but_not_mangohud_path_and_inner_env_wins() {
    for (gate, inner, expected) in [
        ("0", "", None),
        ("1", "", Some(true)),
        ("1", "env PROTON_VKD3D_LOWLATENCY=0 ", Some(false)),
    ] {
        let mut host = Memory::default();
        host.put("/fixture/game/bgmod.conf",format!("[Config]\nGOVERLAY_TWEAKS={gate}\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\ngame-performance\nMANGOHUD_CONFIGFILE=/fixture/hud.conf\n"));
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        gsa_collect::collection::chain::collect(
            &mut c,
            &mut config,
            &format!("./bgmod {inner}%command%"),
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Supported);
        assert_eq!(
            value(&config, EnvironmentKey::Vkd3dLowLatency),
            expected.map(SettingValue::Boolean)
        );
        assert!(config.tool_paths.contains_key("MANGOHUD_CONFIGFILE"));
        let settings = gsa_advice::rules::assess_settings(
            &config.profile,
            &gsa_collect::catalog::Catalog::builtin().unwrap(),
        );
        for setting in settings
            .iter()
            .filter(|s| s.setting == gsa_core::model::SettingId::ProtonVkd3dLowLatency)
        {
            assert_eq!(setting.review_status, gsa_core::model::ReviewStatus::Draft);
            assert_eq!(
                setting.configured.value,
                expected.map(SettingValue::Boolean),
                "review must not hide configured values"
            );
        }
        if expected.is_some() {
            assert_eq!(
                config.sources[&EnvironmentKey::Vkd3dLowLatency],
                if inner.is_empty() {
                    "goverlay.selected_config"
                } else {
                    "steam.launch_options"
                }
            );
        }
    }
}

#[test]
fn steam_prefix_and_goverlay_config_reach_cards_without_env_command() {
    for (options, expected, source) in [
        (
            "PROTON_VKD3D_LOWLATENCY=1 %command%",
            true,
            "steam.launch_options",
        ),
        (
            "PROTON_VKD3D_LOWLATENCY=0 %command%",
            false,
            "steam.launch_options",
        ),
        (
            "/fixture/game/bgmod %command%",
            true,
            "goverlay.selected_config",
        ),
        (
            "PROTON_VKD3D_LOWLATENCY=0 /fixture/game/bgmod %command%",
            true,
            "goverlay.selected_config",
        ),
    ] {
        let mut host = Memory::default();
        steam(&mut host);
        host.put(
            "/fixture/game/bgmod.conf",
            "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\ngame-performance\n",
        );
        host.put(
            "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
            include_str!("../../../../../tests/fixtures/steam/localconfig.vdf")
                .replace("PROTON_VKD3D_LOWLATENCY=1 %command%", options),
        );
        let game = selected(&host, "steam-native");
        let mut collector = Collector::new(&host);
        let config = adapters::collect(&mut collector, &paths(), &game);
        assert_eq!(config.chain.status, ChainStatus::Supported, "{options}");
        assert!(!config.chain.wrappers.contains(&Wrapper::Env));
        assert_eq!(
            value(&config, EnvironmentKey::Vkd3dLowLatency),
            Some(SettingValue::Boolean(expected))
        );
        assert_eq!(config.sources[&EnvironmentKey::Vkd3dLowLatency], source);
        assert!(
            !collector
                .gaps
                .iter()
                .any(|g| g.source == gsa_collect::collection::chain::ASSIGNMENT_ISSUE)
        );
        let mut report = crate::tests::capture();
        report.launch.facts = config.profile;
        report.launch.setting_sources = config.sources;
        report.launch.environment_layers = config.environment_layers;
        report.launch.chain = config.chain;
        report.assessment.settings = gsa_advice::rules::assess_settings(
            &report.launch.facts,
            &gsa_collect::catalog::Catalog::builtin().unwrap(),
        );
        let view = crate::ReportView::project(report, crate::AttemptToken(1)).unwrap();
        let row = view
            .settings
            .iter()
            .find(|s| s.title == "Low-latency integration")
            .unwrap();
        assert_eq!(row.current, if expected { "On" } else { "Off" });
        assert_eq!(row.state, crate::FindingState::Draft);
    }
}

#[test]
fn goverlay_bare_control_is_scoped_and_other_malformed_entries_stay_rejected() {
    let text = b"[Env]\ngame-performance\nPROTON_VKD3D_LOWLATENCY=1\n";
    assert!(tools::ini(text).is_err());
    assert!(tools::goverlay_ini(text).is_ok());
    for text in [
        b"[Env]\nprivate-command\n".as_slice(),
        b"[Config]\ngame-performance\n",
        b"[Env]\ngame-performance\ngame-performance=1\n",
    ] {
        assert!(tools::goverlay_ini(text).is_err());
    }
}

#[test]
fn unresolved_assignments_retain_sidecar_declarations_without_repairing_the_environment() {
    let mut host = Memory::default();
    host.put(
        "/fixture/game/bgmod.conf",
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=0\n",
    );
    for options in [
        "./bgmod PROTON_VKD3D_LOWLATENCY=1 %command%",
        "gamemoderun /fixture/game/bgmod PROTON_VKD3D_LOWLATENCY=1 TOKEN=SECRET %command%",
        "./bgmod -- PROTON_VKD3D_LOWLATENCY=1 VKD3D_LOW_LATENCY_OFFSET=7 %command% --literal",
        "./bgmod TOKEN=SECRET PROTON_VKD3D_LOWLATENCY=1 %command%",
    ] {
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        gsa_collect::collection::chain::collect(
            &mut c,
            &mut config,
            options,
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Unsupported);
        assert!(config.chain.wrappers.is_empty());
        assert!(config.profile.environment.is_empty());
        assert!(config.sources.is_empty());
        assert!(
            host.opened
                .borrow()
                .iter()
                .all(|path| path == Path::new("/fixture/game")
                    || path == Path::new("/fixture/game/bgmod.conf")),
            "only the explicit bounded sidecar may be read"
        );
        assert_eq!(
            config
                .environment_layers
                .iter()
                .filter(|layer| layer.values.contains_key(&EnvironmentKey::Vkd3dLowLatency))
                .count(),
            2
        );
        assert_eq!(
            config.environment_layers[0].values[&EnvironmentKey::Vkd3dLowLatency],
            SettingValue::Boolean(false)
        );
        assert_eq!(
            config.environment_layers[1].values[&EnvironmentKey::Vkd3dLowLatency],
            SettingValue::Boolean(true)
        );
        assert!(
            !serde_json::to_string(&config.environment_layers)
                .unwrap()
                .contains("SECRET")
        );
        assert_eq!(
            config.tools["launch.misplaced.PROTON_VKD3D_LOWLATENCY"],
            SettingValue::Boolean(true)
        );
        assert!(
            c.gaps
                .iter()
                .any(|gap| gap.source == gsa_collect::collection::chain::ASSIGNMENT_ISSUE)
        );
        assert!(
            !serde_json::to_string(&config.tools)
                .unwrap()
                .contains("SECRET")
        );
    }
    for options in [
        "unknown-wrapper PROTON_VKD3D_LOWLATENCY=1 %command%",
        "./bgmod PROTON_VKD3D_LOWLATENCY=1 unknown-wrapper %command%",
        "./bgmod PROTON_VKD3D_LOWLATENCY=1 %command%; touch /private",
        "./bgmod PROTON_VKD3D_LOWLATENCY=1 '%command%'",
        "./bgmod PROTON_VKD3D_LOWLATENCY=1 %command% %command%",
        "./bgmod PROTON_VKD3D_LOWLATENCY=1 gamemoderun VKD3D_LOW_LATENCY_OFFSET=2 %command%",
    ] {
        host.opened.borrow_mut().clear();
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        gsa_collect::collection::chain::collect(
            &mut c,
            &mut config,
            options,
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Unsupported);
        assert!(
            !c.gaps
                .iter()
                .any(|gap| gap.source == gsa_collect::collection::chain::ASSIGNMENT_ISSUE),
            "{options}"
        );
        assert!(config.tools.is_empty());
        assert!(host.opened.borrow().is_empty());
    }
}

#[test]
fn nvapi_goverlay_exports_are_gated_and_inner_assignments_win() {
    for (gate, inner, expected, source) in [
        ("0", "", NvapiValue::Integer(0), "steam.launch_options"),
        ("1", "", NvapiValue::Integer(1), "goverlay.selected_config"),
        (
            "1",
            "env DXVK_NVAPI_VKREFLEX=0 ",
            NvapiValue::Integer(0),
            "steam.launch_options",
        ),
    ] {
        let mut host = Memory::default();
        host.put("/fixture/game/bgmod.conf", format!("[Config]\nGOVERLAY_TWEAKS={gate}\n[Env]\nDXVK_NVAPI_VKREFLEX=1\nDXVK_NVAPI_LOG_PATH=/private/SECRET\n"));
        let mut config = adapters::Configuration::default();
        gsa_collect::collection::chain::collect(
            &mut Collector::new(&host),
            &mut config,
            &format!("DXVK_NVAPI_VKREFLEX=0 ./bgmod {inner}%command% DXVK_NVAPI_VKREFLEX=1"),
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        let declaration = &config.nvapi_declarations["DXVK_NVAPI_VKREFLEX"];
        assert_eq!(declaration.value, expected);
        assert_eq!(declaration.source, source);
        assert_eq!(config.nvapi_declarations.len(), 1);
        assert!(
            !serde_json::to_string(&config.nvapi_declarations)
                .unwrap()
                .contains("SECRET")
        );
    }
}

#[test]
fn unsupported_chains_do_not_read_wrappers_or_erase_launcher_declarations() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "one", "custom");
    host.put("/fixture/data/Steam/config/config.vdf",br#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "900000001" { "name" "custom" } } } } } }"#);
    for options in [
        "sh private.sh %command%",
        "bgmod %command%",
        "env -i %command%",
        "gamescope --unsupported -- %command%",
        "%command%; touch /secret",
        "' %command% '",
        "./bgmod unknown %command%",
    ] {
        let mut config = adapters::Configuration::default();
        let mut c = Collector::new(&host);
        host.opened.borrow_mut().clear();
        gsa_collect::collection::chain::collect(
            &mut c,
            &mut config,
            options,
            Path::new("/fixture/game"),
            "test",
        );
        assert_eq!(config.chain.status, ChainStatus::Unsupported, "{options}");
        assert!(host.opened.borrow().is_empty(), "{options}");
    }
    let options = include_str!("../../../../../tests/fixtures/steam/localconfig.vdf").replace(
        "PROTON_VKD3D_LOWLATENCY=1 %command%",
        "sh private.sh %command%",
    );
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        options,
    );
    let game = selected(&host, "steam-native");
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    assert!(config.runner.is_some());
    assert!(config.prefix.is_some());
    assert_eq!(config.chain.status, ChainStatus::Unsupported);
    assert!(config.runner_selection.unwrap().installation_found);
}

#[test]
fn missing_sidecar_is_explicit_and_protonpath_selection_tracks_resolution() {
    let mut host = Memory::default();
    steam(&mut host);
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    gsa_collect::collection::chain::collect(
        &mut c,
        &mut config,
        "/fixture/absent/bgmod %command%",
        Path::new("/fixture/game"),
        "test",
    );
    assert_eq!(config.chain.status, ChainStatus::Unsupported);
    assert!(
        c.gaps
            .iter()
            .any(|g| g.source == "goverlay.selected_config" && g.issue == CollectionIssue::Missing)
    );
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        include_str!("../../../../../tests/fixtures/steam/localconfig.vdf")
            .replace("PROTON_VKD3D_LOWLATENCY=1", "PROTONPATH=/fixture/runner"),
    );
    let game = selected(&host, "steam-native");
    for installed in [false, true] {
        if installed {
            host.put("/fixture/runner/version", "proton-10.0-1");
        }
        let config = adapters::collect(&mut Collector::new(&host), &paths(), &game);
        let selection = config.runner_selection.unwrap();
        assert_eq!(selection.source, "steam.launch_options");
        assert_eq!(selection.name, "Explicit PROTONPATH");
        assert_eq!(selection.installation_found, installed);
        assert_eq!(config.runner.is_some(), installed);
    }
}

#[test]
fn discovery_separates_support_tools_and_labels_lutris_filename_fallbacks() {
    let mut host = Memory::default();
    steam(&mut host);
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_228980.acf",
        br#""appstate" { "appid" "228980" "name" "Steam support" "installdir" "support" }"#,
    );
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_123.acf",
        br#""appstate" { "appid" "123" "name" "New tool" "installdir" "new-tool" }"#,
    );
    host.put(
        "/fixture/data/Steam/appcache/appinfo.vdf",
        gsa_collect::collection::appinfo::fixture(
            0x28,
            &[(
                123,
                json!({"appinfo":{"appid":123,"common":{"type":"Tool"}}}),
            )],
        ),
    );
    let (games, report) = discovery::discover(&host, &paths(), &enabled("steam-native"));
    assert_eq!(games.len(), 1);
    assert_eq!(report.support_tools.len(), 2);
    assert!(discovery_text(&report).contains("support tools excluded from game selection: 2"));
    jsonschema::validator_for(&serde_json::to_value(discovery_schema()).unwrap())
        .unwrap()
        .validate(&serde_json::to_value(report).unwrap())
        .unwrap();
    host.put(
        "/fixture/config/lutris/games/my-example-game-1700000000.yml",
        "game:\n  exe: /fixture/game/Game.exe\n",
    );
    let game = selected(&host, "lutris-native");
    assert_eq!(game.title, "My Example Game (Lutris entry)");
}

#[test]
fn discovery_excludes_proton_11_via_sharded_v42_and_metadata_fallback() {
    let mut host = Memory::default();
    steam(&mut host);
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_4628710.acf",
        br#""appstate" { "appid" "4628710" "name" "Proton 11.0" "installdir" "Proton 11.0" }"#,
    );
    host.put(
        "/fixture/data/Steam/appcache/appinfo/appinfo_00.vdf",
        gsa_collect::collection::appinfo::fixture(0x2a, &[]),
    );
    host.put(
        "/fixture/data/Steam/appcache/appinfo/appinfo_ff.vdf",
        gsa_collect::collection::appinfo::fixture(
            0x2a,
            &[(
                4_628_710,
                json!({"appinfo":{"appid":4_628_710,"common":{"type":"Tool","name":"Proton 11.0"}}}),
            )],
        ),
    );

    let (games, report) = discovery::discover(&host, &paths(), &enabled("steam-native"));
    assert_eq!(games.len(), 1);
    assert_eq!(report.support_tools.len(), 1);
    assert!(report.support_tools[0].key.contains("4628710"));
    assert!(
        report
            .coverage
            .iter()
            .all(|g| g.source != "steam.application_types")
    );

    // Without any appinfo at all, fallback still excludes Proton 11.0 and future Proton 12.0
    // using only manifest metadata, never opening paths under game.installation.
    host.files.remove(Path::new(
        "/fixture/data/Steam/appcache/appinfo/appinfo_00.vdf",
    ));
    host.files.remove(Path::new(
        "/fixture/data/Steam/appcache/appinfo/appinfo_ff.vdf",
    ));
    host.put(
        "/fixture/data/Steam/steamapps/appmanifest_9999991.acf",
        br#""appstate" { "appid" "9999991" "name" "Proton 12.0" "installdir" "Proton 12.0" }"#,
    );
    host.opened.borrow_mut().clear();

    let (games, report) = discovery::discover(&host, &paths(), &enabled("steam-native"));
    assert_eq!(games.len(), 1);
    assert_eq!(report.support_tools.len(), 2);
    assert!(!host.opened.borrow().iter().any(|p| {
        p.starts_with("/fixture/data/Steam/steamapps/common/Proton 11.0")
            || p.starts_with("/fixture/data/Steam/steamapps/common/Proton 12.0")
    }));
}

#[test]
fn invalid_path_overrides_are_local_gaps_not_unknown_wrapper_syntax() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "one", "custom");
    host.put("/fixture/data/Steam/config/config.vdf",br#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "900000001" { "name" "custom" } } } } } }"#);
    host.put("/fixture/data/Steam/userdata/123456/config/localconfig.vdf",include_str!("../../../../../tests/fixtures/steam/localconfig.vdf").replace("PROTON_VKD3D_LOWLATENCY=1","PROTON_VKD3D_LOWLATENCY=1 MANGOHUD_CONFIGFILE= PROTONPATH=relative WINEPREFIX=relative"));
    let game = selected(&host, "steam-native");
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    assert_eq!(config.chain.status, ChainStatus::Supported);
    assert!(
        !config
            .profile
            .diagnostics
            .contains(&Diagnostic::UnsupportedLaunchSyntax)
    );
    assert!(config.runner.is_none());
    assert!(config.prefix.is_none());
    assert!(!config.runner_selection.unwrap().installation_found);
    assert_eq!(
        c.gaps
            .iter()
            .filter(|g| g.source.starts_with("steam.launch_options."))
            .count(),
        3
    );
}

#[test]
fn malformed_mapping_fields_block_fallback_and_legacy_is_source_labelled() {
    let mut host = Memory::default();
    steam(&mut host);
    custom(&mut host, "one", "global");
    let game = selected(&host, "steam-native");
    cache(&mut host, json!({"oslist":"windows"}), json!({}));
    let mut settings = mapping("", "global");
    settings["installconfigstore"]["software"]["valve"]["steam"]["compattoolmapping"]["900000001"]
        ["name"] = json!(4);
    let mut config = adapters::Configuration::default();
    let mut c = Collector::new(&host);
    gsa_collect::collection::steam::resolve(&mut c, &paths(), &game, &mut config, &settings);
    assert!(config.runner_selection.is_none());
    assert!(
        c.gaps
            .iter()
            .any(|g| g.issue == CollectionIssue::UnsupportedFormat)
    );
    let settings = json!({"installconfigstore":{"software":{"valve":{"steam":{"toolmapping":{"0":{"name":"global"}}}}}}});
    let mut config = adapters::Configuration::default();
    gsa_collect::collection::steam::resolve(
        &mut Collector::new(&host),
        &paths(),
        &game,
        &mut config,
        &settings,
    );
    assert_eq!(
        config.runner_selection.unwrap().source,
        "steam.legacy_mapping"
    );
    assert!(config.runner.is_some());
    cache(
        &mut host,
        json!({"oslist":"windows"}),
        json!({"app_mappings":{"900000001":{"tool":5}}}),
    );
    let mut config = adapters::Configuration::default();
    gsa_collect::collection::steam::resolve(
        &mut Collector::new(&host),
        &paths(),
        &game,
        &mut config,
        &mapping("", "global"),
    );
    assert!(config.runner_selection.is_none());
    assert!(config.runner.is_none());
}
