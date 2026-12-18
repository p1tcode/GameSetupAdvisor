use crate::{
    collection::{ChainStatus, Gpu},
    guard::GuardState,
    model::{Diagnostic, GpuVendor},
};
use gsa_collect::collection::{
    graphics_config::*,
    pacing::{Origin, Selection},
    *,
};

pub fn example() -> gsa_collect::collection::AutomaticReport {
    let mut report = crate::tests::capture();
    report.assessment.advice_context = Some(gsa_advice::advice::Context {
        steam_app_id: Some(900000001),
        ..Default::default()
    });
    report.runner.execution = Some(gsa_collect::collection::Execution {
        platform: gsa_collect::collection::LaunchPlatform::NativeLinux,
        ..Default::default()
    });
    report.launch.chain.status = ChainStatus::Supported;
    report.launch.goverlay_profiles = vec![gsa_collect::collection::environment::GoverlayProfile {
        scope: gsa_collect::collection::environment::GoverlayScope::PerGame,
        selected: gsa_collect::collection::environment::GoverlaySaved {
            tweaks_enabled: true,
            values: Default::default(),
            game_performance: None,
            gamemode: None,
        },
        unselected_global: None,
    }];
    report.system.gpus = vec![Gpu {
        vendor: GpuVendor::Amd,
        pci_device: "744c".into(),
        name: Some(gsa_collect::collection::GpuName {
            label: "Synthetic Chip [Radeon Fixture GPU]".into(),
            source: gsa_collect::collection::GpuNameSource::Hwdata,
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
        record(
            &mut report.configuration.graphics,
            key,
            value,
            origin,
            Selection::Configured,
        );
    }
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    report
}

pub(crate) fn stale_selector_example() -> gsa_collect::collection::AutomaticReport {
    let mut report = example();
    report.configuration.graphics.clear();
    report.launch.goverlay_profiles.clear();
    report.system.pci_inventory = Some(gsa_collect::collection::PciInventory {
        devices_checked: 2,
        complete: true,
    });
    record(
        &mut report.configuration.graphics,
        "DRI_PRIME",
        "1002:abcd!",
        "steam.launch_options",
        Selection::Configured,
    );
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    report
}

#[test]
fn obsolete_pci_selectors_offer_only_scoped_conditional_cleanup() {
    use gsa_advice::advice::{Operation, Status};
    for key in [Key::DriPrime, Key::MesaDevice] {
        let mut report = stale_selector_example();
        report.configuration.graphics[0].key = key;
        report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
        let finding = report
            .assessment
            .advice
            .as_ref()
            .unwrap()
            .findings
            .iter()
            .find(|f| f.rule_id.starts_with("graphics.stale_"))
            .unwrap();
        assert_eq!(finding.status, Status::Conditional);
        assert!(finding.review.is_some());
        let action = finding.action.as_ref().unwrap();
        assert_eq!(action.operation, Operation::RemoveDeclaration);
        assert_eq!(action.target, key.name());
        assert!(
            action
                .instruction
                .contains(&format!("{}=1002:abcd!", key.name()))
        );
        assert!(action.conditions.iter().any(|s| s.contains("external GPU")));
        assert!(action.rollback.as_ref().unwrap().contains("1002:abcd!"));
        let target = pci_target(&report, key, "1002:abcd!").unwrap();
        assert_eq!(target.matches, 0);
        assert!(target.inventory_complete);
        let text = crate::report_text(&report);
        assert!(text.contains("No installed PCI GPU matches this ID"));
        let view = crate::ReportView::project(report, crate::AttemptToken(160)).unwrap();
        let rows: Vec<_> = view
            .settings
            .iter()
            .filter(|s| s.control.as_ref().is_some_and(|c| c.name == key.name()))
            .collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].priority, crate::FindingPriority::Medium);
        let card = rows[0].card_summary(false);
        assert_eq!(card.title, format!("{}=1002:abcd!", key.name()));
        assert_eq!(
            card.value.as_deref(),
            Some("No installed PCI GPU matches this ID")
        );
        assert!(
            card.action
                .unwrap()
                .contains("only if this GPU is no longer used")
        );
        assert!(
            rows[0]
                .details(false)
                .facts
                .iter()
                .any(|f| f.contains("1002:abcd!"))
        );
    }
}

#[test]
fn uncertain_shared_repeated_and_multi_selector_setups_never_receive_obsolete_gpu_actions() {
    let original = stale_selector_example();
    for case in 0..16 {
        let mut report = original.clone();
        match case {
            0 => report.system.pci_inventory = None,
            1 => report.system.pci_inventory.as_mut().unwrap().complete = false,
            2 => {
                report
                    .system
                    .pci_inventory
                    .as_mut()
                    .unwrap()
                    .devices_checked = 513
            }
            3 => report.system.gpus.clear(),
            4 => report.evidence.coverage.push(gsa_collect::collection::Gap {
                area: gsa_collect::collection::Area::System,
                source: "pci.class".into(),
                issue: CollectionIssue::UnsupportedFormat,
            }),
            5 => report.configuration.graphics[0].value = Some("1002:744c!".into()),
            6 => report.configuration.graphics[0].value = Some("1!".into()),
            7 => report.configuration.graphics[0].value = Some("pci-0000_02_00_0".into()),
            8 => report.configuration.graphics[0].value = Some("9999:abcd".into()),
            9 => report
                .configuration
                .graphics
                .push(report.configuration.graphics[0].clone()),
            10 => record(
                &mut report.configuration.graphics,
                "__NV_PRIME_RENDER_OFFLOAD",
                "1",
                "steam.launch_options",
                Selection::Configured,
            ),
            11 => report.configuration.graphics[0].selection = Selection::Disabled,
            12 => report.configuration.graphics[0].origin = Some(Origin::HeroicGlobal),
            13 => report.launch.chain.status = ChainStatus::Unsupported,
            14 => {
                report.integration.installation = gsa_collect::collection::InstallationKind::Flatpak
            }
            _ => {
                report.configuration.graphics[0].key = Key::MesaDevice;
                report.configuration.graphics[0].value = Some("list".into());
            }
        }
        let advice = gsa_advice::advice::assess(&report, false).unwrap();
        assert!(
            !advice
                .findings
                .iter()
                .any(|f| f.rule_id.starts_with("graphics.stale_")),
            "case {case}"
        );
    }
    let mut report = original;
    report.guard.state = GuardState::Aborted;
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    assert!(
        report
            .assessment
            .advice
            .as_ref()
            .unwrap()
            .findings
            .iter()
            .all(|f| { !f.rule_id.starts_with("graphics.stale_") || f.action.is_none() })
    );
    let view = crate::ReportView::project(report, crate::AttemptToken(161)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| s.control.as_ref().is_some_and(|c| c.name == "DRI_PRIME"))
        .unwrap();
    assert_eq!(row.state, crate::FindingState::Withheld);
    assert_eq!(
        row.control.as_ref().unwrap().context.as_deref(),
        Some("Verification unavailable · assessment unfinished")
    );
    assert!(row.change(false).is_none());
}

#[test]
fn lutris_stale_selector_requires_the_database_runner_and_an_isolated_game_override() {
    use gsa_collect::collection::{
        LaunchPlatform, Launcher, Method, Observation,
        launcher_config::{EnvironmentOrder, LauncherConfiguration},
    };
    let mut original = stale_selector_example();
    original.integration.launcher = Launcher::Lutris;
    original.runner.execution.as_mut().unwrap().source = Some("lutris.library.runner".into());
    original.launch.launcher_configuration = Some(LauncherConfiguration {
        wine: None,
        complete: true,
        launch_unresolved: false,
        controls: vec![],
        environment_order: EnvironmentOrder::LutrisCascade,
    });
    original.evidence.observations.push(Observation {
        source: "lutris.library_index".into(),
        method: Method::Index,
        kind: gsa_core::model::FactKind::Included,
        sha256: Some("4".repeat(64)),
    });
    original.evidence.observations.push(Observation {
        source: "lutris.game".into(),
        method: Method::Configuration,
        kind: gsa_core::model::FactKind::Configured,
        sha256: Some("5".repeat(64)),
    });
    for (key, platform) in [
        (Key::DriPrime, LaunchPlatform::Windows),
        (Key::MesaDevice, LaunchPlatform::NativeLinux),
    ] {
        original.runner.execution.as_mut().unwrap().platform = platform;
        original.configuration.graphics[0].key = key;
        original.configuration.graphics[0].origin = Some(Origin::LutrisGame);
        let reviewed = |r: &gsa_collect::collection::AutomaticReport| {
            gsa_advice::advice::assess(r, false)
                .unwrap()
                .findings
                .into_iter()
                .filter(|f| f.action.is_some())
                .collect::<Vec<_>>()
        };
        let findings = reviewed(&original);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].action.as_ref().unwrap().target, key.name());
        assert!(findings[0].sources.iter().any(|s| s == "K024"));
        for case in 0..6 {
            let mut r = original.clone();
            match case {
                0 => r.configuration.graphics[0].origin = Some(Origin::LutrisSystem),
                1 => {
                    r.launch
                        .launcher_configuration
                        .as_mut()
                        .unwrap()
                        .launch_unresolved = true
                }
                2 => r
                    .evidence
                    .observations
                    .retain(|o| o.source != "lutris.library_index"),
                3 => {
                    r.runner.execution.as_mut().unwrap().source = Some("lutris.game.runner".into())
                }
                4 => r.launch.launcher_configuration.as_mut().unwrap().complete = false,
                _ => r.system.pci_inventory.as_mut().unwrap().complete = false,
            }
            assert!(reviewed(&r).is_empty(), "case {case}");
        }
    }
}

