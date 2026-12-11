use serde_json::Value;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    process::{Command, Output},
};
use tempfile::TempDir;
#[path = "../../../tests/support/mod.rs"]
mod support;

const BINARIES: [&str; 2] = [
    env!("CARGO_BIN_EXE_gamesetupadvisor"),
    env!("CARGO_BIN_EXE_gsadvisor"),
];

#[test]
fn both_entry_points_identify_the_same_project_and_license() {
    let outputs: Vec<_> = BINARIES
        .iter()
        .map(|binary| {
            let output = Command::new(binary).arg("--version").output().unwrap();
            assert!(output.status.success());
            assert!(output.stderr.is_empty());
            let text = String::from_utf8(output.stdout).unwrap();
            assert!(text.starts_with("GameSetupAdvisor "));
            assert!(text.contains("License: MIT"));
            assert!(text.contains("not affiliated with"));
            text
        })
        .collect();
    assert_eq!(outputs[0], outputs[1]);
}

#[test]
fn missing_registration_is_a_usage_error_not_a_successful_report() {
    for binary in BINARIES {
        let sandbox = TempDir::new().unwrap();
        let output = run(binary, &sandbox, &["check", "synthetic-game", "--json"]);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}

fn run(binary: &str, sandbox: &TempDir, args: &[&str]) -> Output {
    Command::new(binary)
        .args(args)
        .env_clear()
        .env("HOME", sandbox.path().join("home"))
        .env("XDG_CONFIG_HOME", sandbox.path().join("config"))
        .env("PATH", "")
        .current_dir(sandbox.path())
        .output()
        .unwrap()
}

fn register(binary: &str, sandbox: &TempDir) {
    let input = support::input();
    let mut args = vec![
        "register",
        &input.id,
        "--path",
        &input.path,
        "--launch-options",
        &input.launch_options,
    ];
    for value in &input.environment {
        args.extend(["--env", value]);
    }
    let output = run(binary, sandbox, &args);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn registration_path(sandbox: &TempDir) -> std::path::PathBuf {
    sandbox
        .path()
        .join("config/gamesetupadvisor/registrations/synthetic-game.default.json")
}

#[test]
fn both_commands_complete_the_registration_to_report_chain() {
    for binary in BINARIES {
        let sandbox = TempDir::new().unwrap();
        register(binary, &sandbox);
        let path = registration_path(&sandbox);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        assert_eq!(
            fs::metadata(path.parent().unwrap())
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o700
        );
        let before = fs::read(&path).unwrap();
        let list = run(binary, &sandbox, &["list", "--json"]);
        assert_eq!(
            serde_json::from_slice::<Value>(&list.stdout).unwrap(),
            serde_json::json!([{"game_id":"synthetic-game", "profile_id":"default"}])
        );
        let json = run(binary, &sandbox, &["check", "synthetic-game", "--json"]);
        assert_eq!(json.status.code(), Some(3));
        assert!(json.stderr.is_empty());
        assert_eq!(
            json.stdout,
            gamesetupadvisor::reports::json(&support::report())
                .unwrap()
                .as_bytes()
        );
        assert_eq!(
            json.stdout,
            run(binary, &sandbox, &["check", "synthetic-game", "--json"]).stdout
        );
        let text = run(binary, &sandbox, &["check", "synthetic-game"]);
        assert_eq!(text.status.code(), Some(3));
        assert_eq!(
            text.stdout,
            gamesetupadvisor::reports::text(&support::report()).as_bytes()
        );
        assert_eq!(fs::read(path).unwrap(), before);
    }
}

#[test]
fn commands_do_not_inspect_or_modify_target_and_do_not_execute_shell() {
    let sandbox = TempDir::new().unwrap();
    let game = sandbox.path().join("game");
    fs::create_dir(&game).unwrap();
    fs::write(game.join("sentinel"), b"do not change").unwrap();
    fs::set_permissions(&game, fs::Permissions::from_mode(0o000)).unwrap();
    let output = run(
        BINARIES[0],
        &sandbox,
        &[
            "register",
            "private",
            "--path",
            game.to_str().unwrap(),
            "--env",
            "API_TOKEN=invented-sensitive-token",
            "--launch-options",
            "$(touch EXECUTED) %command%",
        ],
    );
    assert_eq!(output.status.code(), Some(0));
    let report = run(BINARIES[0], &sandbox, &["check", "private", "--json"]);
    assert_eq!(report.status.code(), Some(3));
    let public = String::from_utf8(report.stdout).unwrap();
    for secret in [
        "invented-sensitive-token",
        "API_TOKEN",
        game.to_str().unwrap(),
        "EXECUTED",
    ] {
        assert!(!public.contains(secret));
    }
    let stored = fs::read_to_string(
        sandbox
            .path()
            .join("config/gamesetupadvisor/registrations/private.default.json"),
    )
    .unwrap();
    assert!(!stored.contains("invented-sensitive-token"));
    assert!(!stored.contains("EXECUTED"));
    assert!(!sandbox.path().join("EXECUTED").exists());
    fs::set_permissions(&game, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(fs::read(game.join("sentinel")).unwrap(), b"do not change");
    assert_eq!(fs::read_dir(&game).unwrap().count(), 1);
}

#[test]
fn registrations_are_create_only_and_reject_corruption_future_schemas_and_symlinks() {
    let sandbox = TempDir::new().unwrap();
    register(BINARIES[0], &sandbox);
    let path = registration_path(&sandbox);
    let original = fs::read(&path).unwrap();
    let duplicate = run(
        BINARIES[0],
        &sandbox,
        &["register", "synthetic-game", "--path", "/other"],
    );
    assert_eq!(duplicate.status.code(), Some(2));
    assert_eq!(fs::read(&path).unwrap(), original);
    let mut data: Value = serde_json::from_slice(&original).unwrap();
    data["schema_version"] = "v999".into();
    fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
    let result = run(
        BINARIES[0],
        &sandbox,
        &["check", "synthetic-game", "--json"],
    );
    assert_eq!(result.status.code(), Some(2));
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("unsupported schema"));
    fs::write(&path, b"{\"private-token\": corrupt}").unwrap();
    let result = run(
        BINARIES[0],
        &sandbox,
        &["check", "synthetic-game", "--json"],
    );
    assert_eq!(result.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&result.stderr).contains("private-token"));
    fs::remove_file(&path).unwrap();
    let target = sandbox.path().join("outside.json");
    fs::write(&target, original).unwrap();
    symlink(&target, &path).unwrap();
    assert_eq!(
        run(BINARIES[0], &sandbox, &["check", "synthetic-game"])
            .status
            .code(),
        Some(2)
    );
}

#[test]
fn symlinked_app_directories_do_not_redirect_writes() {
    let sandbox = TempDir::new().unwrap();
    fs::create_dir(sandbox.path().join("config")).unwrap();
    let outside = sandbox.path().join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, sandbox.path().join("config/gamesetupadvisor")).unwrap();
    let result = run(
        BINARIES[0],
        &sandbox,
        &["register", "test", "--path", "/synthetic/game"],
    );
    assert_eq!(result.status.code(), Some(2));
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
}

