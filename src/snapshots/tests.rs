use super::*;
use crate::{
    collection::{
        Area, AutomaticEnvelope, AutomaticReport, AutomaticSchemaVersion, Binary, GameSummary,
        InstallationKind, Instance, IntegrationPolicy, LaunchChain, Launcher, System,
    },
    guard::{GuardState, GuardSummary},
    inspection::{self, FileIdentity, FileReport},
    model::*,
};
use std::{
    collections::BTreeMap,
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    sync::{Arc, Barrier},
};

fn report() -> AutomaticReport {
    let facts = crate::launch::parse("PROTON_USE_WINED3D=0 %command%", &[]);
    let catalog = Catalog::builtin().unwrap();
    let settings = catalog
        .rules
        .iter()
        .map(|r| crate::rules::assess_rule(&facts, &catalog, r))
        .collect();
    let (nvapi, sources) = crate::collection::nvapi::assess(&[], BTreeMap::new()).unwrap();
    AutomaticReport {
        runner_components: Vec::new(),
        runner_app_defaults: None,
        local_protonfixes: Vec::new(),
        runner_capabilities: None,
        anti_cheat_hints: Vec::new(),
        mod_hygiene: None,
        d3d12_crash_evidence: None,
        schema_version: AutomaticSchemaVersion::V2,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor,
        tool_version: crate::VERSION.into(),
        status: AnalysisStatus::Partial,
        game: GameSummary {
            key: "manual-synthetic".into(),
            title: "Synthetic game".into(),
            instance: "manual".into(),
            build: Some("100".into()),
        },
        integration: Instance {
            id: "manual".into(),
            launcher: Launcher::Manual,
            installation: InstallationKind::Manual,
            policy: IntegrationPolicy::Enabled,
            detected: true,
            format: "registration-v1".into(),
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
        facts,
        launch_chain: LaunchChain::default(),
        runner_selection: None,
        execution: None,
        setting_sources: BTreeMap::new(),
        environment_layers: Vec::new(),
        goverlay_profiles: Vec::new(),
        system: System::default(),
        pacing: Vec::new(),
        graphics_configuration: Vec::new(),
        proton_configuration: Vec::new(),
        launcher_configuration: None,
        wrapper_files: Vec::new(),
        session_log: None,
        controllers: None,
        target_fps: None,
        maximum_fps: false,
        configured_tools: BTreeMap::new(),
        cyberpunk: None,
        game_declarations: BTreeMap::new(),
        observations: vec![],
        binaries: vec![],
        nvapi,
        coverage: vec![],
        settings,
        sources,
        knowledge_version: catalog.version,
        knowledge_sha256: Catalog::builtin_hash(),
        advice_context: None,
        advice: None,
    }
}

#[test]
fn explicit_removal_is_scoped_and_preserves_other_captures_and_instance() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let state = temp.path().join("state");
    let store = Store::testing(data.clone(), state.clone());
    let first = store.save_captured(report(), 1000, 2000).unwrap();
    let second = store.save_captured(report(), 3000, 4000).unwrap();
    store.mark(&first.id, UserMark::WorkedWell).unwrap();
    let snapshots = data.join("gamesetupadvisor/snapshots");
    let first_path = snapshots.join(format!("{}.json", first.id));
    let second_path = snapshots.join(format!("{}.json", second.id));
    let instance = fs::read(snapshots.join("local-instance.json")).unwrap();
    let retained = fs::read(&second_path).unwrap();
    assert!(
        store
            .remove(
                &first.id,
                &GameId::try_from("different-game".to_owned()).unwrap()
            )
            .is_err()
    );
    assert!(first_path.exists() && store.mark_for(&first.id).unwrap().is_some());
    assert_eq!(
        store.remove(&first.id, &first.capture.key.game).unwrap(),
        None
    );
    assert!(!first_path.exists());
    assert!(
        !state
            .join("gamesetupadvisor/snapshot-marks")
            .join(format!("{}.json", first.id))
            .exists()
    );
    assert_eq!(fs::read(&second_path).unwrap(), retained);
    assert_eq!(
        fs::read(snapshots.join("local-instance.json")).unwrap(),
        instance
    );
    assert_eq!(store.list(None).unwrap().len(), 1);
    assert!(store.remove(&first.id, &first.capture.key.game).is_err());
    assert_eq!(
        store.remove(&second.id, &second.capture.key.game).unwrap(),
        None
    );
    assert!(store.list(None).unwrap().is_empty());
}

