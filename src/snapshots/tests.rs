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
        },
        facts,
        launch_chain: LaunchChain::default(),
        runner_selection: None,
        execution: None,
        setting_sources: BTreeMap::new(),
        system: System::default(),
        configured_tools: BTreeMap::new(),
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
    let loaded: Snapshot = serde_json::from_slice(&bytes).unwrap();
    loaded.validate().unwrap();
    assert_eq!(canonical(&loaded).unwrap(), bytes);
    assert!(loaded.capture.report.execution.is_none());
    assert_eq!(reassess(&loaded).unwrap().settings.len(), 4);
    assert!(!reassess(&loaded).unwrap().nvapi.features.is_empty());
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
