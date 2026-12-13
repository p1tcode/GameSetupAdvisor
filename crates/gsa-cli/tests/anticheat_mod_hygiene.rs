//! Black-box acceptance and regression tests for R1:
//! Anti-Cheat + leftover mod/proxy DLL detection, read-only collection guarantees,
//! user-triggered remediation (--disable, --quarantine, --restore), redaction,
//! and WorkspaceService / ReportView projections.
mod e2e_common;

use e2e_common::*;
use gamesetupadvisor::{
    collection::AutomaticReport,
    remediation::{
        RemediationAction, RemediationError, RemediationOutcome, inspect_remediation_state,
        remediate, remediate_with_test_guard,
    },
    workspace::{
        AttemptToken, FindingPriority, FindingState, JobEvent, JobRequest, ReportView, SetupArea,
        WorkspaceService,
    },
};
use serde_json::Value;
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::Command,
    time::Duration,
};

fn discover_key_for_prefix(sb: &Sandbox, prefix: &str) -> String {
    let out = sb.run(BIN_ALIAS, &["discover", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", stderr_str(&out));
    let val = parse_json(&out);
    assert_matches_schema("discovery-v1", &val);
    val["games"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|g| {
            let k = g["key"].as_str()?;
            k.starts_with(prefix).then(|| k.to_owned())
        })
        .unwrap_or_else(|| panic!("no discovered game matching prefix `{prefix}` in {val}"))
}

fn run_analyze_json(sb: &Sandbox, key: &str) -> Option<Value> {
    let out = sb.run(BIN_ALIAS, &["analyze", key, "--json"]);
    let val = parse_json(&out);
    assert_matches_schema("automatic-v3", &val);
    if is_host_visibility_blocked(&out, Some(&val)) {
        return None;
    }
    assert_eq!(
        out.status.code(),
        Some(3),
        "analyze failed for {key}: {}",
        stderr_str(&out)
    );
    assert!(out.stderr.is_empty());
    Some(val)
}

fn assert_clean_redaction(sb: &Sandbox, game_dir: &Path, text: &str) {
    let home = sb.home().to_string_lossy().into_owned();
    let root = sb.root().to_string_lossy().into_owned();
    let gdir = game_dir.to_string_lossy().into_owned();
    assert_no_leaks(text, &[&home, &root, &gdir, "PRIVATE-FIXTURE-NAME"]);
}

#[test]
fn eac_steam_conflicted_artifacts_trigger_mod_hygiene_and_redact_paths() {
    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");
    let game_dir = create_steam_game(
        &steam_root,
        900_100_001,
        "EAC Modded Arena",
        "EacModdedArena",
        "%command%",
        None,
    );
    let bin_dir = game_dir.join("Binaries/Win64");
    write_file(
        &bin_dir.join("GameClient.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(
        &game_dir.join("EasyAntiCheat/easyanticheat_x64.dll"),
        build_pe_fixture(64, "kernel32.dll", "CreateFileW", "CreateClientInterface"),
    );
    write_file(&game_dir.join("start_protected_game.exe"), b"MZ");
    // Proxy DLLs, OptiScaler, ASI plugins/scripts, ReShade + shaders, fgmod, and injected upscalers.
    write_file(&bin_dir.join("dxgi.dll"), b"proxy-dxgi");
    write_file(&bin_dir.join("d3d12.dll"), b"proxy-d3d12");
    write_file(&bin_dir.join("OptiScaler.ini"), b"[OptiScaler]\n");
    write_file(&bin_dir.join("OptiScaler.dll"), b"opti");
    write_file(&bin_dir.join("plugins/custom.asi"), b"asi-plugin");
    write_file(&bin_dir.join("scripts/tweaks.asi"), b"asi-script");
    write_file(&bin_dir.join("ReShade.ini"), b"[GENERAL]\n");
    write_file(&bin_dir.join("ReShade64.dll"), b"reshade");
    write_file(&bin_dir.join("reshade-shaders/Shaders/test.fx"), b"fx");
    write_file(&game_dir.join("fgmod.sh"), b"#!/bin/sh\n");
    write_file(&bin_dir.join("amd_fidelityfx_dx12.dll"), b"fsr");
    write_file(&bin_dir.join("libxess.dll"), b"xess");

    let before = fingerprint_tree_with_mtimes(&game_dir);
    let key = discover_key_for_prefix(&sb, "steam-native-900100001-");

    let Some(report) = run_analyze_json(&sb, &key) else {
        return;
    };
    let text_out = sb.run(BIN_MAIN, &["analyze", &key]);
    assert_eq!(text_out.status.code(), Some(3));
    let text = stdout_str(&text_out);

    assert_clean_redaction(&sb, &game_dir, &serde_json::to_string(&report).unwrap());
    assert_clean_redaction(&sb, &game_dir, &text);

    // Strictly read-only detection: no files, dirs, or mtimes changed.
    assert_eq!(fingerprint_tree_with_mtimes(&game_dir), before);

    let hygiene = &report["inspection"]["mod_hygiene"];
    assert_eq!(hygiene["conflict_detected"], true);
    assert_eq!(
        hygiene["anti_cheat_engines"],
        serde_json::json!(["easy_anti_cheat"])
    );
    let artifacts = hygiene["artifacts"].as_array().unwrap();
    let rels: Vec<&str> = artifacts
        .iter()
        .map(|a| a["relative_path"].as_str().unwrap())
        .collect();
    for expected in [
        "fgmod.sh",
        "Binaries/Win64/dxgi.dll",
        "Binaries/Win64/d3d12.dll",
        "Binaries/Win64/OptiScaler.ini",
        "Binaries/Win64/OptiScaler.dll",
        "Binaries/Win64/plugins/custom.asi",
        "Binaries/Win64/scripts/tweaks.asi",
        "Binaries/Win64/ReShade.ini",
        "Binaries/Win64/ReShade64.dll",
        "Binaries/Win64/reshade-shaders",
        "Binaries/Win64/amd_fidelityfx_dx12.dll",
        "Binaries/Win64/libxess.dll",
    ] {
        assert!(
            rels.contains(&expected),
            "expected `{expected}` in detected artifacts: {rels:?}"
        );
    }
    assert!(text.contains("Anti-cheat mod conflict detected (Easy Anti-Cheat):"));
    assert!(text.contains("Binaries/Win64/dxgi.dll"));
    assert!(text.contains("gsadvisor remediate"));
}

#[test]
fn battleye_heroic_and_manual_conflicted_fixtures_detect_conflicts() {
    let sb = Sandbox::new();

    // 1. Heroic game with BattlEye + dinput8.dll + ReShade + scripts/*.asi
    let heroic_dir = sb.games_dir().join("HeroicBattlEye");
    create_heroic_game(
        &sb.config_home().join("heroic"),
        "heroic-be-app",
        "Heroic BE Game",
        &heroic_dir,
        "Game/Client.exe",
    );
    write_file(&heroic_dir.join("BattlEye/BEService_x64.exe"), b"MZ");
    write_file(&heroic_dir.join("BattlEye/BEClient_x64.dll"), b"MZ");
    write_file(&heroic_dir.join("Game/dinput8.dll"), b"proxy");
    write_file(&heroic_dir.join("Game/scripts/trainer.asi"), b"asi");

    // 2. Manual game with EAC + winhttp.dll + OptiScaler.ini + fgmod-remover.sh
    let manual_dir = sb.games_dir().join("ManualEac");
    write_file(
        &manual_dir.join("App.exe"),
        build_pe_fixture(
            64,
            "d3d11.dll",
            "D3D11CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(&manual_dir.join("EasyAntiCheat/Settings.json"), b"{}");
    write_file(&manual_dir.join("winhttp.dll"), b"proxy");
    write_file(&manual_dir.join("OptiScaler.ini"), b"[OptiScaler]");
    write_file(&manual_dir.join("fgmod-remover.sh"), b"#!/bin/sh");

    let reg = sb.run(
        BIN_MAIN,
        &[
            "register",
            "manual-eac-game",
            "--path",
            manual_dir.to_str().unwrap(),
        ],
    );
    assert_eq!(reg.status.code(), Some(0), "{}", stderr_str(&reg));

    let heroic_key = discover_key_for_prefix(&sb, "heroic-native-");
    let manual_key = discover_key_for_prefix(&sb, "manual-");

    let before_heroic = fingerprint_tree_with_mtimes(&heroic_dir);
    let before_manual = fingerprint_tree_with_mtimes(&manual_dir);

    if let Some(hr) = run_analyze_json(&sb, &heroic_key) {
        assert_eq!(hr["inspection"]["mod_hygiene"]["conflict_detected"], true);
        assert_eq!(
            hr["inspection"]["mod_hygiene"]["anti_cheat_engines"],
            serde_json::json!(["battl_eye"])
        );
        let rels: Vec<&str> = hr["inspection"]["mod_hygiene"]["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["relative_path"].as_str().unwrap())
            .collect();
        assert!(rels.contains(&"Game/dinput8.dll"));
        assert!(rels.contains(&"Game/scripts/trainer.asi"));
        assert_clean_redaction(&sb, &heroic_dir, &serde_json::to_string(&hr).unwrap());
    }
    assert_eq!(fingerprint_tree_with_mtimes(&heroic_dir), before_heroic);

    if let Some(mr) = run_analyze_json(&sb, &manual_key) {
        assert_eq!(mr["inspection"]["mod_hygiene"]["conflict_detected"], true);
        assert_eq!(
            mr["inspection"]["mod_hygiene"]["anti_cheat_engines"],
            serde_json::json!(["easy_anti_cheat"])
        );
        let rels: Vec<&str> = mr["inspection"]["mod_hygiene"]["artifacts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["relative_path"].as_str().unwrap())
            .collect();
        assert!(rels.contains(&"winhttp.dll"));
        assert!(rels.contains(&"OptiScaler.ini"));
        assert!(rels.contains(&"fgmod-remover.sh"));
        assert_clean_redaction(&sb, &manual_dir, &serde_json::to_string(&mr).unwrap());
    }
    assert_eq!(fingerprint_tree_with_mtimes(&manual_dir), before_manual);
}

#[test]
fn clean_anticheat_games_with_stock_upscalers_and_runtimes_produce_no_mod_hygiene_findings() {
    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");

    // Clean EAC game shipping stock libxess.dll, amd_fidelityfx_dx12.dll, dbghelp.dll, xinput1_3.dll,
    // plus an orphaned reshade-shaders dir (no ReShade DLL/INI).
    let eac_dir = create_steam_game(
        &steam_root,
        900_100_002,
        "Clean EAC Title",
        "CleanEacTitle",
        "%command%",
        None,
    );
    write_file(
        &eac_dir.join("Game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(&eac_dir.join("EasyAntiCheat/easyanticheat_eos.so"), b"eac");
    write_file(&eac_dir.join("libxess.dll"), b"stock-xess");
    write_file(&eac_dir.join("amd_fidelityfx_dx12.dll"), b"stock-fsr");
    write_file(&eac_dir.join("dbghelp.dll"), b"stock-dbghelp");
    write_file(&eac_dir.join("xinput1_3.dll"), b"stock-xinput");
    write_file(&eac_dir.join("reshade-shaders/empty.fx"), b"orphan");

    // Clean BattlEye game in Heroic without any mod files.
    let be_dir = sb.games_dir().join("CleanBattlEye");
    create_heroic_game(
        &sb.config_home().join("heroic"),
        "clean-be-app",
        "Clean BE Title",
        &be_dir,
        "Bin/Game.exe",
    );
    write_file(&be_dir.join("BattlEye/BEClient.dll"), b"MZ");

    let eac_key = discover_key_for_prefix(&sb, "steam-native-900100002-");
    let be_key = discover_key_for_prefix(&sb, "heroic-native-");

    let before_eac = fingerprint_tree_with_mtimes(&eac_dir);
    let before_be = fingerprint_tree_with_mtimes(&be_dir);

    if let Some(report) = run_analyze_json(&sb, &eac_key) {
        assert!(
            report.get("mod_hygiene").is_none(),
            "clean EAC game must omit mod_hygiene: {report}"
        );
        let parsed: AutomaticReport = serde_json::from_value(report).unwrap();
        assert!(parsed.inspection.mod_hygiene.is_none());
        let view = ReportView::project(parsed, AttemptToken(1)).unwrap();
        assert!(view.mod_hygiene().is_none());
        assert!(view.diagnostics.game.mod_conflicts.is_empty());

        let text = stdout_str(&sb.run(BIN_MAIN, &["analyze", &eac_key]));
        assert!(!text.contains("Anti-cheat mod conflict"));
    }
    if let Some(report) = run_analyze_json(&sb, &be_key) {
        assert!(
            report.get("mod_hygiene").is_none(),
            "clean BattlEye game must omit mod_hygiene: {report}"
        );
    }

    assert_eq!(fingerprint_tree_with_mtimes(&eac_dir), before_eac);
    assert_eq!(fingerprint_tree_with_mtimes(&be_dir), before_be);
}

#[test]
fn detection_commands_inspect_and_check_are_strictly_readonly() {
    let sb = Sandbox::new();
    let game_dir = sb.games_dir().join("ReadOnlyCheck");
    write_file(
        &game_dir.join("Game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(&game_dir.join("EasyAntiCheat/eac.bin"), b"eac");
    write_file(&game_dir.join("dxgi.dll"), b"proxy");
    write_file(&game_dir.join("OptiScaler.ini"), b"[OptiScaler]");

    assert_eq!(
        sb.run(
            BIN_MAIN,
            &["register", "ro-check", "--path", game_dir.to_str().unwrap()],
        )
        .status
        .code(),
        Some(0)
    );
    let key = discover_key_for_prefix(&sb, "manual-");
    let before = fingerprint_tree_with_mtimes(&game_dir);

    let _ = sb.run(BIN_ALIAS, &["discover", "--json"]);
    let _ = sb.run(BIN_ALIAS, &["analyze", &key, "--json"]);
    let _ = sb.run(
        BIN_ALIAS,
        &["inspect", "ro-check", "--file", "Game.exe", "--json"],
    );
    let _ = sb.run(BIN_ALIAS, &["check", "ro-check", "--json"]);

    assert_eq!(
        fingerprint_tree_with_mtimes(&game_dir),
        before,
        "detection commands must never create, modify, rename, or delete files or mtimes"
    );
}

#[test]
fn cli_remediate_disable_quarantine_restore_and_safety_checks() {
    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");
    let game_dir = create_steam_game(
        &steam_root,
        900_100_003,
        "Remediate Arena",
        "RemediateArena",
        "%command%",
        None,
    );
    let bin_dir = game_dir.join("Binaries");
    write_file(
        &bin_dir.join("Game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(&game_dir.join("EasyAntiCheat/easyanticheat_x64.dll"), b"MZ");
    write_file(&bin_dir.join("dxgi.dll"), b"dxgi-payload");
    write_file(&bin_dir.join("ReShade.ini"), b"[GENERAL]");
    write_file(&bin_dir.join("ReShade64.dll"), b"reshade-payload");
    write_file(&bin_dir.join("reshade-shaders/shader.fx"), b"fx");
    write_file(&bin_dir.join("plugins/hook.asi"), b"asi-payload");

    let key = discover_key_for_prefix(&sb, "steam-native-900100003-");
    let before_dry = fingerprint_tree_with_mtimes(&game_dir);

    let run_remediate = |binary: &str, args: &[&str], still_unmutated: &dyn Fn() -> bool| {
        let mut attempts = 0;
        loop {
            let out = sb.run(binary, args);
            let transient_guard = out.status.code() == Some(4)
                && stderr_str(&out).contains("could not verify that the target game is stopped");
            if !transient_guard || !still_unmutated() || attempts >= 5 {
                return out;
            }
            attempts += 1;
            std::thread::sleep(Duration::from_millis(25));
        }
    };

    // 1. Dry-run quarantine must not touch filesystem (and fails closed with exit 4 in containers).
    let dry = run_remediate(
        BIN_ALIAS,
        &["remediate", &key, "--quarantine", "--dry-run", "--json"],
        &|| true,
    );
    if dry.status.code() == Some(4) && !require_live_host() {
        assert_eq!(fingerprint_tree_with_mtimes(&game_dir), before_dry);
        assert!(!game_dir.join(".gsa-quarantine").exists());
        let live_err =
            remediate(&game_dir, None, RemediationAction::Quarantine, None, true).unwrap_err();
        assert!(matches!(live_err, RemediationError::GuardBlocked(_)));

        // Still verify full quarantine/disable/restore/inventory roundtrip via test guard seam.
        let dry_res =
            remediate_with_test_guard(&game_dir, None, RemediationAction::Quarantine, None, true)
                .unwrap();
        assert!(dry_res.dry_run);
        assert_eq!(dry_res.processed.len(), 5);
        assert_eq!(fingerprint_tree_with_mtimes(&game_dir), before_dry);

        let dis_outcome = remediate_with_test_guard(
            &game_dir,
            None,
            RemediationAction::Disable,
            Some(&["Binaries/dxgi.dll".into()]),
            false,
        )
        .unwrap();
        assert_eq!(dis_outcome.processed.len(), 1);
        assert!(bin_dir.join("dxgi.dll.disabled").is_file());

        let quar_outcome =
            remediate_with_test_guard(&game_dir, None, RemediationAction::Quarantine, None, false)
                .unwrap();
        assert_eq!(quar_outcome.processed.len(), 4);
        let inv = inspect_remediation_state(&game_dir).unwrap();
        assert_eq!(inv.quarantined_files.len(), 4);
        assert_eq!(inv.disabled_files, vec!["Binaries/dxgi.dll.disabled"]);

        write_file(&bin_dir.join("ReShade.ini"), b"fresh-user-ini");
        let res_outcome =
            remediate_with_test_guard(&game_dir, None, RemediationAction::Restore, None, false)
                .unwrap();
        assert_eq!(res_outcome.skipped.len(), 1);
        assert_eq!(res_outcome.processed.len(), 4);
        assert_eq!(fs::read(bin_dir.join("dxgi.dll")).unwrap(), b"dxgi-payload");
        return;
    }

    assert_eq!(dry.status.code(), Some(0), "{}", stderr_str(&dry));
    let dry_outcome: RemediationOutcome = serde_json::from_slice(&dry.stdout).unwrap();
    assert!(dry_outcome.dry_run);
    assert_eq!(dry_outcome.action, RemediationAction::Quarantine);
    assert_eq!(dry_outcome.processed.len(), 5);
    assert_eq!(fingerprint_tree_with_mtimes(&game_dir), before_dry);
    assert!(!game_dir.join(".gsa-quarantine").exists());

    // 2. Disable a single file (Binaries/dxgi.dll) -> renamed to .disabled, excluded from subsequent scan.
    let dis = run_remediate(
        BIN_MAIN,
        &[
            "remediate",
            &key,
            "--disable",
            "--file",
            "Binaries/dxgi.dll",
            "--json",
        ],
        &|| bin_dir.join("dxgi.dll").exists(),
    );
    assert_eq!(dis.status.code(), Some(0), "{}", stderr_str(&dis));
    let dis_outcome: RemediationOutcome = serde_json::from_slice(&dis.stdout).unwrap();
    assert_eq!(dis_outcome.action, RemediationAction::Disable);
    assert_eq!(dis_outcome.processed.len(), 1);
    assert_eq!(
        dis_outcome.processed[0].destination_path.as_deref(),
        Some("Binaries/dxgi.dll.disabled")
    );
    assert!(!bin_dir.join("dxgi.dll").exists());
    assert!(bin_dir.join("dxgi.dll.disabled").is_file());

    // 3. Quarantine remaining detected conflicts.
    let quar = run_remediate(
        BIN_ALIAS,
        &["remediate", &key, "--quarantine", "--json"],
        &|| !game_dir.join(".gsa-quarantine/manifest.json").exists(),
    );
    assert_eq!(quar.status.code(), Some(0), "{}", stderr_str(&quar));
    let quar_outcome: RemediationOutcome = serde_json::from_slice(&quar.stdout).unwrap();
    assert_eq!(quar_outcome.action, RemediationAction::Quarantine);
    assert_eq!(quar_outcome.processed.len(), 4);
    assert!(!bin_dir.join("ReShade.ini").exists());
    assert!(!bin_dir.join("ReShade64.dll").exists());
    assert!(!bin_dir.join("reshade-shaders").exists());
    assert!(!bin_dir.join("plugins/hook.asi").exists());
    assert!(game_dir.join(".gsa-quarantine/manifest.json").is_file());
    assert_eq!(
        fs::metadata(game_dir.join(".gsa-quarantine"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    assert!(
        game_dir
            .join(".gsa-quarantine/Binaries/ReShade64.dll")
            .is_file()
    );
    assert!(
        game_dir
            .join(".gsa-quarantine/Binaries/reshade-shaders/shader.fx")
            .is_file()
    );
    // Add an extra PE DLL inside .gsa-quarantine to prove selection.rs does not descend into .gsa-quarantine.
    write_file(
        &game_dir.join(".gsa-quarantine/should_not_scan.dll"),
        build_pe_fixture(64, "d3d11.dll", "D3D11CreateDevice", "ExportedTest"),
    );

    // 4. Subsequent assessment reports completely clean (mod_hygiene omitted & quarantined PE ignored).
    if let Some(after) = run_analyze_json(&sb, &key) {
        assert!(
            after["inspection"].get("mod_hygiene").is_none(),
            "post-remediation game must be clean: {after}"
        );
        let binaries = after["inspection"]["binaries"].as_array().unwrap();
        assert_eq!(
            binaries.len(),
            1,
            "selection.rs must ignore .gsa-quarantine and .disabled files: {binaries:?}"
        );
        assert_clean_redaction(&sb, &game_dir, &serde_json::to_string(&after).unwrap());
    }

    // 5. Reject traversal & symlink targets with exit code 2.
    symlink("/etc/passwd", bin_dir.join("evil.dll")).unwrap();
    let sym_out = sb.run(
        BIN_ALIAS,
        &[
            "remediate",
            &key,
            "--disable",
            "--file",
            "Binaries/evil.dll",
        ],
    );
    assert_eq!(sym_out.status.code(), Some(2));
    let trav_out = sb.run(
        BIN_ALIAS,
        &["remediate", &key, "--disable", "--file", "../outside.dll"],
    );
    assert_eq!(trav_out.status.code(), Some(2));
    fs::remove_file(bin_dir.join("evil.dll")).unwrap();

    // 6. Collision on restore: place a fresh Binaries/ReShade.ini before --restore.
    write_file(&bin_dir.join("ReShade.ini"), b"fresh-user-ini");
    let restore = run_remediate(
        BIN_ALIAS,
        &["remediate", &key, "--restore", "--json"],
        &|| game_dir.join(".gsa-quarantine/manifest.json").exists(),
    );
    assert_eq!(restore.status.code(), Some(0), "{}", stderr_str(&restore));
    let res_outcome: RemediationOutcome = serde_json::from_slice(&restore.stdout).unwrap();
    assert_eq!(res_outcome.action, RemediationAction::Restore);
    assert_eq!(res_outcome.skipped.len(), 1);
    assert!(res_outcome.skipped[0].contains("Binaries/ReShade.ini"));
    assert_eq!(
        fs::read(bin_dir.join("ReShade.ini")).unwrap(),
        b"fresh-user-ini"
    );
    // Other 3 quarantined items + 1 disabled item (dxgi.dll) restored cleanly.
    assert_eq!(res_outcome.processed.len(), 4);
    assert_eq!(fs::read(bin_dir.join("dxgi.dll")).unwrap(), b"dxgi-payload");
    assert_eq!(
        fs::read(bin_dir.join("ReShade64.dll")).unwrap(),
        b"reshade-payload"
    );
    assert_eq!(
        fs::read(bin_dir.join("plugins/hook.asi")).unwrap(),
        b"asi-payload"
    );
    assert!(bin_dir.join("reshade-shaders/shader.fx").is_file());
}

fn recv_event(service: &mut WorkspaceService) -> JobEvent {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while std::time::Instant::now() < deadline {
        if let Some(ev) = service.try_recv().expect("workspace service channel") {
            return ev;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out waiting for WorkspaceService event");
}

#[test]
fn workspace_service_projects_mod_conflicts_and_remediate_mods_clears_assessment() {
    if std::env::var_os("GSA_TEST_WORKSPACE_MOD_HYGIENE").is_some() {
        let mut service = WorkspaceService::spawn().expect("spawn WorkspaceService");
        service
            .try_submit(JobRequest::Discover {
                token: AttemptToken(1),
            })
            .expect("submit discover");
        let disc = match recv_event(&mut service) {
            JobEvent::Discovered { result, .. } => result.expect("discovery ok"),
            _ => panic!("expected Discovered event"),
        };
        assert_eq!(disc.installations.len(), 1);
        let key = disc.installations[0].key.clone();

        // Assess conflicted game.
        service
            .try_submit(JobRequest::Assess {
                token: AttemptToken(2),
                key: key.clone(),
                log: None,
            })
            .expect("submit assess");
        let report = match recv_event(&mut service) {
            JobEvent::Finished { result, .. } => result.expect("assess ok"),
            _ => panic!("expected Finished event"),
        };
        if !report.finalizable() {
            // HostVisibility fallback if run in a restricted container without PID 1 init.
            let _ = service.finish_idle();
            return;
        }

        let hygiene = report
            .mod_hygiene()
            .expect("expected mod_hygiene on conflicted game");
        assert!(hygiene.conflict_detected);
        assert_eq!(
            report.diagnostics.game.mod_conflicts,
            vec!["dxgi.dll", "plugins/mod.asi"]
        );
        let row = report
            .settings
            .iter()
            .find(|s| s.area == SetupArea::Game && s.title.contains("Mod/proxy DLL conflict"))
            .expect("expected Game SettingView warning row for mod conflict");
        assert_eq!(row.priority, FindingPriority::High);
        assert_eq!(row.state, FindingState::Change);
        let change = row.change.as_ref().expect("expected SuggestedChange");
        assert_eq!(change.targets, vec!["dxgi.dll", "plugins/mod.asi"]);

        // Ensure no raw sandbox paths leaked into diagnostics or setting strings.
        let root_str = std::env::current_dir()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(!format!("{:?}", report.diagnostics).contains(&root_str));
        assert!(!format!("{row:?}").contains(&root_str));

        // User-triggered remediation through WorkspaceService::remediate_mods.
        let outcome = service
            .remediate_mods(&key, RemediationAction::Quarantine, None)
            .expect("remediate_mods quarantine");
        assert_eq!(outcome.processed.len(), 2);

        // Re-assess -> clean!
        service
            .try_submit(JobRequest::Assess {
                token: AttemptToken(3),
                key: key.clone(),
                log: None,
            })
            .expect("submit re-assess");
        let clean_report = match recv_event(&mut service) {
            JobEvent::Finished { result, .. } => result.expect("re-assess ok"),
            _ => panic!("expected Finished event"),
        };
        assert!(clean_report.mod_hygiene().is_none());
        assert!(clean_report.diagnostics.game.mod_conflicts.is_empty());
        assert!(
            !clean_report
                .settings
                .iter()
                .any(|s| s.title.contains("Mod/proxy DLL conflict"))
        );
        let _ = service.finish_idle();
        return;
    }

    let sb = Sandbox::new();
    let steam_root = sb.data_home().join("Steam");
    let game_dir = create_steam_game(
        &steam_root,
        900_100_004,
        "Workspace Mod Hygiene",
        "WorkspaceModHygiene",
        "%command%",
        None,
    );
    write_file(
        &game_dir.join("Game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(&game_dir.join("EasyAntiCheat/Settings.json"), b"{}");
    write_file(&game_dir.join("dxgi.dll"), b"proxy");
    write_file(&game_dir.join("plugins/mod.asi"), b"asi");

    let child = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "workspace_service_projects_mod_conflicts_and_remediate_mods_clears_assessment",
            "--nocapture",
        ])
        .env_clear()
        .env("GSA_TEST_WORKSPACE_MOD_HYGIENE", "1")
        .env("HOME", sb.home())
        .env("XDG_CONFIG_HOME", sb.config_home())
        .env("XDG_DATA_HOME", sb.data_home())
        .env("XDG_STATE_HOME", sb.state_home())
        .env("PATH", "")
        .current_dir(sb.root())
        .output()
        .unwrap();
    assert!(
        child.status.success(),
        "child failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&child.stdout),
        String::from_utf8_lossy(&child.stderr)
    );
}
