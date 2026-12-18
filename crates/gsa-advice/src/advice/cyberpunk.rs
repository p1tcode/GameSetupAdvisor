use super::{Action, Finding, Operation, Value, action};
use gsa_collect::collection::{
    self, AutomaticReport, InstallationKind,
    cyberpunk::{Mode, Multiplier},
    graphics_config::{self, Key},
    system::HostTelemetry,
    vulkan_probe::ExtendedVulkanExtension,
};
use gsa_core::model::GpuVendor;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Capability {
    NoNativeDlssFg,
    Single,
    Multi,
}

// GeForce PCI device IDs with an unambiguous RTX generation in NVIDIA's 575.64
// supported-products table (K026). Subsystem-dependent and unlisted IDs stay unknown.
fn capability(gpu: &collection::Gpu) -> Option<Capability> {
    if matches!(gpu.vendor, GpuVendor::Amd | GpuVendor::Intel) {
        return Some(Capability::NoNativeDlssFg);
    }
    if gpu.vendor != GpuVendor::Nvidia {
        return None;
    }
    let id = u16::from_str_radix(&gpu.pci_device, 16).ok()?;
    Some(match id {
        0x1e04 | 0x1e07 | 0x1e81 | 0x1e82 | 0x1e84 | 0x1e87 | 0x1e89 | 0x1e90 | 0x1e91 | 0x1e93
        | 0x1ec2 | 0x1ec7 | 0x1ed0 | 0x1ed1 | 0x1ed3 | 0x1f02 | 0x1f03 | 0x1f06 | 0x1f07
        | 0x1f08 | 0x1f10 | 0x1f11 | 0x1f12 | 0x1f14 | 0x1f15 | 0x1f42 | 0x1f47 | 0x1f50
        | 0x1f51 | 0x1f54 | 0x1f55 | 0x2203 | 0x2204 | 0x2206 | 0x2207 | 0x2208 | 0x220a
        | 0x2216 | 0x2414 | 0x2420 | 0x2460 | 0x2482 | 0x2484 | 0x2486 | 0x2487 | 0x2488
        | 0x2489 | 0x249c | 0x249d | 0x24a0 | 0x24c7 | 0x24c9 | 0x24dc | 0x24dd | 0x24e0
        | 0x2503 | 0x2504 | 0x2507 | 0x2508 | 0x2520 | 0x2521 | 0x2523 | 0x2544 | 0x2560
        | 0x2563 | 0x2582 | 0x2584 | 0x25a0 | 0x25a2 | 0x25a5 | 0x25a7 | 0x25a9 | 0x25ab
        | 0x25ac | 0x25ad | 0x25e0 | 0x25e2 | 0x25e5 | 0x25ec | 0x25ed | 0x2822 | 0x28a3
        | 0x28e3 => Capability::NoNativeDlssFg,
        0x2684 | 0x2685 | 0x2689 | 0x2702 | 0x2704 | 0x2705 | 0x2709 | 0x2717 | 0x2757 | 0x2782
        | 0x2783 | 0x2786 | 0x2788 | 0x27a0 | 0x27e0 | 0x2803 | 0x2805 | 0x2808 | 0x2820
        | 0x2860 | 0x2882 | 0x28a0 | 0x28a1 | 0x28e0 | 0x28e1 => Capability::Single,
        0x2b85 | 0x2b87 | 0x2c02 | 0x2c05 | 0x2c18 | 0x2c19 | 0x2c58 | 0x2c59 | 0x2d04 | 0x2d05
        | 0x2d18 | 0x2d19 | 0x2d58 | 0x2d59 | 0x2f04 | 0x2f18 | 0x2f58 => Capability::Multi,
        _ => return None,
    })
}

fn capability_with_telemetry(
    gpu: &collection::Gpu,
    telemetry: Option<&HostTelemetry>,
) -> Option<Capability> {
    if let Some(ext_dev) = telemetry.and_then(|t| {
        t.extended_vulkan.iter().find(|d| {
            d.device.vendor == gpu.vendor
                && d.device.pci_device.eq_ignore_ascii_case(&gpu.pci_device)
        })
    }) && !ext_dev
        .extended_extensions
        .contains(&ExtendedVulkanExtension::NvOpticalFlow)
    {
        return Some(Capability::NoNativeDlssFg);
    }
    capability(gpu)
}

