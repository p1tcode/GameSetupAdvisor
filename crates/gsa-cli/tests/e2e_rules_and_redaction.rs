//! Opaque-box E2E tests for F1 (Proton & Kernel Proactive Rules),
//! F2 (Driver, Shader Cache & Upscaler Rules), F4 (Launch Synthesis & CLI Presentation),
//! F5 (Surfaced Diagnostics), F6 (Redaction & Safety Boundary), F12 (Snapshot Reassess/Compare),
//! and Tier 3 Pairwise Cross-Feature Combinations.
mod e2e_common;

use e2e_common::*;
use serde_json::{Value, json};

fn reassess(sb: &Sandbox, b: &SnapshotBuilder) -> Value {
    let id = b.write_to_sandbox(sb);
    let out = sb.run(BIN_ALIAS, &["snapshot", "reassess", &id, "--json"]);
    assert_eq!(out.status.code(), Some(3), "{}", stderr_str(&out));
    assert!(out.stderr.is_empty());
    let val = parse_json(&out);
    assert_matches_schema("reassessment-v1", &val);
    val
}

fn find_finding(reassessment: &Value, rule_id: &str) -> Value {
    reassessment["advice"]["findings"]
        .as_array()
        .expect("advice.findings")
        .iter()
        .find(|f| f["rule_id"] == rule_id)
        .cloned()
        .unwrap_or_else(|| {
            panic!(
                "missing finding `{rule_id}`; present={:?}",
                reassessment["advice"]["findings"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| f["rule_id"].as_str().unwrap_or(""))
                    .collect::<Vec<_>>()
            )
        })
}

fn maybe_finding<'a>(reassessment: &'a Value, rule_id: &str) -> Option<&'a Value> {
    reassessment["advice"]["findings"]
        .as_array()
        .expect("advice.findings")
        .iter()
        .find(|f| f["rule_id"] == rule_id)
}

fn assert_goal_and_undo(f: &Value) {
    assert!(
        f["rationale"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty()),
        "expected non-empty rationale on finding {}",
        f["rule_id"]
    );
    let action = &f["action"];
    if !action.is_null() {
        assert!(
            action["instruction"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty()),
            "expected non-empty action.instruction on finding {}",
            f["rule_id"]
        );
        let op = action["operation"].as_str().unwrap_or("");
        if matches!(op, "set" | "remove_declaration") {
            assert!(
                action["rollback"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty()),
                "expected non-empty action.rollback for `{op}` on finding {}",
                f["rule_id"]
            );
        }
    }
}

// ============================================================================
// Tier 1: F1 — Proton & Kernel Proactive Rules (>= 5)
// ============================================================================

#[test]
fn tier1_f1_ntsync_set_keep_and_conflict_removal() {
    let sb = Sandbox::new();

    // 1. Supported kernel + runner -> Set PROTON_USE_NTSYNC=1 with goal/undo
    let b_set = SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000001", 900_000_001);
    let r_set = reassess(&sb, &b_set);
    let f_set = find_finding(&r_set, "proton.ntsync");
    assert_eq!(f_set["status"], "conditional");
    assert_eq!(f_set["action"]["operation"], "set");
    assert_eq!(f_set["action"]["target"], "PROTON_USE_NTSYNC");
    assert_eq!(
        f_set["action"]["value"],
        json!({ "kind": "integer", "value": 1 })
    );
    assert!(f_set["action"]["rollback"].as_str().is_some());
    assert!(!f_set["basis"].as_array().unwrap().is_empty());
    assert_goal_and_undo(&f_set);

    // 2. Already set -> Keep
    let b_keep = SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000002", 900_000_001)
        .with_proton_var("PROTON_USE_NTSYNC", "1", "steam.launch_options");
    let f_keep = find_finding(&reassess(&sb, &b_keep), "proton.ntsync");
    assert_eq!(f_keep["action"]["operation"], "keep");
    assert_goal_and_undo(&f_keep);

    // 3. Kernel lacks ntsync while PROTON_USE_NTSYNC=1 -> RemoveDeclaration
    let mut b_nokern =
        SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000003", 900_000_001)
            .with_proton_var("PROTON_USE_NTSYNC", "1", "steam.launch_options");
    b_nokern.report["system"]["host_capabilities"]["ntsync_device"] = json!(false);
    let f_nokern = find_finding(&reassess(&sb, &b_nokern), "proton.ntsync");
    assert_eq!(f_nokern["action"]["operation"], "remove_declaration");
    assert_eq!(f_nokern["action"]["target"], "PROTON_USE_NTSYNC");
    assert_goal_and_undo(&f_nokern);

    // 4. Both PROTON_USE_NTSYNC=1 and PROTON_NO_NTSYNC=1 -> RemoveDeclaration PROTON_NO_NTSYNC
    let b_conflict =
        SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000004", 900_000_001)
            .with_proton_var("PROTON_USE_NTSYNC", "1", "steam.launch_options")
            .with_proton_var("PROTON_NO_NTSYNC", "1", "steam.launch_options");
    let f_conflict = find_finding(&reassess(&sb, &b_conflict), "proton.ntsync");
    assert_eq!(f_conflict["action"]["operation"], "remove_declaration");
    assert_eq!(f_conflict["action"]["target"], "PROTON_NO_NTSYNC");
    assert_goal_and_undo(&f_conflict);
}

#[test]
fn tier1_f1_ntsync_vs_no_fsync_esync_conflict_m1() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000005", 900_000_001)
        .with_proton_var("PROTON_USE_NTSYNC", "1", "steam.launch_options")
        .with_proton_var("PROTON_NO_FSYNC", "1", "steam.launch_options")
        .with_proton_var("PROTON_NO_ESYNC", "1", "steam.launch_options");
    let r = reassess(&sb, &b);
    let f = find_finding(&r, "proton.ntsync");
    assert_eq!(f["action"]["operation"], "remove_declaration");
    assert_eq!(f["action"]["target"], "proton.ntsync_conflicts");
    assert_eq!(
        f["action"]["value"],
        json!({ "kind": "tokens", "value": ["PROTON_NO_FSYNC", "PROTON_NO_ESYNC"] })
    );
    assert_goal_and_undo(&f);
}

#[test]
fn tier1_f1_wayland_and_hdr_prerequisites() {
    let sb = Sandbox::new();

    // Non-HDR Wayland session without Gamescope -> do not proactively push PROTON_ENABLE_WAYLAND=1
    let b_wl = SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000006", 900_000_001);
    assert!(
        maybe_finding(&reassess(&sb, &b_wl), "proton.wayland").is_none(),
        "non-HDR Wayland must not proactively push PROTON_ENABLE_WAYLAND=1"
    );

    // HDR=1 on Wayland without PROTON_ENABLE_WAYLAND -> proton.hdr_prerequisites sets Wayland
    let b_hdr_wl =
        SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000007", 900_000_001)
            .with_proton_var("PROTON_ENABLE_HDR", "1", "steam.launch_options");
    let f_hdr_wl = find_finding(&reassess(&sb, &b_hdr_wl), "proton.hdr_prerequisites");
    assert_eq!(f_hdr_wl["action"]["operation"], "set");
    assert_eq!(f_hdr_wl["action"]["target"], "PROTON_ENABLE_WAYLAND");
    assert_goal_and_undo(&f_hdr_wl);

    // HDR=1 on X11 without Gamescope -> RemoveDeclaration PROTON_ENABLE_HDR
    let mut b_hdr_x11 =
        SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000008", 900_000_001)
            .with_proton_var("PROTON_ENABLE_HDR", "1", "steam.launch_options");
    b_hdr_x11.report["system"]["session"] = json!("x11");
    let f_hdr_x11 = find_finding(&reassess(&sb, &b_hdr_x11), "proton.hdr_prerequisites");
    assert_eq!(f_hdr_x11["action"]["operation"], "remove_declaration");
    assert_eq!(f_hdr_x11["action"]["target"], "PROTON_ENABLE_HDR");
    assert_goal_and_undo(&f_hdr_x11);
}

#[test]
fn tier1_f1_local_shader_cache_and_pipewire() {
    let sb = Sandbox::new();
    let b_cachy =
        SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000009", 900_000_001);
    let r_cachy = reassess(&sb, &b_cachy);

    let f_cache = find_finding(&r_cachy, "proton.local_shader_cache");
    assert_eq!(f_cache["action"]["operation"], "set");
    assert_eq!(f_cache["action"]["target"], "PROTON_LOCAL_SHADER_CACHE");
    assert_eq!(
        f_cache["action"]["value"],
        json!({ "kind": "integer", "value": 1 })
    );
    assert!(f_cache["action"]["rollback"].as_str().is_some());
    assert_goal_and_undo(&f_cache);

    // CachyOS / Proton-CachyOS enables PipeWire audio by default; do not nag when unset.
    assert!(
        maybe_finding(&r_cachy, "proton.pipewire").is_none(),
        "CachyOS default should not emit proton.pipewire"
    );

    // Non-CachyOS host + runner offers optional PipeWire opt-in.
    let mut b_arch =
        SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000099", 900_000_001);
    b_arch.report["system"]["host_capabilities"]["distro"] = json!("arch");
    b_arch.report["runner"]["selection"]["name"] = json!("GE-Proton10-1");
    b_arch.report["launch"]["facts"]["runner"]["family"] = json!("ge_proton");
    b_arch.report["launch"]["facts"]["runner_script"]["family"] = json!("ge_proton");
    let r_arch = reassess(&sb, &b_arch);
    let f_pw = find_finding(&r_arch, "proton.pipewire");
    assert_eq!(f_pw["action"]["operation"], "set");
    assert_eq!(f_pw["action"]["target"], "PROTON_USE_PIPEWIRE");
    assert_eq!(
        f_pw["action"]["value"],
        json!({ "kind": "integer", "value": 1 })
    );
    assert!(f_pw["action"]["rollback"].as_str().is_some());
    assert_goal_and_undo(&f_pw);
}

#[test]
fn tier1_f1_wow64_32bit_and_laa_64bit_cleanup() {
    let sb = Sandbox::new();

    // 32-bit-only executable -> Set PROTON_USE_WOW64=1
    let b32 = SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000010", 900_000_001)
        .with_binary(1, "executable", "pe32", "x86", &["d3d9"]);
    let f32 = find_finding(&reassess(&sb, &b32), "proton.wow64_and_laa");
    assert_eq!(f32["action"]["operation"], "set");
    assert_eq!(f32["action"]["target"], "PROTON_USE_WOW64");
    assert_eq!(
        f32["action"]["value"],
        json!({ "kind": "integer", "value": 1 })
    );
    assert_goal_and_undo(&f32);

    // 64-bit-only executable with PROTON_FORCE_LARGE_ADDRESS_AWARE=1 -> RemoveDeclaration
    let b64 = SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000011", 900_000_001)
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_proton_var(
            "PROTON_FORCE_LARGE_ADDRESS_AWARE",
            "1",
            "steam.launch_options",
        );
    let f64 = find_finding(&reassess(&sb, &b64), "proton.wow64_and_laa");
    assert_eq!(f64["action"]["operation"], "remove_declaration");
    assert_eq!(f64["action"]["target"], "PROTON_FORCE_LARGE_ADDRESS_AWARE");
    assert_goal_and_undo(&f64);
}

#[test]
fn tier1_f1_dxvk_d3d8_proactive_rule_m1() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000012", 900_000_001)
        .with_binary(1, "executable", "pe32", "x86", &["d3d8"]);
    let r = reassess(&sb, &b);
    let f = find_finding(&r, "proton.dxvk_d3d8");
    assert_eq!(f["action"]["operation"], "set");
    assert_eq!(f["action"]["target"], "PROTON_DXVK_D3D8");
    assert_eq!(
        f["action"]["value"],
        json!({ "kind": "integer", "value": 1 })
    );
    assert_goal_and_undo(&f);
}

#[test]
fn tier1_f1_unsupported_proton_flag_cleanup() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000013", 900_000_001)
        .with_proton_var("PROTON_USE_WOW64", "1", "steam.launch_options");
    // Runner script only supports PROTON_USE_NTSYNC, not PROTON_USE_WOW64
    b.report["runner"]["capabilities"]["supported_vars"] = json!(["PROTON_USE_NTSYNC"]);
    let r = reassess(&sb, &b);
    let f = find_finding(&r, "proton.unsupported_flag");
    assert_eq!(f["action"]["operation"], "remove_declaration");
    assert_eq!(f["action"]["target"], "PROTON_USE_WOW64");
    assert_goal_and_undo(&f);
}

