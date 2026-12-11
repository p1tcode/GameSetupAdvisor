use super::*;
use gsa_collect::collection::pacing::{self, OptionKey, Selection, Value};
use gsa_collect::collection::test_fixtures::*;

fn gather<'a>(
    host: &'a Memory,
    game: &Game,
    assignments: &[&str],
) -> (adapters::Configuration, Collector<'a, Memory>) {
    let mut config = adapters::Configuration::default();
    adapters::env(
        &mut config,
        &assignments.iter().map(|s| (*s).into()).collect::<Vec<_>>(),
        "steam.launch_options",
    );
    let mut collector = Collector::new(host);
    pacing::collect(&mut collector, &paths(), game, &mut config);
    (config, collector)
}
fn current(config: &adapters::Configuration, key: OptionKey) -> pacing::Setting {
    pacing::settings(&config.pacing)
        .into_iter()
        .find(|s| s.option == key)
        .unwrap()
}
fn fixture() -> (Memory, Game) {
    let mut host = Memory::default();
    steam(&mut host);
    let game = selected(&host, "steam-native");
    (host, game)
}

fn rate_chain(host: &Memory, game: &Game, options: &str) -> adapters::Configuration {
    let mut config = adapters::Configuration::default();
    let mut c = Collector::new(host);
    chain::collect(
        &mut c,
        &mut config,
        options,
        &game.installation,
        "steam.launch_options",
    );
    pacing::collect(&mut c, &paths(), game, &mut config);
    config
}

#[test]
fn frame_rate_environment_preserves_numeric_values_without_inventing_legacy_semantics() {
    let (host, game) = fixture();
    let (empty, _) = gather(&host, &game, &[]);
    assert!(pacing::settings(&empty.pacing).is_empty());
    for (raw, expected) in [
        ("59.94", "59.94 FPS"),
        ("120.0", "120 FPS"),
        ("0", "No cap from this limiter (0)"),
    ] {
        let (config, _) = gather(
            &host,
            &game,
            &[
                &format!("VKD3D_FRAME_RATE={raw}"),
                &format!("DXVK_FRAME_RATE={raw}"),
            ],
        );
        let vkd3d = current(&config, OptionKey::Vkd3dFpsEnvironment);
        assert_eq!(vkd3d.current, expected);
        assert!(!vkd3d.uncertain);
        let mut report = crate::tests::capture();
        report.configuration.pacing = config.pacing;
        let limits = frame_limits::limits(&report);
        let legacy = limits
            .iter()
            .find(|l| l.title.starts_with("DXVK_FRAME_RATE"))
            .unwrap();
        assert!(legacy.fps.is_none());
        assert_eq!(
            legacy.comparison(frame_limits::Goal::Target(60)),
            "Legacy option · DXVK version unverified"
        );
        let limit = limits
            .iter()
            .find(|l| l.title.starts_with("VKD3D_FRAME_RATE"))
            .unwrap();
        assert_eq!(limit.fps, raw.parse::<f64>().ok().filter(|n| *n > 0.0));
    }
    let (config, _) = gather(&host, &game, &["DXVK_FRAME_RATE=-1", "VKD3D_FRAME_RATE=-1"]);
    // Modern DXVK config's special -1 semantics must not leak into the removed variable.
    assert_eq!(
        current(&config, OptionKey::DxvkFpsEnvironment).current,
        "-1 · legacy setting"
    );
    let vkd3d = current(&config, OptionKey::Vkd3dFpsEnvironment);
    assert!(vkd3d.uncertain && vkd3d.resolved.is_none());
    assert_eq!(vkd3d.literal.as_deref(), Some("-1"));
    for raw in [
        "",
        "NaN",
        "inf",
        "65537",
        "-65537",
        "60,90",
        "60fps",
        "1e2",
        "$(SYNTHETIC_SECRET)",
        "60\nSECRET",
        " 60 ",
    ] {
        let (config, _) = gather(
            &host,
            &game,
            &["VKD3D_FRAME_RATE=120", &format!("VKD3D_FRAME_RATE={raw}")],
        );
        let value = current(&config, OptionKey::Vkd3dFpsEnvironment);
        assert!(value.uncertain && value.resolved.is_none(), "{raw}");
        assert!(value.literal.is_none());
        assert!(
            !serde_json::to_string(&config.pacing)
                .unwrap()
                .contains("SECRET")
        );
        assert!(!value.facts.join("\n").contains("SECRET"));
    }
}

