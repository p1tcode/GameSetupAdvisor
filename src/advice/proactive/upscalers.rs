use super::*;

pub(super) fn eval_dlss_upgrade(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let dlss_present =
        has_game_role(report, "dlss_component") || has_game_role(report, "streamline_component");
    let has_nvidia = has_vendor(report, GpuVendor::Nvidia);
    let enabled = proton_enabled(report, PKey::DlssUpgrade);
    let supported = runner_supports(report, "PROTON_DLSS_UPGRADE");
    let location = edit_location(report)?;

    if enabled && !has_nvidia && !report.system.gpus.is_empty() {
        finding.basis.push(
            "PROTON_DLSS_UPGRADE is enabled, but no NVIDIA GPU was detected in the host inventory."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_DLSS_UPGRADE",
            location,
            "DLSS upgrade applies only to NVIDIA RTX GPUs.",
            &["Keep this variable only if you use OptiScaler or an external NVIDIA GPU."],
        ));
    }

    if enabled && !dlss_present && game_binary_scan_complete(report) {
        finding.basis.push(
            "PROTON_DLSS_UPGRADE is enabled, but completed game binary inspection found no DLSS or Streamline DLLs."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_DLSS_UPGRADE",
            location,
            "This game does not appear to bundle DLSS libraries.",
            &["Keep this variable only if the game downloads DLSS DLLs into a separate directory."],
        ));
    }

    if !report.anti_cheat_hints.is_empty() {
        if enabled {
            let ac = anti_cheat_label(&report.anti_cheat_hints);
            finding.basis.push(format!(
                "PROTON_DLSS_UPGRADE is enabled, and {ac} files were detected in the game installation."
            ));
            return Some(remove_env_action(
                "PROTON_DLSS_UPGRADE",
                location,
                "Replacing signed upscaler DLLs on anti-cheat titles can trigger integrity failures or kicks.",
                &[
                    "Keep PROTON_DLSS_UPGRADE only if you have confirmed this anti-cheat title permits upgraded NGX DLLs.",
                ],
            ));
        }
        return None;
    }

    if dlss_present && has_nvidia && supported == Some(true) {
        finding.basis.push(
            "Game bundles DLSS or Streamline libraries, an NVIDIA GPU is present, no anti-cheat markers were found, and the selected Proton script supports PROTON_DLSS_UPGRADE."
                .into(),
        );
        if enabled {
            return Some(action(
                Operation::Keep,
                "PROTON_DLSS_UPGRADE",
                None,
                "Keep PROTON_DLSS_UPGRADE=1 to use the newer DLSS library supplied by your Proton runner.",
                &[],
                None,
            ));
        }
        return Some(set_env_action(
            report,
            "PROTON_DLSS_UPGRADE",
            1,
            location,
            &[
                "Upgrades the game's bundled DLSS library to the newer version provided by your Proton build.",
                "Revert using the undo step if the upgraded DLSS DLL causes visual artifacts or instability.",
            ],
        ));
    }
    None
}