// ============================================================================
// Tier 1: F2 — Driver, Shader Cache & Upscaler Rules (>= 5)
// ============================================================================

#[test]
fn tier1_f2_dlss_upgrade_set_and_keep_with_nvidia_and_dlss_dll() {
    let sb = Sandbox::new();
    let b_set = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000001", 900_000_001)
        .with_gpu(
            "nvidia",
            "2c02",
            "nvidia",
            Some("nvidia_proprietary"),
            &["ext_descriptor_heap"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12", "nvngx"])
        .with_role_marker(2, "dlss_component");
    let f_set = find_finding(&reassess(&sb, &b_set), "proton.dlss_upgrade");
    assert_eq!(f_set["action"]["operation"], "set");
    assert_eq!(f_set["action"]["target"], "PROTON_DLSS_UPGRADE");
    assert_eq!(
        f_set["action"]["value"],
        json!({ "kind": "integer", "value": 1 })
    );
    assert_goal_and_undo(&f_set);

    let b_keep = b_set.with_proton_var("PROTON_DLSS_UPGRADE", "1", "steam.launch_options");
    let f_keep = find_finding(&reassess(&sb, &b_keep), "proton.dlss_upgrade");
    assert_eq!(f_keep["action"]["operation"], "keep");
    assert_goal_and_undo(&f_keep);
}

#[test]
fn tier1_f2_fsr4_upgrade_set_amd_only() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000002", 900_000_001)
        .with_gpu(
            "amd",
            "7550",
            "amdgpu",
            Some("mesa_radv"),
            &["ext_descriptor_heap"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "fsr31_component");
    let f = find_finding(&reassess(&sb, &b), "proton.fsr4_upgrade");
    assert_eq!(f["action"]["operation"], "set");
    assert_eq!(f["action"]["target"], "PROTON_FSR4_UPGRADE");
    assert_eq!(
        f["action"]["value"],
        json!({ "kind": "integer", "value": 1 })
    );
    assert_goal_and_undo(&f);

    // RDNA 3 (744c) + fsr31_component -> Set PROTON_FSR4_RDNA3_UPGRADE=1
    let b_rdna3 =
        SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000022", 900_000_001)
            .with_gpu(
                "amd",
                "744c",
                "amdgpu",
                Some("mesa_radv"),
                &["ext_descriptor_heap"],
            )
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
            .with_role_marker(2, "fsr31_component");
    let f_rdna3 = find_finding(&reassess(&sb, &b_rdna3), "proton.fsr4_upgrade");
    assert_eq!(f_rdna3["action"]["operation"], "set");
    assert_eq!(f_rdna3["action"]["target"], "PROTON_FSR4_RDNA3_UPGRADE");
    assert_goal_and_undo(&f_rdna3);
}

#[test]
fn tier1_f2_fsr4_upgrade_hybrid_gpu_m1() {
    let sb = Sandbox::new();
    // Hybrid Intel iGPU + AMD RDNA 4 dGPU with DRI_PRIME selecting AMD -> M1 F2 enables PROTON_FSR4_UPGRADE
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000003", 900_000_001)
        .with_gpu("intel", "a7a0", "i915", Some("mesa_anv"), &[])
        .with_gpu(
            "amd",
            "7550",
            "amdgpu",
            Some("mesa_radv"),
            &["ext_descriptor_heap"],
        )
        .with_graphics_var("DRI_PRIME", "1002:7550!", "steam.launch_options")
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "fsr31_component");
    let f = find_finding(&reassess(&sb, &b), "proton.fsr4_upgrade");
    assert_eq!(f["action"]["operation"], "set");
    assert_eq!(f["action"]["target"], "PROTON_FSR4_UPGRADE");
    assert_goal_and_undo(&f);
}

#[test]
fn tier1_f2_xess_upgrade_set_with_xess_component() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000004", 900_000_001)
        .with_gpu("intel", "56a0", "xe", Some("mesa_anv"), &[])
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "xess_component");
    let f = find_finding(&reassess(&sb, &b), "proton.xess_upgrade");
    assert_eq!(f["action"]["operation"], "set");
    assert_eq!(f["action"]["target"], "PROTON_XESS_UPGRADE");
    assert_eq!(
        f["action"]["value"],
        json!({ "kind": "integer", "value": 1 })
    );
    assert_goal_and_undo(&f);
}

#[test]
fn tier1_f2_nvidia_shader_cache_and_radv_cleanup() {
    let sb = Sandbox::new();

    // 1. NVIDIA host -> Set __GL_SHADER_DISK_CACHE_SIZE=12884901888
    let b_nv = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000005", 900_000_001)
        .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[]);
    let f_nv = find_finding(&reassess(&sb, &b_nv), "graphics.nvidia_shader_cache");
    assert_eq!(f_nv["action"]["operation"], "set");
    assert_eq!(f_nv["action"]["target"], "__GL_SHADER_DISK_CACHE_SIZE");
    assert_eq!(
        f_nv["action"]["value"],
        json!({ "kind": "tokens", "value": ["12884901888"] })
    );
    assert_goal_and_undo(&f_nv);

    // 2. NVIDIA-only host with RADV_DEBUG -> RemoveDeclaration RADV_DEBUG
    let b_radv = b_nv.with_graphics_var("RADV_DEBUG", "allbos", "steam.launch_options");
    let f_radv = find_finding(&reassess(&sb, &b_radv), "graphics.nvidia_shader_cache");
    assert_eq!(f_radv["action"]["operation"], "remove_declaration");
    assert_eq!(f_radv["action"]["target"], "RADV_DEBUG");
    assert_goal_and_undo(&f_radv);

    // 3. AMD-only host with __GL_SHADER_DISK_CACHE_SKIP_CLEANUP -> RemoveDeclaration
    let b_amd = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000006", 900_000_001)
        .with_gpu("amd", "744c", "amdgpu", Some("mesa_radv"), &[])
        .with_graphics_var(
            "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP",
            "1",
            "steam.launch_options",
        );
    let f_amd = find_finding(&reassess(&sb, &b_amd), "graphics.nvidia_shader_cache");
    assert_eq!(f_amd["action"]["operation"], "remove_declaration");
    assert_eq!(
        f_amd["action"]["target"],
        "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"
    );
    assert_goal_and_undo(&f_amd);
}

#[test]
fn tier1_f2_obsolete_dxvk_flags_cleanup() {
    let sb = Sandbox::new();

    // DXVK 3.1.1 + DXVK_FRAME_RATE=120 -> RemoveDeclaration
    let b_fps = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000007", 900_000_001)
        .with_context_env("DXVK_FRAME_RATE", "120", "steam.launch_options");
    let f_fps = find_finding(&reassess(&sb, &b_fps), "graphics.obsolete_dxvk");
    assert_eq!(f_fps["action"]["operation"], "remove_declaration");
    assert_eq!(f_fps["action"]["target"], "DXVK_FRAME_RATE");
    assert_goal_and_undo(&f_fps);

    // DXVK_ASYNC=1 on DXVK >= 2 -> RemoveDeclaration
    let b_async =
        SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000008", 900_000_001)
            .with_graphics_var("DXVK_ASYNC", "1", "steam.launch_options");
    let f_async = find_finding(&reassess(&sb, &b_async), "graphics.obsolete_dxvk");
    assert_eq!(f_async["action"]["operation"], "remove_declaration");
    assert_eq!(f_async["action"]["target"], "DXVK_ASYNC");
    assert_goal_and_undo(&f_async);

    // DXVK_STATE_CACHE=0 -> RemoveDeclaration
    let b_sc = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000009", 900_000_001)
        .with_graphics_var("DXVK_STATE_CACHE", "0", "steam.launch_options");
    let f_sc = find_finding(&reassess(&sb, &b_sc), "graphics.obsolete_dxvk");
    assert_eq!(f_sc["action"]["operation"], "remove_declaration");
    assert_eq!(f_sc["action"]["target"], "DXVK_STATE_CACHE");
    assert_goal_and_undo(&f_sc);

    // PROTON_DLSS_INDICATOR=1 -> RemoveDeclaration
    let b_ind = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000010", 900_000_001)
        .with_proton_var("PROTON_DLSS_INDICATOR", "1", "steam.launch_options");
    let f_ind = find_finding(&reassess(&sb, &b_ind), "graphics.obsolete_dxvk");
    assert_eq!(f_ind["action"]["operation"], "remove_declaration");
    assert_eq!(f_ind["action"]["target"], "PROTON_DLSS_INDICATOR");
    assert_goal_and_undo(&f_ind);
}

#[test]
fn tier1_f2_dxvk_hud_and_fsr4_absent_dll_cleanup_m1() {
    let sb = Sandbox::new();

    // DXVK_HUD=full leftover debug overlay -> M1 F2 cleanup via graphics.leftover_debug_flags
    let b_hud = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000011", 900_000_001)
        .with_graphics_var("DXVK_HUD", "full", "steam.launch_options");
    let f_hud = find_finding(&reassess(&sb, &b_hud), "graphics.leftover_debug_flags");
    assert_eq!(f_hud["action"]["operation"], "remove_declaration");
    assert_eq!(f_hud["action"]["target"], "DXVK_HUD");
    assert_goal_and_undo(&f_hud);

    // PROTON_FSR4_UPGRADE=1 on AMD GPU when completed binary scan finds no FSR DLL -> M1 F2 cleanup
    let b_no_fsr =
        SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000012", 900_000_001)
            .with_gpu("amd", "744c", "amdgpu", Some("mesa_radv"), &[])
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
            .with_proton_var("PROTON_FSR4_UPGRADE", "1", "steam.launch_options");
    let f_no_fsr = find_finding(&reassess(&sb, &b_no_fsr), "proton.fsr4_upgrade");
    assert_eq!(f_no_fsr["action"]["operation"], "remove_declaration");
    assert_eq!(f_no_fsr["action"]["target"], "PROTON_FSR4_UPGRADE");
    assert_goal_and_undo(&f_no_fsr);
}

