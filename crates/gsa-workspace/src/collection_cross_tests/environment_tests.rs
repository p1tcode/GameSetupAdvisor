use super::*;
use crate::{AttemptToken, FindingPriority, FindingState, ReportView};
use gsa_collect::collection::environment::{self, GoverlayScope};
use gsa_collect::collection::proton_config;
use gsa_collect::collection::test_fixtures::*;

const LOCAL: &str = "/fixture/goverlay/gameconfig/private-game";
const GLOBAL: &str = "/fixture/goverlay/gameconfig/global";
const KEY: EnvironmentKey = EnvironmentKey::Vkd3dLowLatency;

fn collect(host: &Memory, options: &str) -> AutomaticReport {
    let mut host = Memory {
        files: host.files.clone(),
        aliases: host.aliases.clone(),
        ..Default::default()
    };
    steam(&mut host);
    host.put(
        "/fixture/data/Steam/userdata/123456/config/localconfig.vdf",
        include_str!("../../../../tests/fixtures/steam/localconfig.vdf")
            .replace("PROTON_VKD3D_LOWLATENCY=1 %command%", options),
    );
    let game = selected(&host, "steam-native");
    let mut c = Collector::new(&host);
    let config = adapters::collect(&mut c, &paths(), &game);
    let mut report = crate::tests::capture();
    report.launch.facts = config.profile;
    report.launch.setting_sources = config.sources;
    report.launch.environment_layers = config.environment_layers;
    report.launch.goverlay_profiles = config.goverlay_profiles;
    report.configuration.tools = config.tools;
    report.configuration.graphics = config.graphics_configuration;
    report.configuration.proton = config.proton_configuration;
    report.launch.chain = config.chain;
    report.evidence.coverage = c.gaps;
    report.evidence.observations = c.observations;
    report.assessment.settings = gsa_advice::rules::assess_settings(
        &report.launch.facts,
        &gsa_collect::catalog::Catalog::builtin().unwrap(),
    );
    report
}

fn profiles(local: &str, global: &str) -> Memory {
    let mut host = Memory::default();
    host.put(format!("{LOCAL}/bgmod.conf"), local);
    host.put(format!("{GLOBAL}/bgmod.conf"), global);
    host
}

#[test]
fn proton_switches_keep_literals_selected_profile_and_tweaks_gate() {
    use gsa_collect::collection::proton_config::{self, Key};
    for enabled in [false, true] {
        let host = profiles(
            &format!(
                "[Config]\nGOVERLAY_TWEAKS={}\n[Env]\nPROTON_NO_FSYNC=false\nPROTON_HEAP_DELAY_FREE=1\n",
                u8::from(enabled)
            ),
            "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_NO_FSYNC=off\nPROTON_USE_WOW64=1\n",
        );
        let report = collect(&host, &format!("PROTON_NO_FSYNC=0 {LOCAL}/bgmod %command%"));
        let values = proton_config::settings(&report);
        let fsync = values.iter().find(|s| s.key == Key::NoFsync).unwrap();
        assert_eq!(
            fsync.value.as_deref(),
            Some(if enabled { "false" } else { "0" })
        );
        assert_eq!(fsync.repeated, enabled);
        assert_eq!(
            values
                .iter()
                .find(|s| s.key == Key::HeapDelayFree)
                .unwrap()
                .disabled,
            !enabled
        );
        assert!(!values.iter().any(|s| s.key == Key::UseWow64));
        assert!(
            !report
                .configuration
                .proton
                .iter()
                .any(|d| d.value.as_deref() == Some("off"))
        );
    }
    let report = collect(
        &profiles(
            "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_NO_FSYNC=0\n",
            "",
        ),
        &format!("{LOCAL}/bgmod PROTON_NO_FSYNC=false %command%"),
    );
    assert!(proton_config::settings(&report).iter().all(|s| !s.resolved));
}