#[test]
fn pci_id_context_is_visible_and_searchable_but_never_maps_numeric_device_indices() {
    let mut report = example();
    report
        .configuration
        .graphics
        .retain(|d| d.key == Key::DriPrime);
    report.assessment.advice = Some(gsa_advice::advice::assess(&report, false).unwrap());
    let view = crate::ReportView::project(report.clone(), crate::AttemptToken(162)).unwrap();
    let row = view
        .settings
        .iter()
        .find(|s| s.control.as_ref().is_some_and(|c| c.name == "DRI_PRIME"))
        .unwrap();
    assert!(
        row.card_summary(false)
            .value
            .unwrap()
            .contains("Radeon Fixture GPU")
    );
    assert!(row.matches_search("DRI_PRIME Radeon", false));
    for (key, value) in [
        (Key::DriPrime, "1!"),
        (Key::Vkd3dDevice, "1"),
        (Key::DriPrime, "pci-0000_02_00_0"),
        (Key::MesaDevice, "list"),
    ] {
        assert!(pci_target(&report, key, value).is_none());
    }
    let gpu = report.system.gpus[0].clone();
    report.system.gpus.push(gpu);
    let target = pci_target(&report, Key::DriPrime, "1002:744c!").unwrap();
    assert_eq!(target.matches, 2);
    assert!(target.label.contains("does not identify one card"));
}