#[test]
fn removal_rejects_corrupt_or_redirected_records_before_deleting() {
    for hostile_mark in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let state = temp.path().join("state");
        let store = Store::testing(data.clone(), state.clone());
        let saved = store.save_captured(report(), 1000, 2000).unwrap();
        store.mark(&saved.id, UserMark::WorkedWell).unwrap();
        let capture = data
            .join("gamesetupadvisor/snapshots")
            .join(format!("{}.json", saved.id));
        let mark = state
            .join("gamesetupadvisor/snapshot-marks")
            .join(format!("{}.json", saved.id));
        let attacked = if hostile_mark { &mark } else { &capture };
        let original = fs::read(attacked).unwrap();
        fs::write(attacked, b"corrupt").unwrap();
        assert!(store.remove(&saved.id, &saved.capture.key.game).is_err());
        assert!(capture.exists() && mark.exists());
        fs::remove_file(attacked).unwrap();
        let outside = temp.path().join("unrelated");
        fs::write(&outside, &original).unwrap();
        fs::set_permissions(&outside, fs::Permissions::from_mode(0o600)).unwrap();
        symlink(&outside, attacked).unwrap();
        assert!(store.remove(&saved.id, &saved.capture.key.game).is_err());
        assert!(capture.exists() && mark.exists());
        assert_eq!(fs::read(&outside).unwrap(), original);
        fs::remove_file(attacked).unwrap();
        fs::hard_link(&outside, attacked).unwrap();
        assert!(store.remove(&saved.id, &saved.capture.key.game).is_err());
        assert!(capture.exists() && mark.exists());
        assert_eq!(fs::read(&outside).unwrap(), original);
    }
}

#[test]
fn goverlay_gamemode_switch_preserves_old_capture_bytes_and_compares_as_configuration() {
    let report = crate::collection::controllers::gamemode::example();
    let current = snapshot(report.clone());
    let bytes = canonical(&current).unwrap();
    let restored: Snapshot = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(canonical(&restored).unwrap(), bytes);
    let mut old_report = report;
    old_report.goverlay_profiles[0].selected.gamemode = None;
    old_report.advice = None;
    let old = snapshot(old_report);
    let old_bytes = canonical(&old).unwrap();
    let restored: Snapshot = serde_json::from_slice(&old_bytes).unwrap();
    assert!(
        restored.capture.report.goverlay_profiles[0]
            .selected
            .gamemode
            .is_none()
    );
    assert_eq!(canonical(&restored).unwrap(), old_bytes);
    assert!(
        compare(&old, &current)
            .unwrap()
            .changes
            .iter()
            .any(|c| { c.field == "goverlay_profiles" && c.area == ChangeArea::Configuration })
    );
    assert!(
        !crate::collection::controllers::gamemode::per_game_switch_on(&restored.capture.report)
    );
}

#[test]
fn controller_policy_evidence_roundtrips_and_old_captures_keep_canonical_bytes() {
    let current = snapshot(crate::collection::controllers::policy_example());
    let bytes = canonical(&current).unwrap();
    let restored: Snapshot = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(canonical(&restored).unwrap(), bytes);
    let mut old_report = current.capture.report.clone();
    let controllers = old_report.controllers.as_mut().unwrap();
    controllers.power = None;
    controllers.falcond = None;
    let old = snapshot(old_report);
    let old_bytes = canonical(&old).unwrap();
    let restored: Snapshot = serde_json::from_slice(&old_bytes).unwrap();
    assert_eq!(canonical(&restored).unwrap(), old_bytes);
    let changes = compare(&old, &current).unwrap();
    assert!(changes.changes.iter().any(|c| c.field == "controllers.power.gamemode" && c.area == ChangeArea::Configuration));
    assert!(
        changes
            .changes
            .iter()
            .any(|c| c.field == "controllers.power.cpu_policies" && c.area == ChangeArea::System)
    );
    assert!(
        changes.changes.iter().any(
            |c| c.field == "controllers.falcond.matches" && c.area == ChangeArea::Configuration
        )
    );
    let derived = reassess(&old).unwrap();
    assert!(
        !derived
            .advice
            .as_ref()
            .unwrap()
            .findings
            .iter()
            .any(|f| matches!(
                f.rule_id.as_str(),
                "cpu.gamemode_power_profile" | "cpu.gamemode_falcond"
            ))
    );
    assert_eq!(canonical(&old).unwrap(), old_bytes);
}

#[test]
fn saved_controller_policy_changes_are_configuration_not_process_observations() {
    let before = crate::collection::controllers::example();
    let mut after = before.clone();
    after.controllers.as_mut().unwrap().ananicy_configs[0].apply_nice = Some(false);
    let changes = compare(&snapshot(before), &snapshot(after)).unwrap();
    assert!(
        changes
            .changes
            .iter()
            .any(|change| change.area == ChangeArea::Configuration
                && change.field == "controllers.ananicy_configs")
    );
}