#[test]
fn frame_rate_environment_keeps_steam_goverlay_order_and_respects_tweaks_gate() {
    use pacing::Origin;
    let (mut host, game) = fixture();
    let root = "/fixture/goverlay/gameconfig/private-game";
    host.put(
        "/fixture/goverlay/gameconfig/global/bgmod.conf",
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nVKD3D_FRAME_RATE=30\n",
    );
    for enabled in [false, true] {
        host.put(format!("{root}/bgmod.conf"), format!("[Config]\nGOVERLAY_TWEAKS={}\n[Env]\nVKD3D_FRAME_RATE=90\nDXVK_FRAME_RATE=50\nUNRELATED=SYNTHETIC_SECRET\n", u8::from(enabled)));
        let config = rate_chain(
            &host,
            &game,
            &format!("VKD3D_FRAME_RATE=60 {root}/bgmod %command%"),
        );
        let value = current(&config, OptionKey::Vkd3dFpsEnvironment);
        assert_eq!(
            value.literal.as_deref(),
            Some(if enabled { "90" } else { "60" })
        );
        assert_eq!(
            value.origin,
            Some(if enabled {
                Origin::GoverlayConfig
            } else {
                Origin::SteamLaunchOptions
            })
        );
        assert!(!value.uncertain);
        assert!(
            value
                .facts
                .iter()
                .any(|f| f.contains("steam.launch_options: VKD3D_FRAME_RATE=60"))
        );
        assert!(
            value
                .facts
                .iter()
                .any(|f| f.contains("goverlay.selected_config: VKD3D_FRAME_RATE=90"))
        );
        assert_eq!(
            value.note,
            Some(if enabled {
                "Different saved values · last assignment shown"
            } else {
                "Configured cap · graphics path unverified"
            })
        );
        let encoded = serde_json::to_string(&config.pacing).unwrap();
        for secret in ["private-game", "SYNTHETIC_SECRET", "30.0"] {
            assert!(!encoded.contains(secret));
        }
        let config = rate_chain(&host, &game, &format!("{root}/bgmod %command%"));
        let value = current(&config, OptionKey::Vkd3dFpsEnvironment);
        assert_eq!(value.literal.as_deref(), Some("90"));
        assert_eq!(value.resolved.is_some(), enabled);
        if !enabled {
            assert_eq!(value.note, Some("Saved only · GOverlay Tweaks is off"));
        }
    }
    let config = rate_chain(
        &host,
        &game,
        &format!("VKD3D_FRAME_RATE=60 {root}/bgmod env VKD3D_FRAME_RATE=144 %command%"),
    );
    let value = current(&config, OptionKey::Vkd3dFpsEnvironment);
    assert_eq!(value.literal.as_deref(), Some("144"));
    assert_eq!(value.origin, Some(Origin::SteamLaunchOptions));
    assert_eq!(
        config
            .pacing
            .iter()
            .filter(|l| l.source == pacing::Source::Vkd3dFpsEnvironment)
            .count(),
        3
    );
    let config = rate_chain(
        &host,
        &game,
        "VKD3D_FRAME_RATE=60 VKD3D_FRAME_RATE=60 %command%",
    );
    assert_eq!(
        current(&config, OptionKey::Vkd3dFpsEnvironment).note,
        Some("Repeated assignment · same saved value")
    );
}

#[test]
fn frame_rate_environment_withholds_resolution_for_incomplete_or_inapplicable_chains() {
    let (host, game) = fixture();
    for options in [
        "VKD3D_FRAME_RATE=120 /fixture/missing/bgmod %command%",
        "VKD3D_FRAME_RATE=120 game-performance %command%",
        "gamemoderun VKD3D_FRAME_RATE=120 %command%",
    ] {
        let config = rate_chain(&host, &game, options);
        let setting = current(&config, OptionKey::Vkd3dFpsEnvironment);
        assert_eq!(setting.literal.as_deref(), Some("120"));
        assert!(setting.uncertain && setting.resolved.is_none());
    }
    for (native, flatpak) in [(true, false), (false, true)] {
        let mut config = adapters::Configuration::default();
        adapters::env(
            &mut config,
            &["VKD3D_FRAME_RATE=120".into()],
            "steam.launch_options",
        );
        let mut selected = game.clone();
        if native {
            config.execution.platform = LaunchPlatform::NativeLinux;
        }
        if flatpak {
            selected.instance.installation = InstallationKind::Flatpak;
        }
        pacing::collect(&mut Collector::new(&host), &paths(), &selected, &mut config);
        let setting = current(&config, OptionKey::Vkd3dFpsEnvironment);
        assert!(setting.uncertain && setting.resolved.is_none());
        assert_eq!(setting.literal.as_deref(), Some("120"));
    }
    for options in ["%command% VKD3D_FRAME_RATE=120", "VKD3D_FRAME_RATE=120"] {
        assert!(rate_chain(&host, &game, options).pacing.is_empty());
    }
}

