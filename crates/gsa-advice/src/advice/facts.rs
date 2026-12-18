//! Normalized read-only view of collected facts for declarative and custom advice rules.
use gsa_collect::{
    collection::{
        Area, AutomaticReport, DistroFamily, InstallationKind, LaunchPlatform, Wrapper,
        controllers::Controller,
        graphics_config,
        graphics_config::Key as GKey,
        launcher_config, pacing, proton_config,
        proton_config::Key as PKey,
        protonfixes,
        system::MountFilesystem,
        vulkan_probe::{VulkanDriverId, VulkanExtension},
    },
    inspection::{Architecture, Library, PeFormat},
};
use gsa_core::{
    advice_model::Context,
    model::{ComponentFamily, GpuVendor, SettingValue},
};
use gsa_launch::gamescope_types::GamescopeLimitKind;
use std::collections::{BTreeMap, BTreeSet};

#[allow(dead_code)]
pub(crate) struct FactView<'a> {
    pub report: &'a AutomaticReport,
    pub context: &'a Context,
    pub graphics_settings: Vec<graphics_config::Setting>,
    pub proton_settings: Vec<proton_config::Setting>,
    graphics_index: BTreeMap<GKey, usize>,
    proton_index: BTreeMap<PKey, usize>,
    pub is_native_scope: bool,
    pub is_native_install: bool,
    pub is_flatpak: bool,
    pub has_nvidia: bool,
    pub has_nvidia_proprietary: bool,
    pub has_nvidia_nvk: bool,
    pub has_amd: bool,
    pub has_intel: bool,
    pub is_hybrid_gpu: bool,
    pub nvidia_dgpu_targeted: bool,
    pub nvidia_dgpu_active: bool,
    pub nvidia_proprietary_dgpu_active: bool,
    pub has_anti_cheat: bool,
    pub has_32bit_exe: bool,
    pub has_64bit_exe: bool,
    pub has_hardware_vulkan: bool,
    pub has_llvmpipe_only: bool,
    pub radv_present: bool,
    pub amdvlk_or_pro_present: bool,
    pub only_radv_installed: bool,
    pub is_cachyos_host_or_runner: bool,
    pub is_cachyos_runner: bool,
    pub has_gamemode: bool,
    pub has_game_performance: bool,
    pub has_mangohud: bool,
    pub has_gamescope: bool,
    pub ananicy_observed: bool,
    pub falcond_observed: bool,
    pub documented_d3d12: Option<(&'static str, &'static str)>,
    pub runner_major: Option<u32>,
    pub prefix_major: Option<u32>,
    pub fps_caps_summary: Option<String>,
    pub missing_wrappers: Vec<&'static str>,
    pub local_protonfix_overlaps: Vec<String>,
    pub obsolete_radv_perftest_tokens: Vec<String>,
    pub remaining_radv_perftest_tokens: Vec<String>,
}

const OBSOLETE_RADV_PERFTEST_TOKENS: &[&str] = &["aco", "gpl", "nggc", "sam"];

fn index_graphics_settings(settings: &[graphics_config::Setting]) -> BTreeMap<GKey, usize> {
    settings
        .iter()
        .enumerate()
        .map(|(idx, s)| (s.key, idx))
        .collect()
}

fn index_proton_settings(settings: &[proton_config::Setting]) -> BTreeMap<PKey, usize> {
    settings
        .iter()
        .enumerate()
        .map(|(idx, s)| (s.key, idx))
        .collect()
}

fn lookup_graphics<'a>(
    settings: &'a [graphics_config::Setting],
    index: &BTreeMap<GKey, usize>,
    key: GKey,
) -> Option<&'a graphics_config::Setting> {
    index.get(&key).and_then(|&idx| settings.get(idx))
}

fn lookup_proton<'a>(
    settings: &'a [proton_config::Setting],
    index: &BTreeMap<PKey, usize>,
    key: PKey,
) -> Option<&'a proton_config::Setting> {
    index.get(&key).and_then(|&idx| settings.get(idx))
}

fn env_value_in<'a>(
    graphics_settings: &'a [graphics_config::Setting],
    graphics_index: &BTreeMap<GKey, usize>,
    proton_settings: &'a [proton_config::Setting],
    proton_index: &BTreeMap<PKey, usize>,
    key: &str,
) -> Option<&'a str> {
    if let Some(gk) = GKey::from_name(key)
        && let Some(val) = lookup_graphics(graphics_settings, graphics_index, gk)
            .filter(|s| s.resolved && !s.disabled && !s.repeated)
            .and_then(|s| s.value.as_deref())
    {
        return Some(val);
    }
    if let Some(pk) = PKey::from_name(key)
        && let Some(val) = lookup_proton(proton_settings, proton_index, pk)
            .filter(|s| s.resolved && !s.disabled && !s.repeated)
            .and_then(|s| s.value.as_deref())
    {
        return Some(val);
    }
    None
}

fn env_truthy_in(
    graphics_settings: &[graphics_config::Setting],
    graphics_index: &BTreeMap<GKey, usize>,
    key: GKey,
) -> bool {
    lookup_graphics(graphics_settings, graphics_index, key)
        .filter(|s| s.resolved && !s.disabled)
        .and_then(|s| s.value.as_deref())
        .is_some_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"))
}

