use super::super::facts::FactView;
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AmdGeneration {
    Rdna4,
    Rdna3,
    Legacy,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NvidiaGeneration {
    Rtx20Plus,
    PreRtx,
    Unknown,
}

fn parse_pci_id(raw: &str) -> Option<u16> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    u16::from_str_radix(hex, 16).ok()
}

fn classify_amd_gpu(gpu: &gsa_collect::collection::Gpu) -> AmdGeneration {
    if let Some(id) = parse_pci_id(&gpu.pci_device) {
        match id {
            // RDNA 4 (Navi 48 / Navi 44: RX 9070 / RX 9060 / R9700)
            0x7550 | 0x7551 | 0x7590 => return AmdGeneration::Rdna4,
            // RDNA 3 / 3.5 (Navi 31/32/33 + Phoenix / Strix Point / Strix Halo / Krackan iGPUs)
            0x7440..=0x749f | 0x15bf | 0x15c8 | 0x150e | 0x1586 | 0x1114 => {
                return AmdGeneration::Rdna3;
            }
            // Legacy AMD (RDNA 2, Steam Deck Van Gogh/Sephiroth, RDNA 1, Vega, Polaris, older GCN)
            0x163f
            | 0x1435
            | 0x164d
            | 0x1681
            | 0x164e
            | 0x13c0
            | 0x1506
            | 0x15dd
            | 0x15d8
            | 0x1636
            | 0x1638
            | 0x164c
            | 0x15e7
            | 0x6600..=0x69ff
            | 0x6fdf
            | 0x7300..=0x73ff
            | 0x7420..=0x743f
            | 0x9800..=0x98ff => return AmdGeneration::Legacy,
            _ => {}
        }
    }
    if let Some(name) = gpu.name.as_ref().map(|n| n.label.to_ascii_lowercase()) {
        if name.contains("rx 90")
            || name.contains("radeon 90")
            || name.contains("r9700")
            || name.contains("rdna 4")
            || name.contains("navi 4")
        {
            return AmdGeneration::Rdna4;
        }
        if name.contains("rx 79")
            || name.contains("rx 78")
            || name.contains("rx 77")
            || name.contains("rx 76")
            || name.contains("w7900")
            || name.contains("w7800")
            || name.contains("w7700")
            || name.contains("w7600")
            || name.contains("w7500")
            || name.contains("780m")
            || name.contains("760m")
            || name.contains("880m")
            || name.contains("890m")
            || name.contains("8060s")
            || name.contains("8050s")
            || name.contains("rdna 3")
            || name.contains("navi 3")
        {
            return AmdGeneration::Rdna3;
        }
        if name.contains("rx 6")
            || name.contains("rx 5")
            || name.contains("rx 4")
            || name.contains("vangogh")
            || name.contains("van gogh")
            || name.contains("vega")
            || name.contains("polaris")
            || name.contains("680m")
            || name.contains("660m")
            || name.contains("rdna 2")
            || name.contains("rdna 1")
            || name.contains("radeon r9")
            || name.contains("radeon r7")
        {
            return AmdGeneration::Legacy;
        }
    }
    AmdGeneration::Unknown
}

fn classify_nvidia_gpu(gpu: &gsa_collect::collection::Gpu) -> NvidiaGeneration {
    if let Some(id) = parse_pci_id(&gpu.pci_device) {
        match id {
            // Turing TU102/104/106 RTX 20, Ampere RTX 30, Ada RTX 40, Blackwell RTX 50
            0x1e00..=0x1f7f | 0x2200..=0x28ff | 0x2b00..=0x2fff => {
                return NvidiaGeneration::Rtx20Plus;
            }
            // Turing TU117/TU116 GTX 16-series (no Tensor Cores), Pascal GTX 10, Maxwell, Kepler, older
            0x1f80..=0x1fff | 0x2180..=0x21ff | 0x0600..=0x1dff => {
                return NvidiaGeneration::PreRtx;
            }
            _ => {}
        }
    }
    if let Some(name) = gpu.name.as_ref().map(|n| n.label.to_ascii_lowercase()) {
        if name.contains("rtx ") || name.contains("geforce rtx") {
            return NvidiaGeneration::Rtx20Plus;
        }
        if name.contains("gtx ")
            || name.contains("geforce gt ")
            || name.contains("quadro p")
            || name.contains("quadro m")
            || name.contains("quadro k")
            || name.contains("geforce mx")
        {
            return NvidiaGeneration::PreRtx;
        }
    }
    NvidiaGeneration::Unknown
}