fn configured_gpu<'a>(
    r: &'a AutomaticReport,
    settings: &[graphics_config::Setting],
) -> Option<(&'a collection::Gpu, &'static str)> {
    let sources_ok = match r.integration.launcher {
        collection::Launcher::Steam => collection::environment::selected_steam_sources_read(r),
        collection::Launcher::Lutris => collection::launcher_config::indexed_lutris_profile(r),
        collection::Launcher::Heroic | collection::Launcher::Faugus => {
            collection::launcher_config::saved_order_known(r)
        }
        _ => false,
    };
    if r.integration.installation != InstallationKind::Native
        || !sources_ok
        || r.launch.chain.wrappers.iter().any(|w| {
            matches!(
                w,
                collection::Wrapper::GoverlayFgmod | collection::Wrapper::DlssSwapper
            )
        })
        || r.configuration.graphics.iter().any(|d| d.issue.is_some())
        || !collection::environment::unset_in_selected_sources(
            r,
            gsa_core::model::EnvironmentKey::CompatConfig,
        )
        || r.assessment
            .advice_context
            .as_ref()?
            .environment
            .keys()
            .any(|k| matches!(k.as_str(), "VKD3D_FILTER_DEVICE_NAME" | "WINEDLLOVERRIDES"))
        || r.configuration.proton.iter().any(|d| {
            d.issue.is_some()
                || matches!(
                    d.key,
                    collection::proton_config::Key::HideNvidia
                        | collection::proton_config::Key::DisableNvapi
                ) && d.value.as_deref() != Some("0")
        })
    {
        return None;
    }
    let selectors: Vec<_> = settings
        .iter()
        .filter(|s| !s.disabled && super::graphics::is_gpu_selector_or_visibility_key(s.key))
        .collect();
    let (gpu, basis) = if let [s] = selectors.as_slice() {
        if !s.resolved || s.repeated || !super::graphics::per_game(r, s) {
            return None;
        }
        if matches!(s.key, Key::DriPrime | Key::MesaDevice) {
            let value = s.value.as_deref()?;
            let (vendor, device) = value.strip_suffix('!')?.split_once(':')?;
            let target = graphics_config::pci_target(r, s.key, value)?;
            if !target.inventory_complete || target.matches != 1 {
                return None;
            }
            let gpu = r.system.gpus.iter().find(|g| {
                graphics_config::pci_vendor_id(g.vendor) == u16::from_str_radix(vendor, 16).ok()
                    && device.eq_ignore_ascii_case(&g.pci_device)
            })?;
            (gpu, "the explicit per-game Vulkan device selection")
        } else if s.key == Key::NvidiaOffload && s.value.as_deref() == Some("1") {
            let nvidia_gpus: Vec<_> = r
                .system
                .gpus
                .iter()
                .filter(|g| g.vendor == GpuVendor::Nvidia)
                .collect();
            let [gpu] = nvidia_gpus.as_slice() else {
                return None;
            };
            if !r.system.pci_inventory.as_ref().is_some_and(|p| p.complete) {
                return None;
            }
            (*gpu, "the explicit per-game NVIDIA PRIME render offload")
        } else {
            return None;
        }
    } else if !selectors.is_empty() {
        return None;
    } else {
        let [gpu] = r.system.gpus.as_slice() else {
            return None;
        };
        let id = format!(
            "{:04x}:{}",
            graphics_config::pci_vendor_id(gpu.vendor)?,
            gpu.pci_device
        );
        if !graphics_config::pci_target(r, Key::MesaDevice, &id)?.inventory_complete {
            return None;
        }
        (
            gpu,
            "the only graphics adapter in the completed PCI inventory",
        )
    };
    Some((gpu, basis))
}

#[doc(hidden)]
pub fn coverage(r: &AutomaticReport) -> &'static str {
    let Some(saved) = collection::cyberpunk::saved(r) else {
        return "Saved graphics setting unavailable";
    };
    match saved.mode {
        Mode::Off => return "Frame generation is off",
        Mode::Other => return "Saved mode is unrecognized",
        Mode::Fsr3 | Mode::Fsr4 | Mode::Xess => {
            return "DLSS guidance applies only when DLSS is selected";
        }
        Mode::Dlss => {}
    }
    match saved.replacement_detected {
        Some(true) => return "Possible frame-generation replacement found",
        None => return "Graphics component directory unread",
        _ => {}
    }
    let settings = graphics_config::settings(r);
    let Some((gpu, _)) = configured_gpu(r, &settings) else {
        return "The graphics setup could not be tied to one adapter";
    };
    match (
        capability_with_telemetry(gpu, r.system.telemetry.as_ref()),
        saved.multiplier,
    ) {
        (Some(Capability::Single | Capability::Multi), None | Some(Multiplier::Other)) => {
            "DLSS multiplier unavailable"
        }
        (Some(Capability::Single), Some(Multiplier::X2)) | (Some(Capability::Multi), _) => {
            "Saved mode fits this GPU generation"
        }
        (None, _) => "GPU generation unverified",
        _ => "Saved mode exceeds this GPU generation’s stock DLSS support",
    }
}