#[test]
fn matched_game_rules_separate_saved_priority_changes_from_scan_coverage() {
    let before = crate::collection::controllers::overlap_example();
    let captured = snapshot(before.clone());
    let bytes = canonical(&captured).unwrap();
    let restored: Snapshot = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(canonical(&restored).unwrap(), bytes);
    let mut after = before;
    let rules = after
        .controllers
        .as_mut()
        .unwrap()
        .game_rules
        .as_mut()
        .unwrap();
    rules.matches[0].nice = Some(-4);
    rules.rules_issue = Some(crate::collection::CollectionIssue::Limit);
    let changes = compare(&captured, &snapshot(after)).unwrap();
    for (field, area) in [
        ("controllers.game_rules.matches", ChangeArea::Configuration),
        ("controllers.game_rules.rules_issue", ChangeArea::Coverage),
    ] {
        assert!(
            changes
                .changes
                .iter()
                .any(|change| change.field == field && change.area == area)
        );
    }
}

#[test]
fn pci_scan_completeness_is_coverage_not_a_hardware_change() {
    let before = crate::collection::graphics_config::tests::stale_selector_example();
    let mut after = before.clone();
    after.system.pci_inventory.as_mut().unwrap().complete = false;
    let changes = compare(&snapshot(before), &snapshot(after)).unwrap();
    assert!(
        changes.changes.iter().any(|change| {
            change.area == ChangeArea::Coverage && change.field == "pci_inventory"
        })
    );
    assert!(
        changes
            .changes
            .iter()
            .all(|change| change.area != ChangeArea::System)
    );
}

#[test]
fn graphics_declarations_keep_source_order_and_compare_as_configuration() {
    let before = crate::collection::graphics_config::tests::example();
    let mut after = before.clone();
    after.graphics_configuration.swap(1, 2);
    let before = snapshot(before);
    let encoded = canonical(&before).unwrap();
    let restored: Snapshot = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(canonical(&restored).unwrap(), encoded);
    let changes = compare(&before, &snapshot(after)).unwrap();
    assert!(
        changes
            .changes
            .iter()
            .any(|c| c.area == ChangeArea::Configuration && c.field == "graphics_configuration")
    );
}

#[test]
fn gpu_names_preserve_old_capture_bytes_and_do_not_create_hardware_changes() {
    let mut before = crate::collection::graphics_config::tests::example();
    for gpu in &mut before.system.gpus {
        gpu.name = None;
    }
    let before = snapshot(before);
    let encoded = canonical(&before).unwrap();
    let restored: Snapshot = serde_json::from_slice(&encoded).unwrap();
    assert_eq!(canonical(&restored).unwrap(), encoded);
    let mut after = before.capture.report.clone();
    after.system.gpus[0].name = Some(crate::collection::GpuName {
        label: "Updated synthetic name".into(),
        source: crate::collection::GpuNameSource::Hwdata,
    });
    let changes = compare(&before, &snapshot(after)).unwrap();
    assert!(changes.changes.iter().all(|c| c.field != "gpus"));
}

#[test]
fn comparison_goals_and_observed_daemons_are_not_configuration_changes() {
    let before = report();
    let bytes = serde_json::to_vec(&before).unwrap();
    let decoded: AutomaticReport = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(serde_json::to_vec(&decoded).unwrap(), bytes);
    assert!(!String::from_utf8(bytes).unwrap().contains("target_fps"));
    assert!(
        !serde_json::to_string(&decoded)
            .unwrap()
            .contains("maximum_fps")
    );
    let mut after = before.clone();
    after.target_fps = Some(120);
    after.controllers = Some(crate::collection::controllers::Controllers::default());
    // Same configuration collection on both sides; only observation and goal differ.
    let mut before = before;
    before.controllers = after.controllers.clone();
    after
        .controllers
        .as_mut()
        .unwrap()
        .observed
        .push(crate::collection::controllers::Controller::GameMode);
    let changes = compare(&snapshot(before), &snapshot(after)).unwrap();
    assert!(!changes.changes.is_empty());
    assert!(
        changes
            .changes
            .iter()
            .all(|change| change.area == ChangeArea::Coverage)
    );
}

#[test]
fn maximum_goal_roundtrips_and_does_not_count_as_a_setup_change() {
    let mut before = report();
    before.target_fps = Some(120);
    let legacy_bytes = serde_json::to_vec(&before).unwrap();
    let legacy: AutomaticReport = serde_json::from_slice(&legacy_bytes).unwrap();
    assert_eq!(serde_json::to_vec(&legacy).unwrap(), legacy_bytes);
    assert!(!legacy.maximum_fps);
    let mut after = before.clone();
    after.target_fps = None;
    after.maximum_fps = true;
    let captured = snapshot(after);
    let bytes = serde_json::to_vec(&captured).unwrap();
    let decoded: Snapshot = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(serde_json::to_vec(&decoded).unwrap(), bytes);
    let changes = compare(&snapshot(before), &decoded).unwrap();
    assert!(!changes.setup_changed);
    assert!(
        changes
            .changes
            .iter()
            .any(|c| c.field == "user_goal.maximum_fps")
    );
    assert!(
        changes
            .changes
            .iter()
            .all(|c| c.area == ChangeArea::Coverage)
    );
}