#[test]
fn literals_are_closed_and_do_not_retain_paths_commands_or_private_names() {
    for (key, values) in [
        (
            Key::DriPrime,
            vec!["1", "1!", "pci-0000_03_00_0!", "1002:744c!"],
        ),
        (Key::MesaDevice, vec!["list", "8086:1234", "10de:2c02!"]),
        (Key::NvidiaOrder, vec!["NVIDIA_only", "non_NVIDIA_only"]),
        (Key::MesaCache, vec!["true", "false"]),
        (Key::Vkd3dDevice, vec!["0", "255"]),
        (
            Key::DxvkFilterDeviceName,
            vec!["NVIDIA GeForce RTX 4090", "AMD Radeon RX 7900 XTX"],
        ),
    ] {
        for value in values {
            assert_eq!(literal(key, value).as_deref(), Some(value));
        }
    }
    for key in Key::ALL
        .iter()
        .filter(|key| !key.private_path() && **key != Key::DxvkFilterDeviceName)
    {
        for value in [
            "/home/PRIVATE",
            "$(touch SECRET)",
            "private-token",
            "true\n",
            "true=1",
            "1!!",
            "256",
            "pci-0000_03_ff_0",
            "pci-0000_03_00_9",
        ] {
            assert!(literal(*key, value).is_none(), "{key:?}: {value}");
        }
    }
    for bad_name in [
        "",
        "/home/PRIVATE",
        "$(touch SECRET)",
        "true\nnext",
        "true=1",
        "1!!",
    ] {
        assert!(
            literal(Key::DxvkFilterDeviceName, bad_name).is_none(),
            "DxvkFilterDeviceName: {bad_name}"
        );
    }
    assert!(literal(Key::DxvkFilterDeviceName, &"A".repeat(65)).is_none());
    for (raw, expected) in [
        ("1", "true"),
        ("true", "true"),
        ("TRUE", "true"),
        ("yes", "true"),
        ("Yes", "true"),
        ("0", "false"),
        ("false", "false"),
        ("FALSE", "false"),
        ("no", "false"),
        ("No", "false"),
    ] {
        assert_eq!(literal(Key::MesaCache, raw).as_deref(), Some(expected));
        assert_eq!(literal(Key::Software, raw).as_deref(), Some(expected));
    }
    assert!(literal(Key::NvidiaOffload, "true").is_none());
    assert!(literal(Key::MesaDevice, "list!").is_none());
    let mut layers = vec![];
    record(
        &mut layers,
        "MESA_SHADER_CACHE_DISABLE",
        "/home/PRIVATE",
        "steam.launch_options",
        Selection::Configured,
    );
    record(
        &mut layers,
        "SECRET_KEY",
        "SECRET",
        "steam.launch_options",
        Selection::Configured,
    );
    let text = serde_json::to_string(&layers).unwrap();
    assert_eq!(layers.len(), 1);
    assert!(!text.contains("PRIVATE") && !text.contains("SECRET"));
}

