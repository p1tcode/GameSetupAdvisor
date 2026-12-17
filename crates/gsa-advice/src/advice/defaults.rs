//! Reviewed Proton defaults in the selected game's saved configuration.
use super::{Action, Context, Finding, Operation, action};
use gsa_collect::collection::{
    self, AutomaticReport, LaunchPlatform, Wrapper, environment,
    pacing::{Origin, Selection},
    proton_config::Key,
};
use gsa_core::model::{EnvironmentKey, GraphicsApi};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Renderer,
    Fsync,
    Log,
}

impl Check {
    pub fn from_rule(id: &str) -> Option<Self> {
        match id {
            "proton.renderer_default" => Some(Self::Renderer),
            "proton.fsync_default" => Some(Self::Fsync),
            "proton.session_logging" => Some(Self::Log),
            _ => None,
        }
    }

    #[doc(hidden)]
    pub fn key(self) -> Key {
        match self {
            Self::Renderer => Key::UseWined3d,
            Self::Fsync => Key::NoFsync,
            Self::Log => Key::Log,
        }
    }

    #[doc(hidden)]
    pub fn title(self) -> &'static str {
        match self {
            Self::Renderer => "Direct3D renderer",
            Self::Fsync => "Proton thread synchronization",
            Self::Log => "Proton session logging",
        }
    }

    #[doc(hidden)]
    pub fn summary(self, keep: bool) -> (&'static str, &'static str) {
        match (self, keep) {
            (Self::Renderer, true) => (
                "Leave the renderer choice to Proton",
                "Leave the OpenGL fallback unset so Proton can use the game’s renderer profile. Its usual choices are DXVK for Direct3D 9–11 and VKD3D-Proton for Direct3D 12.",
            ),
            (Self::Renderer, false) => (
                "Restore Proton’s renderer if the OpenGL workaround is finished",
                "This game requests WineD3D. Removing that override lets Proton choose its usual Direct3D renderer again.",
            ),
            (Self::Fsync, true) => (
                "Let Proton manage FSync",
                "FSync helps Windows game threads coordinate. Leaving its disable switch unset lets Proton apply the game’s compatibility settings.",
            ),
            (Self::Fsync, false) => (
                "Restore Proton’s FSync policy if the workaround is finished",
                "The saved switch asks Proton to disable FSync. Remove it to give the game its normal synchronization policy.",
            ),
            (Self::Log, _) => (
                "Turn off the Proton session log after troubleshooting",
                "This game requests a debug log each time it starts. Remove the request when you have the log you need.",
            ),
        }
    }

    pub(super) fn conflicts(self, report: &AutomaticReport, context: &Context) -> bool {
        let (options, other_keys): (&[Key], &[&str]) = match self {
            Self::Renderer => (
                &[Key::UseWined3d11, Key::DxvkLowLatency, Key::Vkd3dLowLatency],
                &["WINEDLLOVERRIDES", "PROTON_NO_D3D11", "PROTON_NO_D3D10"],
            ),
            Self::Fsync => (
                &[Key::NoEsync, Key::NoNtsync, Key::UseNtsync],
                &["WINEFSYNC", "WINEESYNC", "WINE_DISABLE_FAST_SYNC"],
            ),
            Self::Log => return false,
        };
        (if report.integration.launcher == collection::Launcher::Lutris {
            report
                .launch
                .facts
                .environment
                .contains_key(&EnvironmentKey::CompatConfig)
        } else {
            !environment::unset_in_selected_sources(report, EnvironmentKey::CompatConfig)
        }) || report.configuration.proton.iter().any(|d| {
            options.contains(&d.key)
                && !matches!(d.selection, Selection::Disabled | Selection::Bypassed)
        }) || other_keys
            .iter()
            .any(|k| context.environment.contains_key(*k))
    }

    pub(super) fn evaluate(
        self,
        report: &AutomaticReport,
        context: &Context,
        finding: &mut Finding,
    ) -> Option<Action> {
        if report.integration.launcher == collection::Launcher::Lutris {
            return (self == Self::Renderer)
                .then(|| lutris_renderer(report, context, finding))
                .flatten();
        }
        if !context.proton_options_checked
            || context.steam_app_id.is_none()
            || report.runner.execution.as_ref()?.platform != LaunchPlatform::Windows
            || (self == Self::Renderer
                && report.launch.facts.features.graphics_api.value == Some(GraphicsApi::Vulkan))
            || !report.runner.selection.as_ref()?.installation_found
            || !environment::selected_steam_sources_read(report)
            || report
                .launch
                .chain
                .wrappers
                .contains(&Wrapper::GoverlayFgmod)
            || report
                .configuration
                .proton
                .iter()
                .any(|d| d.issue.is_some())
            || self.conflicts(report, context)
        {
            return None;
        }
        let source = collection::proton_defaults_source(report)?;
        finding.sources.retain(|id| id == "K017" || id == source);
        let key = self.key();
        let name = key.name();
        let mut entries = report.configuration.proton.iter().filter(|d| d.key == key);
        let first = entries.next();
        if entries.next().is_some() {
            return None;
        }
        finding.basis.push(format!("The selected Windows game's installed Proton entry script matches the reviewed source {source} by SHA-256."));
        let Some(saved) = first else {
            if self == Self::Log
                || context.environment.contains_key(name)
                || (self == Self::Renderer
                    && !environment::unset_in_selected_sources(report, EnvironmentKey::UseWined3d))
            {
                return None;
            }
            finding.basis.push(format!("No {name} assignment was found in the selected launch settings. The Steam account choices agree."));
            return Some(action(
                Operation::Keep,
                name,
                None,
                &format!("Leave {name} unset in this game's launch settings. No edit is needed."),
                &[],
                None,
            ));
        };
        if saved.selection != Selection::Configured || saved.value.as_deref() != Some("1") {
            return None;
        }
        let (location, instruction, undo) = match saved.origin? {
            Origin::SteamLaunchOptions => (
                "Steam → Properties → General → Launch Options",
                format!(
                    "Open Steam → Properties → General → Launch Options for this game. Remove only {name}=1. Keep your other options and any existing %command% placeholder."
                ),
                format!(
                    "To undo, restore {name}=1 in its original position in the game's Steam launch options."
                ),
            ),
            Origin::GsaGame => (
                "this game's GSA launch profile",
                format!(
                    "Remove {name}=1 from this game's GSA launch profile (Tweaks tab → Apply). Keep your other options intact."
                ),
                format!("To undo, restore {name}=1 in this game's GSA launch profile."),
            ),
            Origin::GoverlayConfig
                if report.launch.chain.wrappers.contains(&Wrapper::Goverlay)
                    && matches!(report.launch.goverlay_profiles.as_slice(), [p] if p.scope == environment::GoverlayScope::PerGame && p.selected.tweaks_enabled) =>
            {
                (
                    "the selected per-game GOverlay profile",
                    format!(
                        "Open this game's GOverlay profile. Remove {name}=1 from its environment settings and save the profile."
                    ),
                    format!("To undo, restore {name}=1 in the same per-game GOverlay profile."),
                )
            }
            _ => return None,
        };
        let has_hw_vulkan = if !report.system.vulkan_devices.is_empty() {
            report.system.vulkan_devices.iter().any(|d| d.is_hardware())
        } else {
            !report.system.vulkan_manifest_api_versions.is_empty()
        };
        let condition = match self {
            Self::Renderer => {
                if report.system.gpus.is_empty() || !has_hw_vulkan {
                    return None;
                }
                "Use DXVK (Direct3D 9–11) or VKD3D-Proton (Direct3D 12) when the intended GPU and driver support them. Keep WineD3D only if the game specifically needs OpenGL fallback for compatibility."
            }
            Self::Fsync => {
                "Remove this only when the synchronization workaround is no longer needed. Keep it if this game needs FSync disabled to start or run reliably."
            }
            Self::Log => {
                "Keep logging enabled while collecting a troubleshooting log or following a support request."
            }
        };
        finding.basis.push(format!(
            "A single {name}=1 assignment was read from {location}."
        ));
        Some(action(
            Operation::RemoveDeclaration,
            name,
            None,
            &instruction,
            &[condition],
            Some(&undo),
        ))
    }
}