#[test]
fn frame_rate_environment_is_bounded_and_independent_of_dxvk_config_failures() {
    let (host, game) = fixture();
    let (config, _) = gather(
        &host,
        &game,
        &[
            "VKD3D_FRAME_RATE=90",
            "DXVK_FRAME_RATE=60",
            "DXVK_CONFIG=dxvk.maxFrameRate=120\nbad",
        ],
    );
    assert_eq!(
        current(&config, OptionKey::Vkd3dFpsEnvironment).resolved,
        Some(Value::Rates(vec![90.0]))
    );
    assert_eq!(
        current(&config, OptionKey::DxvkFpsEnvironment)
            .literal
            .as_deref(),
        Some("60")
    );
    let mut config = adapters::Configuration::default();
    for n in 0..140 {
        adapters::env(
            &mut config,
            &[format!("VKD3D_FRAME_RATE={n}")],
            "steam.launch_options",
        );
    }
    let mut c = Collector::new(&host);
    pacing::collect(&mut c, &paths(), &game, &mut config);
    assert_eq!(config.pacing.len(), 128);
    let value = current(&config, OptionKey::Vkd3dFpsEnvironment);
    assert!(value.uncertain && value.resolved.is_none());
    assert!(c.gaps.iter().any(|g| g.issue == CollectionIssue::Limit));
}

#[test]
fn frame_rate_cards_share_cli_evidence_remain_neutral_and_roundtrip() {
    use crate::{AttemptToken, FindingPriority, FindingState, ReportView};
    let (host, game) = fixture();
    let (config, _) = gather(
        &host,
        &game,
        &["VKD3D_FRAME_RATE=59.94", "DXVK_FRAME_RATE=120"],
    );
    let mut report = crate::pacing_example();
    report.configuration.pacing = config.pacing;
    let json = serde_json::to_string(&report).unwrap();
    let report2: AutomaticReport = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&report2).unwrap(), json);
    let text = presentation::text(&report);
    let view = ReportView::project(report.clone(), AttemptToken(1)).unwrap();
    assert_eq!(view.settings.len(), 2);
    for row in &view.settings {
        assert_eq!(row.state, FindingState::Observed);
        assert_eq!(row.priority, FindingPriority::None);
        assert!(row.change(false).is_none() && row.preview.is_none());
        let card = row.card_summary(false);
        assert!(text.contains(&card.title));
        assert_eq!(card.location, "Steam launch options");
        assert!(card.action.is_none());
        assert!(matches!(
            card.title.as_str(),
            "VKD3D_FRAME_RATE=59.94" | "DXVK_FRAME_RATE=120"
        ));
    }
    report.status = AnalysisStatus::Aborted;
    report.guard.state = gsa_collect::guard::GuardState::Aborted;
    let view = ReportView::project(report, AttemptToken(2)).unwrap();
    assert!(
        view.settings
            .iter()
            .all(|s| s.state == FindingState::Withheld)
    );
    assert!(view.frame_limits.is_empty());
}

#[test]
fn frame_rate_other_launchers_keep_their_real_environment_precedence() {
    let mut host = Memory::default();
    let root = "/fixture/data/faugus-launcher";
    let config_root = "/fixture/config/faugus-launcher";
    faugus(&mut host, root, config_root, "2.5.5");
    host.put(
        format!("{config_root}/envar.json"),
        r#"["VKD3D_FRAME_RATE=60", "DXVK_FRAME_RATE=90"]"#,
    );
    host.put(
        format!("{root}/games.json"),
        include_str!("../../../../tests/fixtures/faugus/2.5.5/games.json")
            .replace("/fixtures", "/fixture")
            .replace("PROTON_VKD3D_LOWLATENCY=0", "VKD3D_FRAME_RATE=59.94"),
    );
    let game = selected(&host, "faugus-native");
    let mut c = Collector::new(&host);
    let mut config = adapters::collect(&mut c, &paths(), &game);
    pacing::collect(&mut c, &paths(), &game, &mut config);
    let value = current(&config, OptionKey::Vkd3dFpsEnvironment);
    assert_eq!(value.literal.as_deref(), Some("60"));
    assert_eq!(value.origin, Some(pacing::Origin::FaugusEnvironment));
    assert!(!value.uncertain);
    assert!(
        value
            .facts
            .iter()
            .any(|f| f.contains("faugus.environment: VKD3D_FRAME_RATE=60"))
    );

    host.put(
        "/fixture/config/lutris/games/synthetic.yml",
        include_str!("../../../../tests/fixtures/lutris/0.5.22/game.yml")
            .replace("PROTON_VKD3D_LOWLATENCY: '0'", "VKD3D_FRAME_RATE: '90'"),
    );
    host.put(
        "/fixture/config/lutris/system.yml",
        "system:\n  env:\n    VKD3D_FRAME_RATE: '30'\n",
    );
    host.put(
        "/fixture/config/lutris/runners/wine.yml",
        "system:\n  env:\n    VKD3D_FRAME_RATE: '60'\n",
    );
    let game = selected(&host, "lutris-native");
    let mut c = Collector::new(&host);
    let mut config = adapters::collect(&mut c, &paths(), &game);
    pacing::collect(&mut c, &paths(), &game, &mut config);
    let value = current(&config, OptionKey::Vkd3dFpsEnvironment);
    assert_eq!(value.literal.as_deref(), Some("90"));
    assert_eq!(value.origin, Some(pacing::Origin::LutrisGame));
    assert!(!value.uncertain);
    let origins: Vec<_> = config.pacing.iter().map(|l| l.origin).collect();
    assert_eq!(
        origins,
        vec![
            Some(pacing::Origin::LutrisSystem),
            Some(pacing::Origin::LutrisRunner),
            Some(pacing::Origin::LutrisGame)
        ]
    );
}