#[test]
fn precedence_disabled_sources_and_bad_values_are_distinguished() {
    let mut report = example();
    let view = settings(&report)
        .into_iter()
        .find(|s| s.key == Key::MesaCache)
        .unwrap();
    assert!(view.resolved && view.repeated && view.different);
    assert_eq!(view.value.as_deref(), Some("true"));
    assert_eq!(view.origin, Some(Origin::GoverlayConfig));
    report
        .configuration
        .graphics
        .iter_mut()
        .find(|d| d.key == Key::MesaCache && d.origin == Some(Origin::GoverlayConfig))
        .unwrap()
        .selection = Selection::Disabled;
    let view = settings(&report)
        .into_iter()
        .find(|s| s.key == Key::MesaCache)
        .unwrap();
    assert_eq!(view.value.as_deref(), Some("false"));
    assert!(view.resolved && !view.repeated);
    record(
        &mut report.configuration.graphics,
        Key::MesaCache.name(),
        "PRIVATE",
        "steam.launch_options",
        Selection::Configured,
    );
    let view = settings(&report)
        .into_iter()
        .find(|s| s.key == Key::MesaCache)
        .unwrap();
    assert!(view.value.is_none() && !view.resolved);
    assert!(!view.facts.join("\n").contains("PRIVATE"));
}

#[test]
fn ambiguity_and_interruption_never_resolve_and_absence_never_becomes_a_default() {
    for mode in 0..5 {
        let mut report = example();
        match mode {
            0 => report.launch.chain.status = ChainStatus::Unsupported,
            1 => {
                report
                    .launch
                    .facts
                    .diagnostics
                    .insert(Diagnostic::WrapperEffectsUnverified);
            }
            2 => report.guard.state = GuardState::Aborted,
            3 => {
                for d in &mut report.configuration.graphics {
                    d.selection = Selection::Candidate;
                }
            }
            _ => {
                for d in &mut report.configuration.graphics {
                    d.origin = None;
                }
            }
        }
        assert!(settings(&report).iter().all(|s| !s.resolved));
    }
    let mut report = example();
    report.configuration.graphics.clear();
    assert!(settings(&report).is_empty());
    assert!(
        !serde_json::to_string(&report)
            .unwrap()
            .contains("graphics_configuration")
    );
}

#[test]
fn inventory_matching_is_configuration_only_and_numeric_indices_are_not_guessed() {
    let mut report = example();
    let view = settings(&report)
        .into_iter()
        .find(|s| s.key == Key::DriPrime)
        .unwrap();
    assert!(
        view.facts
            .iter()
            .any(|f| f.contains("Matches AMD Radeon Fixture GPU in the PCI inventory"))
    );
    report.system.gpus.clear();
    let view = settings(&report)
        .into_iter()
        .find(|s| s.key == Key::DriPrime)
        .unwrap();
    assert!(
        view.facts
            .iter()
            .any(|f| f.contains("does not establish Vulkan visibility"))
    );
    report.configuration.graphics[0].value = Some("1".into());
    assert!(
        settings(&report)[0]
            .facts
            .iter()
            .any(|f| f.contains("indices and PCI order are not interchangeable"))
    );
    report.configuration.graphics[0].value = Some("/private/SECRET".into());
    let view = settings(&report).remove(0);
    assert!(view.value.is_none());
    assert!(!view.facts.join("\n").contains("SECRET"));
}