impl<'a> FactView<'a> {
    pub(crate) fn build(report: &'a AutomaticReport, context: &'a Context) -> Self {
        let graphics_settings = graphics_config::settings(report);
        let graphics_index = index_graphics_settings(&graphics_settings);
        let proton_settings = proton_config::settings(report);
        let proton_index = index_proton_settings(&proton_settings);

        let gpus = &report.system.gpus;
        let has_nvidia = gpus.iter().any(|g| g.vendor == GpuVendor::Nvidia);
        let has_nvidia_nvk = report
            .system
            .vulkan_devices
            .iter()
            .any(|d| d.vendor == GpuVendor::Nvidia && d.driver_id == VulkanDriverId::MesaNvk)
            || gpus
                .iter()
                .any(|g| g.vendor == GpuVendor::Nvidia && g.driver.as_deref() == Some("nouveau"));
        let has_nvidia_proprietary = has_nvidia
            && (report.system.vulkan_devices.iter().any(|d| {
                d.vendor == GpuVendor::Nvidia && d.driver_id == VulkanDriverId::NvidiaProprietary
            }) || gpus
                .iter()
                .any(|g| g.vendor == GpuVendor::Nvidia && g.driver.as_deref() == Some("nvidia"))
                || !has_nvidia_nvk);
        let has_amd = gpus.iter().any(|g| g.vendor == GpuVendor::Amd);
        let has_intel = gpus.iter().any(|g| g.vendor == GpuVendor::Intel);
        let is_hybrid_gpu = has_nvidia && (has_amd || has_intel);

        let prime_offload_on =
            env_truthy_in(&graphics_settings, &graphics_index, GKey::NvidiaOffload);
        let context_env_has = |key: &str, needle: &str| {
            context
                .environment
                .get(key)
                .is_some_and(|decl| match &decl.value {
                    super::Value::Tokens(tokens) => tokens
                        .iter()
                        .any(|t| t.to_ascii_lowercase().contains(needle)),
                    _ => false,
                })
        };
        let context_env_eq = |key: &str, expected: &str| {
            context
                .environment
                .get(key)
                .is_some_and(|decl| match &decl.value {
                    super::Value::Tokens(tokens) => {
                        tokens.iter().any(|t| t.eq_ignore_ascii_case(expected))
                    }
                    _ => false,
                })
        };
        let vk_nv_optimus = env_value_in(
            &graphics_settings,
            &graphics_index,
            &proton_settings,
            &proton_index,
            "__VK_LAYER_NV_optimus",
        );
        let optimus_nvidia_only = vk_nv_optimus
            .is_some_and(|v| v.eq_ignore_ascii_case("NVIDIA_only"))
            || context_env_eq("__VK_LAYER_NV_optimus", "NVIDIA_only");
        let optimus_non_nvidia = vk_nv_optimus
            .is_some_and(|v| v.eq_ignore_ascii_case("non_NVIDIA_only"))
            || context_env_eq("__VK_LAYER_NV_optimus", "non_NVIDIA_only");
        let glx_nvidia = env_value_in(
            &graphics_settings,
            &graphics_index,
            &proton_settings,
            &proton_index,
            "__GLX_VENDOR_LIBRARY_NAME",
        )
        .is_some_and(|v| v.eq_ignore_ascii_case("nvidia"));
        let dxvk_filter_device_name = env_value_in(
            &graphics_settings,
            &graphics_index,
            &proton_settings,
            &proton_index,
            "DXVK_FILTER_DEVICE_NAME",
        );
        let filter_nvidia = dxvk_filter_device_name
            .is_some_and(|v| v.to_ascii_lowercase().contains("nvidia"))
            || context_env_has("DXVK_FILTER_DEVICE_NAME", "nvidia")
            || optimus_nvidia_only
            || glx_nvidia
            || env_value_in(
                &graphics_settings,
                &graphics_index,
                &proton_settings,
                &proton_index,
                "MESA_VK_DEVICE_SELECT",
            )
            .is_some_and(|v| {
                let low = v.to_ascii_lowercase();
                low.contains("10de:") || low.contains("nvidia")
            });
        let nvidia_dgpu_targeted =
            has_nvidia && (!is_hybrid_gpu || prime_offload_on || filter_nvidia);
        let non_nvidia_selector = !prime_offload_on
            && !filter_nvidia
            && (dxvk_filter_device_name.is_some_and(|v| {
                let low = v.to_ascii_lowercase();
                low.contains("amd") || low.contains("radeon") || low.contains("intel")
            }) || context_env_has("DXVK_FILTER_DEVICE_NAME", "amd")
                || context_env_has("DXVK_FILTER_DEVICE_NAME", "radeon")
                || context_env_has("DXVK_FILTER_DEVICE_NAME", "intel")
                || optimus_non_nvidia
                || env_value_in(
                    &graphics_settings,
                    &graphics_index,
                    &proton_settings,
                    &proton_index,
                    "MESA_VK_DEVICE_SELECT",
                )
                .is_some_and(|v| {
                    let low = v.to_ascii_lowercase();
                    low.contains("1002:")
                        || low.contains("8086:")
                        || low.contains("amd")
                        || low.contains("intel")
                })
                || env_value_in(
                    &graphics_settings,
                    &graphics_index,
                    &proton_settings,
                    &proton_index,
                    "DRI_PRIME",
                )
                .is_some_and(|v| {
                    let low = v.to_ascii_lowercase();
                    low.contains("1002:") || low.contains("8086:")
                }));
        let nvidia_dgpu_active = has_nvidia && (!is_hybrid_gpu || !non_nvidia_selector);
        let nvidia_proprietary_dgpu_active = has_nvidia_proprietary && nvidia_dgpu_active;

        let has_anti_cheat = !report.inspection.anti_cheat_hints.is_empty()
            || report
                .inspection
                .mod_hygiene
                .as_ref()
                .is_some_and(|m| !m.anti_cheat_engines.is_empty());

        let exes: Vec<_> = report
            .inspection
            .binaries
            .iter()
            .filter(|b| b.area == Area::Game && b.role == "executable" && b.result.issue.is_none())
            .filter_map(|b| b.result.evidence.as_ref())
            .collect();
        let has_32bit_exe = exes
            .iter()
            .any(|e| e.format == PeFormat::Pe32 || e.architecture == Architecture::X86);
        let has_64bit_exe = exes
            .iter()
            .any(|e| e.format == PeFormat::Pe32Plus || e.architecture == Architecture::X86_64);

        let has_hardware_vulkan = report
            .system
            .vulkan_devices
            .iter()
            .any(|d| d.driver_id != VulkanDriverId::MesaLvp);
        let has_llvmpipe_only = !report.system.vulkan_devices.is_empty() && !has_hardware_vulkan;
        let radv_present = report
            .system
            .vulkan_devices
            .iter()
            .any(|d| d.vendor == GpuVendor::Amd && d.driver_id == VulkanDriverId::MesaRadv);
        let amdvlk_or_pro_present = report.system.vulkan_devices.iter().any(|d| {
            d.vendor == GpuVendor::Amd
                && matches!(
                    d.driver_id,
                    VulkanDriverId::AmdProprietary | VulkanDriverId::Other
                )
        });
        let only_radv_installed = radv_present && !amdvlk_or_pro_present;

        let host_caps = report.system.host_capabilities.as_ref();
        let is_cachyos_runner = report.launch.facts.runner.family == ComponentFamily::CachyosProton
            || report
                .runner
                .selection
                .as_ref()
                .is_some_and(|s| s.name.to_ascii_lowercase().contains("cachyos"));
        let is_cachyos_host_or_runner = host_caps
            .is_some_and(|c| c.distro == Some(DistroFamily::Cachyos))
            || is_cachyos_runner
            || report
                .system
                .kernel
                .as_deref()
                .is_some_and(|k| k.to_ascii_lowercase().contains("cachyos"));

        let launcher_gamemode = report.launch.launcher_configuration.as_ref().and_then(|c| {
            c.controls
                .iter()
                .rev()
                .find(|ctrl| ctrl.key == launcher_config::LauncherControl::GameMode)
                .and_then(|ctrl| ctrl.value)
        }) == Some(true);
        let launcher_mangohud = report.launch.launcher_configuration.as_ref().and_then(|c| {
            c.controls
                .iter()
                .rev()
                .find(|ctrl| ctrl.key == launcher_config::LauncherControl::MangoHud)
                .and_then(|ctrl| ctrl.value)
        }) == Some(true);

        let tool_gamemode = matches!(
            report
                .configuration
                .tools
                .get("gamemode.launcher_requested"),
            Some(SettingValue::Boolean(true) | SettingValue::Integer(1))
        );
        let has_gamemode = report.launch.chain.wrappers.contains(&Wrapper::Gamemode)
            || report
                .launch
                .chain
                .steam_wrapper_argument
                .is_some_and(|a| a.wrapper() == Wrapper::Gamemode)
            || launcher_gamemode
            || tool_gamemode;
        let has_game_performance = report
            .launch
            .chain
            .wrappers
            .contains(&Wrapper::GamePerformance)
            || gsa_collect::collection::environment::goverlay_game_performance_enabled(report);
        let pacing_mangohud = report.configuration.pacing.iter().any(|l| {
            l.selection == pacing::Selection::Configured
                && l.declarations
                    .iter()
                    .any(|d| d.option == pacing::OptionKey::MangoMethod)
        });
        let mangoapp_requested = report
            .launch
            .chain
            .gamescope
            .iter()
            .any(|g| g.mangoapp_requested);
        let goverlay_mangohud_enabled =
            report.configuration.tools.get("goverlay.GOVERLAY_MANGOHUD")
                == Some(&SettingValue::Boolean(true))
                && (report.launch.goverlay_profiles.is_empty()
                    || report
                        .launch
                        .goverlay_profiles
                        .iter()
                        .any(|p| p.selected.tweaks_enabled));
        let tool_mangohud = goverlay_mangohud_enabled
            || report
                .configuration
                .tools
                .get("mangohud.launcher_requested")
                == Some(&SettingValue::Boolean(true));
        let mangohud_wrapper_requested = report.launch.chain.wrappers.contains(&Wrapper::Mangohud)
            || report
                .launch
                .chain
                .steam_wrapper_argument
                .is_some_and(|a| a.wrapper() == Wrapper::Mangohud)
            || launcher_mangohud
            || report
                .configuration
                .tools
                .get("mangohud.launcher_requested")
                == Some(&SettingValue::Boolean(true));
        let mangohud_env_val = env_value_in(
            &graphics_settings,
            &graphics_index,
            &proton_settings,
            &proton_index,
            "MANGOHUD",
        );
        let mangohud_explicitly_off =
            mangohud_env_val.is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
        let mangohud_env_on = env_truthy_in(&graphics_settings, &graphics_index, GKey::Mangohud)
            || report.configuration.game_declarations.get("env.MANGOHUD")
                == Some(&SettingValue::Boolean(true))
            || context
                .environment
                .get("MANGOHUD")
                .is_some_and(|d| matches!(d.value, super::Value::Integer(n) if n != 0));
        let mangohud_dlsym_on =
            env_truthy_in(&graphics_settings, &graphics_index, GKey::MangohudDlsym)
                || report
                    .configuration
                    .game_declarations
                    .get("env.MANGOHUD_DLSYM")
                    == Some(&SettingValue::Boolean(true))
                || context
                    .environment
                    .get("MANGOHUD_DLSYM")
                    .is_some_and(|d| matches!(d.value, super::Value::Integer(n) if n != 0));
        let mangohud_config_env = report.configuration.pacing.iter().any(|l| {
            l.source == pacing::Source::MangoEnvironment
                && l.selection == pacing::Selection::Configured
                && l.issue.is_none()
        });
        let has_mangohud = mangohud_wrapper_requested
            || mangoapp_requested
            || tool_mangohud
            || pacing_mangohud
            || mangohud_env_on
            || mangohud_dlsym_on
            || (mangohud_config_env && !mangohud_explicitly_off);
        let launcher_gamescope = report.launch.launcher_configuration.as_ref().and_then(|c| {
            c.controls
                .iter()
                .rev()
                .find(|ctrl| ctrl.key == launcher_config::LauncherControl::Gamescope)
                .and_then(|ctrl| ctrl.value)
        }) == Some(true);
        let tool_gamescope = report
            .configuration
            .tools
            .get("gamescope.launcher_requested")
            == Some(&SettingValue::Boolean(true));
        let has_gamescope = report.launch.chain.wrappers.contains(&Wrapper::Gamescope)
            || report
                .launch
                .chain
                .steam_wrapper_argument
                .is_some_and(|a| a.wrapper() == Wrapper::Gamescope)
            || launcher_gamescope
            || tool_gamescope;

        let ananicy_observed = report.inspection.controllers.as_ref().is_some_and(|c| {
            c.observed.contains(&Controller::AnanicyCpp)
                || c.name_only.contains(&Controller::AnanicyCpp)
        });
        let falcond_observed = report.inspection.controllers.as_ref().is_some_and(|c| {
            c.falcond.is_some()
                || c.observed.contains(&Controller::Falcond)
                || c.name_only.contains(&Controller::Falcond)
        });

        let is_flatpak = report.integration.installation == InstallationKind::Flatpak;
        let is_sandboxed = matches!(
            report.integration.installation,
            InstallationKind::Flatpak | InstallationKind::Snap
        );
        let mut missing_wrappers = Vec::new();
        if let Some(caps) = host_caps
            && !is_sandboxed
            && !caps.host_flatpak_sandbox
        {
            if has_gamemode && !caps.gamemoderun_installed {
                missing_wrappers.push("gamemoderun");
            }
            if has_game_performance && !caps.game_performance_installed {
                missing_wrappers.push("game-performance");
            }
            if mangohud_wrapper_requested && !caps.mangohud_installed {
                missing_wrappers.push("mangohud");
            }
            if mangoapp_requested && caps.mangoapp_installed == Some(false) {
                missing_wrappers.push("mangoapp");
            }
            if has_gamescope && !caps.gamescope_installed {
                missing_wrappers.push("gamescope");
            }
        }
        for wf in &report.launch.wrapper_files {
            if wf.blocks_setup() {
                let wname = gsa_collect::collection::wrappers::name(wf.wrapper);
                if !missing_wrappers.contains(&wname) {
                    missing_wrappers.push(wname);
                }
            }
        }

        let documented_d3d12 = gsa_collect::collection::tools::documented_d3d12_game(report);
        let runner_major = Self::detect_runner_major(report);
        let prefix_major = match report
            .configuration
            .game_declarations
            .get("prefix.proton_major")
        {
            Some(SettingValue::Integer(n)) if *n > 0 => Some(*n as u32),
            _ => None,
        };

        let fps_caps_summary = Self::detect_conflicting_fps_caps(report);
        let local_protonfix_overlaps = Self::detect_protonfix_overlaps(
            report,
            context,
            &graphics_settings,
            &graphics_index,
            &proton_settings,
            &proton_index,
        );
        let (obsolete_radv_perftest_tokens, remaining_radv_perftest_tokens) =
            Self::detect_obsolete_radv_perftest(&graphics_settings, &graphics_index);

        Self {
            report,
            context,
            graphics_settings,
            proton_settings,
            graphics_index,
            proton_index,
            is_native_scope: report.native_scope(),
            is_native_install: report.integration.installation == InstallationKind::Native,
            is_flatpak,
            has_nvidia,
            has_nvidia_proprietary,
            has_nvidia_nvk,
            has_amd,
            has_intel,
            is_hybrid_gpu,
            nvidia_dgpu_targeted,
            nvidia_dgpu_active,
            nvidia_proprietary_dgpu_active,
            has_anti_cheat,
            has_32bit_exe,
            has_64bit_exe,
            has_hardware_vulkan,
            has_llvmpipe_only,
            radv_present,
            amdvlk_or_pro_present,
            only_radv_installed,
            is_cachyos_host_or_runner,
            is_cachyos_runner,
            has_gamemode,
            has_game_performance,
            has_mangohud,
            has_gamescope,
            ananicy_observed,
            falcond_observed,
            documented_d3d12,
            runner_major,
            prefix_major,
            fps_caps_summary,
            missing_wrappers,
            local_protonfix_overlaps,
            obsolete_radv_perftest_tokens,
            remaining_radv_perftest_tokens,
        }
    }