#[test]
fn misplaced_proton_and_graphics_assignments_explain_syntax_without_private_values() {
    let host = profiles("[Config]\nGOVERLAY_TWEAKS=1\n", "");
    let report = collect(
        &host,
        &format!(
            "{LOCAL}/bgmod PROTON_HEAP_DELAY_FREE=1 VK_LOADER_DRIVERS_DISABLE='*' PROTON_USE_SDL=PRIVATE_SECRET VK_DRIVER_FILES=/private/driver.json %command%"
        ),
    );
    let assignments = launch_assignment_issue(&report).unwrap().join("\n");
    assert!(assignments.contains("PROTON_HEAP_DELAY_FREE=1"));
    assert!(assignments.contains("VK_LOADER_DRIVERS_DISABLE='*'"));
    assert!(assignments.contains("PROTON_USE_SDL (value not resolved)"));
    assert!(assignments.contains("VK_DRIVER_FILES (value not resolved or private)"));
    assert!(!assignments.contains("PRIVATE_SECRET") && !assignments.contains("/private/"));
    assert!(proton_config::settings(&report).iter().all(|s| !s.resolved));
    let good = collect(
        &host,
        &format!("PROTON_HEAP_DELAY_FREE=1 {LOCAL}/bgmod %command%"),
    );
    assert!(launch_assignment_issue(&good).is_none());
    assert_eq!(good.launch.chain.status, ChainStatus::Supported);
}

#[test]
fn vkd3d_options_preserve_selected_source_and_tweaks_gate() {
    use gsa_collect::collection::graphics_config::{self, Key};
    for enabled in [false, true] {
        let host = profiles(
            &format!(
                "[Config]\nGOVERLAY_TWEAKS={}\n[Env]\nVKD3D_CONFIG=no_upload_hvv\n",
                u8::from(enabled)
            ),
            "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nVKD3D_CONFIG=descriptor_heap,no_upload_hvv\n",
        );
        let report = collect(
            &host,
            &format!("VKD3D_CONFIG=descriptor_heap {LOCAL}/bgmod %command%"),
        );
        let settings = graphics_config::settings(&report);
        let value = settings.iter().find(|s| s.key == Key::Vkd3dConfig).unwrap();
        assert!(value.resolved);
        assert_eq!(value.repeated, enabled);
        assert_eq!(value.different, enabled);
        assert_eq!(
            value.value.as_deref(),
            Some(if enabled {
                "no_upload_hvv"
            } else {
                "descriptor_heap"
            })
        );
        assert!(value.facts.join("\n").contains("C038"));
        assert!(
            !report
                .configuration
                .graphics
                .iter()
                .any(|d| d.value.as_deref() == Some("descriptor_heap,no_upload_hvv")),
            "Global profile must remain unselected"
        );
    }
}

#[test]
fn vulkan_loader_collection_respects_quotes_goverlay_gates_and_private_paths() {
    use gsa_collect::collection::graphics_config::{self, Key};
    for enabled in [false, true] {
        let host = profiles(
            &format!(
                "[Config]\nGOVERLAY_TWEAKS={}\n[Env]\nVK_LOADER_DRIVERS_SELECT=*nvidia*\nVK_DRIVER_FILES=/home/PRIVATE/profile.json\n",
                u8::from(enabled)
            ),
            "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nVK_LOADER_DRIVERS_SELECT=*radeon*\n",
        );
        let report = collect(
            &host,
            &format!("VK_LOADER_DRIVERS_DISABLE='*' {LOCAL}/bgmod %command%"),
        );
        let values = graphics_config::settings(&report);
        let disable = values.iter().find(|s| s.key == Key::VulkanDisable).unwrap();
        assert!(disable.resolved);
        assert_eq!(disable.value.as_deref(), Some("*"));
        assert_eq!(
            values
                .iter()
                .find(|s| s.key == Key::VulkanSelect)
                .unwrap()
                .disabled,
            !enabled
        );
        assert_eq!(disable.note.contains("exceptions"), enabled);
        let exported = serde_json::to_string(&report).unwrap();
        assert!(!exported.contains("PRIVATE") && !exported.contains("*radeon*"));
        assert_eq!(
            values
                .iter()
                .find(|s| s.key == Key::VulkanFiles)
                .unwrap()
                .value
                .as_deref(),
            Some("<private path list>")
        );
    }
}

