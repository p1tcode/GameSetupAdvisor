use super::*;

fn script(exports: &str) -> String {
    format!(
        "#!/usr/bin/env bash\n# ver 1.7.3\nif [[ $# -gt 1 ]]; then\n  # Execute the original command\n{exports}\n  # Filter out leading -- separators (from Steam launch options)\n  \"$@\"\nfi\n"
    )
}
const VIDEO: &str = r#""video.cfg" { "Version" "16" "VendorID" "4318" "DeviceID" "11266" "setting.defaultres" "3072" "setting.defaultresheight" "1728" "setting.mat_vsync" "0" "setting.r_low_latency" "2" "PrivateAccount" "PRIVATE_ACCOUNT" }"#;

#[test]
fn advice_declarations_follow_launcher_precedence_without_importing_arguments_or_scripts() {
    let host = Memory::default();
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    adapters::env(
        &mut config,
        &[
            "VKD3D_CONFIG=no_upload_hvv".into(),
            "PROTON_ENABLE_NVAPI=0".into(),
        ],
        "fixture.global",
    );
    chain::collect(
        &mut c,
        &mut config,
        "PROTON_ENABLE_NVAPI=1 env VKD3D_CONFIG=descriptor_heap,no_upload_hvv %command% PROTON_ENABLE_HDR=1 SECRET=PRIVATE_SECRET",
        Path::new("/fixture/game"),
        "steam.launch_options",
    );
    assert_eq!(
        config.tuning_declarations["PROTON_ENABLE_NVAPI"].value,
        gsa_core::advice_model::Value::Integer(1)
    );
    assert_eq!(
        config.tuning_declarations["VKD3D_CONFIG"].source,
        "steam.launch_options"
    );
    assert!(!config.tuning_declarations.contains_key("PROTON_ENABLE_HDR"));
    for options in [
        "PROTON_ENABLE_HDR=1",
        "custom %command%",
        "PROTON_ENABLE_HDR=$(touch /private) %command%",
    ] {
        let mut config = adapters::Configuration::default();
        chain::collect(
            &mut c,
            &mut config,
            options,
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert!(config.tuning_declarations.is_empty());
    }
    let data = serde_json::to_string(&config.tuning_declarations).unwrap();
    assert!(!data.contains("PRIVATE_SECRET") && !data.contains("SECRET"));
    let mut config = adapters::Configuration::default();
    adapters::options(
        &mut config,
        "PROTON_ENABLE_NVAPI=1 %command%",
        "fixture.options",
    );
    assert_eq!(config.tuning_declarations.len(), 1);
}

#[test]
fn actual_chain_shape_is_automatic_and_exports_remain_script_declarations() {
    let mut host = Memory::default();
    host.put("/private path/goverlay/fgmod/fgmod", script("export LD_PRELOAD=\"/private/secret.so\" PROTON_ENABLE_NVAPI=1 MANGOHUD=1\nexport PROTON_VKD3D_LOWLATENCY=1\nexport WINEDLLOVERRIDES=\"$WINEDLLOVERRIDES,dxgi=n,b\"\nexport SECRET_TOKEN=PRIVATE_SECRET"));
    for prefix in [
        "dlss-swapper game-performance",
        "/usr/bin/dlss-swapper /usr/bin/game-performance",
    ] {
        let mut c = Collector::new(&host);
        let mut config = adapters::Configuration::default();
        chain::collect(
            &mut c,
            &mut config,
            &format!("\"/private path/goverlay/fgmod/fgmod\" {prefix} %command% -nojoy"),
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert_eq!(config.chain.status, ChainStatus::Supported);
        assert_eq!(
            config.chain.wrappers,
            [
                Wrapper::GoverlayFgmod,
                Wrapper::DlssSwapper,
                Wrapper::GamePerformance
            ]
        );
        assert_eq!(
            config.tools["goverlay.fgmod.export.PROTON_ENABLE_NVAPI"],
            SettingValue::Integer(1)
        );
        assert_eq!(
            config.tools["goverlay.fgmod.export.LD_PRELOAD"],
            SettingValue::Unknown
        );
        assert!(config.profile.environment.is_empty());
        assert!(
            config
                .profile
                .diagnostics
                .contains(&Diagnostic::WrapperEffectsUnverified)
        );
        let exported = serde_json::to_string(&json!({"tools":config.tools,"observations":c.observations,"gaps":c.gaps,"chain":config.chain})).unwrap();
        for private in ["/private", "PRIVATE_SECRET", "SECRET_TOKEN"] {
            assert!(!exported.contains(private));
        }
    }
    assert!(
        host.opened
            .borrow()
            .iter()
            .all(|p| p == Path::new("/private path/goverlay/fgmod/fgmod"))
    );
}

#[test]
fn missing_script_keeps_recognized_names_but_never_implies_exports() {
    let host = Memory::default();
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    chain::collect(
        &mut c,
        &mut config,
        "./fgmod dlss-swapper game-performance %command%",
        Path::new("/fixture/game"),
        "steam.launch_options",
    );
    assert_eq!(config.chain.status, ChainStatus::Supported);
    assert_eq!(config.chain.wrappers.len(), 3);
    assert!(!config.tools.keys().any(|k| k.contains(".export.")));
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Missing));
    for text in [
        "dlss-swapper game-performance --unknown %command%",
        "./fgmod custom-wrapper %command%",
        "dlss-swapper game-performance -high",
        "./fgmod dlss-swapper",
    ] {
        host.opened.borrow_mut().clear();
        let mut config = adapters::Configuration::default();
        chain::collect(
            &mut c,
            &mut config,
            text,
            Path::new("/fixture/game"),
            "steam.launch_options",
        );
        assert!(host.opened.borrow().is_empty());
        assert!(config.chain.wrappers.is_empty());
    }
}