    pub(crate) fn is_windows(&self) -> bool {
        !self.is_native_scope
            && self
                .report
                .runner
                .execution
                .as_ref()
                .is_some_and(|e| e.platform == LaunchPlatform::Windows)
    }

    pub(crate) fn graphics_settings(&self) -> &[graphics_config::Setting] {
        &self.graphics_settings
    }

    pub(crate) fn proton_settings(&self) -> &[proton_config::Setting] {
        &self.proton_settings
    }

    pub(crate) fn graphics_setting(&self, key: GKey) -> Option<&graphics_config::Setting> {
        lookup_graphics(&self.graphics_settings, &self.graphics_index, key)
    }

    pub(crate) fn proton_setting(&self, key: PKey) -> Option<&proton_config::Setting> {
        lookup_proton(&self.proton_settings, &self.proton_index, key)
    }

    pub(crate) fn env_value(&self, key: &str) -> Option<&str> {
        env_value_in(
            &self.graphics_settings,
            &self.graphics_index,
            &self.proton_settings,
            &self.proton_index,
            key,
        )
    }

    pub(crate) fn env_truthy(&self, key: GKey) -> bool {
        env_truthy_in(&self.graphics_settings, &self.graphics_index, key)
    }

    pub(crate) fn anti_cheat_label(&self) -> String {
        let mut labels = Vec::new();
        let hygiene = self
            .report
            .inspection
            .mod_hygiene
            .as_ref()
            .map(|m| m.anti_cheat_engines.as_slice())
            .unwrap_or(&[]);
        for hint in self
            .report
            .inspection
            .anti_cheat_hints
            .iter()
            .chain(hygiene.iter())
        {
            let label = hint.label();
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
        if labels.is_empty() {
            "anti-cheat".to_owned()
        } else {
            labels.join(" and ")
        }
    }

    pub(crate) fn edit_location(&self) -> Option<&'static str> {
        super::proactive::edit_location(self.report)
    }