#[test]
fn session_log_changes_evidence_coverage_without_changing_setup_or_assessment() {
    let old = report();
    let old_bytes = serde_json::to_vec(&old).unwrap();
    assert!(!String::from_utf8_lossy(&old_bytes).contains("session_log"));
    let mut imported = old.clone();
    imported.session_log = Some(
        crate::collection::session_log::parse(
            include_bytes!("../../tests/fixtures/proton-session.txt"),
            730,
            "a".repeat(64),
            None,
        )
        .unwrap(),
    );
    let captured = snapshot(imported);
    let roundtrip: Snapshot =
        serde_json::from_slice(&serde_json::to_vec(&captured).unwrap()).unwrap();
    roundtrip.validate().unwrap();
    let legacy = snapshot(old);
    let delta = compare(&legacy, &roundtrip).unwrap();
    assert!(!delta.setup_changed && delta.coverage_changed && !delta.knowledge_changed);
    assert_eq!(delta.changes.len(), 1);
    assert_eq!(delta.changes[0].field, "historical_session_log");
    assert_eq!(
        serde_json::to_value(reassess(&legacy).unwrap().settings).unwrap(),
        serde_json::to_value(reassess(&roundtrip).unwrap().settings).unwrap()
    );
}
fn snapshot(report: AutomaticReport) -> Snapshot {
    Snapshot::new(Capture {
        key: ComparisonKey {
            local_instance: Id::try_from("1".repeat(64)).unwrap(),
            game: GameId::try_from(report.game.key.clone()).unwrap(),
            profile: GameId::try_from("automatic".to_owned()).unwrap(),
        },
        started_unix_ms: 1000,
        finished_unix_ms: 2000,
        report,
    })
    .unwrap()
}
fn binary(slot: u32, hash: char) -> Binary {
    Binary {
        area: Area::Game,
        role: "graphics_wrapper".into(),
        result: FileReport {
            slot,
            identity: Some(FileIdentity {
                device: 1,
                inode: slot as u64,
                size: 2048,
                modified_seconds: 1,
                modified_nanoseconds: 0,
                changed_seconds: 1,
                changed_nanoseconds: 0,
            }),
            sha256: Some(
                serde_json::from_value(serde_json::json!(hash.to_string().repeat(64))).unwrap(),
            ),
            evidence: Some(
                inspection::pe::parse(include_bytes!("../../tests/fixtures/pe/pe64.bin")).unwrap(),
            ),
            issue: None,
        },
    }
}

#[test]
fn comparisons_ignore_scan_order_inode_and_timing_but_count_inventory_copies() {
    let mut a = report();
    a.binaries = vec![binary(1, 'a'), binary(2, 'b')];
    let mut b = a.clone();
    b.binaries.reverse();
    for (i, file) in b.binaries.iter_mut().enumerate() {
        file.result.slot = 10 + i as u32;
        file.result.identity.as_mut().unwrap().inode = 90 + i as u64;
    }
    b.guard.maximum_scan_ms = 50;
    assert!(
        compare(&snapshot(a.clone()), &snapshot(b.clone()))
            .unwrap()
            .changes
            .is_empty()
    );
    b.binaries.push(binary(3, 'a'));
    let difference = compare(&snapshot(a), &snapshot(b)).unwrap();
    assert_eq!(difference.changes.len(), 1);
    assert_eq!(difference.changes[0].area, ChangeArea::Components);
    assert_eq!(difference.changes[0].after.as_ref().unwrap()["copies"], 2);
}

#[test]
fn comparison_separates_configuration_provenance_knowledge_and_coverage() {
    let a = report();
    let mut b = a.clone();
    b.setting_sources
        .insert(EnvironmentKey::UseWined3d, "steam.launch_options".into());
    let diff = compare(&snapshot(a.clone()), &snapshot(b.clone())).unwrap();
    assert!(diff.setup_changed && !diff.coverage_changed && !diff.knowledge_changed);
    assert!(
        diff.changes
            .iter()
            .any(|c| c.field == "environment.PROTON_USE_WINED3D")
    );
    b = a.clone();
    b.knowledge_version = "next".into();
    let diff = compare(&snapshot(a.clone()), &snapshot(b.clone())).unwrap();
    assert!(!diff.setup_changed && !diff.coverage_changed && diff.knowledge_changed);
    b = a.clone();
    b.status = AnalysisStatus::Aborted;
    b.guard.state = GuardState::Aborted;
    let diff = compare(&snapshot(a.clone()), &snapshot(b)).unwrap();
    assert!(diff.coverage_changed && !diff.setup_changed);
    let mut other = snapshot(a.clone()).capture;
    other.key.local_instance = Id::try_from("2".repeat(64)).unwrap();
    assert!(compare(&snapshot(a), &Snapshot::new(other).unwrap()).is_err());
}

