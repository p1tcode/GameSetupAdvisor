use super::{Action, Finding, Operation, Value, action};
use crate::{
    collection::{
        self, AutomaticReport, InstallationKind,
        cyberpunk::{Mode, Multiplier},
        graphics_config::{self, Key},
    },
    model::GpuVendor,
};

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

fn configured_gpu(r: &AutomaticReport) -> Option<(&collection::Gpu, &'static str)> {
    if r.integration.installation != InstallationKind::Native
        || !collection::environment::selected_steam_sources_read(r)
        || r.launch_chain.wrappers.iter().any(|w| {
            matches!(
                w,
                collection::Wrapper::GoverlayFgmod | collection::Wrapper::DlssSwapper
            )
        })
        || r.graphics_configuration.iter().any(|d| d.issue.is_some())
        || !collection::environment::unset_in_selected_sources(
            r,
            crate::model::EnvironmentKey::CompatConfig,
        )
        || r.advice_context
            .as_ref()?
            .environment
            .keys()
            .any(|k| matches!(k.as_str(), "VKD3D_FILTER_DEVICE_NAME" | "WINEDLLOVERRIDES"))
        || r.proton_configuration.iter().any(|d| {
            d.issue.is_some()
                || matches!(
                    d.key,
                    collection::proton_config::Key::DlssUpgrade
                        | collection::proton_config::Key::HideNvidia
                        | collection::proton_config::Key::DisableNvapi
                ) && d.value.as_deref() != Some("0")
        })
    {
        return None;
    }
    let settings = graphics_config::settings(r);
    let mut selectors = settings.iter().filter(|s| {
        !s.disabled
            && !matches!(
                s.key,
                Key::Vkd3dConfig | Key::MesaCache | Key::Software | Key::Vkd3dCache
            )
    });
    let (gpu, basis) = if let Some(s) = selectors.next() {
        if selectors.next().is_some()
            || !s.resolved
            || s.repeated
            || !matches!(s.key, Key::DriPrime | Key::MesaDevice)
            || !super::graphics::per_game(r, s)
        {
            return None;
        }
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

pub(crate) fn coverage(r: &AutomaticReport) -> &'static str {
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
    let Some((gpu, _)) = configured_gpu(r) else {
        return "The graphics setup could not be tied to one adapter";
    };
    match (capability(gpu), saved.multiplier) {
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

pub(super) fn evaluate(r: &AutomaticReport, f: &mut Finding) -> Option<Action> {
    let saved = collection::cyberpunk::saved(r)?;
    if saved.mode != Mode::Dlss || saved.replacement_detected != Some(false) {
        return None;
    }
    let (gpu, why) = configured_gpu(r)?;
    let (target, value, instruction, undo) = match capability(gpu)? {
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
    use crate::collection::{
        Method, Observation,
        cyberpunk::{SOURCE, Settings},
        graphics_config,
        pacing::Selection,
    };
    use crate::workspace::{AttemptToken, ReportView};

    fn report(vendor: GpuVendor, id: &str) -> AutomaticReport {
        let mut r = crate::advice::defaults::tests::clean();
        r.system = graphics_config::tests::stale_selector_example().system;
        r.system.gpus[0].vendor = vendor;
        r.system.gpus[0].pci_device = id.into();
        r.system.gpus[0].name = None;
        r.observations.push(Observation {
            source: SOURCE.into(),
            method: Method::Configuration,
            kind: crate::model::FactKind::Configured,
            sha256: Some("6".repeat(64)),
        });
        r.cyberpunk = Some(Settings {
            mode: Mode::Dlss,
            multiplier: Some(Multiplier::X3),
            replacement_detected: Some(false),
        });
        r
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
    fn shows_a_concrete_game_menu_edit_only_for_a_known_mismatch() {
        for (vendor, id, target, expected) in [
            (GpuVendor::Nvidia, "2704", "DLSS_MultiFrameGeneration", "2×"),
            (GpuVendor::Nvidia, "2206", "FrameGeneration", "Off"),
            (GpuVendor::Intel, "56a0", "FrameGeneration", "Off"),
            (GpuVendor::Amd, "744c", "FrameGeneration", "Off"),
        ] {
            let mut r = report(vendor, id);
            assert_eq!(action(&r).unwrap().target, target);
            r.advice = Some(crate::advice::assess(&r, false).unwrap());
            let view = ReportView::project(r, AttemptToken(301)).unwrap();
            let row = view
                .settings
                .iter()
                .find(|s| s.title == "Cyberpunk 2077 · Frame generation")
                .unwrap();
            assert_eq!(row.suggested, expected);
            assert!(view.can_recheck(&row.detail.id));
            assert!(
                row.reviewed_change()
                    .unwrap()
                    .steps
                    .as_ref()
                    .unwrap()
                    .instruction
                    .contains("Settings → Graphics")
            );
        }
        let mut r = report(GpuVendor::Nvidia, "2c02");
        assert!(action(&r).is_none());
        assert!(coverage(&r).contains("fits"));
        r = report(GpuVendor::Nvidia, "2704");
        r.cyberpunk.as_mut().unwrap().multiplier = Some(Multiplier::X2);
        assert!(action(&r).is_none());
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
            &mut r.graphics_configuration,
            "DRI_PRIME",
            "10de:2704!",
            "steam.launch_options",
            Selection::Configured,
        );
        assert_eq!(action(&r).unwrap().target, "DLSS_MultiFrameGeneration");
        for case in 0..13 {
            let mut r = r.clone();
            match case {
                0 => r.cyberpunk.as_mut().unwrap().replacement_detected = Some(true),
                1 => r.cyberpunk.as_mut().unwrap().replacement_detected = None,
                2 => r.observations.retain(|o| o.source != SOURCE),
                3 => r.graphics_configuration[0].value = Some("1!".into()),
                4 => r.graphics_configuration[0].value = Some("10de:2704".into()),
                5 => r.system.pci_inventory.as_mut().unwrap().complete = false,
                6 => r
                    .graphics_configuration
                    .push(r.graphics_configuration[0].clone()),
                7 => r.cyberpunk.as_mut().unwrap().mode = Mode::Off,
                8 => r.advice_context.as_mut().unwrap().steam_app_id = Some(730),
                9 => r
                    .launch_chain
                    .wrappers
                    .push(collection::Wrapper::DlssSwapper),
                10 => r.guard.state = crate::guard::GuardState::Aborted,
                11 => {
                    r.graphics_configuration[0].origin =
                        Some(collection::pacing::Origin::GoverlayConfig)
                }
                _ => r.cyberpunk.as_mut().unwrap().mode = Mode::Fsr3,
            }
            assert!(action(&r).is_none(), "case {case}");
        }
    }
}