#[test]
fn mango_lists_decimals_order_and_privacy_are_retained() {
    let (mut host, game) = fixture();
    host.put("/private/SECRET/mango.conf", "fps_limit=60\nfps_limit=59.94,120,0 # selectable\nfps_limit_method=early\nvsync=3\nvulkan_present_mode=fifo_relaxed\ngl_vsync=-2\npreset=-1,2\nexec=touch /private/SECRET\ncustom_text=SECRET\n");
    let (config, collector) = gather(
        &host,
        &game,
        &["MANGOHUD_CONFIGFILE=/private/SECRET/mango.conf"],
    );
    let fps = current(&config, OptionKey::MangoFpsLimit);
    assert_eq!(fps.current, "59.94 FPS / 120 FPS / Unlimited");
    assert!(!fps.uncertain);
    assert!(fps.facts.iter().any(|s| s.contains("60 FPS")));
    assert!(fps.facts.iter().any(|s| s.contains("active choice")));
    assert_eq!(
        current(&config, OptionKey::MangoPresentMode).current,
        "Relaxed FIFO"
    );
    assert_eq!(current(&config, OptionKey::MangoGlVsync).current, "-2");
    assert!(
        collector
            .observations
            .iter()
            .any(|o| o.source == "mangohud.explicit_config" && o.sha256.is_some())
    );
    assert_eq!(config.profile.environment.len(), 0);
    let json = serde_json::to_string(&config.pacing).unwrap();
    assert!(!json.contains("SECRET"));
    assert!(!json.contains("touch"));
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p == Path::new("/private/SECRET"))
    );
}

#[test]
fn custom_presets_keep_choices_and_never_override_main_declarations() {
    let (mut host, game) = fixture();
    host.put("/private/SECRET/presets.conf", "[preset 1]\nfps_limit=30\nfps_limit=40\ninherit\nexec=touch /private/SECRET\ncustom_text=PRIVATE\n[preset 2]\nfps_limit=60,120,0\nvsync=3\n[preset 1]\nfps_limit=15\n[preset 3]\nfps_limit=90\n[PRIVATE]\nfps_limit=5\n");
    let (config, collector) = gather(
        &host,
        &game,
        &[
            "MANGOHUD_PRESETSFILE=/private/SECRET/presets.conf",
            "MANGOHUD_CONFIG=preset=1+2,preset=3,fps_limit=144",
        ],
    );
    let layers: Vec<_> = config.pacing.iter().filter(|l| l.source.preset()).collect();
    assert_eq!(layers.len(), 2);
    assert_eq!(layers[0].preset.as_ref().unwrap().number, 1);
    assert!(layers[0].preset.as_ref().unwrap().inherits_builtin);
    assert!(layers.iter().all(|l| l.selection == Selection::Candidate));
    let fps = current(&config, OptionKey::MangoFpsLimit);
    assert_eq!(fps.current, "144 FPS");
    assert_eq!(fps.resolved, Some(Value::Rates(vec![144.0])));
    let details = fps.facts.join("\n");
    assert!(details.contains("preset 1 + built-in inheritance: 40 FPS"));
    assert!(details.contains("preset 2: 60 FPS / 120 FPS / Unlimited"));
    assert!(!details.contains("15 FPS") && !details.contains("90 FPS"));
    assert!(
        collector
            .observations
            .iter()
            .any(|o| o.source == "mangohud.explicit_presets" && o.sha256.is_some())
    );
    let mut report = crate::pacing_example();
    report.configuration.pacing = config.pacing;
    let before = serde_json::to_string(&report).unwrap();
    let roundtrip: AutomaticReport = serde_json::from_str(&before).unwrap();
    assert_eq!(serde_json::to_string(&roundtrip).unwrap(), before);
    let rows = frame_limits::limits(&report);
    let presets: Vec<_> = rows
        .iter()
        .filter(|r| r.title.contains("Preset "))
        .collect();
    assert_eq!(presets.len(), 2);
    assert!(presets.iter().all(|r| {
        r.fps.is_none()
            && r.comparison(frame_limits::Goal::Target(120))
                .contains("candidate")
    }));
    assert_eq!(presets[0].current, "40 FPS");
    let cli = presentation::text(&report);
    let view = crate::ReportView::project(report.clone(), crate::AttemptToken(5)).unwrap();
    assert!(cli.contains("Preset 1 · fps_limit") && cli.contains("40 FPS"));
    assert!(
        view.frame_limits
            .iter()
            .any(|r| r.title == "MangoHud · Preset 2 · fps_limit")
    );
    for secret in ["SECRET", "PRIVATE", "touch", "/private/"] {
        assert!(!before.contains(secret) && !cli.contains(secret) && !details.contains(secret));
    }
}