#[test]
fn tier1_f2_vkd3d_descriptor_heap_set_on_supported_driver_and_runner() {
    let sb = Sandbox::new();
    // 1. Unset VKD3D_CONFIG on supported D3D12 game without crashes -> Set descriptor_heap
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000013", 900_000_001)
        .with_gpu(
            "nvidia",
            "2c02",
            "nvidia",
            Some("nvidia_proprietary"),
            &["ext_descriptor_heap"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"]);
    let f_set = find_finding(&reassess(&sb, &b), "graphics.vkd3d_descriptor_heap");
    assert_eq!(f_set["action"]["operation"], "set");
    assert_eq!(
        f_set["action"]["value"],
        json!({ "kind": "tokens", "value": ["descriptor_heap"] })
    );
    assert_goal_and_undo(&f_set);

    // 1b. Unset VKD3D_CONFIG with prefix d3d12core crash -> Keep unset (never re-recommend)
    let mut b_unset_crash =
        SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000015", 900_000_001)
            .with_gpu(
                "nvidia",
                "2c02",
                "nvidia",
                Some("nvidia_proprietary"),
                &["ext_descriptor_heap"],
            )
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"]);
    b_unset_crash.report["inspection"]["d3d12_crash_evidence"] = json!({
        "d3d12core_crash_count": 1,
        "error_kind": "EXCEPTION_ACCESS_VIOLATION",
        "engine_version": "5.5.4",
        "source": "unreal_crash_context"
    });
    let f_keep_unset = find_finding(
        &reassess(&sb, &b_unset_crash),
        "graphics.vkd3d_descriptor_heap",
    );
    assert_eq!(f_keep_unset["action"]["operation"], "keep");

    // 2. Explicit opt-in descriptor_heap without crashes -> Keep
    let mut b_opt_in =
        b.with_graphics_var("VKD3D_CONFIG", "descriptor_heap", "steam.launch_options");
    let f_keep = find_finding(&reassess(&sb, &b_opt_in), "graphics.vkd3d_descriptor_heap");
    assert_eq!(f_keep["action"]["operation"], "keep");

    // 3. Explicit descriptor_heap with prefix d3d12core crash evidence -> RemoveDeclaration
    b_opt_in.report["inspection"]["d3d12_crash_evidence"] = json!({
        "d3d12core_crash_count": 2,
        "error_kind": "EXCEPTION_ACCESS_VIOLATION",
        "engine_version": "5.5.4",
        "source": "unreal_crash_context"
    });
    let f_rm = find_finding(&reassess(&sb, &b_opt_in), "graphics.vkd3d_descriptor_heap");
    assert_eq!(f_rm["action"]["operation"], "remove_declaration");
    assert_eq!(f_rm["action"]["target"], "VKD3D_CONFIG");
    assert_goal_and_undo(&f_rm);

    // 4. vkd3d-proton 3.2+ (default-on) with prefix d3d12core crash -> Set no_descriptor_heap
    let mut b_32 =
        SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000014", 900_000_001)
            .with_gpu(
                "nvidia",
                "2c02",
                "nvidia",
                Some("nvidia_proprietary"),
                &["ext_descriptor_heap"],
            )
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"]);
    b_32.report["runner"]["components"][1]["tag"]["minor"] = json!(2);
    b_32.report["inspection"]["d3d12_crash_evidence"] = json!({
        "d3d12core_crash_count": 1,
        "error_kind": "EXCEPTION_ACCESS_VIOLATION",
        "engine_version": "5.5.4",
        "source": "unreal_crash_context"
    });
    let f_no = find_finding(&reassess(&sb, &b_32), "graphics.vkd3d_descriptor_heap");
    assert_eq!(f_no["action"]["operation"], "set");
    assert_eq!(
        f_no["action"]["value"],
        json!({ "kind": "tokens", "value": ["no_descriptor_heap"] })
    );
    assert_goal_and_undo(&f_no);
}

#[test]
fn tier1_f2_mesa_shader_cache_size_and_nvidia_size_cleanup_m1() {
    let sb = Sandbox::new();

    // 1. AMD GPU without MESA_SHADER_CACHE_MAX_SIZE -> Set 12G + appears in Steam & GOverlay launch output
    let mut b_amd =
        SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000014", 900_000_001)
            .with_gpu("amd", "744c", "amdgpu", Some("mesa_radv"), &[]);
    let (id_amd, r_amd) = b_amd.write_with_binary_advice(&sb);
    let f_set = find_finding(&r_amd, "graphics.shader_cache_size");
    assert_eq!(f_set["action"]["operation"], "set");
    assert_eq!(f_set["action"]["target"], "MESA_SHADER_CACHE_MAX_SIZE");
    assert_eq!(
        f_set["action"]["value"],
        json!({ "kind": "tokens", "value": ["12G"] })
    );
    assert_goal_and_undo(&f_set);

    let show_txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id_amd]));
    let steam_line = show_txt
        .lines()
        .find(|l| l.trim_start().starts_with("Steam:"))
        .expect("Steam line");
    assert!(
        steam_line.contains("MESA_SHADER_CACHE_MAX_SIZE=12G"),
        "expected MESA_SHADER_CACHE_MAX_SIZE=12G in Steam launch options:\n{steam_line}"
    );
    let goverlay_section = show_txt
        .split("GOverlay [Env]:")
        .nth(1)
        .expect("GOverlay [Env] section");
    assert!(
        goverlay_section.contains("MESA_SHADER_CACHE_MAX_SIZE=12G"),
        "expected MESA_SHADER_CACHE_MAX_SIZE=12G in GOverlay [Env]:\n{goverlay_section}"
    );

    // 2. Intel Mesa GPU with MESA_SHADER_CACHE_MAX_SIZE=12G already set -> Keep
    let b_intel_keep =
        SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000015", 900_000_001)
            .with_gpu("intel", "56a0", "xe", Some("mesa_anv"), &[])
            .with_graphics_var("MESA_SHADER_CACHE_MAX_SIZE", "12G", "steam.launch_options");
    let f_keep = find_finding(&reassess(&sb, &b_intel_keep), "graphics.shader_cache_size");
    assert_eq!(f_keep["action"]["operation"], "keep");
    assert_eq!(f_keep["action"]["target"], "MESA_SHADER_CACHE_MAX_SIZE");
    assert_goal_and_undo(&f_keep);

    // 3. NVIDIA-only host with MESA_SHADER_CACHE_MAX_SIZE=12G -> RemoveDeclaration
    let b_nv_mesa =
        SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000016", 900_000_001)
            .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
            .with_graphics_var("MESA_SHADER_CACHE_MAX_SIZE", "12G", "steam.launch_options");
    let f_nv_mesa = find_finding(&reassess(&sb, &b_nv_mesa), "graphics.shader_cache_size");
    assert_eq!(f_nv_mesa["action"]["operation"], "remove_declaration");
    assert_eq!(f_nv_mesa["action"]["target"], "MESA_SHADER_CACHE_MAX_SIZE");
    assert_goal_and_undo(&f_nv_mesa);

    // 4. AMD-only host with __GL_SHADER_DISK_CACHE_SIZE -> RemoveDeclaration
    let b_amd_nv =
        SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000017", 900_000_001)
            .with_gpu("amd", "744c", "amdgpu", Some("mesa_radv"), &[])
            .with_graphics_var(
                "__GL_SHADER_DISK_CACHE_SIZE",
                "1073741824",
                "steam.launch_options",
            );
    let f_amd_nv = find_finding(&reassess(&sb, &b_amd_nv), "graphics.shader_cache_size");
    assert_eq!(f_amd_nv["action"]["operation"], "remove_declaration");
    assert_eq!(f_amd_nv["action"]["target"], "__GL_SHADER_DISK_CACHE_SIZE");
    assert_goal_and_undo(&f_amd_nv);
}

#[test]
fn tier1_f2_amd_vulkan_icd_amdvlk_switches_to_radv_m1() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-bb0000000018", 900_000_001)
        .with_gpu("amd", "744c", "amdgpu", Some("mesa_radv"), &[])
        .with_graphics_var("AMD_VULKAN_ICD", "AMDVLK", "steam.launch_options");
    let (id, r) = b.write_with_binary_advice(&sb);
    let f = find_finding(&r, "graphics.amd_vulkan_icd");
    assert_eq!(f["action"]["operation"], "remove_declaration");
    assert_eq!(f["action"]["target"], "AMD_VULKAN_ICD");
    assert_goal_and_undo(&f);

    let show_txt = stdout_str(&sb.run(BIN_ALIAS, &["snapshot", "show", &id]));
    let steam_line = show_txt
        .lines()
        .find(|l| l.trim_start().starts_with("Steam:"))
        .expect("Steam line");
    assert!(
        !steam_line.contains("AMD_VULKAN_ICD=AMDVLK"),
        "expected AMD_VULKAN_ICD=AMDVLK removed in Steam launch options:\n{steam_line}"
    );
    let goverlay_section = show_txt
        .split("GOverlay [Env]:")
        .nth(1)
        .expect("GOverlay [Env] section");
    assert!(
        goverlay_section.contains("Remove AMD_VULKAN_ICD"),
        "expected Remove AMD_VULKAN_ICD note in GOverlay section:\n{goverlay_section}"
    );
}

#[test]
fn tier1_f1_nvapi_policy_disable_hide_and_nvidia_libs_m1() {
    let sb = Sandbox::new();

    // 1. PROTON_DISABLE_NVAPI=1 on NVIDIA + DLSS -> RemoveDeclaration PROTON_DISABLE_NVAPI
    let b_disable =
        SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000014", 900_000_001)
            .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12", "nvngx"])
            .with_role_marker(2, "dlss_component")
            .with_proton_var("PROTON_DISABLE_NVAPI", "1", "steam.launch_options");
    let f_disable = find_finding(&reassess(&sb, &b_disable), "proton.nvapi_policy");
    assert_eq!(f_disable["action"]["operation"], "remove_declaration");
    assert_eq!(f_disable["action"]["target"], "PROTON_DISABLE_NVAPI");
    assert_goal_and_undo(&f_disable);

    // 2. PROTON_HIDE_NVIDIA_GPU=1 + PROTON_DLSS_UPGRADE=1 -> RemoveDeclaration PROTON_HIDE_NVIDIA_GPU
    let b_hide = SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000015", 900_000_001)
        .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "dlss_component")
        .with_proton_var("PROTON_HIDE_NVIDIA_GPU", "1", "steam.launch_options")
        .with_proton_var("PROTON_DLSS_UPGRADE", "1", "steam.launch_options");
    let f_hide = find_finding(&reassess(&sb, &b_hide), "proton.nvapi_policy");
    assert_eq!(f_hide["action"]["operation"], "remove_declaration");
    assert_eq!(f_hide["action"]["target"], "PROTON_HIDE_NVIDIA_GPU");
    assert_goal_and_undo(&f_hide);

    // 3. PROTON_NVIDIA_LIBS=1 on AMD-only host -> RemoveDeclaration PROTON_NVIDIA_LIBS
    let b_amd_libs =
        SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000016", 900_000_001)
            .with_gpu("amd", "744c", "amdgpu", Some("mesa_radv"), &[])
            .with_proton_var("PROTON_NVIDIA_LIBS", "1", "steam.launch_options");
    let f_amd_libs = find_finding(&reassess(&sb, &b_amd_libs), "proton.nvapi_policy");
    assert_eq!(f_amd_libs["action"]["operation"], "remove_declaration");
    assert_eq!(f_amd_libs["action"]["target"], "PROTON_NVIDIA_LIBS");
    assert_goal_and_undo(&f_amd_libs);

    // 4. PROTON_NVIDIA_LIBS=1 + PROTON_USE_WOW64=1 on NVIDIA host -> RemoveDeclaration PROTON_NVIDIA_LIBS
    let b_wow_libs =
        SnapshotBuilder::windows_steam("steam-native-900000001-aa0000000017", 900_000_001)
            .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
            .with_proton_var("PROTON_NVIDIA_LIBS", "1", "steam.launch_options")
            .with_proton_var("PROTON_USE_WOW64", "1", "steam.launch_options");
    let f_wow_libs = find_finding(&reassess(&sb, &b_wow_libs), "proton.nvapi_policy");
    assert_eq!(f_wow_libs["action"]["operation"], "remove_declaration");
    assert_eq!(f_wow_libs["action"]["target"], "PROTON_NVIDIA_LIBS");
    assert_goal_and_undo(&f_wow_libs);
}

// ============================================================================
// Tier 1: F4 — Launch Options & GOverlay [Env] Synthesis (>= 5)
// ============================================================================

#[test]
fn tier1_f4_steam_launch_synthesis_and_goverlay_env_text() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-cc0000000001", 900_000_001)
        .with_gpu(
            "nvidia",
            "2c02",
            "nvidia",
            Some("nvidia_proprietary"),
            &["ext_descriptor_heap"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "dlss_component");
    let (id, _) = b.write_with_binary_advice(&sb);

    let out = sb.run(BIN_MAIN, &["snapshot", "show", &id]);
    assert_eq!(out.status.code(), Some(0));
    let txt = stdout_str(&out);
    assert!(txt.contains("Suggested launch options:"));
    assert!(txt.contains("Steam:"));
    assert!(txt.contains("PROTON_USE_NTSYNC=1"));
    assert!(txt.contains("PROTON_DLSS_UPGRADE=1"));
    assert!(txt.contains("VKD3D_CONFIG=descriptor_heap"));
    assert!(txt.contains("game-performance %command%"));

    let goverlay_section = txt
        .split("GOverlay [Env]:")
        .nth(1)
        .expect("GOverlay [Env] section");
    assert!(goverlay_section.contains("__GL_SHADER_DISK_CACHE_SIZE=12884901888"));
    assert!(!goverlay_section.contains("%command%"));
}