#[test]
fn vkd3d_cache_collection_keeps_disabled_gates_and_redacts_custom_paths() {
    use gsa_collect::collection::graphics_config::{self, Key};
    for enabled in [false, true] {
        let host = profiles(
            &format!(
                "[Config]\nGOVERLAY_TWEAKS={}\n[Env]\nVKD3D_SHADER_CACHE_PATH=0\n",
                u8::from(enabled)
            ),
            "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nVKD3D_SHADER_CACHE_PATH=/home/PRIVATE_GLOBAL/cache\n",
        );
        let report = collect(&host, &format!("{LOCAL}/bgmod %command%"));
        let values = graphics_config::settings(&report);
        assert_eq!(values.len(), 1);
        assert_eq!(values[0].key, Key::Vkd3dCache);
        assert_eq!(values[0].value.as_deref(), Some("0"));
        assert_eq!(values[0].disabled, !enabled);
        let report = collect(
            &host,
            "VKD3D_SHADER_CACHE_PATH=/home/PRIVATE_LOCAL/cache %command%",
        );
        assert_eq!(
            report.configuration.graphics[0].value.as_deref(),
            Some("<private path>")
        );
        assert!(!serde_json::to_string(&report).unwrap().contains("PRIVATE"));
    }
}

#[test]
fn graphics_configuration_follows_selected_goverlay_gate_and_steam_order() {
    use gsa_collect::collection::graphics_config::{self, Key};
    for enabled in [false, true] {
        let host = profiles(
            &format!(
                "[Config]\nGOVERLAY_TWEAKS={}\n[Env]\nMESA_SHADER_CACHE_DISABLE=true\nDRI_PRIME=1002:744c!\nLIBGL_ALWAYS_SOFTWARE=/home/SYNTHETIC_SECRET\n",
                u8::from(enabled)
            ),
            "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nMESA_SHADER_CACHE_DISABLE=true\n__NV_PRIME_RENDER_OFFLOAD=1\n",
        );
        let report = collect(
            &host,
            &format!("MESA_SHADER_CACHE_DISABLE=false {LOCAL}/bgmod %command%"),
        );
        let values = graphics_config::settings(&report);
        let cache = values.iter().find(|s| s.key == Key::MesaCache).unwrap();
        assert_eq!(
            cache.value.as_deref(),
            Some(if enabled { "true" } else { "false" })
        );
        assert!(cache.resolved);
        assert_eq!(cache.repeated, enabled);
        assert_eq!(
            values
                .iter()
                .find(|s| s.key == Key::DriPrime)
                .unwrap()
                .disabled,
            !enabled
        );
        assert!(
            !values.iter().any(|s| s.key == Key::NvidiaOffload),
            "unselected global declarations must stay outside current graphics configuration"
        );
        let json = serde_json::to_string(&report).unwrap();
        for private in ["SYNTHETIC_SECRET", "private-game", LOCAL, GLOBAL] {
            assert!(!json.contains(private));
        }
        let reordered = collect(
            &host,
            &format!(
                "MESA_SHADER_CACHE_DISABLE=false {LOCAL}/bgmod env MESA_SHADER_CACHE_DISABLE=false %command%"
            ),
        );
        let cache = graphics_config::settings(&reordered)
            .into_iter()
            .find(|s| s.key == Key::MesaCache)
            .unwrap();
        assert_eq!(cache.value.as_deref(), Some("false"));
        assert_eq!(
            cache.origin,
            Some(super::pacing::Origin::SteamLaunchOptions)
        );
        assert!(cache.resolved);
    }
    let host = profiles("[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nDRI_PRIME=1\n", "");
    for options in [
        "DRI_PRIME=1 game-performance %command%",
        "gamemoderun DRI_PRIME=1 %command%",
        "DRI_PRIME=1 /missing/bgmod %command%",
    ] {
        assert!(
            graphics_config::settings(&collect(&host, options))
                .iter()
                .all(|s| !s.resolved)
        );
    }
    assert!(
        collect(&host, "%command% DRI_PRIME=1")
            .configuration
            .graphics
            .is_empty()
    );
}