#[test]
fn preset_only_caps_are_candidates_and_missing_sections_do_not_mean_disabled() {
    let (mut host, game) = fixture();
    host.put(
        "/fixture/config/MangoHud/presets.conf",
        "[preset -1]\nfps_limit=75\n[preset 1]\nfps_limit=45\n",
    );
    let (config, _) = gather(&host, &game, &["MANGOHUD_CONFIG=cpu_stats"]);
    let fps = current(&config, OptionKey::MangoFpsLimit);
    assert_eq!(fps.current, "Preset choices only");
    assert!(fps.uncertain && fps.resolved.is_none());
    assert!(config.pacing.iter().any(|l| {
        l.preset.as_ref().is_some_and(|p| p.number == 1)
            && l.declarations
                .iter()
                .any(|d| d.value == Value::Rates(vec![45.0]))
    }));
    let (config, _) = gather(&host, &game, &["MANGOHUD_CONFIG=preset=1+2"]);
    assert_eq!(
        config.pacing.iter().filter(|l| l.source.preset()).count(),
        2
    );
    let missing = config
        .pacing
        .iter()
        .find(|l| l.preset.as_ref().is_some_and(|p| p.number == 2))
        .unwrap();
    assert_eq!(missing.issue, Some(CollectionIssue::Missing));
    assert!(
        current(&config, OptionKey::MangoPreset)
            .facts
            .join("\n")
            .contains("built-in presets")
    );
    host.opened.borrow_mut().clear();
    let mut flatpak = game.clone();
    flatpak.instance.installation = InstallationKind::Flatpak;
    let (config, _) = gather(&host, &flatpak, &["MANGOHUD_CONFIG=preset=1"]);
    assert!(!config.pacing.iter().any(|l| l.source.preset()));
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("presets.conf"))
    );
}

#[test]
fn preset_collection_is_bounded_and_never_falls_back_from_an_explicit_path() {
    let (mut host, game) = fixture();
    host.put(
        "/fixture/config/MangoHud/presets.conf",
        "[preset -1]\nfps_limit=75\n",
    );
    for assignment in [
        "MANGOHUD_PRESETSFILE=/missing/presets.conf",
        "MANGOHUD_PRESETSFILE=relative",
        "MANGOHUD_PRESETSFILE=",
    ] {
        host.opened.borrow_mut().clear();
        let (config, collector) = gather(&host, &game, &[assignment, "MANGOHUD_CONFIG=preset=-1"]);
        assert!(
            !host
                .opened
                .borrow()
                .iter()
                .any(|p| p == Path::new("/fixture/config/MangoHud/presets.conf"))
        );
        assert!(
            collector
                .gaps
                .iter()
                .any(|g| g.source == "mangohud.explicit_presets")
        );
        assert!(
            config
                .pacing
                .iter()
                .filter(|l| l.source.preset())
                .all(|l| l.declarations.is_empty())
        );
    }
    for bad in [
        "[preset -1]\nfps_limit=30\ninvalid/key=PRIVATE\n".into(),
        format!("[preset -1]\n{}", "fps_limit=60\n".repeat(129)),
        format!("[preset -1]\nfps_limit=60\n{}", "#ignored\n".repeat(4097)),
        "[preset -1]\nfps_limit=60\n\0".into(),
    ] {
        host.put("/private/presets.conf", bad);
        let (config, collector) = gather(
            &host,
            &game,
            &[
                "MANGOHUD_PRESETSFILE=/private/presets.conf",
                "MANGOHUD_CONFIG=cpu_stats",
            ],
        );
        assert!(
            collector
                .gaps
                .iter()
                .any(|g| g.source == "mangohud.explicit_presets")
        );
        assert!(
            config
                .pacing
                .iter()
                .filter(|l| l.source.preset())
                .all(|l| l.declarations.is_empty())
        );
    }
}