#[test]
fn tier1_f4_launch_synthesis_preserves_gamescope_mangoapp_fgmod_and_trailing_args_m1() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-cc0000000002", 900_000_001)
        .with_gpu(
            "nvidia",
            "2c02",
            "nvidia",
            Some("nvidia_proprietary"),
            &["ext_descriptor_heap"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"]);
    b.report["launch"]["chain"] = json!({
        "status": "supported",
        "wrappers": ["gamescope", "goverlay_fgmod"],
        "gamescope": [{
            "wrapper_index": 0,
            "source": "steam.launch_options",
            "limits": [{ "kind": "foreground", "value": 144 }],
            "mangoapp_requested": true,
            "flags": ["-W", "2560", "-H", "1440", "-r", "144", "--mangoapp"]
        }],
        "trailing_args": ["-novid", "+fps_max", "0"],
        "fgmod_invocation": "bare"
    });
    // Preserving full gamescope flags + --mangoapp + fgmod + trailing game args (M1 F4)
    let (id, _) = b.write_with_binary_advice(&sb);
    let out = sb.run(BIN_ALIAS, &["snapshot", "show", &id]);
    assert_eq!(out.status.code(), Some(0));
    let txt = stdout_str(&out);
    let steam_line = txt
        .lines()
        .find(|l| l.trim_start().starts_with("Steam:"))
        .expect("Steam suggested launch line");
    assert!(
        steam_line.contains("gamescope")
            && steam_line.contains("-W 2560")
            && steam_line.contains("--mangoapp"),
        "expected gamescope + flags + --mangoapp preserved in:\n{steam_line}"
    );
    assert!(
        steam_line.contains("fgmod"),
        "expected fgmod preserved in:\n{steam_line}"
    );
    assert!(
        steam_line.ends_with("%command% -novid +fps_max 0"),
        "expected trailing game args preserved in:\n{steam_line}"
    );
}

#[test]
fn tier1_f4_non_steam_launcher_snippet_faugus_lutris_heroic_m1() {
    let sb = Sandbox::new();
    for (launcher, instance, key) in [
        ("lutris", "lutris-native", "lutris-native-cc0000000003"),
        ("heroic", "heroic-native", "heroic-native-cc0000000004"),
        ("faugus", "faugus-native", "faugus-native-cc0000000005"),
    ] {
        let mut b = SnapshotBuilder::windows_steam(key, 900_000_001)
            .set_launcher(launcher, "native", instance, key);
        let (id, _) = b.write_with_binary_advice(&sb);
        let out = sb.run(BIN_MAIN, &["snapshot", "show", &id]);
        assert_eq!(out.status.code(), Some(0));
        let txt = stdout_str(&out);
        assert!(txt.contains("Suggested launch options:"));
        if launcher == "faugus" {
            assert!(
                txt.contains("Faugus") && txt.contains("PROTON_USE_NTSYNC=1"),
                "expected Faugus launch snippet in:\n{txt}"
            );
        } else {
            assert!(
                txt.contains("PROTON_USE_NTSYNC=1") && !txt.contains("%command%"),
                "expected non-Steam env snippet without %command% for {launcher}:\n{txt}"
            );
        }
    }
}

#[test]
fn tier1_f4_baseline_snippet_when_all_keep_m1() {
    let sb = Sandbox::new();
    // Every applicable proactive rule is already enabled -> all findings are Keep.
    // M1 F4 must still synthesize a verified baseline launch snippet.
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-cc0000000006", 900_000_001)
        .with_proton_var("PROTON_USE_NTSYNC", "1", "steam.launch_options")
        .with_proton_var("PROTON_ENABLE_WAYLAND", "1", "steam.launch_options")
        .with_proton_var("PROTON_LOCAL_SHADER_CACHE", "1", "steam.launch_options")
        .with_proton_var("PROTON_USE_PIPEWIRE", "1", "steam.launch_options");
    b.report["launch"]["chain"]["wrappers"] = json!(["game_performance"]);
    let (id, _) = b.write_with_binary_advice(&sb);

    let out = sb.run(BIN_MAIN, &["snapshot", "show", &id]);
    assert_eq!(out.status.code(), Some(0));
    let txt = stdout_str(&out);
    assert!(
        txt.contains("Suggested launch options:") && txt.contains("PROTON_USE_NTSYNC=1"),
        "expected verified baseline launch snippet when all rules are Keep:\n{txt}"
    );
}

#[test]
fn tier1_f4_changes_bullets_in_cli_launch_output_m1() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-cc0000000007", 900_000_001)
        .with_graphics_var("DXVK_STATE_CACHE", "0", "steam.launch_options");
    let (id, _) = b.write_with_binary_advice(&sb);

    let out = sb.run(BIN_ALIAS, &["snapshot", "show", &id]);
    assert_eq!(out.status.code(), Some(0));
    let txt = stdout_str(&out);
    let launch_section = txt
        .split("Suggested launch options:")
        .nth(1)
        .expect("Suggested launch options section");
    assert!(
        launch_section.contains("Set PROTON_USE_NTSYNC=1")
            && launch_section.contains("Remove DXVK_STATE_CACHE"),
        "expected changes bullets in CLI Suggested launch options:\n{launch_section}"
    );
}

// ============================================================================
// Tier 1: F5 — Surfaced Per-Game & Host Diagnostics (>= 5)
// ============================================================================

#[test]
fn tier1_f5_cli_surfaces_pe_apis_arch_and_upscaler_components() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-dd0000000001", 900_000_001)
        .with_binary(
            1,
            "executable",
            "pe32_plus",
            "x86_64",
            &["d3d12", "dxgi", "nvngx", "streamline"],
        )
        .with_role_marker(2, "dlss_component")
        .with_role_marker(3, "xess_component");
    let id = b.write_to_sandbox(&sb);

    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("Static binaries: 1 usable / 3 attempted"));
    assert!(txt.contains("pe32_plus, x86_64; file version 1.2.3.4"));
    assert!(txt.contains("d3d12, dxgi, nvngx, streamline"));
    assert!(txt.contains("(dlss_component)"));
    assert!(txt.contains("(xess_component)"));
}

#[test]
fn tier1_f5_cli_surfaces_runner_capabilities_and_app_defaults() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-dd0000000002", 900_000_001);
    b.report["runner"]["app_defaults"] = json!({
        "source": "runner.protonfixes",
        "vkd3d_config_tokens": ["no_upload_hvv"]
    });
    let id = b.write_to_sandbox(&sb);

    let json_val = parse_json(&sb.run(BIN_MAIN, &["snapshot", "show", &id, "--json"]));
    let rep = &json_val["capture"]["report"];
    assert_eq!(rep["runner"]["capabilities"]["script_scanned"], true);
    assert!(
        rep["runner"]["capabilities"]["supported_vars"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "PROTON_USE_NTSYNC")
    );
    assert_eq!(
        rep["runner"]["app_defaults"]["vkd3d_config_tokens"],
        json!(["no_upload_hvv"])
    );

    let txt = stdout_str(&sb.run(BIN_ALIAS, &["snapshot", "show", &id]));
    assert!(txt.contains("Runner selection: proton-cachyos"));
    assert!(txt.contains("Runner metadata: family cachyos proton; version 10.0.20261101-slr"));
    assert!(txt.contains("DXVK · Selected runner: 3.1.1"));
    assert!(txt.contains("VKD3D-Proton · Selected runner: 3.1.0"));

    // Behavioral check: runner_app_defaults with descriptor_heap drives graphics.vkd3d_descriptor_heap -> Keep
    let mut b_def =
        SnapshotBuilder::windows_steam("steam-native-900000001-dd0000000007", 900_000_001)
            .with_gpu(
                "nvidia",
                "2c02",
                "nvidia",
                Some("nvidia_proprietary"),
                &["ext_descriptor_heap"],
            )
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"]);
    b_def.report["runner"]["app_defaults"] = json!({
        "source": "runner.protonfixes",
        "vkd3d_config_tokens": ["descriptor_heap"]
    });
    let r_def = reassess(&sb, &b_def);
    let f_heap = find_finding(&r_def, "graphics.vkd3d_descriptor_heap");
    assert_eq!(f_heap["action"]["operation"], "keep");
    assert_eq!(f_heap["action"]["target"], "VKD3D_CONFIG");
    assert!(
        f_heap["basis"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str().is_some_and(|s| s.contains("runner.protonfixes"))),
        "expected runner.protonfixes in basis: {:?}",
        f_heap["basis"]
    );
}

#[test]
fn tier1_f5_cli_surfaces_host_capabilities_and_vulkan_devices() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-dd0000000003", 900_000_001)
        .with_gpu(
            "nvidia",
            "2c02",
            "nvidia",
            Some("nvidia_proprietary"),
            &["ext_descriptor_heap", "nv_low_latency2"],
        );
    let id = b.write_to_sandbox(&sb);

    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("System: kernel 6.14.0; session wayland"));
    assert!(txt.contains("GPU: nvidia PCI 2c02 | driver nvidia"));
    assert!(txt.contains(
        "Vulkan probe: nvidia PCI 2c02 | NVIDIA proprietary 25.0.0 | API 1.4.357 | extensions: VK_EXT_descriptor_heap, VK_NV_low_latency2"
    ));
    assert!(txt.contains(
        "Host capabilities: distro cachyos | ntsync available | sched_ext enabled | pipewire present | game-performance installed"
    ));
}

#[test]
fn tier1_f5_cli_surfaces_active_vs_conflicting_proton_and_graphics_settings() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-dd0000000004", 900_000_001)
        .with_proton_var("PROTON_USE_NTSYNC", "1", "steam.launch_options")
        .with_proton_var("PROTON_NO_NTSYNC", "1", "goverlay.selected_config")
        .with_graphics_var("VKD3D_CONFIG", "descriptor_heap", "steam.launch_options");
    b.report["launch"]["environment_layers"] = json!([
        {
            "source": "steam_launch_options",
            "values": { "PROTON_USE_WINED3D": { "kind": "boolean", "value": true } }
        },
        {
            "source": "goverlay_config",
            "values": { "PROTON_USE_WINED3D": { "kind": "boolean", "value": false } }
        }
    ]);
    let id = b.write_to_sandbox(&sb);

    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("Proton launch configuration:"));
    assert!(txt.contains("PROTON_USE_NTSYNC=1"));
    assert!(txt.contains("PROTON_NO_NTSYNC=1"));
    assert!(txt.contains("GPU and rendering configuration:"));
    assert!(txt.contains("VKD3D_CONFIG=descriptor_heap"));
    assert!(txt.contains("Configuration overlap: PROTON_USE_WINED3D — different values"));
}

#[test]
fn tier1_f5_cli_surfaces_frame_pacing_and_gamescope_limits() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-dd0000000005", 900_000_001);
    b.report["launch"]["chain"] = json!({
        "status": "supported",
        "wrappers": ["gamescope"],
        "gamescope": [{
            "wrapper_index": 0,
            "source": "steam.launch_options",
            "limits": [
                { "kind": "foreground", "value": 144 },
                { "kind": "background", "value": 30 }
            ],
            "mangoapp_requested": true
        }]
    });
    let id = b.write_to_sandbox(&sb);

    let txt = stdout_str(&sb.run(BIN_ALIAS, &["snapshot", "show", &id]));
    assert!(txt.contains("Gamescope 1 configured limits"));
    assert!(txt.contains("Foreground rate (--nested-refresh): 144 FPS"));
    assert!(txt.contains("Background rate (--nested-unfocused-refresh): 30 FPS"));
    assert!(txt.contains("Mangoapp requested: true"));
}

#[test]
fn tier1_f5_cli_surfaces_anti_cheat_hints_and_diagnostics_overview_m1() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-dd0000000006", 900_000_001)
        .with_gpu(
            "nvidia",
            "2c02",
            "nvidia",
            Some("nvidia_proprietary"),
            &["ext_descriptor_heap"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "dlss_component")
        .with_proton_var("PROTON_DLSS_UPGRADE", "1", "steam.launch_options");
    b.report["inspection"]["anti_cheat_hints"] = json!(["easy_anti_cheat", "battl_eye"]);
    let id = b.write_to_sandbox(&sb);

    // CLI JSON exposes anti_cheat_hints and structured runner/system/binary diagnostics,
    // and reassess surfaces anti-cheat impact in findings.
    let show_json = parse_json(&sb.run(BIN_MAIN, &["snapshot", "show", &id, "--json"]));
    assert_eq!(
        show_json["capture"]["report"]["inspection"]["anti_cheat_hints"],
        json!(["easy_anti_cheat", "battl_eye"])
    );
    let r = parse_json(&sb.run(BIN_ALIAS, &["snapshot", "reassess", &id, "--json"]));
    let f = find_finding(&r, "proton.dlss_upgrade");
    assert_eq!(f["action"]["operation"], "remove_declaration");
    assert!(
        f["basis"][0]
            .as_str()
            .unwrap()
            .contains("Easy Anti-Cheat and BattlEye")
    );
}

// ============================================================================
// Tier 2: Boundary & Adversarial Cases (F1, F2, F4, F5, F6, F12)
// ============================================================================