#[test]
fn changed_nvapi_bytes_do_not_appear_as_a_catalog_change() {
    let mut a = report();
    let mut file = binary(1, 'a');
    file.role = "nvapi_component".into();
    a.binaries.push(file);
    let mut b = a.clone();
    b.binaries[0].result.sha256 = binary(1, 'b').result.sha256;
    let diff = compare(&snapshot(a), &snapshot(b)).unwrap();
    assert!(diff.setup_changed && !diff.knowledge_changed);
    assert!(
        diff.changes
            .iter()
            .any(|c| c.area == ChangeArea::Assessment && c.field == "nvapi.identity")
    );
}

#[test]
fn comparison_text_has_a_readable_stable_contract() {
    let a = report();
    let mut b = a.clone();
    b.game.build = Some("101".into());
    let mut diff = compare(&snapshot(a), &snapshot(b)).unwrap();
    diff.before = Id::try_from("a".repeat(64)).unwrap();
    diff.after = Id::try_from("b".repeat(64)).unwrap();
    assert_eq!(
        comparison_text(&diff),
        include_str!("../../tests/golden/snapshot-comparison.txt")
    );
}

#[test]
fn listing_limits_are_explicit_and_orphaned_temporary_files_are_ignored() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let store = Store::testing(data.clone(), temp.path().join("state"));
    store.save(report(), 1000).unwrap();
    let directory = data.join("gamesetupadvisor/snapshots");
    fs::write(directory.join(".pending-interrupted.tmp"), b"incomplete").unwrap();
    assert_eq!(store.list(None).unwrap().len(), 1);
    for i in 0..1024 {
        fs::write(directory.join(format!("{i:064x}.json")), b"{}").unwrap();
    }
    assert!(store.list(None).unwrap_err().contains("listing limit"));
}

#[test]
fn offline_reassessment_uses_current_catalog_and_keeps_original_evidence_and_drafts() {
    let mut old = report();
    old.knowledge_version = "old".into();
    old.settings.clear();
    old.status = AnalysisStatus::Aborted;
    old.guard.state = GuardState::Aborted;
    let old = snapshot(old);
    let before = canonical(&old).unwrap();
    let assessed = reassess(&old).unwrap();
    assert_eq!(assessed.captured_status, AnalysisStatus::Aborted);
    assert_eq!(
        assessed.knowledge_version,
        Catalog::builtin().unwrap().version
    );
    assert_eq!(assessed.settings.len(), 4);
    assert!(
        assessed
            .settings
            .iter()
            .all(|s| s.recommendation == Recommendation::InsufficientBasis)
    );
    assert_eq!(canonical(&old).unwrap(), before);
}

#[test]
fn native_scope_is_preserved_in_text_comparison_and_offline_reassessment() {
    let old = report();
    let mut native = old.clone();
    native.execution = Some(crate::collection::Execution {
        platform: crate::collection::LaunchPlatform::NativeLinux,
        compatibility: crate::collection::CompatibilityKind::SteamLinuxRuntime,
        source: Some("steam.app_default".into()),
        steam_runtime: Some(crate::collection::RuntimeSelection {
            runtime: crate::collection::SteamRuntime::Sniper,
            source: "steam.app_default".into(),
            installation_found: true,
        }),
    });
    native.settings.clear();
    native.nvapi.features.clear();
    let current = snapshot(native);
    let bytes = canonical(&current).unwrap();
    let text = super::text(&current);
    assert!(text.contains("Launcher-selected platform: native linux"));
    assert!(text.contains("Steam Linux Runtime 3.0 (sniper)"));
    assert!(text.contains("ELF executables and game entry scripts are not inspected"));
    assert!(
        !text.contains("Runner metadata:")
            && !text.contains("winevulkan")
            && !text.contains("adds Opacity Micromaps")
    );
    let assessed = reassess(&current).unwrap();
    jsonschema::validator_for(&serde_json::to_value(schema()).unwrap())
        .unwrap()
        .validate(&serde_json::to_value(&current).unwrap())
        .unwrap();
    jsonschema::validator_for(&serde_json::to_value(reassessment_schema()).unwrap())
        .unwrap()
        .validate(&serde_json::to_value(&assessed).unwrap())
        .unwrap();
    assert!(assessed.settings.is_empty() && assessed.nvapi.features.is_empty());
    assert_eq!(
        assessed.execution.unwrap().platform,
        crate::collection::LaunchPlatform::NativeLinux
    );
    assert_eq!(canonical(&current).unwrap(), bytes);
    let comparison = compare(&snapshot(old), &current).unwrap();
    assert!(comparison.setup_changed && !comparison.knowledge_changed);
    assert!(
        comparison
            .changes
            .iter()
            .any(|c| c.area == ChangeArea::Assessment && c.field == "nvapi.context")
    );
}