#[test]
fn all_pacing_values_remain_candidates_when_launch_or_container_context_is_unresolved() {
    let (mut host, game) = fixture();
    host.put("/fixture/mango.conf", "fps_limit=70\n");
    host.put("/fixture/dxvk.conf", "dxgi.maxFrameRate=80\n");
    for case in 0..5 {
        let mut game = game.clone();
        let mut config = adapters::Configuration::default();
        adapters::env(
            &mut config,
            &[
                "MANGOHUD_CONFIGFILE=/fixture/mango.conf".into(),
                "MANGOHUD_CONFIG=read_cfg,fps_limit=90".into(),
                "MANGOHUD_FPS_LIMIT=100".into(),
                "DXVK_CONFIG_FILE=/fixture/dxvk.conf".into(),
                "DXVK_CONFIG=dxgi.maxFrameRate=110".into(),
            ],
            "steam.launch_options",
        );
        match case {
            0 => config.chain.status = ChainStatus::Unsupported,
            1 => {
                config
                    .profile
                    .diagnostics
                    .insert(gsa_core::model::Diagnostic::WrapperEffectsUnverified);
            }
            2 => {
                config
                    .profile
                    .diagnostics
                    .insert(gsa_core::model::Diagnostic::InputTooLarge);
            }
            3 => game.instance.installation = InstallationKind::Flatpak,
            _ => {
                config
                    .profile
                    .diagnostics
                    .insert(gsa_core::model::Diagnostic::UnsupportedLaunchSyntax);
            }
        }
        let mut c = Collector::new(&host);
        pacing::collect(&mut c, &paths(), &game, &mut config);
        assert!(
            config
                .pacing
                .iter()
                .all(|l| l.selection != Selection::Configured)
        );
        for option in [
            OptionKey::MangoFpsLimit,
            OptionKey::MangoFpsEnvironment,
            OptionKey::DxgiMaxFrameRate,
        ] {
            let setting = current(&config, option);
            assert!(setting.uncertain && setting.resolved.is_none());
        }
        let mut report = crate::pacing_example();
        report.configuration.pacing = config.pacing;
        assert!(
            frame_limits::limits(&report)
                .iter()
                .all(|limit| limit.fps.is_none())
        );
    }
    let mut native = adapters::Configuration::default();
    native.execution.platform = LaunchPlatform::NativeLinux;
    adapters::env(
        &mut native,
        &["MANGOHUD_CONFIG=fps_limit=144".into()],
        "steam.launch_options",
    );
    let mut c = Collector::new(&host);
    pacing::collect(&mut c, &paths(), &game, &mut native);
    assert_eq!(
        current(&native, OptionKey::MangoFpsLimit).resolved,
        Some(Value::Rates(vec![144.0]))
    );
}

#[test]
fn mango_environment_bypass_read_cfg_and_initial_choice_are_distinct() {
    let (mut host, game) = fixture();
    host.put(
        "/fixture/mango.conf",
        "fps_limit=30\nfps_limit_method=early",
    );
    for env in [
        "fps_limit=60+120+0",
        "read_cfg=0,fps_limit=60+120+0",
        "fps_limit=60\\,120\\,0",
    ] {
        host.opened.borrow_mut().clear();
        let (config, _) = gather(
            &host,
            &game,
            &[
                "MANGOHUD_CONFIGFILE=/fixture/mango.conf",
                &format!("MANGOHUD_CONFIG={env}"),
            ],
        );
        assert_eq!(
            current(&config, OptionKey::MangoFpsLimit).current,
            "60 FPS / 120 FPS / Unlimited"
        );
        assert!(
            !host
                .opened
                .borrow()
                .iter()
                .any(|p| p.ends_with("mango.conf"))
        );
        assert_eq!(config.pacing[0].selection, Selection::Bypassed);
    }
    let (config, _) = gather(
        &host,
        &game,
        &[
            "MANGOHUD_CONFIGFILE=/fixture/mango.conf",
            "MANGOHUD_CONFIG=read_cfg,fps_limit=144",
            "MANGOHUD_FPS_LIMIT=90",
        ],
    );
    assert_eq!(
        current(&config, OptionKey::MangoFpsLimit).current,
        "144 FPS"
    );
    assert_eq!(current(&config, OptionKey::MangoMethod).current, "Early");
    assert_eq!(
        current(&config, OptionKey::MangoFpsEnvironment).current,
        "90 FPS"
    );
    assert!(
        current(&config, OptionKey::MangoFpsLimit)
            .facts
            .iter()
            .any(|f| f.contains("30 FPS"))
    );
    host.opened.borrow_mut().clear();
    let (config, _) = gather(
        &host,
        &game,
        &[
            "MANGOHUD_CONFIGFILE=/fixture/mango.conf",
            "MANGOHUD_CONFIG=",
        ],
    );
    assert!(pacing::settings(&config.pacing).is_empty());
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("mango.conf"))
    );
    let (config, _) = gather(
        &host,
        &game,
        &["MANGOHUD_CONFIG=preset=1+2,preset=3,fps_limit=60,fps_limit=120"],
    );
    assert_eq!(current(&config, OptionKey::MangoPreset).current, "1 / 2");
    assert_eq!(
        current(&config, OptionKey::MangoFpsLimit).current,
        "120 FPS"
    );
    assert!(
        current(&config, OptionKey::MangoPreset)
            .facts
            .iter()
            .any(|f| f.contains("first preset declaration"))
    );
}