#[test]
fn tier2_f1_wayland_removed_on_x11_and_inside_gamescope() {
    let sb = Sandbox::new();

    // 1. X11 session + PROTON_ENABLE_WAYLAND=1 -> RemoveDeclaration
    let mut b_x11 =
        SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000001", 900_000_001)
            .with_proton_var("PROTON_ENABLE_WAYLAND", "1", "steam.launch_options");
    b_x11.report["system"]["session"] = json!("x11");
    let f_x11 = find_finding(&reassess(&sb, &b_x11), "proton.wayland");
    assert_eq!(f_x11["action"]["operation"], "remove_declaration");
    assert_eq!(f_x11["action"]["target"], "PROTON_ENABLE_WAYLAND");
    assert_goal_and_undo(&f_x11);

    // 2. Wayland + Gamescope + PROTON_USE_WAYLAND=1 -> RemoveDeclaration PROTON_USE_WAYLAND
    let mut b_gs =
        SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000002", 900_000_001)
            .with_proton_var("PROTON_USE_WAYLAND", "1", "steam.launch_options");
    b_gs.report["launch"]["chain"]["wrappers"] = json!(["gamescope"]);
    let f_gs = find_finding(&reassess(&sb, &b_gs), "proton.wayland");
    assert_eq!(f_gs["action"]["operation"], "remove_declaration");
    assert_eq!(f_gs["action"]["target"], "PROTON_USE_WAYLAND");
    assert_goal_and_undo(&f_gs);
}

#[test]
fn tier2_f1_proton_script_omits_var_suppresses_set_and_flags_unused() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000003", 900_000_001)
        .with_proton_var("PROTON_USE_WOW64", "1", "steam.launch_options")
        .with_proton_var("PROTON_LOG", "1", "steam.launch_options");
    // Runner script scanned, empty supported_vars
    b.report["runner"]["capabilities"]["supported_vars"] = json!([]);
    let r = reassess(&sb, &b);

    for rule_id in [
        "proton.ntsync",
        "proton.wayland",
        "proton.local_shader_cache",
        "proton.pipewire",
    ] {
        assert!(
            maybe_finding(&r, rule_id).is_none(),
            "{rule_id} must not trigger Set when runner script omits var"
        );
    }
    let f_unsup = find_finding(&r, "proton.unsupported_flag");
    assert_eq!(f_unsup["action"]["operation"], "remove_declaration");
    assert_eq!(f_unsup["action"]["target"], "PROTON_USE_WOW64");
    assert_goal_and_undo(&f_unsup);
}

#[test]
fn tier2_f1_interrupted_guard_withholds_all_proactive_and_catalog_actions() {
    let sb = Sandbox::new();
    for state in ["aborted", "blocked"] {
        let mut b =
            SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000004", 900_000_001);
        b.report["status"] = json!(state);
        b.report["guard"]["state"] = json!(state);
        b.report["guard"]["reason"] = json!("target_running");
        let r = reassess(&sb, &b);
        for f in r["advice"]["findings"].as_array().unwrap() {
            assert!(
                f["action"].is_null(),
                "interrupted guard ({state}) must withhold action for {}",
                f["rule_id"]
            );
        }
        let id = b.write_to_sandbox(&sb);
        let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
        assert!(!txt.contains("Suggested launch options:"));
    }
}

#[test]
fn tier2_f1_mixed_32_and_64bit_exes_withhold_wow64_and_laa_removal() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000005", 900_000_001)
        .with_binary(1, "executable", "pe32", "x86", &["d3d9"])
        .with_binary(2, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_proton_var(
            "PROTON_FORCE_LARGE_ADDRESS_AWARE",
            "1",
            "steam.launch_options",
        );
    let r = reassess(&sb, &b);
    assert!(
        maybe_finding(&r, "proton.wow64_and_laa").is_none(),
        "mixed 32+64 bit executables must withhold both WoW64 Set and LAA removal"
    );
}

#[test]
fn tier2_f1_hdr_with_wayland_already_set_or_gamescope_no_redundant_action() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000006", 900_000_001)
        .with_proton_var("PROTON_ENABLE_HDR", "1", "steam.launch_options")
        .with_proton_var("PROTON_ENABLE_WAYLAND", "1", "steam.launch_options");
    let r = reassess(&sb, &b);
    assert!(maybe_finding(&r, "proton.hdr_prerequisites").is_none());
}

#[test]
fn tier2_f1_wayland_hdr_dedup_and_x11_both_removed() {
    let sb = Sandbox::new();

    // Wayland + PROTON_ENABLE_HDR=1 without PROTON_ENABLE_WAYLAND -> single Set("PROTON_ENABLE_WAYLAND", 1)
    let mut b_wl =
        SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000007", 900_000_001)
            .with_proton_var("PROTON_ENABLE_HDR", "1", "steam.launch_options");
    let (id_wl, r_wl) = b_wl.write_with_binary_advice(&sb);
    let wayland_sets: Vec<_> = r_wl["advice"]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| {
            f["action"]["operation"] == "set" && f["action"]["target"] == "PROTON_ENABLE_WAYLAND"
        })
        .collect();
    assert_eq!(wayland_sets.len(), 1);
    let txt_wl = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id_wl]));
    assert_eq!(txt_wl.matches("Set PROTON_ENABLE_WAYLAND=1").count(), 1);

    // X11 + PROTON_ENABLE_WAYLAND=1 + PROTON_ENABLE_HDR=1 -> both flagged for removal
    let mut b_x11 =
        SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000008", 900_000_001)
            .with_proton_var("PROTON_ENABLE_WAYLAND", "1", "steam.launch_options")
            .with_proton_var("PROTON_ENABLE_HDR", "1", "steam.launch_options");
    b_x11.report["system"]["session"] = json!("x11");
    let r_x11 = reassess(&sb, &b_x11);
    let f_wl = find_finding(&r_x11, "proton.wayland");
    assert_eq!(f_wl["action"]["operation"], "remove_declaration");
    assert_eq!(f_wl["action"]["target"], "PROTON_ENABLE_WAYLAND");
    let f_hdr = find_finding(&r_x11, "proton.hdr_prerequisites");
    assert_eq!(f_hdr["action"]["operation"], "remove_declaration");
    assert_eq!(f_hdr["action"]["target"], "PROTON_ENABLE_HDR");
}

#[test]
fn tier2_f2_anti_cheat_eac_and_battleye_remove_dlss_fsr4_suppress_xess() {
    let sb = Sandbox::new();
    for ac in ["easy_anti_cheat", "battl_eye"] {
        let mut b =
            SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000001", 900_000_001)
                .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
                .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
                .with_role_marker(2, "dlss_component")
                .with_role_marker(3, "fsr31_component")
                .with_role_marker(4, "xess_component")
                .with_proton_var("PROTON_DLSS_UPGRADE", "1", "steam.launch_options")
                .with_proton_var("PROTON_FSR4_UPGRADE", "1", "steam.launch_options");
        b.report["inspection"]["anti_cheat_hints"] = json!([ac]);

        let r = reassess(&sb, &b);
        let f_dlss = find_finding(&r, "proton.dlss_upgrade");
        assert_eq!(f_dlss["action"]["operation"], "remove_declaration");
        assert_eq!(f_dlss["action"]["target"], "PROTON_DLSS_UPGRADE");
        assert_goal_and_undo(&f_dlss);

        let f_fsr = find_finding(&r, "proton.fsr4_upgrade");
        assert_eq!(f_fsr["action"]["operation"], "remove_declaration");
        assert_eq!(f_fsr["action"]["target"], "PROTON_FSR4_UPGRADE");
        assert_goal_and_undo(&f_fsr);

        assert!(
            maybe_finding(&r, "proton.xess_upgrade").is_none(),
            "anti-cheat `{ac}` must suppress PROTON_XESS_UPGRADE Set"
        );
    }
}

#[test]
fn tier2_f2_absent_dll_and_wrong_gpu_vendor_remove_upscalers() {
    let sb = Sandbox::new();

    // 1. NVIDIA host, completed binary scan with NO DLSS/XeSS DLLs -> RemoveDeclaration
    let b_nodll =
        SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000002", 900_000_001)
            .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
            .with_proton_var("PROTON_DLSS_UPGRADE", "1", "steam.launch_options")
            .with_proton_var("PROTON_XESS_UPGRADE", "1", "steam.launch_options")
            .with_proton_var("PROTON_FSR4_UPGRADE", "1", "steam.launch_options");
    let r = reassess(&sb, &b_nodll);
    let f_dlss = find_finding(&r, "proton.dlss_upgrade");
    assert_eq!(f_dlss["action"]["operation"], "remove_declaration");
    assert_goal_and_undo(&f_dlss);
    let f_xess = find_finding(&r, "proton.xess_upgrade");
    assert_eq!(f_xess["action"]["operation"], "remove_declaration");
    assert_goal_and_undo(&f_xess);
    let f_fsr = find_finding(&r, "proton.fsr4_upgrade");
    assert_eq!(f_fsr["action"]["operation"], "remove_declaration");
    assert_goal_and_undo(&f_fsr);

    // 2. AMD-only host with PROTON_DLSS_UPGRADE=1 -> RemoveDeclaration
    let b_amd = SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000003", 900_000_001)
        .with_gpu("amd", "744c", "amdgpu", Some("mesa_radv"), &[])
        .with_role_marker(1, "dlss_component")
        .with_proton_var("PROTON_DLSS_UPGRADE", "1", "steam.launch_options");
    let f_amd_dlss = find_finding(&reassess(&sb, &b_amd), "proton.dlss_upgrade");
    assert_eq!(f_amd_dlss["action"]["operation"], "remove_declaration");
    assert_goal_and_undo(&f_amd_dlss);
}

#[test]
fn tier2_f2_dxvk_1_and_2_version_boundaries_for_obsolete_flags() {
    let sb = Sandbox::new();

    // DXVK 2.6: DXVK_FRAME_RATE is NOT obsolete; DXVK_ASYNC=1 IS obsolete
    let mut b2 = SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000004", 900_000_001)
        .with_context_env("DXVK_FRAME_RATE", "60", "steam.launch_options")
        .with_graphics_var("DXVK_ASYNC", "1", "steam.launch_options");
    b2.report["runner"]["components"][0]["tag"] =
        json!({ "major": 2, "minor": 6, "patch": 0, "commits_after_tag": null });
    let f2 = find_finding(&reassess(&sb, &b2), "graphics.obsolete_dxvk");
    assert_eq!(f2["action"]["target"], "DXVK_ASYNC");
    assert_goal_and_undo(&f2);

    // DXVK 1.10: DXVK_ASYNC=1 is NOT flagged as obsolete
    let mut b1 = SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000005", 900_000_001)
        .with_graphics_var("DXVK_ASYNC", "1", "steam.launch_options");
    b1.report["runner"]["components"][0]["tag"] =
        json!({ "major": 1, "minor": 10, "patch": 3, "commits_after_tag": null });
    assert!(maybe_finding(&reassess(&sb, &b1), "graphics.obsolete_dxvk").is_none());
}

#[test]
fn tier2_f2_vkd3d_descriptor_heap_withheld_on_missing_ext_or_unsupported_version() {
    let sb = Sandbox::new();

    // 1. Missing VK_EXT_descriptor_heap on GPU -> Keep (never Set)
    let b_noext =
        SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000006", 900_000_001)
            .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"]);
    let r_noext = reassess(&sb, &b_noext);
    if let Some(f) = maybe_finding(&r_noext, "graphics.vkd3d_descriptor_heap") {
        assert_eq!(f["action"]["operation"], "keep");
        assert_goal_and_undo(f);
    }

    // 2. Old VKD3D-Proton 2.14 -> Keep (never Set)
    let mut b_old =
        SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000007", 900_000_001)
            .with_gpu(
                "nvidia",
                "2c02",
                "nvidia",
                Some("nvidia_proprietary"),
                &["ext_descriptor_heap"],
            )
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"]);
    b_old.report["runner"]["components"][1]["revision"] = json!("1".repeat(40));
    b_old.report["runner"]["components"][1]["tag"] =
        json!({ "major": 2, "minor": 14, "patch": 0, "commits_after_tag": null });
    let r_old = reassess(&sb, &b_old);
    if let Some(f) = maybe_finding(&r_old, "graphics.vkd3d_descriptor_heap") {
        assert_eq!(f["action"]["operation"], "keep");
        assert_goal_and_undo(f);
    }
}

