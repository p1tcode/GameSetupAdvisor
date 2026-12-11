use super::*;

fn runtime(host: &mut Memory, id: u32, directory: &str) {
    host.put(
        format!("/fixture/data/Steam/steamapps/appmanifest_{id}.acf"),
        format!(r#""AppState" {{ "appid" "{id}" "installdir" "{directory}" }}"#),
    );
    host.put(
        format!("/fixture/data/Steam/steamapps/common/{directory}/toolmanifest.vdf"),
        br#""manifest" { "compatmanager_layer_name" "container-runtime" }"#,
    );
}

#[test]
fn mixed_case_native_runtime_selection_is_not_a_proton_distribution() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    cache(
        &mut host,
        json!({"oslist":"windows,linux"}),
        json!({
            "app_mappings":{"900000001":{"tool":"SteamLinuxRuntime_sniper"}},
            "compat_tools":{"steamlinuxruntime_sniper":{"appid":1628350}}
        }),
    );
    runtime(&mut host, 1628350, "Native Runtime");
    host.opened.borrow_mut().clear();
    let mut c = Collector::new(&host);
    let mut config = adapters::collect(&mut c, &paths(), &game);
    assert!(config.native_scope());
    assert_eq!(
        config.execution.compatibility,
        CompatibilityKind::SteamLinuxRuntime
    );
    let selected = config.runner_selection.as_ref().unwrap();
    assert_eq!(selected.name, "Steam Linux Runtime 3.0 (sniper)");
    assert!(selected.installation_found);
    assert!(
        config
            .execution
            .steam_runtime
            .as_ref()
            .unwrap()
            .installation_found
    );
    assert!(config.prefix.is_none());
    assert_eq!(config.profile.runner.family, ComponentFamily::Unknown);
    tools::collect(&mut c, &game, &mut config);
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("Native Runtime/version")
                || p.ends_with("dxvk.conf")
                || p.to_string_lossy().contains("Saved/Config/Windows"))
    );
    assert!(
        !c.gaps
            .iter()
            .any(|g| g.source == "steam.compatibility_resolution" || g.source == "selected_runner")
    );
}

#[test]
fn native_runtime_declaration_survives_missing_installation_and_opaque_wrapper() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    cache(
        &mut host,
        json!({"oslist":"linux"}),
        json!({
            "app_mappings":{"900000001":{"tool":"SteamLinuxRuntime_sniper"}},
            "compat_tools":{"steamlinuxruntime_sniper":{"appid":"1628350"}}
        }),
    );
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    super::super::steam::resolve(
        &mut c,
        &paths(),
        &game,
        &mut config,
        &mapping("", "proton_experimental"),
    );
    super::super::chain::collect(
        &mut c,
        &mut config,
        "unknown-wrapper %command%",
        &game.installation,
        "steam.launch_options",
    );
    assert!(config.native_scope());
    assert_eq!(config.chain.status, ChainStatus::Unsupported);
    assert!(
        !config
            .execution
            .steam_runtime
            .as_ref()
            .unwrap()
            .installation_found
    );
    assert!(
        c.gaps
            .iter()
            .any(|g| g.source == "launch.unsupported_wrapper_or_arguments")
    );
    assert!(c.gaps.iter().any(
        |g| g.source == "steam.compatibility_resolution" && g.issue == CollectionIssue::Missing
    ));
}

#[test]
fn proton_runtime_dependency_does_not_make_a_windows_game_native() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    host.put("/fixture/data/Steam/config/config.vdf", br#""InstallConfigStore" { "Software" { "Valve" { "Steam" { "CompatToolMapping" { "900000001" { "name" "test-proton" } } } } } }"#);
    host.put("/fixture/data/Steam/compatibilitytools.d/proton/compatibilitytool.vdf", br#""compatibilitytools" { "compat_tools" { "test-proton" { "install_path" "." "from_oslist" "windows" "to_oslist" "linux" } } }"#);
    host.put(
        "/fixture/data/Steam/compatibilitytools.d/proton/version",
        "proton-10.0-1",
    );
    host.put(
        "/fixture/data/Steam/compatibilitytools.d/proton/toolmanifest.vdf",
        br#""manifest" { "require_tool_appid" "1628350" }"#,
    );
    runtime(&mut host, 1628350, "Native Runtime");
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    assert_eq!(config.execution.platform, LaunchPlatform::Windows);
    assert_eq!(
        config.execution.compatibility,
        CompatibilityKind::WindowsCompatibility
    );
    assert!(!config.native_scope());
    let runtime = config.execution.steam_runtime.unwrap();
    assert_eq!(runtime.source, "runner.toolmanifest");
    assert_eq!(runtime.runtime, SteamRuntime::Sniper);
    assert!(runtime.installation_found);
    assert!(config.prefix.is_some());
}

#[test]
fn unknown_custom_tool_and_conflicting_aliases_do_not_inherit_native_identity() {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    cache(
        &mut host,
        json!({"oslist":"linux,windows"}),
        json!({
            "app_mappings":{"900000001":{"tool":"SteamLinuxRuntime_sniper"}},
            "compat_tools":{"steamlinuxruntime_sniper":{"appid":1628350}}
        }),
    );
    custom(&mut host, "override", "steamlinuxruntime_sniper");
    let mut config = adapters::Configuration::default();
    super::super::steam::resolve(
        &mut Collector::new(&host),
        &paths(),
        &game,
        &mut config,
        &mapping("SteamLinuxRuntime_sniper", ""),
    );
    assert_eq!(config.execution.platform, LaunchPlatform::Unknown);
    assert!(config.execution.steam_runtime.is_none());
    cache(
        &mut host,
        json!({"oslist":"linux"}),
        json!({"compat_tools":{
            "one":{"appid":1628350,"aliases":"test"},"two":{"appid":1391110,"aliases":"TEST"}
        }}),
    );
    let mut config = adapters::Configuration::default();
    let mut c = Collector::new(&host);
    super::super::steam::resolve(&mut c, &paths(), &game, &mut config, &mapping("test", ""));
    assert_eq!(config.execution.platform, LaunchPlatform::Unknown);
    assert!(config.runner.is_none());
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Ambiguous));
}

#[test]
fn argument_only_options_are_literal_arguments_and_never_environment_or_wrappers() {
    let host = Memory::default();
    for options in [
        "-novid +fps_max 0",
        "PROTON_USE_WINED3D=1 DXVK_NVAPI_VKREFLEX=1",
        "mangohud --example 'private argument'",
    ] {
        let mut config = adapters::Configuration::default();
        super::super::chain::collect(
            &mut Collector::new(&host),
            &mut config,
            options,
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Supported);
        assert!(config.chain.wrappers.is_empty());
        assert!(config.profile.environment.is_empty());
        assert!(config.nvapi_declarations.is_empty());
    }
    for options in [
        "-novid; touch /private",
        "$(command)",
        "--label=%command%",
        "'%command%'",
        "%command% %command%",
    ] {
        let mut config = adapters::Configuration::default();
        super::super::chain::collect(
            &mut Collector::new(&host),
            &mut config,
            options,
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Unsupported, "{options}");
    }
    assert!(host.opened.borrow().is_empty());
    let mut config = adapters::Configuration::default();
    let mut c = Collector::new(&host);
    super::super::chain::collect(
        &mut c,
        &mut config,
        &format!("{} %command%", "x".repeat(gsa_core::launch::MAX_INPUT)),
        Path::new("/fixture/game"),
        "steam.launch_options",
    );
    assert_eq!(config.chain.status, ChainStatus::Unsupported);
    assert!(c.gaps.iter().any(|g| g.source == "launch.literal_syntax"));
}