pub(super) fn eval_fsr4_upgrade(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let fsr_present = has_game_role(report, "fsr_component");
    let has_amd = has_vendor(report, GpuVendor::Amd);
    let use_fsr4 = proton_enabled(report, PKey::Fsr4Upgrade);
    let use_rdna3 = proton_enabled(report, PKey::Fsr4Rdna3Upgrade);
    let enabled = use_fsr4 || use_rdna3;
    let mut active_vars = Vec::new();
    if use_fsr4 {
        active_vars.push("PROTON_FSR4_UPGRADE".to_owned());
    }
    if use_rdna3 {
        active_vars.push("PROTON_FSR4_RDNA3_UPGRADE".to_owned());
    }
    let active_list = active_vars.join(", ");
    let active_var = if use_rdna3 && !use_fsr4 {
        "PROTON_FSR4_RDNA3_UPGRADE"
    } else {
        "PROTON_FSR4_UPGRADE"
    };
    let supported = runner_supports(report, active_var);
    let location = edit_location(report)?;
    let remove_fsr4 = |why: &str, conditions: &[&str]| -> Action {
        if active_vars.len() == 1 {
            remove_env_action(&active_vars[0], location, why, conditions)
        } else {
            let instruction =
                format!("{why} Remove {active_list} from {location}. Preserve all other options.");
            let rollback = format!("Restore {active_list} in {location} to undo this change.");
            action(
                Operation::RemoveDeclaration,
                "proton.fsr4_conflicts",
                Some(Value::Tokens(active_vars.clone())),
                &instruction,
                conditions,
                Some(&rollback),
            )
        }
    };

    if enabled && !has_amd && !report.system.gpus.is_empty() {
        finding.basis.push(format!(
            "{active_list} is enabled, but no AMD GPU was detected in the host inventory."
        ));
        return Some(remove_fsr4(
            "FSR 4 upgrade targets AMD RDNA GPUs.",
            &["Keep this variable only if you connect an AMD eGPU."],
        ));
    }

    if enabled && !fsr_present && game_binary_scan_complete(report) {
        finding.basis.push(format!(
            "{active_list} is enabled, but completed game binary inspection found no AMD FidelityFX FSR DLLs."
        ));
        return Some(remove_fsr4(
            "This game does not appear to bundle AMD FidelityFX FSR libraries.",
            &[
                "Keep this variable only if the game downloads FSR DLLs outside its install directory.",
            ],
        ));
    }

    if !report.anti_cheat_hints.is_empty() {
        if enabled {
            let ac = anti_cheat_label(&report.anti_cheat_hints);
            finding.basis.push(format!(
                "{active_list} is enabled, and {ac} files were detected in the game installation."
            ));
            return Some(remove_fsr4(
                "Replacing upscaler DLLs on anti-cheat titles can trigger integrity errors.",
                &["Keep this variable only if you confirmed this title allows FSR DLL upgrades."],
            ));
        }
        return None;
    }

    if fsr_present && has_amd && supported == Some(true) {
        let amd_selected = only_vendor(report, GpuVendor::Amd)
            || crate::collection::capabilities::selected_gpu_vendor(report) == Some(GpuVendor::Amd);
        if amd_selected {
            finding.basis.push(format!(
                "Game bundles AMD FidelityFX FSR libraries, an AMD GPU is selected, no anti-cheat markers were found, and the selected Proton script supports {active_var}."
            ));
            if enabled {
                return Some(action(
                    Operation::Keep,
                    active_var,
                    None,
                    &format!("Keep {active_var}=1 for FSR 4 upscaling on compatible AMD hardware."),
                    &[],
                    None,
                ));
            }
            return Some(set_env_action(
                report,
                "PROTON_FSR4_UPGRADE",
                1,
                location,
                &[
                    "Requires an AMD RDNA 4 GPU (or use PROTON_FSR4_RDNA3_UPGRADE=1 on RDNA 3) and FSR 3.1+ support in the game.",
                    "Revert using the undo step if your GPU generation or game build does not support FSR 4.",
                ],
            ));
        }
        if enabled {
            finding.basis.push(format!(
                "Game bundles AMD FidelityFX FSR libraries and {active_var} is configured on a multi-GPU host with an AMD GPU installed."
            ));
            return Some(action(
                Operation::Keep,
                active_var,
                None,
                &format!("Keep {active_var}=1 if this game runs on your AMD GPU."),
                &["Confirm this game runs on your AMD GPU rather than another installed GPU."],
                None,
            ));
        }
        finding.basis.push(
            "Game bundles AMD FidelityFX FSR libraries and an AMD GPU is installed alongside another GPU."
                .into(),
        );
        finding.missing.push(
            "An explicit PCI GPU selector (MESA_VK_DEVICE_SELECT or DRI_PRIME) targeting your AMD GPU on this multi-GPU host."
                .into(),
        );
        return None;
    }
    None
}

pub(super) fn eval_xess_upgrade(report: &AutomaticReport, finding: &mut Finding) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let xess_present = has_game_role(report, "xess_component");
    let enabled = proton_enabled(report, PKey::XessUpgrade);
    let supported = runner_supports(report, "PROTON_XESS_UPGRADE");
    let location = edit_location(report)?;

    if enabled && !xess_present && game_binary_scan_complete(report) {
        finding.basis.push(
            "PROTON_XESS_UPGRADE is enabled, but completed game binary inspection found no XeSS DLLs."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_XESS_UPGRADE",
            location,
            "This game does not appear to bundle Intel XeSS libraries.",
            &[
                "Keep this variable only if the game stores XeSS DLLs outside its install directory.",
            ],
        ));
    }

    if !report.anti_cheat_hints.is_empty() {
        return None;
    }

    if xess_present && supported == Some(true) {
        finding.basis.push(
            "Game bundles Intel XeSS libraries, no anti-cheat markers were found, and the selected Proton script supports PROTON_XESS_UPGRADE."
                .into(),
        );
        if enabled {
            return Some(action(
                Operation::Keep,
                "PROTON_XESS_UPGRADE",
                None,
                "Keep PROTON_XESS_UPGRADE=1 to use the updated XeSS library from your Proton build.",
                &[],
                None,
            ));
        }
        return Some(set_env_action(
            report,
            "PROTON_XESS_UPGRADE",
            1,
            location,
            &[
                "Upgrades the game's bundled XeSS DLL to the newer version shipped with your Proton runner.",
                "Revert using the undo step if XeSS exhibits artifacts in this title.",
            ],
        ));
    }
    None
}