#[test]
fn global_enabled_is_comparison_only_when_steam_selects_unset_per_game_profile() {
    let host = profiles(
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nUNRELATED=SYNTHETIC_SECRET\n",
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\nTOKEN=SYNTHETIC_SECRET\n",
    );
    let report = collect(&host, &format!("{LOCAL}/bgmod %command%"));
    assert!(environment::unset_in_selected_sources(&report, KEY));
    assert!(report.launch.facts.environment.is_empty());
    assert!(environment::overlaps(&report).is_empty());
    let profile = &report.launch.goverlay_profiles[0];
    assert_eq!(profile.scope, GoverlayScope::PerGame);
    assert!(profile.selected.values.is_empty());
    assert_eq!(
        profile.unselected_global.as_ref().unwrap().values[&KEY],
        SettingValue::Boolean(true)
    );
    assert_eq!(profile.summary(), "1 saved option differs from global");
    let json = serde_json::to_string(&report).unwrap();
    for secret in ["SYNTHETIC_SECRET", "private-game", LOCAL, GLOBAL] {
        assert!(!json.contains(secret));
    }
    let roundtrip: AutomaticReport = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&roundtrip).unwrap(), json);
    let text = presentation::text(&report);
    assert!(text.contains("No override set in collected sources"));
    assert!(text.contains(
        "selected profile Not set · global profile PROTON_VKD3D_LOWLATENCY=1 (comparison only)"
    ));
    let view = ReportView::project(report, AttemptToken(1)).unwrap();
    for row in view
        .settings
        .iter()
        .filter(|s| s.state == FindingState::Draft)
    {
        assert_eq!(row.current, "No override set");
        assert!(row.detail.facts.iter().any(|f| f.starts_with("Option: ")));
        assert!(
            row.detail
                .facts
                .iter()
                .any(|f| f == &format!("Check: {}", row.title))
        );
        assert!(
            row.detail
                .facts
                .iter()
                .any(|f| f.contains("does not mean the feature is off"))
        );
        assert_eq!(row.priority, FindingPriority::None);
    }
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "GOverlay · Selected profile")
        .unwrap();
    assert_eq!(row.current, "Per-game profile");
    assert_eq!(row.suggested, "1 saved option differs from global");
    assert!(row.change(false).is_none());
    let setting = view
        .settings
        .iter()
        .find(|s| s.title == "Low-latency integration")
        .unwrap();
    let card = setting.card_summary(false);
    assert_eq!(card.title, "PROTON_VKD3D_LOWLATENCY");
    assert!(
        card.note
            .unwrap()
            .contains("Saved only in the global profile")
    );
    assert!(card.action.is_none());

    let report = collect(
        &host,
        &format!("PROTON_VKD3D_LOWLATENCY=0 {LOCAL}/bgmod %command%"),
    );
    assert!(!environment::unset_in_selected_sources(&report, KEY));
    assert_eq!(
        report.launch.facts.environment[&KEY].value,
        Some(SettingValue::Boolean(false))
    );
    assert!(
        environment::overlaps(&report).is_empty(),
        "unused global values cannot create an overlap"
    );
}

#[test]
fn selected_global_and_wrapper_relative_profiles_preserve_selection() {
    let mut host = profiles(
        "[Env]\n",
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\n",
    );
    host.put(
        "/fixture/data/Steam/steamapps/common/SyntheticGame/bgmod.conf",
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=0\n",
    );
    for (wrapper, scope, on) in [
        ("/fixture/goverlay/bgmod/bgmod", GoverlayScope::Global, true),
        (
            "/fixture/goverlay/gameconfig/global/bgmod",
            GoverlayScope::Global,
            true,
        ),
        ("./bgmod", GoverlayScope::BesideWrapper, false),
    ] {
        let report = collect(&host, &format!("{wrapper} %command%"));
        let profile = &report.launch.goverlay_profiles[0];
        assert_eq!(profile.scope, scope);
        assert!(profile.unselected_global.is_none());
        assert!(!environment::unset_in_selected_sources(&report, KEY));
        assert_eq!(
            report.launch.facts.environment[&KEY].value,
            Some(SettingValue::Boolean(on))
        );
    }
}