#[test]
fn automatic_files_are_candidates_and_flatpak_does_not_inherit_host_defaults() {
    let (mut host, mut game) = fixture();
    host.put("/fixture/config/MangoHud/MangoHud.conf", "fps_limit=60");
    host.put("/fixture/etc/MangoHud.conf", "fps_limit=90");
    host.put(game.installation.join("dxvk.conf"), "dxgi.maxFrameRate=120");
    let (config, _) = gather(&host, &game, &[]);
    let fps = current(&config, OptionKey::MangoFpsLimit);
    assert_eq!(fps.current, "Multiple candidate values");
    assert!(fps.uncertain);
    assert!(fps.literal.is_none());
    let candidate = current(&config, OptionKey::DxgiMaxFrameRate);
    assert_eq!(candidate.literal.as_deref(), Some("120"));
    assert!(candidate.resolved.is_none());
    assert_eq!(
        current(&config, OptionKey::DxgiMaxFrameRate).current,
        "120 FPS · candidate"
    );
    game.instance.installation = InstallationKind::Flatpak;
    host.opened.borrow_mut().clear();
    let (config, collector) = gather(&host, &game, &[]);
    assert!(!config.pacing.iter().any(|l| l.source.mango()));
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.starts_with("/fixture/config/MangoHud") || p.starts_with("/fixture/etc"))
    );
    assert!(
        collector
            .gaps
            .iter()
            .any(|g| g.source == "pacing.container_file_visibility")
    );
}

#[test]
fn per_application_candidates_use_declared_executable_and_platform_only() {
    let (mut host, mut game) = fixture();
    game.executable = Some(game.installation.join("Synthetic.exe"));
    host.put(game.installation.join("MangoHud.conf"), "fps_limit=75");
    host.put(
        "/fixture/config/MangoHud/wine-Synthetic.conf",
        "fps_limit=90",
    );
    host.put(
        "/fixture/config/MangoHud/Synthetic.exe.conf",
        "fps_limit=144",
    );
    for (platform, expected) in [
        (LaunchPlatform::Windows, "90 FPS"),
        (LaunchPlatform::NativeLinux, "144 FPS"),
    ] {
        let mut config = adapters::Configuration::default();
        config.execution.platform = platform;
        let mut collector = Collector::new(&host);
        pacing::collect(&mut collector, &paths(), &game, &mut config);
        let fps = current(&config, OptionKey::MangoFpsLimit);
        assert!(fps.uncertain);
        assert_eq!(fps.current, "Multiple candidate values");
        assert!(
            fps.facts
                .iter()
                .any(|f| f.contains("Per-application MangoHud file") && f.contains(expected))
        );
        assert!(
            !serde_json::to_string(&config.pacing)
                .unwrap()
                .contains("Synthetic")
        );
    }
}

#[test]
fn dxvk_sections_require_executable_identity_and_environment_overrides_files() {
    let (mut host, mut game) = fixture();
    host.put("/fixture/dxvk.conf", "dxgi.maxFrameRate=60\ndxgi.maxFrameRate=75\n[SECRET.exe]\ndxgi.maxFrameRate=90\n[game.exe]\ndxgi.maxFrameRate=100\ndxvk.latencySleep=Auto\n");
    let (config, _) = gather(&host, &game, &["DXVK_CONFIG_FILE=/fixture/dxvk.conf"]);
    assert_eq!(
        current(&config, OptionKey::DxgiMaxFrameRate).current,
        "Executable section unresolved"
    );
    assert!(
        !serde_json::to_string(&config.pacing)
            .unwrap()
            .contains("SECRET")
    );
    let (config, _) = gather(
        &host,
        &game,
        &[
            "DXVK_CONFIG_FILE=/fixture/dxvk.conf",
            "DXVK_CONFIG=dxgi.maxFrameRate=144; dxvk.latencySleep=True; d3d9.maxFrameRate=-60; dxvk.maxFrameRate=-1",
        ],
    );
    assert_eq!(
        current(&config, OptionKey::DxgiMaxFrameRate).current,
        "144 FPS"
    );
    assert!(!current(&config, OptionKey::DxgiMaxFrameRate).uncertain);
    assert_eq!(
        current(&config, OptionKey::DxvkLatencySleep).current,
        "Enabled"
    );
    assert_eq!(
        current(&config, OptionKey::D3d9MaxFrameRate).current,
        "60 FPS · conditional"
    );
    assert_eq!(
        current(&config, OptionKey::DxvkMaxFrameRate).current,
        "Disabled (-1)"
    );
    game.executable = Some(game.installation.join("game.exe"));
    let (config, _) = gather(&host, &game, &["DXVK_CONFIG_FILE=/fixture/dxvk.conf"]);
    assert_eq!(
        current(&config, OptionKey::DxgiMaxFrameRate).current,
        "100 FPS"
    );
    assert_eq!(config.pacing[0].declarations.len(), 5);
    game.executable = Some(game.installation.join("other.exe"));
    let (config, _) = gather(&host, &game, &["DXVK_CONFIG_FILE=/fixture/dxvk.conf"]);
    assert_eq!(
        current(&config, OptionKey::DxgiMaxFrameRate).current,
        "75 FPS"
    );
}