    fn detect_runner_major(report: &AutomaticReport) -> Option<u32> {
        let runner = &report.launch.facts.runner;
        if matches!(
            runner.family,
            ComponentFamily::ValveProton
                | ComponentFamily::GeProton
                | ComponentFamily::CachyosProton
                | ComponentFamily::ProtonExperimental
        ) && let Some(m) = Self::parse_leading_major(runner.version.as_str())
            .or_else(|| Self::parse_runner_name_major(runner.version.as_str()))
        {
            return Some(m);
        }
        report
            .runner
            .selection
            .as_ref()
            .and_then(|sel| Self::parse_runner_name_major(&sel.name))
    }

    fn parse_runner_name_major(name: &str) -> Option<u32> {
        let low = name.to_ascii_lowercase();
        if let Some(rest) = low.strip_prefix("ge-proton")
            && let Some(m) = Self::parse_leading_major(rest)
        {
            return Some(m);
        }
        if let Some(rest) = low.strip_prefix("proton ")
            && let Some(m) = Self::parse_leading_major(rest.trim())
        {
            return Some(m);
        }
        if let Some(rest) = low.strip_prefix("proton-")
            && let Some(m) = Self::parse_leading_major(rest)
        {
            return Some(m);
        }
        if let Some(rest) = low.strip_prefix("experimental-")
            && let Some(m) = Self::parse_leading_major(rest)
        {
            return Some(m);
        }
        if low.contains("cachyos") {
            for part in low.split(['-', ' ', '_']) {
                // Skip x86-64 microarchitecture level suffixes (e.g. `v3`, `v4`) and date tags.
                if matches!(part, "v2" | "v3" | "v4" | "x86" | "64" | "slr") {
                    continue;
                }
                if part.bytes().next().is_some_and(|b| b.is_ascii_digit())
                    && let Some(m) = Self::parse_leading_major(part)
                {
                    return Some(m);
                }
            }
        }
        None
    }