#[test]
fn disabled_gate_retains_saved_values_without_enabling_them() {
    let host = profiles(
        "[Config]\nGOVERLAY_TWEAKS=0\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\nVKD3D_LOW_LATENCY_OFFSET=PRIVATE_SECRET\n",
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\n",
    );
    let report = collect(&host, &format!("{LOCAL}/bgmod %command%"));
    assert!(environment::unset_in_selected_sources(&report, KEY));
    assert!(report.launch.facts.environment.is_empty());
    assert!(!report.launch.goverlay_profiles[0].selected.tweaks_enabled);
    assert_eq!(environment::unset_label(&report, KEY), "Tweaks disabled");
    assert_eq!(
        report.launch.goverlay_profiles[0].selected.values[&KEY],
        SettingValue::Boolean(true)
    );
    assert_eq!(
        report.launch.goverlay_profiles[0].selected.values[&EnvironmentKey::LowLatencyOffset],
        SettingValue::Unknown
    );
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("PRIVATE_SECRET")
    );
    assert!(environment::overlaps(&report).is_empty());
    let view = ReportView::project(report, AttemptToken(2)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "Low-latency integration")
        .unwrap();
    let card = row.card_summary(false);
    assert_eq!(card.title, "PROTON_VKD3D_LOWLATENCY=1");
    assert_eq!(card.note, Some("Saved value · GOverlay Tweaks is off"));
    assert!(card.action.is_none());
    let profile = view
        .settings
        .iter()
        .find(|s| s.title == "GOverlay · Selected profile")
        .unwrap();
    assert!(
        profile
            .card_summary(false)
            .value
            .unwrap()
            .contains("Saved tweaks are not passed")
    );
}

#[test]
fn goverlay_gamemode_checkbox_compares_actual_launch_request_independently_of_tweaks() {
    use environment::GoverlayGamemode as Switch;
    for gate in ["0", "1"] {
        for (value, expected) in [("0", Switch::Off), ("1", Switch::On)] {
            for wrapper in ["", "-- env gamemoderun "] {
                let host = profiles(
                    &format!("[Config]\nGOVERLAY_TWEAKS={gate}\ngamemode={value}\n"),
                    "[Config]\nGOVERLAY_TWEAKS=1\ngamemode=1\n",
                );
                let report = collect(&host, &format!("{LOCAL}/bgmod {wrapper}%command%"));
                assert_eq!(
                    report.launch.goverlay_profiles[0].selected.gamemode,
                    Some(expected)
                );
                let summary = controllers::summarize(&report);
                assert_eq!(
                    summary.current.contains("GameMode requested"),
                    !wrapper.is_empty()
                );
                let text = presentation::text(&report);
                assert!(text.contains(expected.label()));
                let view = ReportView::project(report, AttemptToken(185)).unwrap();
                let row = view
                    .settings
                    .iter()
                    .find(|s| s.title == "GOverlay · GameMode")
                    .unwrap();
                assert_eq!(row.state, FindingState::Observed);
                assert_eq!(row.priority, FindingPriority::None);
                assert!(row.change.is_none());
                let card = row.card_summary(false);
                assert_eq!(card.title, expected.label());
                assert_eq!(card.status, "Configuration check");
                let note = card.note.unwrap();
                assert_eq!(note.contains("missing"), value == "1" && wrapper.is_empty());
                assert_eq!(
                    note.contains("remains"),
                    value == "0" && !wrapper.is_empty()
                );
                assert_eq!(note.contains("agree"), value == "1" && !wrapper.is_empty());
                assert!(row.detail.facts.iter().any(|f| f.contains("C036 / K014")));
            }
        }
    }
}

