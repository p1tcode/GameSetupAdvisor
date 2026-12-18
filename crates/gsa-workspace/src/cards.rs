//! Plain-language card summaries. Rule decisions and evidence stay unchanged.
use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlSource {
    pub location: &'static str,
    pub value: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ControlView {
    pub name: &'static str,
    pub value: Option<String>,
    /// Concise, safely projected context, such as a PCI selector's matching GPU.
    pub context: Option<String>,
    pub description: &'static str,
    pub location: Option<&'static str>,
    /// All active collected declaration sources for this variable in precedence order.
    pub sources: Vec<ControlSource>,
    pub note: Option<&'static str>,
    pub recommended: Option<String>,
}
impl ControlView {
    pub fn assignment(&self) -> String {
        self.value.as_ref().map_or_else(
            || self.name.into(),
            |value| format!("{}={value}", self.name),
        )
    }

    pub fn has_source_overlap(&self) -> bool {
        self.sources.len() > 1
    }

    pub fn has_source_conflict(&self) -> bool {
        if self.sources.len() < 2 {
            return false;
        }
        let first = &self.sources[0].value;
        self.sources.iter().skip(1).any(|s| &s.value != first)
    }

    pub fn unique_source_locations(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        for s in &self.sources {
            if !out.contains(&s.location) {
                out.push(s.location);
            }
        }
        out
    }
}

pub struct CardSummary {
    pub title: String,
    pub value: Option<String>,
    pub status: &'static str,
    pub description: String,
    pub action: Option<String>,
    pub location: &'static str,
    pub note: Option<&'static str>,
}

impl SettingView {
    pub fn reviewed_change(&self) -> Option<&SuggestedChange> {
        self.change
            .as_ref()
            .filter(|change| self.state.actionable() && change.steps.is_some())
    }

    /// Literal assignments when available, with the reviewed wording for non-assignment actions.
    pub fn reviewed_values(&self, change: &SuggestedChange) -> (String, String) {
        let Some(control) = &self.control else {
            return (self.current.clone(), self.suggested.clone());
        };
        let suggested = change
            .set_value
            .as_ref()
            .map(|value| format!("{}={value}", control.name))
            .or_else(|| control.recommended.clone())
            .unwrap_or_else(|| self.suggested.clone());
        let current = if control.value.is_none()
            && (self.state == FindingState::Keep || self.current == "Unset in launch settings")
        {
            format!("{} · {}", control.name, self.current)
        } else {
            control.assignment()
        };
        (current, suggested)
    }

    /// Search the same concise, redacted information displayed on cards.
    pub fn matches_search(&self, query: &str, preview: bool) -> bool {
        let summary = self.card_summary(preview);
        let source_labels = self
            .control
            .as_ref()
            .map(|c| {
                c.sources
                    .iter()
                    .map(|s| s.location)
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .unwrap_or_default();
        let text = [
            summary.title,
            summary.value.unwrap_or_default(),
            summary.status.into(),
            summary.description,
            summary.action.unwrap_or_default(),
            summary.location.into(),
            summary.note.unwrap_or_default().into(),
            source_labels,
        ]
        .join("\n")
        .to_lowercase();
        query
            .split_whitespace()
            .all(|term| text.contains(&term.to_lowercase()))
    }

    pub fn is_diagnostic(&self) -> bool {
        self.state == FindingState::Historical
            || matches!(
                self.kind,
                CardKind::PrefixMatch
                    | CardKind::RunnerComponent
                    | CardKind::SteamBuild
                    | CardKind::UnmappedDeclaration
            )
    }
    pub fn card_summary(&self, preview: bool) -> CardSummary {
        let draft = preview && self.preview.is_some();
        let status = if draft {
            "Unreviewed idea"
        } else {
            match self.state {
                FindingState::Keep => "Matches recommendation",
                FindingState::Change if self.priority == FindingPriority::Low => "Optional cleanup",
                FindingState::Change => "Change suggested",
                FindingState::Conditional => "Check before changing",
                FindingState::Observed => match self.kind {
                    CardKind::GoverlayProfile => "Profile selected",
                    CardKind::CpuPolicyControllers | CardKind::GoverlayGamemode => {
                        "Configuration check"
                    }
                    CardKind::ControllerSetting => {
                        if self.control.as_ref().is_some_and(|c| c.value.is_some()) {
                            "Saved configuration"
                        } else {
                            "Value not established"
                        }
                    }
                    CardKind::ControllerRequest | CardKind::GoverlayGamePerformance => {
                        "Saved wrapper control"
                    }
                    CardKind::GpuInventory => "Installed hardware",
                    CardKind::GraphicsSetting | CardKind::ProtonSetting | CardKind::WrapperFile => {
                        match self.kind {
                            CardKind::WrapperFile => "Host file check",
                            _ => "Saved configuration",
                        }
                    }
                    CardKind::LauncherConfiguration | CardKind::LauncherControl => {
                        "Saved configuration"
                    }
                    _ => "No recommendation yet",
                },
                FindingState::Draft => "No recommendation yet",
                FindingState::Unknown => "Not verified",
                FindingState::Conflict => "Advice is inconclusive",
                FindingState::LaunchUnresolved => "Check launch options",
                FindingState::Overlap if self.priority == FindingPriority::Medium => {
                    "Different values found"
                }
                FindingState::Overlap if self.priority == FindingPriority::Low => {
                    "Duplicate setting"
                }
                FindingState::Overlap => "Check configuration sources",
                FindingState::Historical => "Earlier session",
                FindingState::ImportFailed => "Log import failed",
                FindingState::Withheld => "Assessment incomplete",
            }
        };
        let action = if draft {
            self.change(true)
                .map(|c| format!("Idea only: {}", c.headline))
        } else if self.state.actionable() {
            self.control
                .as_ref()
                .and_then(|c| c.recommended.clone())
                .or_else(|| {
                    self.change(false).map(|c| {
                        if c.targets.is_empty() {
                            c.headline.clone()
                        } else {
                            format!("{}\n{}", c.headline, c.targets.join(", "))
                        }
                    })
                })
                .or_else(|| {
                    (self.state == FindingState::Keep).then(|| format!("Keep {}", self.suggested))
                })
        } else if self.state == FindingState::Overlap {
            self.change(false).map(|c| c.headline.clone())
        } else if matches!(
            self.state,
            FindingState::ImportFailed | FindingState::Withheld
        ) {
            Some(self.suggested.clone())
        } else {
            None
        };
        let description = if (self.kind == CardKind::CpuPolicyControllers
            && self.state == FindingState::Observed)
            || self.kind == CardKind::GpuInventory
        {
            self.suggested.clone()
        } else {
            self.control
                .as_ref()
                .map(|c| c.description.to_owned())
                .unwrap_or_else(|| description(self).into())
        };
        let current = match self.current.as_str() {
            "Not collected" => "Value not collected",
            "Unknown" => "Value not understood",
            "No override set" => "Not set in selected configuration",
            other => other,
        };
        CardSummary {
            title: self
                .control
                .as_ref()
                .map_or_else(|| self.title.clone(), ControlView::assignment),
            value: if self.state == FindingState::Overlap {
                if let Some(control) = &self.control
                    && control.value.as_deref() == Some(self.current.as_str())
                {
                    control.context.clone()
                } else {
                    Some(self.current.clone())
                }
            } else {
                self.control
                    .as_ref()
                    .filter(|c| c.value.is_some())
                    .map_or_else(
                        || {
                            Some(if self.kind == CardKind::GoverlayProfile {
                                format!("{current} · {}", self.suggested)
                            } else {
                                current.into()
                            })
                        },
                        |control| control.context.clone(),
                    )
            },
            status,
            description,
            action,
            location: self
                .control
                .as_ref()
                .and_then(|c| c.location)
                .unwrap_or(self.area.title()),
            note: self.control.as_ref().and_then(|c| c.note),
        }
    }
}

fn description(row: &SettingView) -> &'static str {
    use collection::{GamescopeLimitKind, pacing::OptionKey};
    match row.kind {
        CardKind::WrapperFile => {
            "Checks a file named by the launch command. If the explicit path is missing, check it in the launcher. PATH and container access remain separate."
        }
        CardKind::GpuInventory => {
            "Detected on this machine. Game selection, user-space driver and Vulkan features are not inferred."
        }
        CardKind::RunnerComponent => {
            "Build information supplied by the selected runner. It does not confirm which graphics files the game loads."
        }
        CardKind::GoverlayProfile => {
            "This profile supplies the GOverlay settings used by your launch command."
        }
        CardKind::CpuPolicyControllers => {
            "Checks for tools that may change CPU priorities while you play."
        }
        CardKind::Advice {
            kind: AdviceCardKind::GameModePriorityOverlap,
            ..
        } => {
            "The saved settings request different CPU priorities. If ananicy manages this game, consider removing gamemoderun from its Steam launch options."
        }
        CardKind::Advice {
            kind: AdviceCardKind::GameModePowerOverlap,
            ..
        } => {
            "GameMode's saved CPU governor differs from the reviewed Intel power-profile policy. If game-performance is your intended manager, consider removing gamemoderun for this game."
        }
        CardKind::Advice {
            kind: AdviceCardKind::GameModeFalcondOverlap,
            ..
        } => {
            "GameMode is requested and a falcond profile matches installed files. If that profile should manage this game, consider removing gamemoderun from its Steam launch options."
        }
        CardKind::Advice {
            kind: AdviceCardKind::Cs2LowLatency,
            ..
        }
        | CardKind::Declaration(Some(DeclarationCardKind::Cs2LowLatency)) => {
            "Controls the game's frame queue to reduce the delay between input and display."
        }
        CardKind::Advice {
            kind: AdviceCardKind::NativeProtonDeclarations,
            ..
        } => "These options are for Windows games running through Proton.",
        CardKind::Declaration(Some(DeclarationCardKind::GameMode)) => {
            "Requests temporary performance settings while the game runs."
        }
        CardKind::Declaration(Some(DeclarationCardKind::MangoHud)) => {
            "Shows performance information over the game."
        }
        CardKind::Declaration(Some(DeclarationCardKind::Gamescope)) => {
            "Runs the game inside a separate display layer."
        }
        _ if row.state == FindingState::LaunchUnresolved => {
            "An option is placed where it may not reach the game."
        }
        _ if row.state == FindingState::ImportFailed => {
            "The selected log could not be used for this game."
        }
        CardKind::Pacing(
            OptionKey::MangoFpsLimit
            | OptionKey::DxgiMaxFrameRate
            | OptionKey::D3d9MaxFrameRate
            | OptionKey::DxvkMaxFrameRate
            | OptionKey::DxvkFpsEnvironment
            | OptionKey::Vkd3dFpsEnvironment,
        )
        | CardKind::Declaration(Some(DeclarationCardKind::FrameLimit))
        | CardKind::Advice {
            kind: AdviceCardKind::FrameLimit | AdviceCardKind::PacingCleanup,
            ..
        } => "Sets a frame-rate cap. Other limiters can also affect the game.",
        CardKind::Pacing(OptionKey::MangoVsync | OptionKey::MangoGlVsync)
        | CardKind::Declaration(Some(DeclarationCardKind::Vsync))
        | CardKind::Advice {
            kind: AdviceCardKind::Vsync,
            ..
        } => "Controls synchronization with the display to reduce tearing.",
        CardKind::GamescopeLimit(GamescopeLimitKind::Foreground) => {
            "Limits frame rate while the game window is active."
        }
        CardKind::GamescopeLimit(GamescopeLimitKind::Background) => {
            "Limits frame rate while another window is active."
        }
        CardKind::GamescopeLimit(GamescopeLimitKind::RefreshDivisor) => {
            "Sets a frame-rate limit relative to the display refresh rate."
        }
        CardKind::SteamBuild => "The game version recorded by Steam for this installation.",
        CardKind::PrefixMatch => {
            "Compares installed graphics files with files supplied by the selected runner."
        }
        _ => "Collected from the game's configuration. Open More info for its source and scope.",
    }
}

pub(super) fn scalar(value: &SettingValue) -> Option<String> {
    collection::environment::scalar(value)
}

pub(super) fn advice_literal(value: &gsa_advice::advice::Value) -> Option<String> {
    match value {
        gsa_advice::advice::Value::Boolean(value) => Some(value.to_string()),
        gsa_advice::advice::Value::Integer(n) => Some(n.to_string()),
        gsa_advice::advice::Value::Tokens(tokens) if !tokens.is_empty() => {
            let joined = tokens.join(",");
            if tokens.iter().all(|s| {
                collection::graphics_config::is_vkd3d_token(s)
                    || matches!(s.as_str(), "12G" | "RADV" | "12884901888")
            }) || (tokens.len() == 1
                && gsa_launch::env_registry::vkd3d_swapchain_present_mode(&tokens[0]).is_some())
                || collection::graphics_config::literal(
                    collection::graphics_config::Key::RadvPerftest,
                    &joined,
                )
                .is_some()
            {
                Some(joined)
            } else if tokens.iter().all(|s| s.contains('=')) {
                gsa_launch::env_registry::validate_dxvk_config(&tokens.join(";")).ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

pub(super) fn environment(
    report: &AutomaticReport,
    name: &str,
    value: Option<String>,
    source: Option<&str>,
) -> Option<ControlView> {
    let graphics = collection::graphics_config::settings(report);
    environment_with(report, &graphics, name, value, source)
}

pub(super) fn environment_with(
    report: &AutomaticReport,
    graphics: &[collection::graphics_config::Setting],
    name: &str,
    value: Option<String>,
    source: Option<&str>,
) -> Option<ControlView> {
    if let Some(key) = collection::graphics_config::Key::from_name(name)
        && let Some(setting) = graphics.iter().find(|s| s.key == key)
    {
        let description = if key == collection::graphics_config::Key::Vkd3dConfig {
            collection::graphics_config::config_description(setting.value.as_deref())
        } else {
            key.description()
        };
        let location = setting
            .origin
            .map(|origin| origin_location_label(report, origin));
        return Some(ControlView {
            name: key.name(),
            context: finalizable(report)
                .then(|| {
                    setting
                        .value
                        .as_deref()
                        .and_then(|value| {
                            collection::graphics_config::pci_target(report, key, value)
                        })
                        .map(|target| target.label)
                })
                .flatten(),
            value: finalizable(report)
                .then_some(setting.value.clone())
                .flatten(),
            description,
            location,
            sources: declared_sources(report, key.name()),
            note: Some(if finalizable(report) {
                setting.note
            } else {
                "Assessment incomplete"
            }),
            recommended: None,
        });
    }
    let (name, description) = match name {
        "PROTON_USE_WINED3D" => (
            "PROTON_USE_WINED3D",
            "Uses OpenGL instead of Vulkan to draw DirectX 9–11 games.",
        ),
        "PROTON_VKD3D_LOWLATENCY" => (
            "PROTON_VKD3D_LOWLATENCY",
            "Requests an alternate DirectX 12 component for low-latency frame pacing. Support depends on the game.",
        ),
        "VKD3D_LOW_LATENCY_OFFSET" => (
            "VKD3D_LOW_LATENCY_OFFSET",
            "Adjusts low-latency frame-pacing timing in microseconds. This does not enable the component.",
        ),
        "VKD3D_FRAME_RATE" => (
            "VKD3D_FRAME_RATE",
            "Sets an FPS cap for games using VKD3D-Proton to draw DirectX 12 graphics. Zero disables this limiter.",
        ),
        "DXVK_FRAME_RATE" => (
            "DXVK_FRAME_RATE",
            "An older FPS-cap option for DXVK. Whether it works depends on the version used by the game.",
        ),
        "STEAM_COMPAT_CONFIG" => (
            "STEAM_COMPAT_CONFIG",
            "Selects Proton compatibility options for this game.",
        ),
        "PROTON_ENABLE_NVAPI" => (
            "PROTON_ENABLE_NVAPI",
            "An older switch for NVIDIA features in Proton. Support depends on the runner.",
        ),
        "VKD3D_CONFIG" => (
            "VKD3D_CONFIG",
            "Advanced graphics options for DirectX 12 games.",
        ),
        "VKD3D_SWAPCHAIN_PRESENT_MODE" => (
            "VKD3D_SWAPCHAIN_PRESENT_MODE",
            "Overrides the Vulkan swapchain present mode for DirectX 12 games via VKD3D-Proton.",
        ),
        "DXVK_CONFIG" => (
            "DXVK_CONFIG",
            "Configures DXVK Direct3D 9, 10, and 11 sync interval, frame-rate limits, and pacing options.",
        ),
        "PROTON_ENABLE_WAYLAND" => (
            "PROTON_ENABLE_WAYLAND",
            "Requests Wine's Wayland display path.",
        ),
        "PROTON_ENABLE_HDR" => (
            "PROTON_ENABLE_HDR",
            "Requests HDR support through the compatibility layer.",
        ),
        "PROTON_DLSS_UPGRADE" => (
            "PROTON_DLSS_UPGRADE",
            "Requests the runner's DLSS replacement files.",
        ),
        "PROTON_XESS_UPGRADE" => (
            "PROTON_XESS_UPGRADE",
            "Requests the runner's Intel XeSS replacement files.",
        ),
        "PROTON_FSR4_UPGRADE" => (
            "PROTON_FSR4_UPGRADE",
            "Requests AMD FSR 4 upgrade replacement files for FSR 3.1+ games.",
        ),
        "PROTON_FSR4_RDNA3_UPGRADE" => (
            "PROTON_FSR4_RDNA3_UPGRADE",
            "Requests AMD RDNA 3 FSR 4 emulation files for FSR 3.1+ games.",
        ),
        "PROTON_LOCAL_SHADER_CACHE" => (
            "PROTON_LOCAL_SHADER_CACHE",
            "Stores compiled shaders per game inside the compatibility prefix.",
        ),
        "PROTON_USE_PIPEWIRE" => (
            "PROTON_USE_PIPEWIRE",
            "Routes Wine audio directly through PipeWire.",
        ),
        "PROTON_USE_NTSYNC" => (
            "PROTON_USE_NTSYNC",
            "Enables kernel NTSync synchronization in supporting Proton builds.",
        ),
        "PROTON_DXVK_LOWLATENCY" => (
            "PROTON_DXVK_LOWLATENCY",
            "Requests DXVK low-latency frame pacing when supported by the runner.",
        ),
        "PROTON_NO_NTSYNC" => (
            "PROTON_NO_NTSYNC",
            "Disables kernel NTSync synchronization in Proton builds that support it.",
        ),
        "PROTON_NO_FSYNC" => (
            "PROTON_NO_FSYNC",
            "Disables futex-based fsync synchronization in Wine/Proton.",
        ),
        "PROTON_NO_ESYNC" => (
            "PROTON_NO_ESYNC",
            "Disables eventfd-based esync synchronization in Wine/Proton.",
        ),
        "WINEFSYNC" => (
            "WINEFSYNC",
            "Legacy Wine/Proton toggle for futex-based fsync synchronization.",
        ),
        "WINEESYNC" => (
            "WINEESYNC",
            "Legacy Wine/Proton toggle for eventfd-based esync synchronization.",
        ),
        "WINE_DISABLE_FAST_SYNC" => (
            "WINE_DISABLE_FAST_SYNC",
            "Disables Wine fast-sync / NTSync primitives.",
        ),
        "PROTON_USE_WOW64" => (
            "PROTON_USE_WOW64",
            "Runs 32-bit Windows binaries inside a 64-bit Wine/Proton WoW64 process without 32-bit host libraries.",
        ),
        "PROTON_FORCE_LARGE_ADDRESS_AWARE" => (
            "PROTON_FORCE_LARGE_ADDRESS_AWARE",
            "Exposes up to 4 GiB of virtual address space to 32-bit Windows executables.",
        ),
        "PROTON_DXVK_D3D8" => (
            "PROTON_DXVK_D3D8",
            "Translates legacy Direct3D 8 calls through DXVK instead of WineD3D.",
        ),
        "PROTON_USE_OPTISCALER" => (
            "PROTON_USE_OPTISCALER",
            "Injects OptiScaler upscaler translation files (avoid in anti-cheat games).",
        ),
        "PROTON_USE_SDL" => (
            "PROTON_USE_SDL",
            "Uses SDL for Wine/Proton controller input handling.",
        ),
        "PROTON_PREFER_SDL" => ("PROTON_PREFER_SDL", "Deprecated alias for PROTON_USE_SDL."),
        "PROTON_DISABLE_NVAPI" => (
            "PROTON_DISABLE_NVAPI",
            "Disables DXVK-NVAPI / NVIDIA feature exposure in Proton.",
        ),
        "PROTON_FORCE_NVAPI" => (
            "PROTON_FORCE_NVAPI",
            "Forces DXVK-NVAPI loading even on GPUs or titles where Proton normally leaves it off.",
        ),
        "PROTON_NVIDIA_LIBS" => (
            "PROTON_NVIDIA_LIBS",
            "Controls NVIDIA CUDA/PhysX library forwarding in supported Proton builds.",
        ),
        "PROTON_HIDE_NVIDIA_GPU" => (
            "PROTON_HIDE_NVIDIA_GPU",
            "Masks NVIDIA GPU identification from Windows games.",
        ),
        "PROTON_DLSS_INDICATOR" => (
            "PROTON_DLSS_INDICATOR",
            "Shows NVIDIA's DLSS debug overlay watermark on screen.",
        ),
        "DXVK_ENABLE_NVAPI" => (
            "DXVK_ENABLE_NVAPI",
            "Enables DXVK-NVAPI forwarding for NVIDIA features such as DLSS and Reflex.",
        ),
        "DISABLE_DXVK_NVAPI_VKREFLEX" => (
            "DISABLE_DXVK_NVAPI_VKREFLEX",
            "Disables NVIDIA Reflex forwarding inside DXVK-NVAPI.",
        ),
        "DXVK_ASYNC" => (
            "DXVK_ASYNC",
            "Obsolete flag from third-party DXVK-async patches; ignored by modern GPL-enabled DXVK.",
        ),
        "DXVK_STATE_CACHE" => (
            "DXVK_STATE_CACHE",
            "Controls DXVK's pipeline state cache (obsolete with modern VK_EXT_graphics_pipeline_library).",
        ),
        "DXVK_HUD" => (
            "DXVK_HUD",
            "Displays DXVK's built-in on-screen performance and diagnostics HUD.",
        ),
        "DXVK_LOG_LEVEL" => (
            "DXVK_LOG_LEVEL",
            "Controls DXVK diagnostic logging verbosity (can add CPU/disk overhead during play).",
        ),
        "PROTON_LOG" => (
            "PROTON_LOG",
            "Writes a Proton diagnostic log file to your home directory (can add disk overhead during play).",
        ),
        "WINEDEBUG" => (
            "WINEDEBUG",
            "Controls Wine debug channel logging (verbose channels can significantly reduce frame rate).",
        ),
        "VKD3D_DEBUG" => (
            "VKD3D_DEBUG",
            "Controls VKD3D-Proton runtime diagnostic logging.",
        ),
        "VKD3D_SHADER_DEBUG" => (
            "VKD3D_SHADER_DEBUG",
            "Controls VKD3D-Proton shader compiler diagnostic logging.",
        ),
        "ENABLE_HDR_WSI" => (
            "ENABLE_HDR_WSI",
            "Legacy vk_hdr_layer Vulkan WSI switch (obsolete on Mesa 25.1+ and NVIDIA 595+ native Wayland color management).",
        ),
        "PROTON_NO_D3D11" => (
            "PROTON_NO_D3D11",
            "Disables Direct3D 11 in Proton so multi-API games fall back to Direct3D 12 or Vulkan.",
        ),
        "PROTON_VKD3D_HEAP" => (
            "PROTON_VKD3D_HEAP",
            "Retired experimental VKD3D descriptor-heap flag (superseded by VKD3D-Proton 3.2+ and VKD3D_CONFIG).",
        ),
        "NVPRESENT_ENABLE_SMOOTH_MOTION" => (
            "NVPRESENT_ENABLE_SMOOTH_MOTION",
            "Enables NVIDIA driver-level Smooth Motion frame generation (do not stack with in-game DLSS Frame Generation).",
        ),
        "WINE_CPU_TOPOLOGY" => (
            "WINE_CPU_TOPOLOGY",
            "Restricts Wine/Proton visible logical CPU IDs (useful for pinning AMD X3D V-Cache CCDs or Intel P-cores).",
        ),
        "MANGOHUD" => (
            "MANGOHUD",
            "Requests the MangoHud overlay via environment variable.",
        ),
        "MANGOHUD_DLSYM" => (
            "MANGOHUD_DLSYM",
            "Requests MangoHud's dlsym hooking mode via environment variable.",
        ),
        "ENABLE_VKBASALT" => (
            "ENABLE_VKBASALT",
            "Requests the vkBasalt Vulkan post-processing layer.",
        ),
        "MESA_VK_WSI_PRESENT_MODE" => (
            "MESA_VK_WSI_PRESENT_MODE",
            "Overrides Mesa's Vulkan WSI swapchain presentation mode.",
        ),
        _ => return None,
    };
    let description = if name == "VKD3D_CONFIG" {
        collection::graphics_config::config_description(value.as_deref())
    } else {
        description
    };
    let location = source.and_then(|source| source_location_label(report, source));
    Some(ControlView {
        name,
        value,
        context: None,
        description,
        location,
        sources: declared_sources(report, name),
        note: None,
        recommended: None,
    })
}

pub(super) fn declared_sources(report: &AutomaticReport, name: &str) -> Vec<ControlSource> {
    use collection::pacing::Selection;

    let mut out = Vec::new();
    for d in &report.configuration.proton {
        if d.key.name() == name && !matches!(d.selection, Selection::Disabled | Selection::Bypassed)
        {
            let location = d
                .origin
                .map_or("Source unverified", |o| origin_location_label(report, o));
            let value = d
                .value
                .as_deref()
                .and_then(|v| collection::proton_config::literal_for(d.key, v))
                .map(|v| {
                    if v.is_empty() {
                        "empty".to_owned()
                    } else {
                        v.to_owned()
                    }
                });
            out.push(ControlSource { location, value });
        }
    }
    if !out.is_empty() {
        return out;
    }

    for d in &report.configuration.graphics {
        if d.key.name() == name && !matches!(d.selection, Selection::Disabled | Selection::Bypassed)
        {
            let location = d
                .origin
                .map_or("Source unverified", |o| origin_location_label(report, o));
            let value = d
                .value
                .as_deref()
                .and_then(|v| collection::graphics_config::literal(d.key, v))
                .map(|v| match v.as_str() {
                    "<private path>" => "custom path (private)".to_owned(),
                    "<private path list>" => "path list (private)".to_owned(),
                    "" => "empty".to_owned(),
                    _ => v,
                });
            out.push(ControlSource { location, value });
        }
    }
    if !out.is_empty() {
        return out;
    }

    for layer in &report.launch.environment_layers {
        for (key, val) in &layer.values {
            if collection::environment::name(*key) == name {
                let location = match layer.source {
                    collection::environment::Source::GoverlayConfig => {
                        goverlay_location_label(report)
                    }
                    collection::environment::Source::GsaGlobal => "GSA · Global profile",
                    collection::environment::Source::GsaGame => "GSA · Per-game profile",
                    other => other.label(),
                };
                out.push(ControlSource {
                    location,
                    value: scalar(val),
                });
            }
        }
    }
    out
}

pub(super) fn origin_location_label(
    report: &AutomaticReport,
    origin: collection::pacing::Origin,
) -> &'static str {
    match origin {
        collection::pacing::Origin::GoverlayConfig => goverlay_location_label(report),
        collection::pacing::Origin::GsaGlobal => "GSA · Global profile",
        collection::pacing::Origin::GsaGame => "GSA · Per-game profile",
        other => other.label(),
    }
}

pub(crate) fn goverlay_location_label(report: &AutomaticReport) -> &'static str {
    if report.launch.goverlay_profiles.len() == 1 {
        match report.launch.goverlay_profiles[0].scope {
            collection::environment::GoverlayScope::PerGame => "GOverlay · Per-game profile",
            collection::environment::GoverlayScope::Global => "GOverlay · Global profile",
            collection::environment::GoverlayScope::BesideWrapper => "GOverlay · Selected config",
        }
    } else {
        "GOverlay · Selected config"
    }
}

fn source_location_label(report: &AutomaticReport, source: &str) -> Option<&'static str> {
    match source {
        "steam.launch_options" | "steam.shortcuts_launch_options" => Some("Steam launch options"),
        "goverlay.selected_config" => Some(goverlay_location_label(report)),
        "gsa.global" => Some("GSA · Global profile"),
        "gsa.game" => Some("GSA · Per-game profile"),
        "faugus.environment"
        | "faugus.launch_arguments"
        | "faugus.global_settings"
        | "faugus.game_settings" => Some("Faugus configuration"),
        "lutris.game" | "lutris.system" | "lutris.runner" => Some("Lutris configuration"),
        "heroic.game" | "heroic.global" => Some("Heroic configuration"),
        "bottles.environment" | "bottles.bottle" => Some("Bottles configuration"),
        _ => None,
    }
}

pub(super) fn core_control(
    report: &AutomaticReport,
    setting: &gsa_core::model::SettingReport,
) -> ControlView {
    let key = collection::environment::setting_key(setting.setting);
    let unresolved = collection::unresolved_launch_setting(report, setting);
    let mut value = setting.configured.value.as_ref().and_then(scalar);
    let mut note = None;
    if unresolved {
        let declarations = collection::environment::declarations(report, key);
        value = declarations
            .first()
            .filter(|(_, first)| declarations.iter().all(|(_, v)| v == first))
            .and_then(|(_, value)| scalar(value));
        note = Some("Saved value · launch options unresolved");
    } else if value.is_none()
        && collection::environment::unset_in_selected_sources(report, key)
        && let Some(profile) = report
            .launch
            .goverlay_profiles
            .iter()
            .find(|p| !p.selected.tweaks_enabled && p.selected.values.contains_key(&key))
    {
        value = profile.selected.values.get(&key).and_then(scalar);
        note = Some("Saved value · GOverlay Tweaks is off");
    }
    if note.is_none()
        && value.is_none()
        && collection::environment::unset_in_selected_sources(report, key)
        && report.launch.goverlay_profiles.iter().any(|p| {
            p.unselected_global
                .as_ref()
                .is_some_and(|g| g.values.contains_key(&key))
        })
    {
        note = Some(
            "Saved only in the global profile · This launch selects a separate per-game profile",
        );
    }
    if note.is_none() {
        note = match setting.configured.value {
            Some(SettingValue::Boolean(true)) => Some("Enabled in saved configuration"),
            Some(SettingValue::Boolean(false)) => Some("Disabled in saved configuration"),
            Some(SettingValue::Unknown)
                if key == gsa_core::model::EnvironmentKey::LowLatencyOffset =>
            {
                Some("Value not read · expected decimal microseconds")
            }
            _ => None,
        };
    }
    let source = report
        .launch
        .setting_sources
        .get(&key)
        .map(String::as_str)
        .or_else(|| {
            collection::environment::unset_in_selected_sources(report, key).then_some(
                if report.launch.goverlay_profiles.is_empty() {
                    "steam.launch_options"
                } else {
                    "goverlay.selected_config"
                },
            )
        });
    let mut control = environment(
        report,
        collection::environment::name(key),
        value.clone(),
        source,
    )
    .unwrap_or_else(|| ControlView {
        name: collection::environment::name(key),
        value,
        context: None,
        description: "Environment option.",
        location: None,
        sources: declared_sources(report, collection::environment::name(key)),
        note: None,
        recommended: None,
    });
    control.note = note;
    control
}

/// Combine only checks with identical conclusions. Distinct decisions are never
/// discarded; both checks and all their evidence remain in the details dialog.
pub(super) fn combine_identical_checks(rows: &mut Vec<SettingView>) {
    let mut combined: Vec<SettingView> = Vec::new();
    for row in rows.drain(..) {
        let existing = row.control.as_ref().and_then(|control| {
            combined.iter_mut().find(|other| {
                other.control.as_ref().is_some_and(|c| {
                    c.name == control.name && c.value == control.value && c.note == control.note
                }) && other.current == row.current
                    && other.suggested == row.suggested
                    && other.state == row.state
                    && other.priority == row.priority
                    && other.change.is_none()
                    && row.change.is_none()
                    && other.preview.is_none()
                    && row.preview.is_none()
            })
        });
        if let Some(existing) = existing {
            existing
                .detail
                .facts
                .push(format!("Related check: {}", row.title));
            existing.detail.facts.extend(row.detail.facts);
        } else {
            combined.push(row);
        }
    }
    // Distinct conclusions keep their check labels. Do not replace important
    // unresolved-launch or disabled-gate notes with an ordinary check label.
    let mut counts = std::collections::BTreeMap::new();
    for row in &combined {
        if let Some(control) = &row.control {
            *counts.entry(control.name).or_insert(0) += 1;
        }
    }
    for row in &mut combined {
        if let Some(control) = &mut row.control
            && counts[control.name] > 1
            && matches!(
                control.note,
                None | Some("Enabled in saved configuration" | "Disabled in saved configuration")
            )
        {
            control.note = match row.title.as_str() {
                "Low-latency integration" => Some("Check: support in this game"),
                "Low latency with frame generation" => Some("Check: use with frame generation"),
                _ => control.note,
            };
        }
    }
    *rows = combined;
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_core::model::{EnvironmentKey, Fact, FactKind, ReviewStatus};

    fn configured(value: SettingValue) -> ReportView {
        let mut report = super::super::goverlay_profile_example();
        let key = EnvironmentKey::Vkd3dLowLatency;
        report.launch.facts.environment.insert(
            key,
            Fact {
                value: Some(value),
                origin: Origin::LauncherConfig,
                kind: FactKind::Configured,
            },
        );
        report
            .launch
            .setting_sources
            .insert(key, "goverlay.selected_config".into());
        report.assessment.settings = gsa_advice::rules::assess_settings(
            &report.launch.facts,
            &gsa_collect::catalog::Catalog::builtin().unwrap(),
        );
        assert!(
            report
                .assessment
                .settings
                .iter()
                .all(|s| s.review_status == ReviewStatus::Draft)
        );
        ReportView::project(report, AttemptToken(1)).unwrap()
    }

    #[test]
    fn exact_assignments_are_visible_without_claiming_the_value_is_recommended() {
        for (value, expected) in [
            (true, "PROTON_VKD3D_LOWLATENCY=1"),
            (false, "PROTON_VKD3D_LOWLATENCY=0"),
        ] {
            let view = configured(SettingValue::Boolean(value));
            let rows: Vec<_> = view
                .settings
                .iter()
                .filter(|s| {
                    s.control
                        .as_ref()
                        .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
                })
                .collect();
            assert_eq!(
                rows.len(),
                1,
                "one variable should not become two identical cards"
            );
            let row = rows[0];
            let summary = row.card_summary(false);
            assert_eq!(summary.title, expected);
            assert_eq!(summary.status, "No recommendation yet");
            assert_eq!(summary.location, "GOverlay · Per-game profile");
            assert!(summary.action.is_none());
            assert!(summary.description.contains("DirectX 12"));
            assert!(
                row.detail
                    .facts
                    .iter()
                    .any(|f| f.contains("Low latency with frame generation"))
            );
            assert!(
                row.detail
                    .facts
                    .iter()
                    .any(|f| f.contains("Low-latency integration"))
            );
        }
    }

    #[test]
    fn missing_and_unrecognized_values_do_not_invent_assignments_or_turn_red() {
        let view = configured(SettingValue::Unknown);
        let row = view
            .settings
            .iter()
            .find(|s| {
                s.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .unwrap();
        let summary = row.card_summary(false);
        assert_eq!(summary.title, "PROTON_VKD3D_LOWLATENCY");
        assert_eq!(summary.value.as_deref(), Some("Value not understood"));
        assert!(summary.action.is_none());
        assert_eq!(row.priority, FindingPriority::None);
        let unset =
            ReportView::project(super::super::goverlay_profile_example(), AttemptToken(2)).unwrap();
        let row = unset
            .settings
            .iter()
            .find(|s| {
                s.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .unwrap();
        assert_eq!(
            row.card_summary(false).value.as_deref(),
            Some("Not set in selected configuration")
        );
        assert!(row.control.as_ref().unwrap().value.is_none());
    }

    #[test]
    fn combining_identical_cards_never_hides_a_different_conclusion() {
        let mut rows = configured(SettingValue::Boolean(true)).settings;
        let mut different = rows
            .iter()
            .find(|s| {
                s.control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY")
            })
            .unwrap()
            .clone();
        different.state = FindingState::Conflict;
        rows.push(different);
        combine_identical_checks(&mut rows);
        assert_eq!(
            rows.iter()
                .filter(|s| s
                    .control
                    .as_ref()
                    .is_some_and(|c| c.name == "PROTON_VKD3D_LOWLATENCY"))
                .count(),
            2
        );
    }
}