fn selected_pci_selector(facts: &FactView<'_>) -> Option<(GpuVendor, String)> {
    let mut targets = Vec::new();
    for key in [GKey::MesaDevice, GKey::DriPrime] {
        let Some(setting) = facts.graphics_setting(key) else {
            continue;
        };
        if !setting.resolved || setting.disabled || setting.repeated {
            return None;
        }
        let value = setting.value.as_deref()?;
        let trimmed = value.trim_end_matches('!');
        let (vendor_hex, device_hex) = trimmed.split_once(':')?;
        let vendor = match u16::from_str_radix(vendor_hex, 16).ok()? {
            0x10de => GpuVendor::Nvidia,
            0x1002 => GpuVendor::Amd,
            0x8086 => GpuVendor::Intel,
            _ => return None,
        };
        targets.push((vendor, device_hex.to_ascii_lowercase()));
    }
    match targets.as_slice() {
        [(vendor, pci)] => Some((*vendor, pci.clone())),
        _ => None,
    }
}

fn selected_amd_gpu<'a>(
    report: &'a AutomaticReport,
    facts: &FactView<'_>,
) -> Option<&'a gsa_collect::collection::Gpu> {
    if let Some((GpuVendor::Amd, pci)) = selected_pci_selector(facts) {
        let matches: Vec<_> = report
            .system
            .gpus
            .iter()
            .filter(|g| g.vendor == GpuVendor::Amd && g.pci_device.eq_ignore_ascii_case(&pci))
            .collect();
        if let [only] = matches.as_slice() {
            return Some(*only);
        }
        return None;
    }
    // Only fall back to implicit GPU selection when there is a single GPU on the host
    // so dual-AMD systems (e.g. RDNA 2 iGPU + RX 7000/9000 dGPU) are never misclassified.
    if report.system.gpus.len() == 1 && only_vendor(report, GpuVendor::Amd) {
        return report
            .system
            .gpus
            .iter()
            .find(|g| g.vendor == GpuVendor::Amd);
    }
    None
}