#[test]
fn goverlay_gamemode_global_values_comments_and_invalid_values_never_invent_requests() {
    use environment::GoverlayGamemode as Switch;
    for (entry, expected) in [
        ("#gamemode\n[Env]\ngamemode=1", Switch::NotSet),
        ("gamemode=PRIVATE_SYNTHETIC_VALUE", Switch::OtherValue),
        ("GameMode=0", Switch::Off),
    ] {
        let host = profiles(
            &format!("[Config]\nGOVERLAY_TWEAKS=1\n{entry}\n"),
            "[Config]\ngamemode=1\n",
        );
        let report = collect(&host, &format!("{LOCAL}/bgmod %command%"));
        let profile = &report.launch.goverlay_profiles[0];
        assert_eq!(profile.selected.gamemode, Some(expected));
        assert_eq!(
            profile.unselected_global.as_ref().unwrap().gamemode,
            Some(Switch::On)
        );
        assert!(
            !controllers::summarize(&report)
                .current
                .contains("GameMode requested")
        );
        assert!(
            !serde_json::to_string(&report)
                .unwrap()
                .contains("PRIVATE_SYNTHETIC_VALUE")
        );
        assert!(!controllers::gamemode::per_game_switch_on(&report));
    }
    let host = profiles("[Config]\ngamemode=1\nGameMode=0\n", "");
    let report = collect(&host, &format!("{LOCAL}/bgmod %command%"));
    assert!(report.launch.goverlay_profiles.is_empty());
    assert_ne!(report.launch.chain.status, ChainStatus::Supported);
}

#[test]
fn goverlay_gamemode_unknown_chains_and_interrupted_attempts_withhold_comparison() {
    let host = profiles("[Config]\ngamemode=1\n", "");
    let original = collect(
        &host,
        &format!("{LOCAL}/bgmod -- env gamemoderun %command%"),
    );
    for case in 0..4 {
        let mut report = original.clone();
        match case {
            0 => report.launch.chain.status = ChainStatus::Unsupported,
            1 => report.integration.installation = InstallationKind::Flatpak,
            2 => report
                .launch
                .goverlay_profiles
                .push(report.launch.goverlay_profiles[0].clone()),
            _ => report.launch.chain.wrappers.push(Wrapper::Goverlay),
        }
        assert_eq!(
            controllers::gamemode::comparison(&report, environment::GoverlayGamemode::On),
            "Launch comparison unavailable"
        );
        assert!(!controllers::gamemode::per_game_switch_on(&report));
    }
    let mut report = original;
    report.status = gsa_core::model::AnalysisStatus::Aborted;
    report.guard.state = gsa_collect::guard::GuardState::Aborted;
    let view = ReportView::project(report, AttemptToken(186)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "GOverlay · GameMode")
        .unwrap();
    assert_eq!(row.state, FindingState::Withheld);
    assert_eq!(row.current, "Withheld");
    assert!(row.control.as_ref().unwrap().value.is_none());
    assert!(row.change.is_none());
}

