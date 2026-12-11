//! Normalized read-only view of collected facts for declarative and custom advice rules.
use gsa_collect::{
    collection::{
        Area, AutomaticReport, DistroFamily, InstallationKind, LaunchPlatform, Wrapper,
        controllers::Controller, graphics_config, graphics_config::Key as GKey, launcher_config,
        pacing, proton_config, proton_config::Key as PKey, system::MountFilesystem,
        vulkan_probe::VulkanDriverId,
    },
    inspection::{Architecture, PeFormat},
};
use gsa_core::{
    advice_model::Context,
    model::{ComponentFamily, GpuVendor, SettingValue},
};
use gsa_launch::gamescope_types::GamescopeLimitKind;
use std::collections::BTreeSet;

#[allow(dead_code)]
pub(crate) struct FactView<'a> {
    pub report: &'a AutomaticReport,
    pub context: &'a Context,
    pub is_native_scope: bool,
    pub is_native_install: bool,
    pub is_flatpak: bool,
    pub has_nvidia: bool,
    pub has_amd: bool,
    pub has_intel: bool,
    pub is_hybrid_gpu: bool,
    pub nvidia_dgpu_targeted: bool,
    pub has_anti_cheat: bool,
    pub has_32bit_exe: bool,
    pub has_64bit_exe: bool,
    pub has_hardware_vulkan: bool,
    pub has_llvmpipe_only: bool,
    pub radv_present: bool,
    pub amdvlk_or_pro_present: bool,
    pub only_radv_installed: bool,
    pub is_cachyos_host_or_runner: bool,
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