#[test]
fn earlier_v2_captures_without_platform_metadata_keep_their_hash_and_unknown_scope() {
    let legacy = snapshot(report());
    let bytes = canonical(&legacy).unwrap();
    assert!(!String::from_utf8_lossy(&bytes).contains("\"execution\""));
    assert!(!String::from_utf8_lossy(&bytes).contains("\"resolution\""));
    assert!(!String::from_utf8_lossy(&bytes).contains("\"gamescope\""));
    assert!(!String::from_utf8_lossy(&bytes).contains("\"pacing\""));
    assert!(!String::from_utf8_lossy(&bytes).contains("\"runner_components\""));
    let loaded: Snapshot = serde_json::from_slice(&bytes).unwrap();
    loaded.validate().unwrap();
    assert_eq!(canonical(&loaded).unwrap(), bytes);
    assert!(loaded.capture.report.execution.is_none());
    assert!(loaded.capture.report.launch_chain.gamescope.is_empty());
    assert!(loaded.capture.report.pacing.is_empty());
    assert!(loaded.capture.report.runner_components.is_empty());
    assert!(loaded.capture.report.environment_layers.is_empty());
    assert!(loaded.capture.report.goverlay_profiles.is_empty());
    assert!(!String::from_utf8_lossy(&bytes).contains("\"goverlay_profiles\""));
    assert_eq!(reassess(&loaded).unwrap().settings.len(), 4);
    assert!(!reassess(&loaded).unwrap().nvapi.features.is_empty());
}

#[test]
fn pacing_changes_are_configuration_changes_and_round_trip_without_mutation() {
    let old = snapshot(report());
    let mut current = old.capture.report.clone();
    current.pacing = crate::workspace::pacing_example().pacing;
    current.environment_layers = crate::workspace::overlap_example().environment_layers;
    current.goverlay_profiles = crate::workspace::goverlay_profile_example().goverlay_profiles;
    current.runner_components = serde_json::from_value(serde_json::json!([{
        "component":"dxvk", "revision":"0123456789abcdef0123456789abcdef01234567",
        "tag":{"major":3,"minor":1,"patch":1,"commits_after_tag":null}, "checkout":"recorded"
    }]))
    .unwrap();
    let current = snapshot(current);
    let delta = compare(&old, &current).unwrap();
    assert!(delta.setup_changed);
    assert!(
        delta
            .changes
            .iter()
            .any(|c| c.area == ChangeArea::Configuration && c.field == "runner_components")
    );
    assert!(
        delta
            .changes
            .iter()
            .any(|c| c.area == ChangeArea::Configuration && c.field == "goverlay_profiles")
    );
    assert!(
        delta
            .changes
            .iter()
            .any(|c| c.area == ChangeArea::Configuration && c.field == "environment_layers")
    );
    assert!(
        delta
            .changes
            .iter()
            .any(|c| c.area == ChangeArea::Configuration && c.field == "pacing")
    );
    let bytes = canonical(&current).unwrap();
    let loaded: Snapshot = serde_json::from_slice(&bytes).unwrap();
    loaded.validate().unwrap();
    assert_eq!(canonical(&loaded).unwrap(), bytes);
    jsonschema::validator_for(&serde_json::to_value(schema()).unwrap())
        .unwrap()
        .validate(&serde_json::to_value(&loaded).unwrap())
        .unwrap();
}

#[test]
fn rule_resolution_reassesses_legacy_evidence_without_rewriting_or_changing_setup() {
    let legacy = snapshot(report());
    let bytes = canonical(&legacy).unwrap();
    let derived = reassess(&legacy).unwrap();
    assert!(derived.settings.iter().all(|s| {
        s.resolution.as_ref().is_some_and(|r| {
            r.outcome
                == if s.review_status == ReviewStatus::Draft {
                    ResolutionOutcome::NotActionable
                } else {
                    ResolutionOutcome::Unresolved
                }
                && r.policy_version == SchemaVersion::V1
        })
    }));
    let mut current = legacy.capture.report.clone();
    current.settings = derived.settings;
    let current = snapshot(current);
    let comparison = compare(&legacy, &current).unwrap();
    assert!(
        !comparison.setup_changed && !comparison.knowledge_changed && !comparison.coverage_changed
    );
    assert!(!comparison.changes.is_empty());
    assert!(
        comparison
            .changes
            .iter()
            .all(|change| change.area == ChangeArea::Assessment)
    );
    assert_eq!(canonical(&legacy).unwrap(), bytes);
    let roundtrip: Snapshot = serde_json::from_slice(&canonical(&current).unwrap()).unwrap();
    assert_eq!(canonical(&roundtrip).unwrap(), canonical(&current).unwrap());
    jsonschema::validator_for(&serde_json::to_value(schema()).unwrap())
        .unwrap()
        .validate(&serde_json::to_value(&current).unwrap())
        .unwrap();
}