#[test]
fn goverlay_performance_wrapper_uses_presence_and_tweaks_not_boolean_value() {
    use environment::GoverlayPerformance as Control;
    for (gate, entry, expected) in [
        ("1", "game-performance", Control::FlagOrOne),
        ("1", "game-performance=1", Control::FlagOrOne),
        ("1", "GAME-PERFORMANCE=0", Control::Zero),
        (
            "1",
            "game-performance=PRIVATE_SYNTHETIC_COMMAND",
            Control::OtherValue,
        ),
        ("0", "game-performance=1", Control::FlagOrOne),
        ("0", "game-performance=0", Control::Zero),
    ] {
        let host = profiles(
            &format!("[Config]\nGOVERLAY_TWEAKS={gate}\n[Env]\n{entry}\n"),
            "",
        );
        let report = collect(&host, &format!("{LOCAL}/bgmod %command%"));
        assert_eq!(
            report.launch.goverlay_profiles[0].selected.game_performance,
            Some(expected)
        );
        let summary = controllers::summarize(&report);
        assert_eq!(
            summary.current.contains("game-performance requested"),
            gate == "1"
        );
        assert!(
            !report
                .configuration
                .tools
                .contains_key("game_performance.launcher_requested")
        );
        let serialized = serde_json::to_string(&report).unwrap();
        assert!(!serialized.contains("PRIVATE_SYNTHETIC_COMMAND"));
        let text = presentation::text(&report);
        assert!(text.contains(expected.label()) && text.contains(expected.note(gate == "1")));
        let view = ReportView::project(report, AttemptToken(150)).unwrap();
        let row = view
            .settings
            .iter()
            .find(|s| s.title == "GOverlay · game-performance")
            .unwrap();
        assert_eq!(row.state, FindingState::Observed);
        assert_eq!(row.priority, FindingPriority::None);
        assert!(row.change.is_none());
        let card = row.card_summary(false);
        assert_eq!(card.location, "GOverlay · Per-game profile");
        assert!(card.note.unwrap().contains(if gate == "1" {
            "Tweaks on"
        } else {
            "Tweaks off"
        }));
        if expected == Control::Zero {
            assert_eq!(card.title, "game-performance=0");
        }
    }
}

#[test]
fn goverlay_global_comparison_cannot_request_the_helper_and_repeated_requests_are_not_controllers()
{
    let host = profiles(
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\n",
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\ngame-performance\n",
    );
    let report = collect(&host, &format!("{LOCAL}/bgmod %command%"));
    assert!(
        !controllers::summarize(&report)
            .current
            .contains("game-performance requested")
    );
    assert_eq!(
        report.launch.goverlay_profiles[0].summary(),
        "1 saved option differs from global"
    );
    let view = ReportView::project(report, AttemptToken(151)).unwrap();
    assert!(
        !view
            .settings
            .iter()
            .any(|s| s.title == "GOverlay · game-performance")
    );
    let host = profiles("[Config]\nGOVERLAY_TWEAKS=1\n[Env]\ngame-performance\n", "");
    let mut report = collect(
        &host,
        &format!("game-performance gamemoderun {LOCAL}/bgmod %command%"),
    );
    let summary = controllers::summarize(&report);
    assert_eq!(
        summary
            .current
            .matches("game-performance requested")
            .count(),
        1
    );
    assert_eq!(
        summary.check,
        "Both power requests are saved; a shared-policy conflict is not established"
    );
    report.guard.state = GuardState::Aborted;
    report.status = AnalysisStatus::Aborted;
    let view = ReportView::project(report, AttemptToken(152)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| s.title == "GOverlay · game-performance")
        .unwrap();
    assert_eq!(row.state, FindingState::Withheld);
    assert_eq!(row.card_summary(false).value.as_deref(), Some("Withheld"));
}

#[test]
fn old_goverlay_profiles_preserve_absent_wrapper_collection_and_canonical_bytes() {
    let old = r#"{"tweaks_enabled":true,"values":{}}"#;
    let restored: environment::GoverlaySaved = serde_json::from_str(old).unwrap();
    assert!(restored.game_performance.is_none());
    assert_eq!(serde_json::to_string(&restored).unwrap(), old);
}