pub(super) fn eval_dlss_upgrade(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let dlss_present =
        has_game_role(report, "dlss_component") || has_game_role(report, "streamline_component");
    let reflex_only_streamline =
        !dlss_present && has_game_role(report, "streamline_reflex_component");
    let nvidia_gpus: Vec<_> = report
        .system
        .gpus
        .iter()
        .filter(|g| g.vendor == GpuVendor::Nvidia)
        .collect();
    let has_nvidia = !nvidia_gpus.is_empty();
    let has_rtx20_plus = nvidia_gpus
        .iter()
        .any(|g| classify_nvidia_gpu(g) == NvidiaGeneration::Rtx20Plus);
    let all_pre_rtx = has_nvidia
        && nvidia_gpus
            .iter()
            .all(|g| classify_nvidia_gpu(g) == NvidiaGeneration::PreRtx);
    let enabled = proton_enabled(facts, PKey::DlssUpgrade);
    let supported = runner_supports(report, "PROTON_DLSS_UPGRADE");
    let location = edit_location(report)?;

    if enabled && !facts.has_nvidia_proprietary && !report.system.gpus.is_empty() {
        finding.basis.push(if facts.has_nvidia_nvk {
            "PROTON_DLSS_UPGRADE is enabled, but this host uses the open-source Nouveau/Mesa NVK driver rather than the proprietary NVIDIA driver."
                .into()
        } else {
            "PROTON_DLSS_UPGRADE is enabled, but no NVIDIA GPU was detected in the host inventory."
                .into()
        });
        return Some(remove_env_action(
            "PROTON_DLSS_UPGRADE",
            location,
            "DLSS upgrade applies only to NVIDIA RTX GPUs using the proprietary NVIDIA driver.",
            &[
                "Keep this variable only if you use OptiScaler or an external NVIDIA GPU with the proprietary driver.",
            ],
        ));
    }

    if enabled && all_pre_rtx {
        finding.basis.push(
            "PROTON_DLSS_UPGRADE is enabled, but the detected NVIDIA GPU is GTX 10/16-series or older without DLSS Tensor Cores."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_DLSS_UPGRADE",
            location,
            "DLSS requires an NVIDIA RTX 20-series or newer GPU; GTX 10/16 and older cards do not support DLSS.",
            &["Keep this variable only if an RTX GPU is added or selected for this session."],
        ));
    }

    if enabled && !dlss_present && game_binary_scan_complete(report) {
        finding.basis.push(if reflex_only_streamline {
            "PROTON_DLSS_UPGRADE is enabled, but completed game binary inspection found only Streamline Reflex DLLs and no DLSS super-resolution or frame-generation DLLs."
                .into()
        } else {
            "PROTON_DLSS_UPGRADE is enabled, but completed game binary inspection found no DLSS super-resolution or frame-generation DLLs."
                .into()
        });
        return Some(remove_env_action(
            "PROTON_DLSS_UPGRADE",
            location,
            "This game does not appear to bundle DLSS super-resolution or frame-generation libraries.",
            &["Keep this variable only if the game downloads DLSS DLLs into a separate directory."],
        ));
    }

    if facts.has_anti_cheat {
        if enabled {
            let ac = facts.anti_cheat_label();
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

    if dlss_present && facts.nvidia_proprietary_dgpu_active && supported == Some(true) {
        if has_rtx20_plus {
            finding.basis.push(
                "Game bundles DLSS super-resolution/frame-generation libraries, an NVIDIA RTX 20+ GPU is present, no anti-cheat markers were found, and the selected Proton script supports PROTON_DLSS_UPGRADE."
                    .into(),
            );
            if enabled {
                return Some(action(
                    Operation::Keep,
                    "PROTON_DLSS_UPGRADE",
                    None,
                    "Keep PROTON_DLSS_UPGRADE to use the newer DLSS library supplied by your Proton runner.",
                    &[],
                    None,
                ));
            }
            if proton_explicitly_disabled(facts, PKey::DlssUpgrade)
                || proton_enabled(facts, PKey::DisableNvapi)
                || proton_enabled(facts, PKey::HideNvidia)
            {
                return None;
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
        if enabled && !all_pre_rtx {
            finding.basis.push(
                "Game bundles DLSS libraries and PROTON_DLSS_UPGRADE is enabled, though the NVIDIA GPU generation could not be matched from PCI metadata."
                    .into(),
            );
            return Some(action(
                Operation::Keep,
                "PROTON_DLSS_UPGRADE",
                None,
                "Keep PROTON_DLSS_UPGRADE if this NVIDIA GPU is RTX 20-series or newer.",
                &["DLSS requires NVIDIA RTX 20-series or newer hardware with Tensor Cores."],
                None,
            ));
        }
    }
    None
}

pub(super) fn eval_fsr4_upgrade(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let fsr31_present = has_game_role(report, "fsr31_component");
    let legacy_fsr_present = has_game_role(report, "fsr_component");
    let amd_gpus: Vec<_> = report
        .system
        .gpus
        .iter()
        .filter(|g| g.vendor == GpuVendor::Amd)
        .collect();
    let has_amd = !amd_gpus.is_empty();
    let use_fsr4 = proton_enabled(facts, PKey::Fsr4Upgrade);
    let use_rdna3 = proton_enabled(facts, PKey::Fsr4Rdna3Upgrade);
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
            "FSR 4 upgrade targets AMD RDNA 3/4 GPUs.",
            &["Keep this variable only if you connect an AMD eGPU."],
        ));
    }

    if enabled && !fsr31_present && game_binary_scan_complete(report) {
        finding.basis.push(if legacy_fsr_present {
            format!(
                "{active_list} is enabled, but completed game binary inspection found only legacy FSR 2.x/3.0 DLLs rather than upgradable FSR 3.1+ libraries."
            )
        } else {
            format!(
                "{active_list} is enabled, but completed game binary inspection found no upgradable AMD FidelityFX FSR 3.1+ DLLs."
            )
        });
        return Some(remove_fsr4(
            "FSR 4 upgrade requires bundled FSR 3.1+ libraries; legacy FSR 2.x/3.0 DLLs cannot be upgraded.",
            &[
                "Keep this variable only if the game downloads FSR 3.1+ DLLs outside its install directory.",
            ],
        ));
    }

    if facts.has_anti_cheat {
        if enabled {
            let ac = facts.anti_cheat_label();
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

    let selected_amd = selected_amd_gpu(report, facts);
    let target_amd_gens: Vec<_> = if let Some(gpu) = selected_amd {
        vec![classify_amd_gpu(gpu)]
    } else {
        amd_gpus.iter().map(|g| classify_amd_gpu(g)).collect()
    };
    let all_legacy_amd =
        !target_amd_gens.is_empty() && target_amd_gens.iter().all(|g| *g == AmdGeneration::Legacy);

    if enabled && all_legacy_amd {
        finding.basis.push(format!(
            "{active_list} is enabled, but the targeted AMD GPU is RDNA 2, Steam Deck, RDNA 1, Vega, Polaris, or older."
        ));
        return Some(remove_fsr4(
            "FSR 4 upgrade requires AMD RDNA 3 or RDNA 4 hardware and does not work on RDNA 2, Steam Deck, Vega, or Polaris GPUs.",
            &["Keep this variable only if a compatible RDNA 3/4 GPU is used."],
        ));
    }

    let has_rdna3_amd = target_amd_gens.contains(&AmdGeneration::Rdna3);
    let has_rdna4_amd = target_amd_gens.contains(&AmdGeneration::Rdna4);
    let has_unknown_amd = target_amd_gens.contains(&AmdGeneration::Unknown);

    let runner_uses_separate_rdna3_flag =
        runner_supports(report, "PROTON_FSR4_RDNA3_UPGRADE") == Some(true);

    if use_fsr4
        && has_rdna3_amd
        && !has_rdna4_amd
        && !has_unknown_amd
        && runner_uses_separate_rdna3_flag
    {
        finding.basis.push(
            "PROTON_FSR4_UPGRADE is enabled on an AMD RDNA 3 GPU, and this Proton build uses PROTON_FSR4_RDNA3_UPGRADE=1 for RDNA 3 emulation."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_FSR4_UPGRADE",
            location,
            "On this Proton build, RDNA 3 GPUs use PROTON_FSR4_RDNA3_UPGRADE=1 rather than PROTON_FSR4_UPGRADE=1.",
            &["Set PROTON_FSR4_RDNA3_UPGRADE=1 instead if you want RDNA 3 FSR 4 emulation."],
        ));
    }

    if use_rdna3 && has_rdna4_amd && !has_rdna3_amd && !has_unknown_amd {
        finding.basis.push(
            "PROTON_FSR4_RDNA3_UPGRADE is enabled on an AMD RDNA 4 GPU, which supports native FP8 WMMA via PROTON_FSR4_UPGRADE=1 instead."
                .into(),
        );
        return Some(remove_env_action(
            "PROTON_FSR4_RDNA3_UPGRADE",
            location,
            "RDNA 4 GPUs use native FSR 4 via PROTON_FSR4_UPGRADE=1 rather than RDNA 3 emulation (PROTON_FSR4_RDNA3_UPGRADE=1).",
            &[
                "Remove PROTON_FSR4_RDNA3_UPGRADE and use PROTON_FSR4_UPGRADE=1 for native RDNA 4 FSR 4 upscaling.",
            ],
        ));
    }

    if fsr31_present && has_amd {
        if let Some(gpu) = selected_amd {
            let gpu_gen = classify_amd_gpu(gpu);
            match gpu_gen {
                AmdGeneration::Rdna4 => {
                    if runner_supports(report, "PROTON_FSR4_UPGRADE") == Some(true) {
                        finding.basis.push(
                            "Game bundles FSR 3.1+ libraries, an AMD RDNA 4 GPU is selected, no anti-cheat markers were found, and the selected Proton script supports PROTON_FSR4_UPGRADE."
                                .into(),
                        );
                        if use_fsr4 {
                            return Some(action(
                                Operation::Keep,
                                "PROTON_FSR4_UPGRADE",
                                None,
                                "Keep PROTON_FSR4_UPGRADE for native FSR 4 upscaling on AMD RDNA 4 hardware.",
                                &[],
                                None,
                            ));
                        }
                        if proton_explicitly_disabled(facts, PKey::Fsr4Upgrade) {
                            return None;
                        }
                        return Some(set_env_action(
                            report,
                            "PROTON_FSR4_UPGRADE",
                            1,
                            location,
                            &[
                                "Enables FSR 4 upscaling on your AMD RDNA 4 GPU for this FSR 3.1+ title.",
                                "Revert using the undo step if FSR 4 exhibits artifacts in this game.",
                            ],
                        ));
                    }
                }
                AmdGeneration::Rdna3 => {
                    if runner_uses_separate_rdna3_flag {
                        finding.basis.push(
                            "Game bundles FSR 3.1+ libraries, an AMD RDNA 3 GPU is selected, no anti-cheat markers were found, and the selected Proton script supports PROTON_FSR4_RDNA3_UPGRADE."
                                .into(),
                        );
                        if use_rdna3 {
                            return Some(action(
                                Operation::Keep,
                                "PROTON_FSR4_RDNA3_UPGRADE",
                                None,
                                "Keep PROTON_FSR4_RDNA3_UPGRADE for RDNA 3 FSR 4 upscaling.",
                                &[],
                                None,
                            ));
                        }
                        if proton_explicitly_disabled(facts, PKey::Fsr4Rdna3Upgrade) {
                            return None;
                        }
                        return Some(set_env_action(
                            report,
                            "PROTON_FSR4_RDNA3_UPGRADE",
                            1,
                            location,
                            &[
                                "Uses Proton's RDNA 3 FSR 4 upgrade path for this FSR 3.1+ title.",
                                "Revert using the undo step if RDNA 3 FSR 4 emulation reduces performance or causes artifacts.",
                            ],
                        ));
                    } else if runner_supports(report, "PROTON_FSR4_UPGRADE") == Some(true) {
                        finding.basis.push(
                            "Game bundles FSR 3.1+ libraries, an AMD RDNA 3 GPU is selected, no anti-cheat markers were found, and the selected Proton script supports unified PROTON_FSR4_UPGRADE."
                                .into(),
                        );
                        if use_fsr4 {
                            return Some(action(
                                Operation::Keep,
                                "PROTON_FSR4_UPGRADE",
                                None,
                                "Keep PROTON_FSR4_UPGRADE for FSR 4 upscaling on AMD RDNA 3 hardware.",
                                &[],
                                None,
                            ));
                        }
                        if proton_explicitly_disabled(facts, PKey::Fsr4Upgrade) {
                            return None;
                        }
                        return Some(set_env_action(
                            report,
                            "PROTON_FSR4_UPGRADE",
                            1,
                            location,
                            &[
                                "Uses Proton's unified FSR 4 upgrade path for this FSR 3.1+ title on AMD RDNA 3.",
                                "Revert using the undo step if FSR 4 emulation reduces performance or causes artifacts.",
                            ],
                        ));
                    }
                }
                AmdGeneration::Legacy => return None,
                AmdGeneration::Unknown => {
                    if enabled && runner_supports(report, active_var) == Some(true) {
                        finding.basis.push(format!(
                            "Game bundles FSR 3.1+ libraries and {active_var} is configured, though the AMD GPU generation could not be matched from PCI metadata."
                        ));
                        return Some(action(
                            Operation::Keep,
                            active_var,
                            None,
                            &format!("Keep {active_var} if this AMD GPU is RDNA 3 or RDNA 4."),
                            &[
                                "FSR 4 requires AMD RDNA 3 (with PROTON_FSR4_RDNA3_UPGRADE) or RDNA 4 hardware.",
                            ],
                            None,
                        ));
                    }
                    return None;
                }
            }
            return None;
        }

        // Multi-GPU host without an explicit AMD PCI selector: never ask NVIDIA dGPU systems
        // (such as Ryzen RDNA 3 iGPU + NVIDIA RTX desktops/laptops) to redirect games to the iGPU.
        if facts.has_nvidia && facts.nvidia_dgpu_active && !enabled {
            return None;
        }
        let has_eligible_amd = amd_gpus.iter().any(|gpu| match classify_amd_gpu(gpu) {
            AmdGeneration::Rdna4 => runner_supports(report, "PROTON_FSR4_UPGRADE") == Some(true),
            AmdGeneration::Rdna3 => {
                runner_uses_separate_rdna3_flag
                    || runner_supports(report, "PROTON_FSR4_UPGRADE") == Some(true)
            }
            AmdGeneration::Legacy | AmdGeneration::Unknown => false,
        });
        if enabled && !all_legacy_amd && runner_supports(report, active_var) == Some(true) {
            finding.basis.push(format!(
                "Game bundles FSR 3.1+ libraries and {active_var} is configured on a multi-GPU host with an AMD GPU installed."
            ));
            return Some(action(
                Operation::Keep,
                active_var,
                None,
                &format!("Keep {active_var} if this game runs on your AMD GPU."),
                &["Confirm this game runs on your AMD GPU rather than another installed GPU."],
                None,
            ));
        }
        if has_eligible_amd {
            finding.basis.push(
                "Game bundles FSR 3.1+ libraries and a compatible AMD RDNA 3/4 GPU is installed alongside another GPU."
                    .into(),
            );
            finding.missing.push(
                "An explicit PCI GPU selector (MESA_VK_DEVICE_SELECT or DRI_PRIME) targeting your AMD GPU on this multi-GPU host."
                    .into(),
            );
        }
        return None;
    }
    None
}

pub(super) fn eval_xess_upgrade(
    report: &AutomaticReport,
    facts: &FactView<'_>,
    finding: &mut Finding,
) -> Option<Action> {
    if !is_windows(report) {
        return None;
    }
    let xess_present = has_game_role(report, "xess_component");
    let enabled = proton_enabled(facts, PKey::XessUpgrade);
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

    if facts.has_anti_cheat {
        if enabled {
            let ac = facts.anti_cheat_label();
            finding.basis.push(format!(
                "PROTON_XESS_UPGRADE is enabled, and {ac} files were detected in the game installation."
            ));
            return Some(remove_env_action(
                "PROTON_XESS_UPGRADE",
                location,
                "Replacing signed upscaler DLLs on anti-cheat titles can trigger integrity failures or kicks.",
                &[
                    "Keep PROTON_XESS_UPGRADE only if you have confirmed this anti-cheat title permits upgraded XeSS DLLs.",
                ],
            ));
        }
        return None;
    }

    if xess_present && supported == Some(true) {
        if enabled {
            finding.basis.push(
                "Game bundles Intel XeSS libraries, no anti-cheat markers were found, and the selected Proton script supports PROTON_XESS_UPGRADE."
                    .into(),
            );
            return Some(action(
                Operation::Keep,
                "PROTON_XESS_UPGRADE",
                None,
                "Keep PROTON_XESS_UPGRADE to use the updated XeSS library from your Proton build.",
                &[],
                None,
            ));
        }
        if proton_explicitly_disabled(facts, PKey::XessUpgrade) {
            return None;
        }
        // Do not push XeSS upgrade alongside a native vendor upscaler (DLSS on NVIDIA RTX or
        // FSR 3.1+ on selected AMD RDNA 3/4) when the user has not opted into XeSS.
        let dlss_native_available = (has_game_role(report, "dlss_component")
            || has_game_role(report, "streamline_component"))
            && facts.nvidia_proprietary_dgpu_active
            && report
                .system
                .gpus
                .iter()
                .filter(|g| g.vendor == GpuVendor::Nvidia)
                .any(|g| classify_nvidia_gpu(g) == NvidiaGeneration::Rtx20Plus);
        let fsr4_native_available = has_game_role(report, "fsr31_component")
            && selected_amd_gpu(report, facts).is_some_and(|g| {
                matches!(
                    classify_amd_gpu(g),
                    AmdGeneration::Rdna3 | AmdGeneration::Rdna4
                )
            });
        if dlss_native_available || fsr4_native_available {
            return None;
        }
        finding.basis.push(
            "Game bundles Intel XeSS libraries, no anti-cheat markers were found, and the selected Proton script supports PROTON_XESS_UPGRADE."
                .into(),
        );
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