fn lutris_renderer(
    report: &AutomaticReport,
    context: &Context,
    finding: &mut Finding,
) -> Option<Action> {
    use collection::{InstallationKind, launcher_config, lutris_wine::Layout};
    let wine = report
        .launch
        .launcher_configuration
        .as_ref()?
        .wine
        .as_ref()?;
    if report.integration.installation != InstallationKind::Native
        || !launcher_config::indexed_lutris_profile(report)
        || !launcher_config::saved_order_known(report)
        || wine.layout != Layout::Proton
        || !wine.umu_found
        || wine.issue.is_some()
        || wine.dll_overrides
        || wine.dxvk.as_ref()?.value != Some(true)
        || !report.runner.selection.as_ref()?.installation_found
        || report.runner.execution.as_ref()?.platform != LaunchPlatform::Windows
        || matches!(
            report.launch.facts.features.graphics_api.value,
            Some(GraphicsApi::Vulkan)
        )
        || report.system.gpus.is_empty()
        || if !report.system.vulkan_devices.is_empty() {
            !report.system.vulkan_devices.iter().any(|d| d.is_hardware())
        } else {
            report.system.vulkan_manifest_api_versions.is_empty()
        }
        || Check::Renderer.conflicts(report, context)
        || report
            .configuration
            .proton
            .iter()
            .any(|d| d.issue.is_some())
    {
        return None;
    }
    let mut entries = report
        .configuration
        .proton
        .iter()
        .filter(|d| d.key == Key::UseWined3d);
    let saved = entries.next()?;
    if entries.next().is_some()
        || saved.origin != Some(Origin::LutrisGame)
        || saved.selection != Selection::Configured
        || saved.value.as_deref() != Some("1")
    {
        return None;
    }
    let source = collection::proton_defaults_source(report)?;
    finding
        .sources
        .retain(|id| id == source || matches!(id.as_str(), "K017" | "K031"));
    finding.basis.push(format!("{} saves dxvk=true. This game's environment separately requests PROTON_USE_WINED3D=1. The matching installed Proton entry script was identified by SHA-256 ({source}).", wine.dxvk.as_ref()?.source.label()));
    Some(action(
        Operation::RemoveDeclaration,
        "PROTON_USE_WINED3D",
        None,
        "In Lutris, right-click this game → Configure → System options → Environment variables. Remove only PROTON_USE_WINED3D=1 and save. Leave Enable DXVK on.",
        &[
            "Use this when you intend to use DXVK for a Direct3D 9–11 game and its GPU and driver support the installed DXVK version. Keep the override if the game needs WineD3D or you are troubleshooting.",
            "The checkbox and environment variable are saved requests. Lutris’s Vulkan check, umu, prefix overrides and the game can still affect which renderer starts.",
        ],
        Some(
            "Restore PROTON_USE_WINED3D=1 in the same game's Lutris environment variables to undo.",
        ),
    ))
}