#[test]
fn overlapping_sources_show_exact_assignments_and_follow_collected_order() {
    let host = profiles(
        "[Config]\nGOVERLAY_TWEAKS=1\n[Env]\nPROTON_VKD3D_LOWLATENCY=1\n",
        "[Env]\n",
    );
    for (options, assignment, source) in [
        (
            format!("PROTON_VKD3D_LOWLATENCY=0 {LOCAL}/bgmod %command%"),
            "PROTON_VKD3D_LOWLATENCY=1",
            "GOverlay config",
        ),
        (
            format!("{LOCAL}/bgmod env PROTON_VKD3D_LOWLATENCY=0 %command%"),
            "PROTON_VKD3D_LOWLATENCY=0",
            "Steam launch options",
        ),
    ] {
        let report = collect(&host, &options);
        let overlaps = environment::overlaps(&report);
        assert_eq!(overlaps.len(), 1);
        let overlap = &overlaps[0];
        assert_eq!(overlap.matching, Some(false));
        assert_eq!(overlap.configured, Some(format!("{assignment} · {source}")));
        assert!(overlap.guidance.contains(&format!("edit {source}")));
        assert!(
            overlap
                .declarations
                .iter()
                .any(|d| d.ends_with("PROTON_VKD3D_LOWLATENCY=0"))
        );
        assert!(
            overlap
                .declarations
                .iter()
                .any(|d| d.ends_with("PROTON_VKD3D_LOWLATENCY=1"))
        );
        let cli = presentation::text(&report);
        let view = ReportView::project(report, AttemptToken(3)).unwrap();
        let card = view
            .settings
            .iter()
            .find(|s| s.state == FindingState::Overlap)
            .unwrap()
            .card_summary(false);
        assert_eq!(card.title, assignment);
        assert!(cli.contains(card.action.as_deref().unwrap()));
    }
}

#[test]
fn global_comparison_failure_cannot_invalidate_selected_config_or_become_advice() {
    for invalid in [
        "[Env]\nmalformed",
        "[Config]\nGOVERLAY_TWEAKS=1\ngoverlay_tweaks=0",
        "[Config]\nGOVERLAY_TWEAKS=2",
    ] {
        let host = profiles("[Config]\nGOVERLAY_TWEAKS=1\n", invalid);
        let report = collect(&host, &format!("{LOCAL}/bgmod %command%"));
        assert_eq!(report.launch.chain.status, ChainStatus::Supported);
        assert!(environment::unset_in_selected_sources(&report, KEY));
        assert!(
            report.launch.goverlay_profiles[0]
                .unselected_global
                .is_none()
        );
        assert!(
            report
                .evidence
                .coverage
                .iter()
                .any(|g| g.source == "goverlay.global_comparison")
        );
    }
    let host = profiles("[Config]\nGOVERLAY_TWEAKS=2\n", "[Env]\n");
    let report = collect(&host, &format!("{LOCAL}/bgmod %command%"));
    assert_eq!(report.launch.chain.status, ChainStatus::Unsupported);
    assert!(!environment::unset_in_selected_sources(&report, KEY));
}

#[test]
fn missing_or_unresolved_collection_never_becomes_known_absence() {
    let base = collect(&Memory::default(), "%command%");
    assert!(environment::unset_in_selected_sources(&base, KEY));
    let incomplete: &[fn(&mut AutomaticReport)] = &[
        |r| r.evidence.observations.clear(),
        |r| r.launch.chain.status = ChainStatus::NotCollected,
        |r| r.launch.chain.status = ChainStatus::Unsupported,
        |r| r.guard.state = gsa_collect::guard::GuardState::Aborted,
        |r| {
            r.launch
                .facts
                .diagnostics
                .insert(gsa_core::model::Diagnostic::WrapperEffectsUnverified);
        },
        |r| r.launch.chain.wrappers.push(Wrapper::Goverlay),
        |r| {
            r.evidence.coverage.push(Gap {
                area: Area::Launcher,
                source: "steam.account_selection".into(),
                issue: CollectionIssue::Ambiguous,
            })
        },
        |r| {
            r.evidence.coverage.push(Gap {
                area: Area::Launcher,
                source: "steam.launch_options".into(),
                issue: CollectionIssue::Unreadable,
            })
        },
    ];
    for change in incomplete {
        let mut report = base.clone();
        change(&mut report);
        assert!(!environment::unset_in_selected_sources(&report, KEY));
    }
    for options in [
        "game-performance %command%",
        "custom-wrapper %command%",
        "/missing/bgmod %command%",
    ] {
        let report = collect(&Memory::default(), options);
        assert!(!environment::unset_in_selected_sources(&report, KEY));
    }
}