#[test]
fn generated_exports_are_bounded_and_no_shell_construct_becomes_an_effective_value() {
    for exports in [
        "source /private/file",
        "if false; then\nexport MANGOHUD=1\nfi",
        "export 'MANGOHUD'=1",
    ] {
        assert!(fgmod::parse(script(exports).as_bytes()).is_err());
    }
    for dynamic in [
        "export MANGOHUD=$(touch /sentinel)",
        "export MANGOHUD=1; touch /sentinel",
        "export LD_PRELOAD=$LD_PRELOAD",
    ] {
        let (values, incomplete) =
            fgmod::parse(script(&format!("{dynamic}\nexport PROTON_ENABLE_NVAPI=1")).as_bytes())
                .unwrap();
        assert!(incomplete);
        assert!(!values.contains_key("MANGOHUD") && !values.contains_key("LD_PRELOAD"));
        assert_eq!(values["PROTON_ENABLE_NVAPI"], SettingValue::Integer(1));
    }
    assert!(
        fgmod::parse(
            script("export MANGOHUD=1")
                .replace("1.7.3", "99.0")
                .as_bytes()
        )
        .is_err()
    );
    assert!(
        fgmod::parse(script("# Execute the original command\nexport MANGOHUD=1").as_bytes())
            .is_err()
    );
    let (values, _) =
        fgmod::parse(script("export MANGOHUD=1\nexport MANGOHUD=0").as_bytes()).unwrap();
    assert_eq!(values["MANGOHUD"], SettingValue::Unknown);
}

#[test]
fn video_parser_rejects_future_duplicate_out_of_range_and_nested_lookalike_settings() {
    let values = cs2::parse(VIDEO.as_bytes()).unwrap();
    assert_eq!(
        values["cs2.saved.setting.r_low_latency"],
        SettingValue::Integer(2)
    );
    assert!(
        !serde_json::to_string(&values)
            .unwrap()
            .contains("PRIVATE_ACCOUNT")
    );
    for input in [
        VIDEO.replace("\"16\"", "\"17\""),
        VIDEO.replace("\"2\"", "\"3\""),
        VIDEO.replace(
            "\"Version\" \"16\"",
            "\"Version\" \"16\" \"version\" \"16\"",
        ),
        format!("\"other\" {{ {VIDEO} }}"),
    ] {
        assert!(cs2::parse(input.as_bytes()).is_err());
    }
}

#[test]
fn steam_saved_video_reads_one_account_and_excludes_ambiguous_accounts() {
    let mut host = Memory::default();
    steam(&mut host);
    let mut game = selected(&host, "steam-native");
    game.local_id = "730".into();
    let users = game.launcher_root.join("userdata");
    // The Steam fixture uses account 123; no account identifier leaves collection.
    let accounts = host.list(&users).unwrap();
    let account = accounts.iter().find(|e| e.kind == Kind::Directory).unwrap();
    host.put(
        users
            .join(&account.name)
            .join("730/local/cfg/cs2_video.txt"),
        VIDEO,
    );
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    cs2::collect(&mut c, &game, &mut config);
    assert_eq!(
        config.game_declarations["cs2.saved.setting.defaultres"],
        SettingValue::Integer(3072)
    );
    drop(c);
    host.put(users.join("9999999999/730/local/cfg/cs2_video.txt"), VIDEO);
    host.opened.borrow_mut().clear();
    let mut c = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    cs2::collect(&mut c, &game, &mut config);
    assert!(config.game_declarations.is_empty());
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Ambiguous));
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("cs2_video.txt"))
    );
}