#[test]
fn withdrawn_advice_is_removed_by_reassessment_without_rewriting_historical_results() {
    let catalog = Catalog::builtin().unwrap();
    let reference = &catalog.runner_artifacts[0];
    let mut capture = report();
    capture.facts.diagnostics.clear();
    capture.facts.environment.clear();
    capture.guard.state = GuardState::Completed;
    capture.facts.runner_script = Some(ComponentIdentity {
        family: ComponentFamily::CachyosProton,
        revision: Some(reference.runner_revision.clone()),
        origin: Origin::RunnerMetadata,
        ..Default::default()
    });
    capture.facts.bundled_low_latency = Some(ComponentIdentity {
        family: ComponentFamily::Vkd3dLowLatency,
        revision: Some(reference.component_revision.clone()),
        origin: Origin::BinaryInspection,
        ..Default::default()
    });
    capture.facts.features.saved_frame_generation_enabled = Some(Fact {
        value: Some(true),
        origin: Origin::GameConfig,
        kind: FactKind::Configured,
    });
    // Reconstruct a recorded v1 outcome. This is historical data, never a
    // current catalog approval or a claim of successful gameplay verification.
    capture.knowledge_version = "0.2.0".into();
    capture.settings = crate::rules::assess_settings(&capture.facts, &catalog);
    let old = capture
        .settings
        .iter_mut()
        .find(|s| s.rule_id.ends_with(".saved_frame_generation"))
        .unwrap();
    old.rule_version = 1;
    old.prerequisites = vec![
        Requirement::PinnedRunnerScript,
        Requirement::PinnedComponent,
        Requirement::SavedFrameGeneration,
    ];
    old.review = Some(Review {
        reviewer: "historical-fixture-only".into(),
        date: "2026-11-01".into(),
        source_revisions: catalog
            .sources
            .iter()
            .filter(|s| old.sources.contains(&s.id))
            .map(|s| {
                (
                    s.id.clone(),
                    crate::versions::Revision::try_from(s.revision.clone()).unwrap(),
                )
            })
            .collect(),
        frame_generation_variants: vec![],
    });
    old.recommendation = Recommendation::KeepDefault;
    old.review_status = ReviewStatus::SourceVerified;
    old.reasons = vec![Reason::SavedFrameGenerationExcludesLowLatency];
    old.assessment = Assessment::Suitable;
    old.availability = Availability::Available;
    old.documented_default = Some(SettingValue::Boolean(false));
    old.resolution = None;
    let stored = snapshot(capture.clone());
    let bytes = canonical(&stored).unwrap();
    let derived = reassess(&stored).unwrap();
    assert_eq!(
        derived
            .settings
            .iter()
            .filter(|s| s.recommendation != Recommendation::InsufficientBasis)
            .count(),
        0
    );
    let current = derived
        .settings
        .iter()
        .find(|s| s.rule_id.ends_with(".saved_frame_generation"))
        .unwrap();
    assert_eq!(current.review_status, ReviewStatus::Draft);
    assert_eq!(current.rule_version, 2);
    assert_eq!(current.reasons, [Reason::RuleUnreviewed]);
    assert_eq!(canonical(&stored).unwrap(), bytes);
    let restored: Snapshot = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(canonical(&restored).unwrap(), bytes);
    capture.guard.state = GuardState::Aborted;
    capture.status = AnalysisStatus::Aborted;
    let stopped = reassess(&snapshot(capture)).unwrap();
    assert!(
        stopped
            .settings
            .iter()
            .all(|s| s.recommendation == Recommendation::InsufficientBasis)
    );
}