impl<'a> FactView<'a> {
    pub(crate) fn build(report: &'a AutomaticReport, context: &'a Context) -> Self {
        let gpus = &report.system.gpus;
        let has_nvidia = gpus.iter().any(|g| g.vendor == GpuVendor::Nvidia);
        let has_amd = gpus.iter().any(|g| g.vendor == GpuVendor::Amd);
        let has_intel = gpus.iter().any(|g| g.vendor == GpuVendor::Intel);
        let is_hybrid_gpu = has_nvidia && (has_amd || has_intel);

        let prime_offload_on = Self::env_truthy(report, GKey::NvidiaOffload);
        let filter_nvidia = Self::env_value(report, "DXVK_FILTER_DEVICE_NAME")
            .is_some_and(|v| v.to_ascii_lowercase().contains("nvidia"))
            || Self::env_value(report, "MESA_VK_DEVICE_SELECT").is_some_and(|v| {
                let low = v.to_ascii_lowercase();
                low.contains("10de:") || low.contains("nvidia")
            });
        let nvidia_dgpu_targeted =
            has_nvidia && (!is_hybrid_gpu || prime_offload_on || filter_nvidia);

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
        let is_cachyos_host_or_runner = host_caps
            .is_some_and(|c| c.distro == Some(DistroFamily::Cachyos))
            || report.launch.facts.runner.family == ComponentFamily::CachyosProton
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

        let has_gamemode = report.launch.chain.wrappers.contains(&Wrapper::Gamemode)
            || report
                .launch
                .chain
                .steam_wrapper_argument
                .is_some_and(|a| a.wrapper() == Wrapper::Gamemode)
            || launcher_gamemode;
        let has_game_performance = report
            .launch
            .chain
            .wrappers
            .contains(&Wrapper::GamePerformance)
            || gsa_collect::collection::environment::goverlay_game_performance_enabled(report);
        let mut env_map = std::collections::BTreeMap::new();
        for l in &report.configuration.pacing {
            for d in &l.declarations {
                if d.option == pacing::OptionKey::MangoMethod {
                    env_map.insert("MANGOHUD".into(), "1".into());
                }
            }
        }
        for (k, d) in &context.environment {
            match &d.value {
                gsa_core::advice_model::Value::Boolean(true) => {
                    env_map.insert(k.clone(), "1".into());
                }
                gsa_core::advice_model::Value::Integer(n) if *n != 0 => {
                    env_map.insert(k.clone(), "1".into());
                }
                gsa_core::advice_model::Value::Tokens(tokens) if !tokens.is_empty() => {
                    env_map.insert(k.clone(), tokens.join(","));
                }
                _ => {}
            }
        }
        let has_mangohud = report.launch.chain.wrappers.contains(&Wrapper::Mangohud)
            || report
                .launch
                .chain
                .steam_wrapper_argument
                .is_some_and(|a| a.wrapper() == Wrapper::Mangohud)
            || report
                .launch
                .chain
                .gamescope
                .iter()
                .any(|g| g.mangoapp_requested)
            || launcher_mangohud
            || gsa_launch::tweak_catalog::mangohud_active_in_env(&env_map);
        let has_gamescope = report.launch.chain.wrappers.contains(&Wrapper::Gamescope)
            || report
                .launch
                .chain
                .steam_wrapper_argument
                .is_some_and(|a| a.wrapper() == Wrapper::Gamescope);

        let ananicy_observed = report
            .inspection
            .controllers
            .as_ref()
            .is_some_and(|c| c.observed.contains(&Controller::AnanicyCpp));
        let falcond_observed = report
            .inspection
            .controllers
            .as_ref()
            .is_some_and(|c| c.falcond.is_some() || c.observed.contains(&Controller::Falcond));

        let is_flatpak = report.integration.installation == InstallationKind::Flatpak;
        let mut missing_wrappers = Vec::new();
        if let Some(caps) = host_caps
            && !is_flatpak
        {
            if has_gamemode && !caps.gamemoderun_installed {
                missing_wrappers.push("gamemoderun");
            }
            if has_game_performance && !caps.game_performance_installed {
                missing_wrappers.push("game-performance");
            }
            if has_mangohud && !caps.mangohud_installed {
                missing_wrappers.push("mangohud");
            }
            if has_gamescope && !caps.gamescope_installed {
                missing_wrappers.push("gamescope");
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
        let local_protonfix_overlaps = Self::detect_protonfix_overlaps(report, context);
        let (obsolete_radv_perftest_tokens, remaining_radv_perftest_tokens) =
            Self::detect_obsolete_radv_perftest(report);

        Self {
            report,
            context,
            is_native_scope: report.native_scope(),
            is_native_install: report.integration.installation == InstallationKind::Native,
            is_flatpak,
            has_nvidia,
            has_amd,
            has_intel,
            is_hybrid_gpu,
            nvidia_dgpu_targeted,
            has_anti_cheat,
            has_32bit_exe,
            has_64bit_exe,
            has_hardware_vulkan,
            has_llvmpipe_only,
            radv_present,
            amdvlk_or_pro_present,
            only_radv_installed,
            is_cachyos_host_or_runner,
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

    pub(crate) fn env_value(report: &AutomaticReport, key: &str) -> Option<String> {
        if let Some(gk) = GKey::from_name(key)
            && let Some(val) = graphics_config::settings(report)
                .into_iter()
                .find(|s| s.key == gk && s.resolved && !s.disabled && !s.repeated)
                .and_then(|s| s.value)
        {
            return Some(val);
        }
        if let Some(pk) = PKey::from_name(key)
            && let Some(val) = proton_config::settings(report)
                .into_iter()
                .find(|s| s.key == pk && s.resolved && !s.disabled && !s.repeated)
                .and_then(|s| s.value)
        {
            return Some(val);
        }
        None
    }

    pub(crate) fn env_truthy(report: &AutomaticReport, key: GKey) -> bool {
        graphics_config::settings(report)
            .into_iter()
            .find(|s| s.key == key && s.resolved && !s.disabled)
            .and_then(|s| s.value)
            .is_some_and(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"))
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
        if let Some(rest) = low.strip_prefix("ge-proton") {
            return Self::parse_leading_major(rest);
        }
        if let Some(rest) = low.strip_prefix("proton ") {
            return Self::parse_leading_major(rest.trim());
        }
        if let Some(rest) = low.strip_prefix("proton-") {
            return Self::parse_leading_major(rest);
        }
        if let Some(rest) = low.strip_prefix("experimental-") {
            return Self::parse_leading_major(rest);
        }
        if low.contains("cachyos") {
            for part in low.split(['-', ' ']) {
                if let Some(m) = Self::parse_leading_major(part) {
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
        let mut active: Vec<(String, i64)> = Vec::new();
        for layer in &report.configuration.pacing {
            if layer.selection != pacing::Selection::Configured {
                continue;
            }
            for decl in &layer.declarations {
                match decl.option {
                    pacing::OptionKey::MangoFpsLimit | pacing::OptionKey::MangoFpsEnvironment => {
                        if let pacing::Value::Rates(rates) = &decl.value
                            && let Some(first) = rates.iter().copied().find(|r| *r > 0.0)
                        {
                            active.push(("MangoHud".into(), first.round() as i64));
                        }
                    }
                    pacing::OptionKey::DxgiMaxFrameRate
                    | pacing::OptionKey::D3d9MaxFrameRate
                    | pacing::OptionKey::DxvkMaxFrameRate
                    | pacing::OptionKey::DxvkFpsEnvironment => {
                        if let pacing::Value::Rates(rates) = &decl.value
                            && let Some(first) = rates.iter().copied().find(|r| *r > 0.0)
                        {
                            active.push(("DXVK".into(), first.round() as i64));
                        }
                    }
                    pacing::OptionKey::Vkd3dFpsEnvironment => {
                        if let pacing::Value::Rates(rates) = &decl.value
                            && let Some(first) = rates.iter().copied().find(|r| *r > 0.0)
                        {
                            active.push(("VKD3D".into(), first.round() as i64));
                        }
                    }
                    _ => {}
                }
            }
        }
        for gs in &report.launch.chain.gamescope {
            for lim in &gs.limits {
                if lim.kind == GamescopeLimitKind::Foreground && lim.value > 0 {
                    active.push(("Gamescope (-r)".into(), i64::from(lim.value)));
                }
            }
        }
        for (k, v) in &report.configuration.game_declarations {
            if k.ends_with(".FrameRateLimit")
                && let SettingValue::Integer(fps) = v
                && *fps > 0
            {
                active.push(("Unreal Engine config".into(), i64::from(*fps)));
            }
        }

        // Deduplicate by layer name keeping latest, then check >= 2 layers active.
        let mut unique_sources: Vec<(String, i64)> = Vec::new();
        for (src, val) in active {
            if let Some(existing) = unique_sources.iter_mut().find(|(s, _)| s == &src) {
                existing.1 = val;
            } else {
                unique_sources.push((src, val));
            }
        }
        if unique_sources.len() < 2 {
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

    fn detect_protonfix_overlaps(report: &AutomaticReport, context: &Context) -> Vec<String> {
        let mut overlaps = BTreeSet::new();
        let user_vkd3d_tokens: BTreeSet<String> = match context.environment.get("VKD3D_CONFIG") {
            Some(d) => match &d.value {
                gsa_core::advice_model::Value::Tokens(t) => t.clone().into_iter().collect(),
                _ => BTreeSet::new(),
            },
            None => BTreeSet::new(),
        };
        for fix in &report.runner.local_protonfixes {
            if !fix.workarounds.has_fix {
                continue;
            }
            for env in &fix.workarounds.env_vars {
                let user_set = context.environment.contains_key(&env.key)
                    || GKey::from_name(&env.key).is_some_and(|gk| {
                        graphics_config::settings(report)
                            .into_iter()
                            .any(|s| s.key == gk && s.resolved && !s.disabled)
                    })
                    || PKey::from_name(&env.key).is_some_and(|pk| {
                        proton_config::settings(report)
                            .into_iter()
                            .any(|s| s.key == pk && s.resolved && !s.disabled)
                    });
                if user_set {
                    overlaps.insert(env.key.clone());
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

    fn detect_obsolete_radv_perftest(report: &AutomaticReport) -> (Vec<String>, Vec<String>) {
        let Some(setting) = graphics_config::settings(report)
            .into_iter()
            .find(|s| s.key == GKey::RadvPerftest && s.resolved && !s.disabled && !s.repeated)
        else {
            return (Vec::new(), Vec::new());
        };
        let Some(val) = setting.value else {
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
        if self.has_nvidia
            && !self.is_hybrid_gpu
            && Self::env_truthy(self.report, GKey::NvidiaOffload)
        {
            return Some((
                "__NV_PRIME_RENDER_OFFLOAD",
                "__NV_PRIME_RENDER_OFFLOAD=1 is set on a host with only an NVIDIA GPU.".into(),
            ));
        }
        if !self.has_nvidia
            && !self.report.system.gpus.is_empty()
            && Self::env_truthy(self.report, GKey::NvidiaOffload)
        {
            return Some((
                "__NV_PRIME_RENDER_OFFLOAD",
                "__NV_PRIME_RENDER_OFFLOAD=1 is set, but no NVIDIA GPU was detected.".into(),
            ));
        }
        if self.is_hybrid_gpu {
            let nv_offload = Self::env_truthy(self.report, GKey::NvidiaOffload);
            let dri_prime = graphics_config::settings(self.report)
                .into_iter()
                .find(|s| s.key == GKey::DriPrime && s.resolved && !s.disabled)
                .and_then(|s| s.value)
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
                && matches!(
                    b.role.as_str(),
                    "dlss_component"
                        | "streamline_component"
                        | "streamline_reflex_component"
                        | "nvapi_component"
                )
        });
        if !self.has_nvidia
            && !self.report.system.gpus.is_empty()
            && self
                .report
                .configuration
                .nvapi
                .declarations
                .contains_key("PROTON_FORCE_NVAPI")
        {
            return Some((
                "PROTON_FORCE_NVAPI",
                "PROTON_FORCE_NVAPI is set, but no NVIDIA GPU was detected on this host.",
                true,
            ));
        }
        if self.has_nvidia && has_nvapi_game_support {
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
            if self
                .report
                .configuration
                .nvapi
                .declarations
                .contains_key("DISABLE_DXVK_NVAPI_VKREFLEX")
            {
                return Some((
                    "DISABLE_DXVK_NVAPI_VKREFLEX",
                    "DISABLE_DXVK_NVAPI_VKREFLEX disables NVIDIA Reflex low-latency support in dxvk-nvapi.",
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