    fn parse_leading_major(text: &str) -> Option<u32> {
        let trimmed = text.trim_start_matches(['v', 'V', '-', ' ']);
        let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return None;
        }
        let n = digits.parse::<u32>().ok()?;
        (3..=30).contains(&n).then_some(n)
    }

    fn detect_conflicting_fps_caps(report: &AutomaticReport) -> Option<String> {
        // Resolve the last value per distinct pacing OptionKey first so a sibling 0
        // (e.g. dxgi.maxFrameRate=60 + d3d9.maxFrameRate=0) does not clear an active DXVK cap.
        let mut by_key: BTreeMap<pacing::OptionKey, Option<i64>> = BTreeMap::new();
        for layer in &report.configuration.pacing {
            if layer.selection != pacing::Selection::Configured || layer.issue.is_some() {
                continue;
            }
            for decl in &layer.declarations {
                if matches!(
                    decl.scope,
                    pacing::Scope::OtherExecutable | pacing::Scope::UnknownExecutable
                ) {
                    continue;
                }
                if matches!(
                    decl.option,
                    pacing::OptionKey::MangoFpsLimit
                        | pacing::OptionKey::MangoFpsEnvironment
                        | pacing::OptionKey::DxgiMaxFrameRate
                        | pacing::OptionKey::D3d9MaxFrameRate
                        | pacing::OptionKey::DxvkMaxFrameRate
                        | pacing::OptionKey::DxvkFpsEnvironment
                        | pacing::OptionKey::Vkd3dFpsEnvironment
                ) && let pacing::Value::Rates(rates) = &decl.value
                    && let Some(&first) = rates.first()
                {
                    let resolved = (first > 0.0).then_some(first.round() as i64);
                    by_key.insert(decl.option, resolved);
                }
            }
        }

        let mut unique_sources: Vec<(String, i64)> = Vec::new();
        // MangoHud: MANGOHUD_CONFIG/env overrides file fps_limit when present.
        if let Some(cap) = by_key
            .get(&pacing::OptionKey::MangoFpsEnvironment)
            .copied()
            .unwrap_or_else(|| {
                by_key
                    .get(&pacing::OptionKey::MangoFpsLimit)
                    .copied()
                    .flatten()
            })
        {
            unique_sources.push(("MangoHud".into(), cap));
        }
        let is_native_linux = report
            .runner
            .execution
            .as_ref()
            .is_some_and(|e| e.platform == LaunchPlatform::NativeLinux);
        if !is_native_linux {
            // DXVK 3.0+ removed DXVK_FRAME_RATE; ignore it here so users do not get a
            // spurious FPS-cap conflict alongside graphics.obsolete_dxvk.
            let dxvk_is_v3_plus = report.runner.components.iter().any(|c| {
                c.component == gsa_collect::collection::graphics::Component::Dxvk
                    && c.tag.as_ref().is_some_and(|t| t.major >= 3)
            });
            // DXVK: DXVK_FRAME_RATE overrides dxvk.conf (on DXVK < 3.0); otherwise any active positive per-API cap counts.
            let dxvk_env_cap = if dxvk_is_v3_plus {
                None
            } else {
                by_key.get(&pacing::OptionKey::DxvkFpsEnvironment).copied()
            };
            let dxvk_cap = match dxvk_env_cap {
                Some(explicit) => explicit,
                None => [
                    pacing::OptionKey::DxvkMaxFrameRate,
                    pacing::OptionKey::DxgiMaxFrameRate,
                    pacing::OptionKey::D3d9MaxFrameRate,
                ]
                .into_iter()
                .find_map(|k| by_key.get(&k).copied().flatten()),
            };
            if let Some(cap) = dxvk_cap {
                unique_sources.push(("DXVK".into(), cap));
            }
            if let Some(cap) = by_key
                .get(&pacing::OptionKey::Vkd3dFpsEnvironment)
                .copied()
                .flatten()
            {
                unique_sources.push(("VKD3D".into(), cap));
            }
        }

        // Gamescope: `--framerate-limit` is the FPS cap; `-r` / `--nested-refresh` is the
        // nested virtual display refresh rate (required for VRR) and not a conflicting limiter.
        let mut gamescope_cap: Option<i64> = None;
        for gs in &report.launch.chain.gamescope {
            for lim in &gs.limits {
                if lim.kind == GamescopeLimitKind::RefreshDivisor {
                    gamescope_cap = (lim.value > 0).then_some(i64::from(lim.value));
                }
            }
        }
        if let Some(cap) = gamescope_cap {
            unique_sources.push(("Gamescope (--framerate-limit)".into(), cap));
        }
        let mut ue_cap: Option<i64> = None;
        for (k, v) in &report.configuration.game_declarations {
            if k.ends_with(".FrameRateLimit")
                && let SettingValue::Integer(fps) = v
            {
                // Saved user config (`unreal.saved_*.FrameRateLimit=0`) overrides default
                // (`unreal.default.FrameRateLimit=60`) in BTreeMap key order.
                ue_cap = (*fps > 0).then_some(i64::from(*fps));
            }
        }
        if let Some(cap) = ue_cap {
            unique_sources.push(("Unreal Engine config".into(), cap));
        }
        // DXVK (D3D9-11) and VKD3D-Proton (D3D12) never limit the same render path simultaneously,
        // so having both configured in a shared profile is not a stacked FPS-cap conflict by itself.
        if unique_sources.len() < 2
            || (unique_sources.len() == 2
                && unique_sources.iter().any(|(name, _)| name == "DXVK")
                && unique_sources.iter().any(|(name, _)| name == "VKD3D"))
        {
            return None;
        }
        let values: BTreeSet<i64> = unique_sources.iter().map(|(_, v)| *v).collect();
        let desc: Vec<String> = unique_sources
            .iter()
            .map(|(s, v)| format!("{s} ({v} FPS)"))
            .collect();
        if values.len() > 1 {
            Some(format!(
                "Conflicting FPS limits configured at the same time: {}",
                desc.join(", ")
            ))
        } else {
            Some(format!(
                "Multiple frame limiters stacked at once: {}",
                desc.join(", ")
            ))
        }
    }

    fn detect_protonfix_overlaps(
        report: &AutomaticReport,
        context: &Context,
        graphics_settings: &[graphics_config::Setting],
        graphics_index: &BTreeMap<GKey, usize>,
        proton_settings: &[proton_config::Setting],
        proton_index: &BTreeMap<PKey, usize>,
    ) -> Vec<String> {
        let mut overlaps = BTreeSet::new();
        let user_vkd3d_tokens: BTreeSet<String> = match context.environment.get("VKD3D_CONFIG") {
            Some(d) => match &d.value {
                gsa_core::advice_model::Value::Tokens(t) => t.clone().into_iter().collect(),
                _ => BTreeSet::new(),
            },
            None => BTreeSet::new(),
        };
        let runner_uses_umu_protonfixes = matches!(
            report.launch.facts.runner.family,
            ComponentFamily::GeProton | ComponentFamily::CachyosProton
        ) || report.runner.selection.as_ref().is_some_and(|s| {
            let low = s.name.to_ascii_lowercase();
            low.contains("ge-proton")
                || low.contains("cachyos")
                || low.contains("umu")
                || low.contains("em-")
        });
        for fix in &report.runner.local_protonfixes {
            if !fix.workarounds.has_fix {
                continue;
            }
            let applies_to_selected = fix.source_kind == protonfixes::SOURCE_SELECTED_RUNNER
                || (fix.source_kind == protonfixes::SOURCE_INSTALLED_UMU
                    && runner_uses_umu_protonfixes);
            if !applies_to_selected {
                continue;
            }
            for env in &fix.workarounds.env_vars {
                let user_val: Option<Option<&str>> = if let Some(gk) = GKey::from_name(&env.key) {
                    lookup_graphics(graphics_settings, graphics_index, gk)
                        .filter(|s| s.resolved && !s.disabled)
                        .map(|s| s.value.as_deref())
                } else if let Some(pk) = PKey::from_name(&env.key) {
                    lookup_proton(proton_settings, proton_index, pk)
                        .filter(|s| s.resolved && !s.disabled)
                        .map(|s| s.value.as_deref())
                } else if let Some(decl) = context.environment.get(&env.key) {
                    Some(match &decl.value {
                        gsa_core::advice_model::Value::Integer(n) => {
                            if *n == 0 {
                                Some("0")
                            } else if *n == 1 {
                                Some("1")
                            } else {
                                None
                            }
                        }
                        gsa_core::advice_model::Value::Tokens(t) if t.len() == 1 => {
                            Some(t[0].as_str())
                        }
                        _ => None,
                    })
                } else {
                    None
                };
                if let Some(u_val) = user_val {
                    // If the user explicitly set the opposite value (e.g. `=0` to disable a
                    // protonfix's `=1`), that is an intentional override, not redundant overlap.
                    let opposite_override = matches!(
                        (env.value.as_str(), u_val),
                        ("1", Some("0")) | ("0", Some("1"))
                    );
                    if !opposite_override {
                        overlaps.insert(env.key.clone());
                    }
                }
            }
            for tok in &fix.workarounds.vkd3d_config_tokens {
                if user_vkd3d_tokens.contains(tok) {
                    overlaps.insert(format!("VKD3D_CONFIG:{tok}"));
                }
            }
        }
        overlaps.into_iter().collect()
    }

    fn detect_obsolete_radv_perftest(
        graphics_settings: &[graphics_config::Setting],
        graphics_index: &BTreeMap<GKey, usize>,
    ) -> (Vec<String>, Vec<String>) {
        let Some(setting) = lookup_graphics(graphics_settings, graphics_index, GKey::RadvPerftest)
            .filter(|s| s.resolved && !s.disabled && !s.repeated)
        else {
            return (Vec::new(), Vec::new());
        };
        let Some(val) = setting.value.as_deref() else {
            return (Vec::new(), Vec::new());
        };
        let mut obsolete = Vec::new();
        let mut remaining = Vec::new();
        for tok in val.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            if OBSOLETE_RADV_PERFTEST_TOKENS
                .iter()
                .any(|o| o.eq_ignore_ascii_case(tok))
            {
                obsolete.push(tok.to_owned());
            } else {
                remaining.push(tok.to_owned());
            }
        }
        (obsolete, remaining)
    }

    pub(crate) fn windows_filesystem_issue(&self) -> Option<(&'static str, MountFilesystem)> {
        let t = self.report.system.telemetry.as_ref()?;
        if let Some(fs) = t.prefix_fs_type
            && fs.is_windows_fs()
            && self.is_windows()
        {
            return Some(("prefix", fs));
        }
        if let Some(fs) = t.game_fs_type
            && fs.is_windows_fs()
        {
            return Some(("game library", fs));
        }
        None
    }

    pub(crate) fn hybrid_prime_issue(&self) -> Option<(&'static str, String)> {
        if self.has_nvidia && !self.is_hybrid_gpu && self.env_truthy(GKey::NvidiaOffload) {
            return Some((
                "__NV_PRIME_RENDER_OFFLOAD",
                "__NV_PRIME_RENDER_OFFLOAD=1 is set on a host with only an NVIDIA GPU.".into(),
            ));
        }
        if !self.has_nvidia
            && !self.report.system.gpus.is_empty()
            && self.env_truthy(GKey::NvidiaOffload)
        {
            return Some((
                "__NV_PRIME_RENDER_OFFLOAD",
                "__NV_PRIME_RENDER_OFFLOAD=1 is set, but no NVIDIA GPU was detected.".into(),
            ));
        }
        if self.is_hybrid_gpu {
            let nv_offload = self.env_truthy(GKey::NvidiaOffload);
            let dri_prime = self
                .graphics_setting(GKey::DriPrime)
                .filter(|s| s.resolved && !s.disabled)
                .and_then(|s| s.value.as_deref())
                .is_some_and(|v| !v.is_empty() && v != "0");
            if nv_offload && dri_prime {
                return Some((
                    "DRI_PRIME",
                    "Both __NV_PRIME_RENDER_OFFLOAD=1 (NVIDIA) and DRI_PRIME (Mesa) are active at once on a hybrid laptop."
                        .into(),
                ));
            }
        }
        None
    }

    pub(crate) fn nvapi_issue(&self) -> Option<(&'static str, &'static str, bool)> {
        if !self.is_windows() {
            return None;
        }
        let has_nvapi_game_support = self.report.inspection.binaries.iter().any(|b| {
            b.area == Area::Game
                && b.result.issue.is_none()
                && (matches!(
                    b.role.as_str(),
                    "dlss_component"
                        | "streamline_component"
                        | "streamline_reflex_component"
                        | "nvapi_component"
                ) || b.result.evidence.as_ref().is_some_and(|e| {
                    e.imported_libraries
                        .iter()
                        .any(|l| matches!(l, Library::Nvapi | Library::Nvngx | Library::Streamline))
                }))
        });
        let optiscaler_or_other_drivers = self
            .proton_setting(PKey::UseOptiscaler)
            .filter(|s| !s.disabled)
            .and_then(|s| s.value.as_deref())
            .is_some_and(|v| !v.is_empty() && v != "0")
            || self
                .report
                .configuration
                .tools
                .get("goverlay.GOVERLAY_OPTISCALER")
                == Some(&SettingValue::Boolean(true))
            || self
                .report
                .launch
                .chain
                .wrappers
                .contains(&Wrapper::GoverlayFgmod)
            || self
                .report
                .configuration
                .nvapi
                .declarations
                .get("DXVK_NVAPI_ALLOW_OTHER_DRIVERS")
                .is_some_and(|d| {
                    matches!(d.value, gsa_collect::collection::NvapiValue::Integer(1))
                });
        if !self.has_nvidia_proprietary
            && !self.report.system.gpus.is_empty()
            && !optiscaler_or_other_drivers
            && self
                .report
                .configuration
                .nvapi
                .declarations
                .get("PROTON_FORCE_NVAPI")
                .is_some_and(|d| {
                    !matches!(
                        d.value,
                        gsa_collect::collection::NvapiValue::Integer(0)
                            | gsa_collect::collection::NvapiValue::Empty
                    )
                })
        {
            let msg = if self.has_nvidia_nvk {
                "PROTON_FORCE_NVAPI is set, but this host is using the open-source Nouveau/Mesa NVK driver rather than the proprietary NVIDIA driver."
            } else {
                "PROTON_FORCE_NVAPI is set, but no NVIDIA GPU was detected on this host."
            };
            return Some(("PROTON_FORCE_NVAPI", msg, true));
        }
        if self.nvidia_proprietary_dgpu_active && has_nvapi_game_support {
            if self
                .report
                .configuration
                .nvapi
                .declarations
                .get("DXVK_ENABLE_NVAPI")
                .is_some_and(|d| matches!(d.value, gsa_collect::collection::NvapiValue::Integer(0)))
            {
                return Some((
                    "DXVK_ENABLE_NVAPI",
                    "DXVK_ENABLE_NVAPI=0 disables NVIDIA DLSS, Reflex, and NVAPI reporting for a title bundling NVIDIA libraries.",
                    true,
                ));
            }
            let vk_low_latency_supported = self.report.system.vulkan_devices.is_empty()
                || self.report.system.vulkan_devices.iter().any(|d| {
                    d.vendor == GpuVendor::Nvidia
                        && d.driver_id == VulkanDriverId::NvidiaProprietary
                        && d.has_extension(VulkanExtension::NvLowLatency2)
                })
                || self
                    .report
                    .configuration
                    .nvapi
                    .declarations
                    .get("DXVK_NVAPI_VKREFLEX")
                    .is_some_and(|d| {
                        matches!(d.value, gsa_collect::collection::NvapiValue::Integer(1))
                    });
            if vk_low_latency_supported
                && self
                    .report
                    .configuration
                    .nvapi
                    .declarations
                    .contains_key("DISABLE_DXVK_NVAPI_VKREFLEX")
            {
                return Some((
                    "DISABLE_DXVK_NVAPI_VKREFLEX",
                    "DISABLE_DXVK_NVAPI_VKREFLEX is set; the Vulkan loader disables the dxvk-nvapi Reflex layer whenever this variable is defined (even as 0 or empty).",
                    true,
                ));
            }
        }
        None
    }

    pub(crate) fn can_add_or_edit_env(&self) -> bool {
        self.edit_location().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_fixtures::ReportBuilder;
    use gsa_collect::collection::{AntiCheatHint, ModHygieneReport, pacing::Selection};

    #[test]
    fn fact_view_precomputed_settings_match_config_semantics() {
        let mut r = ReportBuilder::windows_steam(700)
            .with_graphics_env("__NV_PRIME_RENDER_OFFLOAD", "1", "steam.launch_options")
            .with_graphics_env("RADV_PERFTEST", "aco,rt", "steam.launch_options")
            .with_graphics_env("RADV_PERFTEST", "rt", "gsa.game")
            .with_proton_env("PROTON_USE_WOW64", "1", "steam.launch_options")
            .with_proton_env("PROTON_LOG", "1", "steam.launch_options")
            .with_proton_env("PROTON_USE_PIPEWIRE", "1", "steam.launch_options")
            .build();
        graphics_config::record(
            &mut r.configuration.graphics,
            "DRI_PRIME",
            "1",
            "goverlay.selected_config",
            Selection::Disabled,
        );
        proton_config::record(
            &mut r.configuration.proton,
            "PROTON_ENABLE_HDR",
            "1",
            "goverlay.selected_config",
            Selection::Disabled,
        );
        // Unresolved proton entry (missing origin / non-configured selection).
        r.configuration
            .proton
            .iter_mut()
            .find(|d| d.key == PKey::Log)
            .unwrap()
            .origin = None;

        let ctx = r.assessment.advice_context.clone().unwrap();
        let facts = FactView::build(&r, &ctx);

        let expected_graphics = graphics_config::settings(&r);
        let expected_proton = proton_config::settings(&r);

        assert_eq!(facts.graphics_settings().len(), expected_graphics.len());
        for (got, exp) in facts.graphics_settings().iter().zip(&expected_graphics) {
            assert_eq!(got.key, exp.key);
            assert_eq!(got.value, exp.value);
            assert_eq!(got.resolved, exp.resolved);
            assert_eq!(got.disabled, exp.disabled);
            assert_eq!(got.repeated, exp.repeated);
            assert_eq!(got.origin, exp.origin);
            let looked_up = facts.graphics_setting(exp.key).unwrap();
            assert_eq!(looked_up.value, exp.value);
            assert_eq!(looked_up.disabled, exp.disabled);
            assert_eq!(looked_up.repeated, exp.repeated);
        }

        assert_eq!(facts.proton_settings().len(), expected_proton.len());
        for (got, exp) in facts.proton_settings().iter().zip(&expected_proton) {
            assert_eq!(got.key, exp.key);
            assert_eq!(got.value, exp.value);
            assert_eq!(got.resolved, exp.resolved);
            assert_eq!(got.disabled, exp.disabled);
            assert_eq!(got.repeated, exp.repeated);
            assert_eq!(got.origin, exp.origin);
            let looked_up = facts.proton_setting(exp.key).unwrap();
            assert_eq!(looked_up.value, exp.value);
            assert_eq!(looked_up.disabled, exp.disabled);
            assert_eq!(looked_up.repeated, exp.repeated);
        }

        // Single resolved non-disabled entries return values.
        assert_eq!(facts.env_value("__NV_PRIME_RENDER_OFFLOAD"), Some("1"));
        assert_eq!(facts.env_value("PROTON_USE_WOW64"), Some("1"));
        assert_eq!(facts.env_value("PROTON_USE_PIPEWIRE"), Some("1"));
        assert!(facts.env_truthy(GKey::NvidiaOffload));

        // Repeated, disabled, and unresolved entries return None from env_value.
        assert_eq!(facts.env_value("RADV_PERFTEST"), None);
        assert_eq!(facts.env_value("DRI_PRIME"), None);
        assert!(!facts.env_truthy(GKey::DriPrime));
        assert_eq!(facts.env_value("PROTON_ENABLE_HDR"), None);
        assert_eq!(facts.env_value("PROTON_LOG"), None);
    }

    #[test]
    fn anti_cheat_label_combines_and_deduplicates_both_sources() {
        let mut r = ReportBuilder::windows_steam(701).build();
        let ctx = r.assessment.advice_context.clone().unwrap();

        let empty = FactView::build(&r, &ctx);
        assert!(!empty.has_anti_cheat);
        assert_eq!(empty.anti_cheat_label(), "anti-cheat");

        r.inspection.mod_hygiene = Some(ModHygieneReport {
            conflict_detected: false,
            anti_cheat_engines: vec![AntiCheatHint::BattlEye],
            artifacts: Vec::new(),
        });
        let hygiene_only = FactView::build(&r, &ctx);
        assert!(hygiene_only.has_anti_cheat);
        assert_eq!(hygiene_only.anti_cheat_label(), "BattlEye");

        r.inspection.anti_cheat_hints = vec![AntiCheatHint::EasyAntiCheat];
        r.inspection.mod_hygiene = Some(ModHygieneReport {
            conflict_detected: false,
            anti_cheat_engines: vec![AntiCheatHint::EasyAntiCheat, AntiCheatHint::BattlEye],
            artifacts: Vec::new(),
        });
        let both = FactView::build(&r, &ctx);
        assert!(both.has_anti_cheat);
        assert_eq!(both.anti_cheat_label(), "Easy Anti-Cheat and BattlEye");
    }

    #[test]
    fn parse_runner_name_major_handles_proton_cachyos_prefixes() {
        assert_eq!(
            FactView::parse_runner_name_major("proton-cachyos-8.0-20240519"),
            Some(8)
        );
        assert_eq!(
            FactView::parse_runner_name_major("proton-cachyos-9.0-20250101-slr"),
            Some(9)
        );
        assert_eq!(
            FactView::parse_runner_name_major("Proton CachyOS 10.0"),
            Some(10)
        );
        assert_eq!(FactView::parse_runner_name_major("GE-Proton9-20"), Some(9));
        assert_eq!(FactView::parse_runner_name_major("Proton 8.0-5"), Some(8));
        assert_eq!(FactView::parse_runner_name_major("proton-9.0-4"), Some(9));
        assert_eq!(
            FactView::parse_runner_name_major("experimental-9.0-20241101"),
            Some(9)
        );
    }

    #[test]
    fn nvapi_issue_ignores_zero_overrides_for_force_and_disable_vkreflex() {
        use gsa_collect::collection::{Binary, NvapiDeclaration, NvapiValue};
        use gsa_collect::inspection::{
            Architecture, EvidenceKind, FileReport, PeEvidence, PeFormat, Unknown,
        };
        use gsa_core::model::FactKind;

        // 1. Non-NVIDIA host: PROTON_FORCE_NVAPI=0 must NOT flag; =1 MUST flag.
        let mut non_nv = ReportBuilder::windows_steam(702)
            .with_gpu(GpuVendor::Amd, "744c", "amdgpu")
            .build();
        non_nv.configuration.nvapi.declarations.insert(
            "PROTON_FORCE_NVAPI".into(),
            NvapiDeclaration {
                value: NvapiValue::Integer(0),
                source: "steam.launch_options".into(),
                kind: FactKind::Configured,
                sources: vec!["G003".into()],
            },
        );
        let ctx = non_nv.assessment.advice_context.clone().unwrap();
        assert!(FactView::build(&non_nv, &ctx).nvapi_issue().is_none());

        non_nv
            .configuration
            .nvapi
            .declarations
            .get_mut("PROTON_FORCE_NVAPI")
            .unwrap()
            .value = NvapiValue::Integer(1);
        assert_eq!(
            FactView::build(&non_nv, &ctx)
                .nvapi_issue()
                .map(|(k, _, _)| k),
            Some("PROTON_FORCE_NVAPI")
        );

        // 2. NVIDIA host with NVAPI component: DISABLE_DXVK_NVAPI_VKREFLEX=0 must NOT flag; =1 MUST flag.
        let mut nv = ReportBuilder::windows_steam(703)
            .with_gpu(GpuVendor::Nvidia, "2704", "nvidia")
            .build();
        nv.inspection.binaries.push(Binary {
            area: Area::Game,
            role: "nvapi_component".into(),
            result: FileReport {
                slot: 1,
                identity: None,
                sha256: None,
                evidence: Some(PeEvidence {
                    format: PeFormat::Pe32Plus,
                    architecture: Architecture::X86_64,
                    kind: EvidenceKind::Included,
                    import_count: 0,
                    export_count: 0,
                    imported_libraries: BTreeSet::new(),
                    imported_symbols: BTreeSet::new(),
                    exported_symbols: BTreeSet::new(),
                    fixed_version: None,
                    configured_use: Unknown::Unknown,
                    runtime_use: Unknown::Unknown,
                    component_identity: Unknown::Unknown,
                }),
                issue: None,
            },
        });
        // Per Khronos Vulkan Loader implicit-layer spec (VkLayer_DXVK_NVAPI_reflex.json.in),
        // defining DISABLE_DXVK_NVAPI_VKREFLEX to ANY value (even "0" or empty) disables the layer.
        nv.configuration.nvapi.declarations.insert(
            "DISABLE_DXVK_NVAPI_VKREFLEX".into(),
            NvapiDeclaration {
                value: NvapiValue::Nonempty,
                source: "steam.launch_options".into(),
                kind: FactKind::Configured,
                sources: vec!["G003".into()],
            },
        );
        let ctx_nv = nv.assessment.advice_context.clone().unwrap();
        assert_eq!(
            FactView::build(&nv, &ctx_nv)
                .nvapi_issue()
                .map(|(k, _, _)| k),
            Some("DISABLE_DXVK_NVAPI_VKREFLEX")
        );

        nv.configuration
            .nvapi
            .declarations
            .get_mut("DISABLE_DXVK_NVAPI_VKREFLEX")
            .unwrap()
            .value = NvapiValue::Empty;
        assert_eq!(
            FactView::build(&nv, &ctx_nv)
                .nvapi_issue()
                .map(|(k, _, _)| k),
            Some("DISABLE_DXVK_NVAPI_VKREFLEX")
        );
    }

    #[test]
    fn has_mangohud_consolidates_configured_pacing_tools_and_launcher_controls() {
        use gsa_collect::collection::{
            launcher_config::{
                ControlSource, EnvironmentOrder, LauncherConfiguration, LauncherControl,
                SavedControl,
            },
            pacing::{
                Choice, Declaration as PacingDecl, Layer as PacingLayer, OptionKey, Scope,
                Selection, Source as PacingSource, Value as PacingVal,
            },
        };

        // Disabled pacing layer must NOT set has_mangohud.
        let mut r = ReportBuilder::windows_steam(704).build();
        r.configuration.pacing.push(PacingLayer {
            source: PacingSource::MangoExplicit,
            origin: None,
            preset: None,
            selection: Selection::Disabled,
            declarations: vec![PacingDecl {
                option: OptionKey::MangoMethod,
                value: PacingVal::Choice(Choice::Late),
                section: 1,
                scope: Scope::MatchingExecutable,
            }],
            issue: None,
        });
        let ctx = r.assessment.advice_context.clone().unwrap();
        assert!(!FactView::build(&r, &ctx).has_mangohud);

        // Configured pacing layer with MangoMethod sets has_mangohud.
        r.configuration.pacing[0].selection = Selection::Configured;
        assert!(FactView::build(&r, &ctx).has_mangohud);
        r.configuration.pacing.clear();

        // tools["mangohud.launcher_requested"] sets has_mangohud.
        r.configuration.tools.insert(
            "mangohud.launcher_requested".into(),
            SettingValue::Boolean(true),
        );
        assert!(FactView::build(&r, &ctx).has_mangohud);
        r.configuration.tools.clear();

        // tools["goverlay.GOVERLAY_MANGOHUD"] sets has_mangohud.
        r.configuration.tools.insert(
            "goverlay.GOVERLAY_MANGOHUD".into(),
            SettingValue::Boolean(true),
        );
        assert!(FactView::build(&r, &ctx).has_mangohud);
        r.configuration.tools.clear();

        // launcher_configuration MangoHud control sets has_mangohud.
        r.launch.launcher_configuration = Some(LauncherConfiguration {
            wine: None,
            complete: true,
            launch_unresolved: false,
            environment_order: EnvironmentOrder::LutrisCascade,
            controls: vec![SavedControl {
                key: LauncherControl::MangoHud,
                value: Some(true),
                source: ControlSource::LutrisGame,
            }],
        });
        assert!(FactView::build(&r, &ctx).has_mangohud);
    }
}