#[test]
fn immutable_storage_separates_marks_and_readonly_commands_create_nothing() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let state = temp.path().join("state");
    let store = Store::testing(data.clone(), state.clone());
    assert!(store.list(None).unwrap().is_empty());
    assert!(!data.exists() && !state.exists());
    let a = store.save(report(), 1000).unwrap();
    let path = data.join(format!("gamesetupadvisor/snapshots/{}.json", a.id));
    let before = fs::read(&path).unwrap();
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(store.load(&a.id).unwrap().id, a.id);
    let mark = store.mark(&a.id, UserMark::WorkedWell).unwrap();
    assert_eq!(mark.value, UserMark::WorkedWell);
    assert_eq!(
        store.list(None).unwrap()[0].mark.as_ref().unwrap().value,
        UserMark::WorkedWell
    );
    assert_eq!(
        store.mark(&a.id, UserMark::Unmarked).unwrap().value,
        UserMark::Unmarked
    );
    assert_eq!(fs::read(&path).unwrap(), before);
    assert!(
        state
            .join(format!("gamesetupadvisor/snapshot-marks/{}.json", a.id))
            .is_file()
    );
    let mut next = report();
    next.game.build = Some("101".into());
    let b = store.save(next, 1000).unwrap();
    assert_eq!(a.capture.key, b.capture.key);
    assert_ne!(a.id, b.id);
    assert_eq!(store.list(None).unwrap().len(), 2);
    assert!(
        store
            .list(Some(&GameId::try_from("other".to_owned()).unwrap()))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn stored_corruption_schema_mismatch_and_unsafe_files_are_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let store = Store::testing(data.clone(), temp.path().join("state"));
    let a = store.save(report(), 1000).unwrap();
    let path = data.join(format!("gamesetupadvisor/snapshots/{}.json", a.id));
    let original = fs::read(&path).unwrap();
    let mut changed: serde_json::Value = serde_json::from_slice(&original).unwrap();
    changed["capture"]["report"]["game"]["build"] = "changed".into();
    fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
    assert!(store.load(&a.id).unwrap_err().contains("hash mismatch"));
    for (field, version) in [("schema_version", "v999"), ("schema_version", "v0")] {
        let mut changed: serde_json::Value = serde_json::from_slice(&original).unwrap();
        changed[field] = version.into();
        fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
        assert!(
            store
                .load(&a.id)
                .unwrap_err()
                .contains("unsupported schema")
        );
    }
    let mut changed: serde_json::Value = serde_json::from_slice(&original).unwrap();
    changed["capture"]["report"]["schema_version"] = "v1".into();
    fs::write(&path, serde_json::to_vec(&changed).unwrap()).unwrap();
    assert!(store.load(&a.id).unwrap_err().contains("automatic v2"));
    fs::write(&path, &original).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(store.load(&a.id).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let outside = temp.path().join("outside");
    fs::rename(&path, &outside).unwrap();
    symlink(&outside, &path).unwrap();
    assert!(store.load(&a.id).is_err());
    fs::remove_file(&path).unwrap();
    fs::hard_link(&outside, &path).unwrap();
    assert!(store.load(&a.id).is_err());
    fs::remove_file(&path).unwrap();
    fs::rename(&outside, &path).unwrap();
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(4 * 1024 * 1024 + 1)
        .unwrap();
    assert!(store.load(&a.id).is_err());
    assert!(Id::try_from("../escape".to_owned()).is_err());
}

#[test]
fn symlinked_history_directories_cannot_redirect_writes() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("data");
    let outside = temp.path().join("outside");
    fs::create_dir(&data).unwrap();
    fs::create_dir(&outside).unwrap();
    symlink(&outside, data.join("gamesetupadvisor")).unwrap();
    let store = Store::testing(data, temp.path().join("state"));
    assert!(store.save(report(), 1000).is_err());
    assert_eq!(fs::read_dir(&outside).unwrap().count(), 0);
}

#[test]
fn concurrent_saves_share_one_instance_id_and_publish_only_complete_snapshots() {
    let temp = tempfile::tempdir().unwrap();
    let barrier = Arc::new(Barrier::new(8));
    let threads: Vec<_> = (0..8)
        .map(|i| {
            let data = temp.path().join("data");
            let state = temp.path().join("state");
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let mut r = report();
                r.game.build = Some(i.to_string());
                barrier.wait();
                Store::testing(data, state).save(r, 1000).unwrap()
            })
        })
        .collect();
    let snapshots: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert!(
        snapshots
            .iter()
            .all(|s| s.capture.key == snapshots[0].capture.key)
    );
    let store = Store::testing(temp.path().join("data"), temp.path().join("state"));
    assert_eq!(store.list(None).unwrap().len(), 8);
    for snapshot in snapshots {
        store.load(&snapshot.id).unwrap();
    }
}

#[test]
fn snapshot_comparison_and_reassessment_validate_against_their_schemas() {
    let a = snapshot(report());
    let b = snapshot(report());
    for (schema, document) in [
        (schema(), serde_json::to_value(&a).unwrap()),
        (
            comparison_schema(),
            serde_json::to_value(compare(&a, &b).unwrap()).unwrap(),
        ),
        (
            reassessment_schema(),
            serde_json::to_value(reassess(&a).unwrap()).unwrap(),
        ),
    ] {
        jsonschema::validator_for(&serde_json::to_value(schema).unwrap())
            .unwrap()
            .validate(&document)
            .unwrap();
    }
}