#[test]
fn gpu_cards_name_the_hardware_and_separate_saved_selection_from_use() {
    use gsa_collect::collection::{GpuName, GpuNameSource};
    let mut report = example();
    report.system.gpus.push(Gpu {
        vendor: GpuVendor::Nvidia,
        pci_device: "1234".into(),
        name: Some(GpuName {
            label: "Synthetic [GeForce Fixture]".into(),
            source: GpuNameSource::Hwdata,
        }),
        driver: Some("nvidia".into()),
        driver_version: Some("123.45.6".into()),
    });
    let gpu = inventory(&report).remove(1);
    assert_eq!(gpu.title, "NVIDIA GeForce Fixture");
    assert_eq!(gpu.driver, "Kernel driver: nvidia · 123.45.6");
    let text = gpu.facts.join("\n");
    assert!(text.contains("PCI identifier: 10de:1234"));
    assert!(text.contains("DRI_PRIME=1002:744c!"));
    assert!(text.contains("Game GPU: not established"));
    assert!(text.contains("/usr/share/hwdata/pci.ids"));
    let view = crate::ReportView::project(report.clone(), crate::AttemptToken(91)).unwrap();
    let card = view
        .settings
        .iter()
        .find(|row| row.title == gpu.title)
        .unwrap();
    assert_eq!(card.priority, crate::FindingPriority::None);
    assert!(
        card.card_summary(false)
            .description
            .contains("saved selection")
    );
    assert!(card.matches_search("GeForce 123.45", false));
    assert_eq!(card.detail.facts, gpu.facts);
    let before = gsa_advice::advice::assess(&report, false).unwrap();
    report.system.gpus[1].name.as_mut().unwrap().label = "/home/PRIVATE".into();
    report.system.gpus[1].driver_version = Some("PRIVATE".into());
    report.system.gpus[1].driver = Some("/private/driver".into());
    let gpu = inventory(&report).remove(1);
    assert_eq!(gpu.title, "NVIDIA graphics device (1234)");
    assert!(!gpu.facts.join("\n").contains("PRIVATE"));
    assert_eq!(
        serde_json::to_value(before).unwrap(),
        serde_json::to_value(gsa_advice::advice::assess(&report, false).unwrap()).unwrap()
    );
    report.configuration.graphics.clear();
    assert!(
        inventory(&report)[0]
            .selection
            .contains("no explicit selection")
    );
}

#[test]
fn truncation_cannot_leave_a_plausible_winner() {
    let mut report = example();
    for _ in 0..129 {
        record(
            &mut report.configuration.graphics,
            "DRI_PRIME",
            "1",
            "steam.launch_options",
            Selection::Configured,
        );
    }
    assert_eq!(report.configuration.graphics.len(), 128);
    assert!(settings(&report).iter().all(|s| !s.resolved));
}

#[test]
fn desktop_and_cli_keep_exact_settings_and_review_on_one_card() {
    use crate::{AttemptToken, FindingPriority, FindingState, ReportView};
    let report = example();
    let text = crate::report_text(&report);
    assert!(text.contains("DRI_PRIME=1002:744c!"));
    assert!(text.contains("goverlay.selected_config: MESA_SHADER_CACHE_DISABLE=true"));
    let view = ReportView::project(report, AttemptToken(89)).unwrap();
    for key in [Key::MesaCache, Key::Software] {
        let rows: Vec<_> = view
            .settings
            .iter()
            .filter(|s| s.control.as_ref().is_some_and(|c| c.name == key.name()))
            .collect();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].state, FindingState::Conditional);
        assert_eq!(
            rows[0].priority,
            if key == Key::Software {
                FindingPriority::High
            } else {
                FindingPriority::Medium
            }
        );
        assert!(rows[0].preview.is_none());
        assert_eq!(
            rows[0].control.as_ref().unwrap().note,
            Some(if key == Key::MesaCache {
                "Different saved values · last assignment shown"
            } else {
                "Software rendering requested for Mesa OpenGL"
            })
        );
        assert_eq!(
            rows[0].control.as_ref().unwrap().value.as_deref(),
            Some("true")
        );
        assert!(rows[0].detail.facts.iter().any(|f| f.contains("false")));
        assert!(
            rows[0]
                .change
                .as_ref()
                .unwrap()
                .steps
                .as_ref()
                .unwrap()
                .undo
                .is_some()
        );
        let summary = rows[0].card_summary(false);
        let action = summary.action.unwrap();
        assert!(action.contains(&format!("{}=false", key.name())));
        assert!(action.contains(if key == Key::Software {
            "Mesa OpenGL"
        } else {
            "Mesa games"
        }));
        assert_eq!(summary.status, "Check before changing");
        assert_eq!(
            rows[0].card_summary(true).action.as_deref(),
            Some(action.as_str())
        );
    }
    let mut report = example();
    report.guard.state = GuardState::Aborted;
    let view = ReportView::project(report, AttemptToken(90)).unwrap();
    for row in view.settings.iter().filter(|s| {
        s.control
            .as_ref()
            .is_some_and(|c| Key::from_name(c.name).is_some())
    }) {
        assert_eq!(row.state, FindingState::Withheld);
        assert!(
            row.change.is_none()
                && row.preview.is_none()
                && row.control.as_ref().unwrap().value.is_none()
        );
    }
}