#[test]
fn tier2_f2_nvidia_cache_with_missing_host_caps_or_multi_gpu_boundaries() {
    let sb = Sandbox::new();

    // Missing host_capabilities (legacy snapshot) -> does not emit nvidia_shader_cache
    let mut b_nohc =
        SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000008", 900_000_001)
            .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[]);
    b_nohc.report["system"]["host_capabilities"] = Value::Null;
    assert!(maybe_finding(&reassess(&sb, &b_nohc), "graphics.nvidia_shader_cache").is_none());

    // Hybrid AMD+NVIDIA with RADV_DEBUG -> does NOT remove RADV_DEBUG because AMD GPU is present
    let b_hybrid =
        SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000009", 900_000_001)
            .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
            .with_gpu("amd", "744c", "amdgpu", Some("mesa_radv"), &[])
            .with_graphics_var("RADV_DEBUG", "allbos", "steam.launch_options");
    let f_hyb = find_finding(&reassess(&sb, &b_hybrid), "graphics.nvidia_shader_cache");
    assert_eq!(f_hyb["action"]["target"], "__GL_SHADER_DISK_CACHE_SIZE");
    assert_goal_and_undo(&f_hyb);
}

#[test]
fn tier2_f2_optiscaler_anticheat_and_sdl_alias_cleanup_m1() {
    let sb = Sandbox::new();

    // 1. OptiScaler + EasyAntiCheat / BattlEye -> RemoveDeclaration PROTON_USE_OPTISCALER
    for ac in ["easy_anti_cheat", "battl_eye"] {
        let mut b_opt =
            SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000010", 900_000_001)
                .with_proton_var("PROTON_USE_OPTISCALER", "1", "steam.launch_options");
        b_opt.report["inspection"]["anti_cheat_hints"] = json!([ac]);
        let f_opt = find_finding(&reassess(&sb, &b_opt), "proton.optiscaler_anticheat");
        assert_eq!(f_opt["action"]["operation"], "remove_declaration");
        assert_eq!(f_opt["action"]["target"], "PROTON_USE_OPTISCALER");
        assert_goal_and_undo(&f_opt);
    }

    // 2. PROTON_PREFER_SDL=1 + PROTON_USE_SDL=1 -> RemoveDeclaration PROTON_PREFER_SDL
    let b_sdl = SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000011", 900_000_001)
        .with_proton_var("PROTON_PREFER_SDL", "1", "steam.launch_options")
        .with_proton_var("PROTON_USE_SDL", "1", "steam.launch_options");
    let f_sdl = find_finding(&reassess(&sb, &b_sdl), "proton.sdl_alias");
    assert_eq!(f_sdl["action"]["operation"], "remove_declaration");
    assert_eq!(f_sdl["action"]["target"], "PROTON_PREFER_SDL");
    assert_goal_and_undo(&f_sdl);
}

#[test]
fn tier2_f2_fsr4_hybrid_gpu_suppressed_without_pci_selector_m1() {
    let sb = Sandbox::new();
    let b = SnapshotBuilder::windows_steam("steam-native-900000001-ff0000000012", 900_000_001)
        .with_gpu("intel", "a7a0", "i915", Some("mesa_anv"), &[])
        .with_gpu(
            "amd",
            "744c",
            "amdgpu",
            Some("mesa_radv"),
            &["ext_descriptor_heap"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "fsr31_component");
    let r = reassess(&sb, &b);
    let f = find_finding(&r, "proton.fsr4_upgrade");
    assert!(
        f["action"].is_null(),
        "hybrid GPU without PCI selector must suppress Set action, got: {}",
        f["action"]
    );
    assert_goal_and_undo(&f);
    let missing = f["missing"].as_array().expect("missing array");
    assert!(
        missing.iter().any(|m| {
            m.as_str()
                .is_some_and(|s| s.contains("MESA_VK_DEVICE_SELECT") && s.contains("DRI_PRIME"))
        }),
        "expected missing to mention MESA_VK_DEVICE_SELECT and DRI_PRIME: {missing:?}"
    );
}

#[test]
fn tier2_f1_dxvk_d3d8_absent_dll_and_wined3d_suppression_m1() {
    let sb = Sandbox::new();

    // 1. Complete 64-bit D3D12 scan (no d3d8.dll) + PROTON_DXVK_D3D8=1 -> RemoveDeclaration
    let b_absent =
        SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000007", 900_000_001)
            .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
            .with_proton_var("PROTON_DXVK_D3D8", "1", "steam.launch_options");
    let f_absent = find_finding(&reassess(&sb, &b_absent), "proton.dxvk_d3d8");
    assert_eq!(f_absent["action"]["operation"], "remove_declaration");
    assert_eq!(f_absent["action"]["target"], "PROTON_DXVK_D3D8");
    assert_goal_and_undo(&f_absent);

    // 2. 32-bit D3D8 binary + PROTON_USE_WINED3D=1 -> proton.dxvk_d3d8 suppressed
    let b_wined3d =
        SnapshotBuilder::windows_steam("steam-native-900000001-ee0000000008", 900_000_001)
            .with_binary(1, "executable", "pe32", "x86", &["d3d8"])
            .with_proton_var("PROTON_USE_WINED3D", "1", "steam.launch_options");
    assert!(
        maybe_finding(&reassess(&sb, &b_wined3d), "proton.dxvk_d3d8").is_none(),
        "PROTON_USE_WINED3D=1 must suppress proton.dxvk_d3d8"
    );
}

#[test]
fn tier2_f4_launch_options_shell_metacharacters_never_emitted() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-110000000001", 900_000_001);
    b.report["launch"]["facts"]["diagnostics"] = json!(["omitted_environment"]);
    let (id, _) = b.write_with_binary_advice(&sb);
    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("Suggested launch options:"));
    assert_no_leaks(&txt, &["$(", "`", "SYNTHETIC_SECRET_DO_NOT_EXPORT"]);
}

#[test]
fn tier2_f4_unresolved_launch_chain_withholds_proactive_synthesis() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-110000000002", 900_000_001);
    b.report["launch"]["chain"]["status"] = json!("unsupported");
    let (id, r) = b.write_with_binary_advice(&sb);
    // Unresolved launch chain withholds edit_location / proactive Set actions
    for f in r["advice"]["findings"].as_array().unwrap() {
        assert!(
            f["action"].is_null(),
            "unsupported chain must withhold {}",
            f["rule_id"]
        );
    }
    let txt = stdout_str(&sb.run(BIN_ALIAS, &["snapshot", "show", &id]));
    assert!(!txt.contains("Suggested launch options:"));
}

#[test]
fn tier2_f4_private_vkd3d_cache_path_never_leaks_in_launch() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-110000000003", 900_000_001)
        .with_graphics_var(
            "VKD3D_SHADER_CACHE_PATH",
            "/home/secret/cache",
            "steam.launch_options",
        )
        .with_graphics_var(
            "VK_DRIVER_FILES",
            "/home/secret/icd.json",
            "steam.launch_options",
        );
    let (id, _) = b.write_with_binary_advice(&sb);
    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert_no_leaks(
        &txt,
        &[
            "/home/secret/cache",
            "/home/secret/icd.json",
            "/home/secret",
        ],
    );
}

#[test]
fn tier2_f4_manual_launcher_withholds_suggested_launch() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("manual-demo-110000000004", 900_000_001)
        .set_launcher("manual", "manual", "manual", "manual-demo-110000000004");
    let (id, r) = b.write_with_binary_advice(&sb);
    assert!(r["advice"]["findings"].as_array().unwrap().is_empty());
    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(!txt.contains("Suggested launch options:"));
}

#[test]
fn tier2_f4_empty_proton_caps_and_no_gpu_no_spurious_launch() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-110000000005", 900_000_001);
    b.report["system"]["session"] = json!("x11");
    b.report["system"]["host_capabilities"] = json!({
        "distro": "other",
        "ntsync_device": false,
        "sched_ext_active": false,
        "pipewire_present": false,
        "game_performance_installed": false,
        "gamemoderun_installed": false,
        "mangohud_installed": false,
        "gamescope_installed": false
    });
    b.report["runner"]["capabilities"]["supported_vars"] = json!([]);
    let (id, _) = b.write_with_binary_advice(&sb);
    let txt = stdout_str(&sb.run(BIN_ALIAS, &["snapshot", "show", &id]));
    assert!(!txt.contains("Suggested launch options:"));
}

#[test]
fn tier2_f5_native_linux_scope_withholds_windows_proton_and_nvapi_advice() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-220000000001", 900_000_001);
    b.report["runner"]["execution"] = json!({
        "platform": "native_linux",
        "compatibility": "steam_linux_runtime",
        "source": "steam.appinfo",
        "steam_runtime": {
            "runtime": "sniper",
            "source": "steam.appinfo",
            "installation_found": true
        }
    });
    let r = reassess(&sb, &b);
    assert_eq!(r["execution"]["platform"], "native_linux");
    assert!(r["settings"].as_array().unwrap().is_empty());
    assert!(r["nvapi"]["features"].as_array().unwrap().is_empty());
    for f in r["advice"]["findings"].as_array().unwrap() {
        assert_ne!(f["rule_id"], "proton.ntsync");
        assert_ne!(f["rule_id"], "proton.dlss_upgrade");
    }

    let id = b.write_to_sandbox(&sb);
    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains(
        "Native game binaries: ELF executables and game entry scripts are not inspected"
    ));
    assert!(!txt.contains("DXVK-NVAPI (offline reference"));
}

#[test]
fn tier2_f5_incomplete_binary_scan_reports_coverage_gaps() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-220000000002", 900_000_001)
        .with_proton_var("PROTON_DLSS_UPGRADE", "1", "steam.launch_options")
        .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[]);
    b.report["evidence"]["coverage"] = json!([
        { "area": "game", "source": "binary_search", "issue": "limit" },
        { "area": "system", "source": "vulkan.devices", "issue": "missing" }
    ]);
    let r = reassess(&sb, &b);
    // Incomplete binary scan must NOT claim DLSS DLL is absent and remove PROTON_DLSS_UPGRADE
    assert!(maybe_finding(&r, "proton.dlss_upgrade").is_none());

    let id = b.write_to_sandbox(&sb);
    let txt = stdout_str(&sb.run(BIN_ALIAS, &["snapshot", "show", &id]));
    assert!(txt.contains("Coverage limits:"));
    assert!(txt.contains("game: binary_search"));
    assert!(txt.contains("system: vulkan.devices"));
}

#[test]
fn tier2_f5_unrecognized_version_and_private_fields_redacted_in_diagnostics() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-220000000003", 900_000_001);
    b.report["game"]["title"] = json!("/home/secret/SYNTHETIC_SECRET_DO_NOT_EXPORT=1");
    b.report["evidence"]["coverage"] = json!([
        { "area": "game", "source": "binary_search", "issue": "unreadable" }
    ]);
    let id = b.write_to_sandbox(&sb);
    // Snapshot show text and JSON must still execute without error
    let out = sb.run(BIN_MAIN, &["snapshot", "show", &id, "--json"]);
    assert_eq!(out.status.code(), Some(0));
    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "reassess", &id]));
    assert_no_leaks(&txt, &["SYNTHETIC_SECRET_DO_NOT_EXPORT", "/home/secret"]);
}

#[test]
fn tier2_f5_missing_vulkaninfo_probe_graceful_fallback() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-220000000004", 900_000_001)
        .with_gpu("nvidia", "2c02", "nvidia", None, &[]);
    b.report["evidence"]["coverage"] = json!([
        { "area": "system", "source": "vulkan.devices", "issue": "missing" }
    ]);
    let r = reassess(&sb, &b);
    // Still works cleanly; descriptor_heap is withheld without Vulkan device extensions
    if let Some(f) = maybe_finding(&r, "graphics.vkd3d_descriptor_heap") {
        assert!(f["action"].is_null());
    }
    let id = b.write_to_sandbox(&sb);
    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("GPU: nvidia PCI 2c02"));
    assert!(!txt.contains("Vulkan probe:"));
}

#[test]
fn tier2_f5_blocked_guard_withholds_system_and_binary_diagnostics() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-220000000005", 900_000_001);
    b.report["status"] = json!("blocked");
    b.report["guard"]["state"] = json!("blocked");
    b.report["guard"]["reason"] = json!("host_visibility");
    b.report["system"]["gpus"] = json!([]);
    b.report["inspection"]["binaries"] = json!([]);
    let id = b.write_to_sandbox(&sb);
    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("Status: blocked | guard: blocked (host visibility)"));
    assert!(txt.contains("Static binaries: 0 usable / 0 attempted"));
}