#[test]
fn explicit_unusable_paths_do_not_fall_back_and_absence_does_not_mean_uncapped() {
    let (mut host, game) = fixture();
    host.put(game.installation.join("dxvk.conf"), "dxgi.maxFrameRate=120");
    host.put("/fixture/config/MangoHud/MangoHud.conf", "fps_limit=120");
    for path in [
        "relative.conf",
        "",
        "/fixture/missing.conf",
        "$(cat /SECRET)",
    ] {
        host.opened.borrow_mut().clear();
        let (config, _) = gather(
            &host,
            &game,
            &[
                &format!("DXVK_CONFIG_FILE={path}"),
                &format!("MANGOHUD_CONFIGFILE={path}"),
            ],
        );
        assert!(pacing::settings(&config.pacing).is_empty());
        assert!(config.pacing.iter().all(|l| l.issue.is_some()));
        assert!(
            !host
                .opened
                .borrow()
                .iter()
                .any(|p| p.ends_with("dxvk.conf") || p.ends_with("MangoHud.conf"))
        );
    }
    let (host, game) = fixture();
    let (config, collector) = gather(&host, &game, &[]);
    assert!(config.pacing.is_empty());
    assert!(
        !collector
            .gaps
            .iter()
            .any(|g| g.issue == CollectionIssue::Missing)
    );
}

#[test]
fn unsupported_and_oversized_inputs_leave_gaps_without_partial_facts() {
    let (mut host, game) = fixture();
    for bytes in [
        vec![255],
        b"fps_limit=120\n[unsupported]".to_vec(),
        "fps_limit=60\n".repeat(129).into_bytes(),
        vec![b'x'; io::MAX_CONFIG as usize + 1],
    ] {
        host.put("/fixture/mango.conf", bytes);
        let (config, collector) =
            gather(&host, &game, &["MANGOHUD_CONFIGFILE=/fixture/mango.conf"]);
        assert!(config.pacing[0].declarations.is_empty());
        assert!(config.pacing[0].issue.is_some());
        assert!(
            collector
                .gaps
                .iter()
                .any(|g| g.source == "mangohud.explicit_config")
        );
    }
    for bad in ["NaN", "inf", "60,broken", "-60", "65537", "1e3", "60,,120"] {
        host.put("/fixture/mango.conf", format!("fps_limit={bad}"));
        let (config, _) = gather(&host, &game, &["MANGOHUD_CONFIGFILE=/fixture/mango.conf"]);
        assert_eq!(config.pacing[0].declarations[0].value, Value::Unknown);
        assert!(current(&config, OptionKey::MangoFpsLimit).uncertain);
    }
    host.put("/fixture/dxvk.conf", "dxgi.maxFrameRate=60");
    let (config, _) = gather(
        &host,
        &game,
        &[
            "DXVK_CONFIG_FILE=/fixture/dxvk.conf",
            "DXVK_CONFIG=dxgi.maxFrameRate=144; [broken",
        ],
    );
    assert_eq!(
        current(&config, OptionKey::DxgiMaxFrameRate).current,
        "Configuration unresolved"
    );
    let (config, _) = gather(
        &host,
        &game,
        &[
            "MANGOHUD_CONFIGFILE=/fixture/mango.conf",
            "MANGOHUD_CONFIG=read_cfg=unknown,fps_limit=60",
        ],
    );
    assert!(config.pacing.iter().all(|layer| layer.issue.is_some()));
    assert!(
        !config
            .pacing
            .iter()
            .any(|layer| layer.selection == Selection::Bypassed)
    );
}

#[test]
fn launcher_literals_and_native_scope_preserve_admission_boundaries() {
    let (host, game) = fixture();
    let mut collector = Collector::new(&host);
    let mut config = adapters::Configuration::default();
    chain::collect(
        &mut collector,
        &mut config,
        "MANGOHUD_CONFIG=read_cfg,fps_limit=60+120 DXVK_CONFIG=\"dxgi.maxFrameRate=144; dxvk.latencySleep=Auto\" mangohud %command% MANGOHUD_FPS_LIMIT=999",
        &game.installation,
        "steam.launch_options",
    );
    assert_eq!(config.chain.status, ChainStatus::Supported);
    pacing::collect(&mut collector, &paths(), &game, &mut config);
    assert_eq!(
        current(&config, OptionKey::DxgiMaxFrameRate).current,
        "144 FPS"
    );
    assert!(!config.tool_environment.contains_key("MANGOHUD_FPS_LIMIT"));
    assert!(config.tuning_declarations.is_empty());
    config.execution.platform = LaunchPlatform::NativeLinux;
    host.opened.borrow_mut().clear();
    pacing::collect(&mut collector, &paths(), &game, &mut config);
    assert!(config.pacing.iter().all(|l| l.source.mango()));
    assert!(
        !host
            .opened
            .borrow()
            .iter()
            .any(|p| p.ends_with("dxvk.conf"))
    );
}