pub(super) fn evaluate(
    r: &AutomaticReport,
    facts: &super::facts::FactView<'_>,
    f: &mut Finding,
) -> Option<Action> {
    let saved = collection::cyberpunk::saved(r)?;
    if saved.mode != Mode::Dlss || saved.replacement_detected != Some(false) {
        return None;
    }
    let (gpu, why) = configured_gpu(r, facts.graphics_settings())?;
    let (target, value, instruction, undo) = match capability_with_telemetry(
        gpu,
        r.system.telemetry.as_ref(),
    )? {
        Capability::NoNativeDlssFg => (
            "FrameGeneration",
            Value::Boolean(false),
            "Open Cyberpunk 2077 → Settings → Graphics → Frame Generation. Select Off and apply the change.",
            "Select DLSS in the same Frame Generation menu to restore the saved choice.",
        ),
        Capability::Single
            if matches!(
                saved.multiplier,
                Some(
                    Multiplier::X3
                        | Multiplier::X4
                        | Multiplier::X5
                        | Multiplier::X6
                        | Multiplier::Dynamic
                )
            ) =>
        {
            (
                "DLSS_MultiFrameGeneration",
                Value::Integer(2),
                "Open Cyberpunk 2077 → Settings → Graphics. Keep DLSS Frame Generation selected and choose 2× for its multiplier.",
                "Restore the previous DLSS multiplier shown under Current.",
            )
        }
        _ => return None,
    };
    let adapter = graphics_config::gpu_title(gpu);
    f.basis.push(format!(
        "Cyberpunk’s saved Frame Generation is {}. {adapter} is {why}. This mode exceeds the adapter’s documented stock DLSS support.",
        saved.display()
    ));
    Some(action(
        Operation::Set,
        target,
        Some(value),
        instruction,
        &[
            "Use this change when playing on the identified adapter with the game's standard NVIDIA DLSS implementation. Keep a deliberate frame-generation replacement mod or a setup intended for a different GPU.",
        ],
        Some(undo),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_collect::collection::{
        GameProbe, Method, Observation,
        cyberpunk::{SOURCE, Settings},
        graphics_config,
        pacing::Selection,
    };

    fn report(vendor: GpuVendor, id: &str) -> AutomaticReport {
        let mut r = crate::test_fixtures::defaults_clean();
        r.system = crate::test_fixtures::stale_selector_example().system;
        r.system.gpus[0].vendor = vendor;
        r.system.gpus[0].pci_device = id.into();
        r.system.gpus[0].name = None;
        r.evidence.observations.push(Observation {
            source: SOURCE.into(),
            method: Method::Configuration,
            kind: gsa_core::model::FactKind::Configured,
            sha256: Some("6".repeat(64)),
        });
        r.inspection.game_probes.insert(
            "cyberpunk".into(),
            GameProbe::Cyberpunk(Settings {
                mode: Mode::Dlss,
                multiplier: Some(Multiplier::X3),
                replacement_detected: Some(false),
            }),
        );
        r
    }
    fn cyberpunk_mut(r: &mut AutomaticReport) -> &mut Settings {
        match r.inspection.game_probes.get_mut("cyberpunk").unwrap() {
            GameProbe::Cyberpunk(settings) => settings,
            GameProbe::Declarations { .. } => unreachable!(),
        }
    }
    fn action(r: &AutomaticReport) -> Option<Action> {
        crate::advice::assess(r, false)
            .unwrap()
            .findings
            .into_iter()
            .find(|f| f.rule_id == "cyberpunk.frame_generation_gpu")
            .and_then(|f| f.action)
    }

    #[test]
    fn hybrid_gpus_need_one_proven_selection_and_stock_settings() {
        let mut r = report(GpuVendor::Nvidia, "2704");
        let mut other = r.system.gpus[0].clone();
        other.vendor = GpuVendor::Amd;
        other.pci_device = "744c".into();
        r.system.gpus.push(other);
        assert!(action(&r).is_none());
        graphics_config::record(
            &mut r.configuration.graphics,
            "DRI_PRIME",
            "10de:2704!",
            "steam.launch_options",
            Selection::Configured,
        );
        assert_eq!(action(&r).unwrap().target, "DLSS_MultiFrameGeneration");
        for case in 0..13 {
            let mut r = r.clone();
            match case {
                0 => cyberpunk_mut(&mut r).replacement_detected = Some(true),
                1 => cyberpunk_mut(&mut r).replacement_detected = None,
                2 => r.evidence.observations.retain(|o| o.source != SOURCE),
                3 => r.configuration.graphics[0].value = Some("1!".into()),
                4 => r.configuration.graphics[0].value = Some("10de:2704".into()),
                5 => r.system.pci_inventory.as_mut().unwrap().complete = false,
                6 => r
                    .configuration
                    .graphics
                    .push(r.configuration.graphics[0].clone()),
                7 => cyberpunk_mut(&mut r).mode = Mode::Off,
                8 => r.assessment.advice_context.as_mut().unwrap().steam_app_id = Some(730),
                9 => r
                    .launch
                    .chain
                    .wrappers
                    .push(collection::Wrapper::DlssSwapper),
                10 => r.guard.state = gsa_collect::guard::GuardState::Aborted,
                11 => {
                    r.configuration.graphics[0].origin =
                        Some(collection::pacing::Origin::GoverlayConfig)
                }
                _ => cyberpunk_mut(&mut r).mode = Mode::Fsr3,
            }
            assert!(action(&r).is_none(), "case {case}");
        }
    }
}