#[test]
fn tier2_f6_redaction_canary_across_snapshot_show_reassess_compare() {
    let sb = Sandbox::new();
    let key = "steam-native-900000001-330000000001";
    let mut b1 = SnapshotBuilder::windows_steam(key, 900_000_001)
        .with_graphics_var(
            "VKD3D_SHADER_CACHE_PATH",
            "<private path>",
            "steam.launch_options",
        )
        .with_graphics_var(
            "VK_DRIVER_FILES",
            "<private path list>",
            "steam.launch_options",
        );
    b1.report["game"]["title"] = json!("Title=/home/secret_user/SYNTHETIC_SECRET_DO_NOT_EXPORT");
    let id1 = b1.write_to_sandbox(&sb);

    let mut b2 = SnapshotBuilder::windows_steam(key, 900_000_001).with_proton_var(
        "PROTON_USE_NTSYNC",
        "1",
        "steam.launch_options",
    );
    b2.finished_unix_ms += 2000;
    let id2 = b2.write_to_sandbox(&sb);

    for args in [
        vec!["snapshot", "reassess", &id1, "--json"],
        vec!["snapshot", "reassess", &id1],
    ] {
        let out = sb.run(BIN_MAIN, &args);
        assert_no_leaks(
            &stdout_str(&out),
            &["/home/secret_user", "SYNTHETIC_SECRET_DO_NOT_EXPORT"],
        );
        assert_no_leaks(
            &stderr_str(&out),
            &["/home/secret_user", "SYNTHETIC_SECRET_DO_NOT_EXPORT"],
        );
    }

    // Private path tokens remain redacted in snapshot compare & show
    let cmp = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "compare", &id1, &id2, "--json"]));
    assert!(cmp.contains("<private path>"));
    assert!(cmp.contains("<private path list>"));
    assert_no_leaks(
        &cmp,
        &["/home/secret_user", "SYNTHETIC_SECRET_DO_NOT_EXPORT"],
    );
}

#[test]
fn tier2_f6_live_analyze_with_synthetic_pe_and_proton_script_or_host_visibility() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    let game_dir = create_steam_game(
        &steam,
        900_000_050,
        "Live Rules Title",
        "LiveRulesTitle",
        "PROTON_DLSS_UPGRADE=1 API_TOKEN=SYNTHETIC_SECRET_DO_NOT_EXPORT %command%",
        Some("synthetic-cachyos"),
    );
    write_file(
        &game_dir.join("game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    write_file(
        &game_dir.join("nvngx_dlss.dll"),
        build_pe_fixture(64, "dxgi.dll", "CreateDXGIFactory", "vkGetInstanceProcAddr"),
    );
    write_file(&game_dir.join("EasyAntiCheat/EasyAntiCheat_x64.dll"), b"MZ");
    create_steam_compat_tool(
        &steam,
        "synthetic-cachyos",
        "proton-10.0",
        "#!/usr/bin/env python3\n# PROTON_USE_NTSYNC PROTON_ENABLE_WAYLAND PROTON_DLSS_UPGRADE PROTON_LOCAL_SHADER_CACHE PROTON_USE_PIPEWIRE\n",
        Some(" 26827b131c93a1ef9e29f27e0260f1051fccbff5 dxvk (v3.1.1)\n"),
        Some(" 0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506 vkd3d-proton (v3.1)\n"),
    );
    write_file(
        &steam.join("appcache/appinfo.vdf"),
        encode_appinfo_v28(&[(
            900_000_050,
            json!({"common": {"type": "Game", "oslist": "windows"}}),
        )]),
    );

    let disc = parse_json(&sb.run(BIN_MAIN, &["discover", "--json"]));
    let key = disc["games"][0]["key"].as_str().unwrap().to_owned();
    let before = fingerprint_tree(&game_dir);

    let out = sb.run_with_env(
        BIN_MAIN,
        &["analyze", &key, "--json"],
        &[("XDG_SESSION_TYPE", "wayland")],
    );
    let val = parse_json(&out);
    assert_matches_schema("automatic-v3", &val);
    assert_eq!(fingerprint_tree(&game_dir), before);
    assert_no_leaks(
        &stdout_str(&out),
        &[
            "SYNTHETIC_SECRET_DO_NOT_EXPORT",
            sb.root().to_str().unwrap(),
        ],
    );

    if is_host_visibility_blocked(&out, Some(&val)) {
        assert_eq!(val["status"], "blocked");
        assert!(val["inspection"]["binaries"].as_array().unwrap().is_empty());
        return;
    }

    assert_eq!(out.status.code(), Some(3));
    assert_eq!(
        val["inspection"]["anti_cheat_hints"],
        json!(["easy_anti_cheat"])
    );
    assert_eq!(val["runner"]["capabilities"]["script_scanned"], true);
}

#[test]
fn tier2_f5_live_analyze_scans_protonfixes_gamefix_and_helpers() {
    let sb = Sandbox::new();
    let steam = sb.data_home().join("Steam");
    let game_dir = create_steam_game(
        &steam,
        900_000_050,
        "Protonfix Live Title",
        "ProtonfixLiveTitle",
        "%command%",
        Some("synthetic-cachyos"),
    );
    write_file(
        &game_dir.join("game.exe"),
        build_pe_fixture(
            64,
            "d3d12.dll",
            "D3D12CreateDevice",
            "vkGetInstanceProcAddr",
        ),
    );
    let runner = create_steam_compat_tool(
        &steam,
        "synthetic-cachyos",
        "1700000000 cachyos-10.0-20261101-slr",
        "#!/usr/bin/env python3\nif os.environ.get('PROTON_USE_NTSYNC'):\n    pass\n",
        Some(" 26827b131c93a1ef9e29f27e0260f1051fccbff5 dxvk (v3.1.1)\n"),
        Some(" 0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506 vkd3d-proton (v3.1)\n"),
    );
    write_file(
        &runner.join("protonfixes/util.py"),
        "def check_env(env):\n    return env.get('PROTON_FSR4_UPGRADE') or env.get('PROTON_XESS_UPGRADE')\n",
    );
    write_file(
        &runner.join("protonfixes/gamefixes-steam/900000050.py"),
        "from protonfixes import util\ndef main():\n    util.set_environment('VKD3D_CONFIG', 'descriptor_heap')\n",
    );
    write_file(
        &steam.join("appcache/appinfo.vdf"),
        encode_appinfo_v28(&[(
            900_000_050,
            json!({"common": {"type": "Game", "oslist": "windows"}}),
        )]),
    );

    let disc = parse_json(&sb.run(BIN_MAIN, &["discover", "--json"]));
    let key = disc["games"][0]["key"].as_str().unwrap().to_owned();
    let before_steam = fingerprint_tree(&steam);
    let before_game = fingerprint_tree(&game_dir);

    let out = sb.run_with_env(
        BIN_ALIAS,
        &["analyze", &key, "--json"],
        &[("XDG_SESSION_TYPE", "wayland")],
    );
    let val = parse_json(&out);
    assert_matches_schema("automatic-v3", &val);
    assert_eq!(fingerprint_tree(&steam), before_steam);
    assert_eq!(fingerprint_tree(&game_dir), before_game);
    assert_no_leaks(&stdout_str(&out), &[sb.root().to_str().unwrap()]);

    if is_host_visibility_blocked(&out, Some(&val)) {
        assert_eq!(val["status"], "blocked");
        assert_eq!(val["guard"]["state"], "blocked");
        assert!(val["inspection"]["binaries"].as_array().unwrap().is_empty());
        assert!(
            val["evidence"]["observations"]
                .as_array()
                .unwrap()
                .is_empty()
        );
        return;
    }

    assert_eq!(out.status.code(), Some(3));
    assert_eq!(val["runner"]["capabilities"]["script_scanned"], true);
    let vars = val["runner"]["capabilities"]["supported_vars"]
        .as_array()
        .expect("supported_vars array");
    assert!(vars.iter().any(|v| v == "PROTON_FSR4_UPGRADE"));
    assert!(vars.iter().any(|v| v == "PROTON_XESS_UPGRADE"));
    assert_eq!(
        val["runner"]["app_defaults"],
        json!({
            "source": "runner.protonfixes",
            "vkd3d_config_tokens": ["descriptor_heap"]
        })
    );
}

// ============================================================================
// Tier 3: Pairwise Cross-Feature Combinations (>= 8)
// ============================================================================

#[test]
fn tier3_f1_f2_ntsync_dlss_nvidia_cache_and_obsolete_dxvk_cleanup() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-440000000001", 900_000_001)
        .with_gpu(
            "nvidia",
            "2c02",
            "nvidia",
            Some("nvidia_proprietary"),
            &["ext_descriptor_heap"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12", "nvngx"])
        .with_role_marker(2, "dlss_component")
        .with_proton_var(
            "PROTON_FORCE_LARGE_ADDRESS_AWARE",
            "1",
            "steam.launch_options",
        )
        .with_graphics_var("DXVK_STATE_CACHE", "0", "steam.launch_options")
        .with_context_env("DXVK_FRAME_RATE", "144", "steam.launch_options");
    b.report["system"]["host_capabilities"]["distro"] = json!("arch");
    b.report["runner"]["selection"]["name"] = json!("GE-Proton10-1");
    b.report["launch"]["facts"]["runner"]["family"] = json!("ge_proton");
    b.report["launch"]["facts"]["runner_script"]["family"] = json!("ge_proton");

    let r = reassess(&sb, &b);
    for (rule_id, op) in [
        ("proton.ntsync", "set"),
        ("proton.dlss_upgrade", "set"),
        ("proton.local_shader_cache", "set"),
        ("proton.pipewire", "set"),
        ("graphics.nvidia_shader_cache", "set"),
        ("proton.wow64_and_laa", "remove_declaration"),
        ("graphics.obsolete_dxvk", "remove_declaration"),
        ("graphics.vkd3d_descriptor_heap", "set"),
    ] {
        let f = find_finding(&r, rule_id);
        assert_eq!(f["action"]["operation"], op, "rule `{rule_id}`");
        assert_goal_and_undo(&f);
    }
    assert!(maybe_finding(&r, "proton.wayland").is_none());
}

#[test]
fn tier3_f1_f4_proactive_rules_synthesize_complete_steam_and_goverlay_launch() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-440000000002", 900_000_001)
        .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_proton_var(
            "PROTON_FORCE_LARGE_ADDRESS_AWARE",
            "1",
            "steam.launch_options",
        )
        .with_graphics_var("DXVK_STATE_CACHE", "0", "steam.launch_options");
    b.report["launch"]["chain"]["wrappers"] = json!(["mangohud"]);
    let (id, _) = b.write_with_binary_advice(&sb);

    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    let steam_line = txt
        .lines()
        .find(|l| l.trim_start().starts_with("Steam:"))
        .expect("Steam line");
    assert!(steam_line.contains("PROTON_USE_NTSYNC=1"));
    assert!(!steam_line.contains("PROTON_ENABLE_WAYLAND=1"));
    assert!(steam_line.contains("__GL_SHADER_DISK_CACHE_SIZE=12884901888"));
    assert!(!steam_line.contains("PROTON_FORCE_LARGE_ADDRESS_AWARE"));
    assert!(!steam_line.contains("DXVK_STATE_CACHE"));
    assert!(steam_line.ends_with("game-performance mangohud %command%"));

    let goverlay_and_after = txt
        .split("GOverlay [Env]:")
        .nth(1)
        .expect("GOverlay section");
    let goverlay = goverlay_and_after
        .split("  Changes:")
        .next()
        .unwrap_or(goverlay_and_after);
    assert!(goverlay.contains("PROTON_USE_NTSYNC=1"));
    assert!(!goverlay.contains("%command%"));
    assert!(!goverlay.contains("DXVK_STATE_CACHE"));
    assert!(goverlay_and_after.contains("Remove DXVK_STATE_CACHE"));
}