#[test]
fn multiple_profiles_keep_separate_inputs_and_deterministic_listing() {
    let sandbox = TempDir::new().unwrap();
    register(BINARIES[0], &sandbox);
    let result = run(
        BINARIES[0],
        &sandbox,
        &[
            "register",
            "synthetic-game",
            "--profile",
            "alternate",
            "--path",
            "/synthetic/library/game",
            "--env",
            "PROTON_USE_WINED3D=1",
        ],
    );
    assert_eq!(result.status.code(), Some(0));
    let list = run(BINARIES[1], &sandbox, &["list", "--json"]);
    let ids: Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(ids[0]["profile_id"], "alternate");
    assert_eq!(ids[1]["profile_id"], "default");
    let alternate = run(
        BINARIES[1],
        &sandbox,
        &[
            "check",
            "synthetic-game",
            "--profile",
            "alternate",
            "--json",
        ],
    );
    assert_eq!(alternate.status.code(), Some(3));
    let report: Value = serde_json::from_slice(&alternate.stdout).unwrap();
    assert_eq!(report["profile_id"], "alternate");
    assert_eq!(report["settings"][0]["configured"]["value"]["value"], true);
}

#[test]
fn snapshot_show_redacts_crafted_runner_selection_name_and_system_kernel() {
    use gamesetupadvisor::{
        collection::*,
        model::*,
        snapshots::{Capture, ComparisonKey, Id, Snapshot},
    };
    use std::collections::BTreeMap;

    let sandbox = TempDir::new().unwrap();
    let data_home = sandbox.path().join("data");
    let snap_dir = data_home.join("gamesetupadvisor/snapshots");
    fs::create_dir_all(&snap_dir).unwrap();
    fs::set_permissions(
        data_home.join("gamesetupadvisor"),
        fs::Permissions::from_mode(0o700),
    )
    .unwrap();
    fs::set_permissions(&snap_dir, fs::Permissions::from_mode(0o700)).unwrap();

    let nvapi = NvapiReport {
        catalog_version: "0.2.1".into(),
        catalog_sha256: "0".repeat(64),
        reference_release: "0.7.1".into(),
        copies: vec![],
        declarations: BTreeMap::new(),
        features: vec![],
        effective_copy: gamesetupadvisor::inspection::Unknown::Unknown,
        runtime_use: gamesetupadvisor::inspection::Unknown::Unknown,
        recommendation: Recommendation::InsufficientBasis,
    };
    let sources = vec![];
    let report = AutomaticReport {
        schema_version: AutomaticSchemaVersion::V3,
        envelope: AutomaticEnvelope::AutomaticAssessment,
        tool: Tool::Gamesetupadvisor,
        tool_version: gamesetupadvisor::VERSION.into(),
        status: AnalysisStatus::Partial,
        game: GameSummary {
            key: "steam-native-900000001-0123456789ab".into(),
            title: "Fixture".into(),
            instance: "steam-native".into(),
            build: None,
        },
        integration: Instance {
            id: "steam-native".into(),
            launcher: Launcher::Steam,
            installation: InstallationKind::Native,
            policy: IntegrationPolicy::Auto,
            detected: true,
            format: "fixture".into(),
        },
        level1_while_running: RunningPolicy::Block,
        guard: gamesetupadvisor::guard::GuardSummary {
            state: gamesetupadvisor::guard::GuardState::Completed,
            reason: None,
            transitions: vec![],
            partial_insight_processes: 0,
            poll_ms: 100,
            stale_ms: 250,
            maximum_scan_ms: 1,
            insight: None,
        },
        system: System {
            kernel: Some("6.14.0-/PRIVATE-INSTALL/$API_TOKEN".into()),
            session: Some("/private/session".into()),
            ..Default::default()
        },
        runner: RunnerReport {
            selection: Some(RunnerSelection {
                name: "/home/secretuser/Proton@account/$API_TOKEN/<script>".into(),
                source: "steam.global_mapping".into(),
                installation_found: true,
            }),
            execution: None,
            components: vec![],
            app_defaults: None,
            local_protonfixes: vec![],
            capabilities: None,
        },
        launch: LaunchReport {
            facts: LaunchProfile::default(),
            chain: LaunchChain::default(),
            setting_sources: BTreeMap::new(),
            environment_layers: vec![],
            goverlay_profiles: vec![],
            launcher_configuration: None,
            wrapper_files: vec![],
        },
        configuration: ConfigurationReport {
            graphics: vec![],
            proton: vec![],
            pacing: vec![],
            tools: BTreeMap::new(),
            game_declarations: BTreeMap::new(),
            nvapi,
        },
        inspection: InspectionReport {
            binaries: vec![],
            anti_cheat_hints: vec![],
            mod_hygiene: None,
            d3d12_crash_evidence: None,
            controllers: None,
            session_log: None,
            game_probes: Default::default(),
            goal: ComparisonGoal {
                target_fps: None,
                maximum_fps: false,
            },
        },
        evidence: EvidenceReport {
            observations: vec![],
            coverage: vec![],
        },
        knowledge: KnowledgeReport {
            version: "0.4.0".into(),
            sha256: String::new(),
            sources,
        },
        assessment: AssessmentReport {
            settings: vec![],
            advice_context: None,
            advice: None,
        },
    };

    let snapshot = Snapshot::new(Capture {
        key: ComparisonKey {
            local_instance: Id::try_from("1".repeat(64)).unwrap(),
            game: GameId::try_from("steam-native-900000001-0123456789ab".to_owned()).unwrap(),
            profile: GameId::try_from("automatic".to_owned()).unwrap(),
        },
        started_unix_ms: 1,
        finished_unix_ms: 2,
        report,
    })
    .unwrap();
    let mut snapshot_value = serde_json::to_value(&snapshot).unwrap();
    gamesetupadvisor::snapshots::sort_json_keys(&mut snapshot_value);
    let canonical = serde_json::to_vec(&snapshot_value).unwrap();
    let snap_path = snap_dir.join(format!("{}.json", snapshot.id));
    fs::write(&snap_path, canonical).unwrap();
    fs::set_permissions(&snap_path, fs::Permissions::from_mode(0o600)).unwrap();

    let id_str = snapshot.id.to_string();
    let out = Command::new(BINARIES[1])
        .args(["snapshot", "show", &id_str])
        .env_clear()
        .env("HOME", sandbox.path().join("home"))
        .env("XDG_CONFIG_HOME", sandbox.path().join("config"))
        .env("XDG_DATA_HOME", &data_home)
        .env("PATH", "")
        .current_dir(sandbox.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let txt = String::from_utf8(out.stdout).unwrap();
    for secret in [
        "secretuser",
        "@account",
        "$API_TOKEN",
        "<script>",
        "PRIVATE-INSTALL",
        "/private/session",
    ] {
        assert!(!txt.contains(secret), "leaked `{secret}` in:\n{txt}");
    }
    assert!(txt.contains("Runner selection: This detail is unavailable."));
    assert!(txt.contains("System: kernel unknown; session unknown"));
}

#[test]
fn clap_parse_errors_print_specific_diagnostics_and_exit_code() {
    let sandbox = TempDir::new().unwrap();
    for binary in BINARIES {
        let unknown_flag = run(binary, &sandbox, &["discover", "--bogus-flag"]);
        assert_eq!(unknown_flag.status.code(), Some(2));
        assert!(unknown_flag.stdout.is_empty());
        let stderr = String::from_utf8(unknown_flag.stderr).unwrap();
        assert!(
            stderr.contains("--bogus-flag"),
            "Expected Clap diagnostic mentioning --bogus-flag, got:\n{stderr}"
        );

        let invalid_fps = run(
            binary,
            &sandbox,
            &["analyze", "some-game", "--target-fps", "9999"],
        );
        assert_eq!(invalid_fps.status.code(), Some(2));
        assert!(invalid_fps.stdout.is_empty());
        let fps_stderr = String::from_utf8(invalid_fps.stderr).unwrap();
        assert!(
            fps_stderr.contains("--target-fps") || fps_stderr.contains("9999"),
            "Expected Clap diagnostic for out-of-range --target-fps, got:\n{fps_stderr}"
        );

        let help = run(binary, &sandbox, &["--help"]);
        assert_eq!(help.status.code(), Some(0));
        assert!(help.stderr.is_empty());
        assert!(!help.stdout.is_empty());
    }
}

#[test]
fn both_cli_binaries_reject_retired_worker_flag() {
    let flag = gamesetupadvisor::inspection::worker::WORKER_FLAG;
    let pid = std::process::id().to_string();
    let sandbox = TempDir::new().unwrap();
    for binary in BINARIES {
        let output = run(binary, &sandbox, &[flag, &pid, "1", "0"]);
        assert_eq!(output.status.code(), Some(1), "{binary}");
        assert!(output.stdout.is_empty(), "{binary}");
        assert!(output.stderr.is_empty(), "{binary}");
    }
}