#[test]
fn tier3_f2_f6_eac_plus_dlss_fsr4_xess_and_secret_redaction() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-440000000003", 900_000_001)
        .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "dlss_component")
        .with_role_marker(3, "fsr31_component")
        .with_role_marker(4, "xess_component")
        .with_proton_var("PROTON_DLSS_UPGRADE", "1", "steam.launch_options")
        .with_proton_var("PROTON_FSR4_UPGRADE", "1", "steam.launch_options")
        .with_graphics_var(
            "VKD3D_SHADER_CACHE_PATH",
            "<private path>",
            "steam.launch_options",
        );
    b.report["inspection"]["anti_cheat_hints"] = json!(["easy_anti_cheat"]);

    let (id, r) = b.write_with_binary_advice(&sb);
    let f_dlss = find_finding(&r, "proton.dlss_upgrade");
    assert_eq!(f_dlss["action"]["operation"], "remove_declaration");
    assert_goal_and_undo(&f_dlss);
    let f_fsr = find_finding(&r, "proton.fsr4_upgrade");
    assert_eq!(f_fsr["action"]["operation"], "remove_declaration");
    assert_goal_and_undo(&f_fsr);
    assert!(maybe_finding(&r, "proton.xess_upgrade").is_none());

    let txt = stdout_str(&sb.run(BIN_ALIAS, &["snapshot", "show", &id]));
    assert_no_leaks(&txt, &["/home/secret", "SYNTHETIC_SECRET_DO_NOT_EXPORT"]);
    let steam_line = txt
        .lines()
        .find(|l| l.trim_start().starts_with("Steam:"))
        .expect("Steam launch line");
    assert!(!steam_line.contains("PROTON_DLSS_UPGRADE=1"));
    assert!(!steam_line.contains("PROTON_FSR4_UPGRADE=1"));
}

#[test]
fn tier3_f3_f4_lutris_wine_with_proactive_and_launch_synthesis_m1() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("lutris-native-440000000004", 900_000_001)
        .set_launcher(
            "lutris",
            "native",
            "lutris-native",
            "lutris-native-440000000004",
        )
        .with_gpu(
            "amd",
            "744c",
            "amdgpu",
            Some("mesa_radv"),
            &["ext_descriptor_heap"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"]);
    b.report["system"]["host_capabilities"]["distro"] = json!("arch");
    b.report["system"]["host_capabilities"]["game_performance_installed"] = json!(false);
    b.report["system"]["host_capabilities"]["gamemoderun_installed"] = json!(true);
    b.report["system"]["host_capabilities"]["sched_ext_active"] = json!(false);
    let (id, r) = b.write_with_binary_advice(&sb);

    let f_ntsync = find_finding(&r, "proton.ntsync");
    assert_eq!(f_ntsync["action"]["operation"], "set");
    assert_goal_and_undo(&f_ntsync);
    assert_eq!(
        find_finding(&r, "cpu.power_wrapper")["action"]["operation"],
        "set"
    );
    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("Suggested launch options:"));
    assert!(txt.contains("PROTON_USE_NTSYNC=1"));
    assert!(!txt.contains("%command%"));
}

#[test]
fn tier3_f1_f3_flatpak_steam_with_wayland_hdr_and_pipewire_m1() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-flatpak-900000001-440000000005", 900_000_001)
        .set_launcher(
            "steam",
            "flatpak",
            "steam-flatpak",
            "steam-flatpak-900000001-440000000005",
        )
        .with_proton_var("PROTON_ENABLE_HDR", "1", "steam.launch_options");
    b.report["system"]["host_capabilities"]["distro"] = json!("arch");
    b.report["runner"]["selection"]["name"] = json!("GE-Proton10-1");
    b.report["launch"]["facts"]["runner"]["family"] = json!("ge_proton");
    b.report["launch"]["facts"]["runner_script"]["family"] = json!("ge_proton");
    let r = reassess(&sb, &b);
    let f_hdr = find_finding(&r, "proton.hdr_prerequisites");
    assert_eq!(f_hdr["action"]["target"], "PROTON_ENABLE_WAYLAND");
    assert_goal_and_undo(&f_hdr);
    let f_pw = find_finding(&r, "proton.pipewire");
    assert_eq!(f_pw["action"]["target"], "PROTON_USE_PIPEWIRE");
    assert_goal_and_undo(&f_pw);
    let f_ntsync = find_finding(&r, "proton.ntsync");
    assert_eq!(f_ntsync["action"]["operation"], "set");
    assert_goal_and_undo(&f_ntsync);
}

#[test]
fn tier3_f4_f5_pe_d3d12_upscaler_gamescope_diagnostics_and_launch() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-440000000006", 900_000_001)
        .with_gpu(
            "nvidia",
            "2c02",
            "nvidia",
            Some("nvidia_proprietary"),
            &["ext_descriptor_heap", "nv_low_latency2"],
        )
        .with_binary(
            1,
            "executable",
            "pe32_plus",
            "x86_64",
            &["d3d12", "dxgi", "streamline"],
        )
        .with_role_marker(2, "streamline_component")
        .with_proton_var("PROTON_ENABLE_WAYLAND", "1", "steam.launch_options");
    b.report["launch"]["chain"] = json!({
        "status": "supported",
        "wrappers": ["gamescope"],
        "gamescope": [{
            "wrapper_index": 0,
            "source": "steam.launch_options",
            "limits": [{ "kind": "foreground", "value": 120 }],
            "mangoapp_requested": true
        }]
    });
    let (id, r) = b.write_with_binary_advice(&sb);

    // Wayland conflicts with Gamescope, DLSS upgrade and descriptor_heap are recommended
    let f_wl = find_finding(&r, "proton.wayland");
    assert_eq!(f_wl["action"]["operation"], "remove_declaration");
    assert_goal_and_undo(&f_wl);
    let f_dlss = find_finding(&r, "proton.dlss_upgrade");
    assert_eq!(f_dlss["action"]["operation"], "set");
    assert_goal_and_undo(&f_dlss);
    let f_dh = find_finding(&r, "graphics.vkd3d_descriptor_heap");
    assert_eq!(f_dh["action"]["operation"], "set");
    assert_goal_and_undo(&f_dh);

    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("Vulkan probe: nvidia PCI 2c02"));
    assert!(txt.contains("Gamescope 1 configured limits"));
    assert!(txt.contains("Suggested launch options:"));
    assert!(txt.contains("VKD3D_CONFIG=descriptor_heap"));
    assert!(txt.contains("PROTON_DLSS_UPGRADE=1"));
}

#[test]
fn tier3_f5_f12_snapshot_compare_and_reassess_across_setup_delta() {
    let sb = Sandbox::new();
    let key = "steam-native-900000001-440000000007";

    let mut b1 = SnapshotBuilder::windows_steam(key, 900_000_001).with_graphics_var(
        "DXVK_STATE_CACHE",
        "0",
        "steam.launch_options",
    );
    b1.report["system"]["session"] = json!("x11");
    let id1 = b1.write_to_sandbox(&sb);

    let mut b2 = SnapshotBuilder::windows_steam(key, 900_000_001)
        .with_proton_var("PROTON_USE_NTSYNC", "1", "steam.launch_options")
        .with_proton_var("PROTON_ENABLE_WAYLAND", "1", "steam.launch_options");
    b2.finished_unix_ms += 10_000;
    let id2 = b2.write_to_sandbox(&sb);

    let cmp = parse_json(&sb.run(BIN_MAIN, &["snapshot", "compare", &id1, &id2, "--json"]));
    assert_matches_schema("comparison-v1", &cmp);
    assert_eq!(cmp["setup_changed"], true);
    assert!(!cmp["changes"].as_array().unwrap().is_empty());

    let r1 = parse_json(&sb.run(BIN_ALIAS, &["snapshot", "reassess", &id1, "--json"]));
    let r2 = parse_json(&sb.run(BIN_ALIAS, &["snapshot", "reassess", &id2, "--json"]));
    let f_dxvk = find_finding(&r1, "graphics.obsolete_dxvk");
    assert_eq!(f_dxvk["action"]["target"], "DXVK_STATE_CACHE");
    assert_goal_and_undo(&f_dxvk);
    let f_ntsync = find_finding(&r2, "proton.ntsync");
    assert_eq!(f_ntsync["action"]["operation"], "keep");
    assert_goal_and_undo(&f_ntsync);
    let f_wl = find_finding(&r2, "proton.wayland");
    assert_eq!(f_wl["action"]["operation"], "keep");
    assert_goal_and_undo(&f_wl);
}

#[test]
fn tier3_f2_f5_hybrid_gpu_vulkan_extensions_and_shader_cache_diagnostics() {
    let sb = Sandbox::new();
    let mut b = SnapshotBuilder::windows_steam("steam-native-900000001-440000000008", 900_000_001)
        .with_gpu(
            "amd",
            "164e",
            "amdgpu",
            Some("mesa_radv"),
            &["ext_descriptor_buffer"],
        )
        .with_gpu(
            "nvidia",
            "2c02",
            "nvidia",
            Some("nvidia_proprietary"),
            &["ext_descriptor_heap", "nv_low_latency2"],
        )
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "dlss_component");
    let (id, r) = b.write_with_binary_advice(&sb);

    let f_nv = find_finding(&r, "graphics.nvidia_shader_cache");
    assert_eq!(f_nv["action"]["target"], "__GL_SHADER_DISK_CACHE_SIZE");
    assert_goal_and_undo(&f_nv);
    let f_dlss = find_finding(&r, "proton.dlss_upgrade");
    assert_eq!(f_dlss["action"]["operation"], "set");
    assert_goal_and_undo(&f_dlss);

    let txt = stdout_str(&sb.run(BIN_MAIN, &["snapshot", "show", &id]));
    assert!(txt.contains("Vulkan probe: amd PCI 164e | Mesa RADV"));
    assert!(txt.contains("Vulkan probe: nvidia PCI 2c02 | NVIDIA proprietary"));
    assert!(txt.contains("VK_EXT_descriptor_buffer"));
    assert!(txt.contains("VK_NV_low_latency2"));
}

#[test]
fn sprint1_m2_c8_c9_gpu_gen_xess_ac_pinned_upscalers_and_mesa_booleans() {
    let sb = Sandbox::new();

    // 1. Steam Deck (163f) + fsr31_component -> no FSR4 Set, removes PROTON_FSR4_UPGRADE if set
    let b_deck = SnapshotBuilder::windows_steam("steam-native-900000001-550000000001", 900_000_001)
        .with_gpu("amd", "163f", "amdgpu", Some("mesa_radv"), &[])
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "fsr31_component")
        .with_proton_var("PROTON_FSR4_UPGRADE", "1", "steam.launch_options");
    let f_deck = find_finding(&reassess(&sb, &b_deck), "proton.fsr4_upgrade");
    assert_eq!(f_deck["action"]["operation"], "remove_declaration");
    assert_goal_and_undo(&f_deck);

    // 2. GTX 1660 (2184) + dlss_component -> removes PROTON_DLSS_UPGRADE=1
    let b_gtx = SnapshotBuilder::windows_steam("steam-native-900000001-550000000002", 900_000_001)
        .with_gpu("nvidia", "2184", "nvidia", Some("nvidia_proprietary"), &[])
        .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
        .with_role_marker(2, "dlss_component")
        .with_proton_var("PROTON_DLSS_UPGRADE", "1", "steam.launch_options");
    let f_gtx = find_finding(&reassess(&sb, &b_gtx), "proton.dlss_upgrade");
    assert_eq!(f_gtx["action"]["operation"], "remove_declaration");
    assert_goal_and_undo(&f_gtx);

    // 3. Expanded AntiCheatHint (game_guard, ace, vac, denuvo_anti_cheat) removes XESS & version-pinned DLSS
    for ac in ["game_guard", "ace", "vac", "denuvo_anti_cheat"] {
        let mut b =
            SnapshotBuilder::windows_steam("steam-native-900000001-550000000003", 900_000_001)
                .with_gpu("nvidia", "2c02", "nvidia", Some("nvidia_proprietary"), &[])
                .with_binary(1, "executable", "pe32_plus", "x86_64", &["d3d12"])
                .with_role_marker(2, "dlss_component")
                .with_role_marker(3, "xess_component")
                .with_proton_var("PROTON_DLSS_UPGRADE", "310.2.1", "steam.launch_options")
                .with_proton_var("PROTON_XESS_UPGRADE", "1", "steam.launch_options");
        b.report["inspection"]["anti_cheat_hints"] = json!([ac]);
        let r = reassess(&sb, &b);
        let f_xess = find_finding(&r, "proton.xess_upgrade");
        assert_eq!(f_xess["action"]["operation"], "remove_declaration");
        assert_goal_and_undo(&f_xess);
        let f_dlss = find_finding(&r, "proton.dlss_upgrade");
        assert_eq!(f_dlss["action"]["operation"], "remove_declaration");
        assert_goal_and_undo(&f_dlss);
    }
}
