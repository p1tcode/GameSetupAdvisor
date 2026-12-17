//! Synthesizes actionable per-game advice into ready-to-copy Steam Launch Options,
//! launcher-specific commands/variables, and GSA launch profile items using only
//! allowlisted keys and literal values.
use super::finalizable;
use crate::{
    advice::{Operation, Value, steam_wrappers},
    collection::{
        AutomaticReport, FgmodInvocation, InstallationKind, Launcher, NvapiValue, Wrapper,
        graphics_config, pacing, proton_config,
    },
    launch_profile::{ApplyOperation, GsaWrapper, resolve_gsa_run_command, validate_profile_id},
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProfileScopeAdvice {
    /// Good baseline for most games on this PC — set once in GSA's Global profile
    /// and override or unset per game only for exceptions.
    GlobalDefault,
    /// Specific to this game's API, binary, anti-cheat, or current override —
    /// configure in this game's Per-Game profile only.
    PerGameOnly,
}

impl ProfileScopeAdvice {
    pub const fn label(self) -> &'static str {
        match self {
            Self::GlobalDefault => "All games (global)",
            Self::PerGameOnly => "This game only",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProfileAction {
    Enable,
    Disable,
    Keep,
}

impl ProfileAction {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Enable => "Set",
            Self::Disable => "Remove / Turn off",
            Self::Keep => "Keep",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProfileItem {
    /// Environment variable name or wrapper command (e.g. `PROTON_USE_NTSYNC` or `game-performance`).
    pub name: String,
    /// Literal value for env vars (e.g. `1`, `descriptor_heap`), or `None` for wrapper/removal.
    pub value: Option<String>,
    /// Programmatic recommendation: set globally for most games vs only for this game.
    pub scope: ProfileScopeAdvice,
    /// Enable, Disable/Remove, or Keep.
    pub action: ProfileAction,
    /// Short, plain-language explanation of the scope decision.
    pub scope_reason: &'static str,
}

impl ProfileItem {
    /// Convert this advice item into a structured GSA launch-profile operation.
    pub fn to_apply_operation(&self) -> Option<ApplyOperation> {
        if let Some(wrapper) = GsaWrapper::from_name(&self.name) {
            return Some(match self.action {
                ProfileAction::Disable if self.scope == ProfileScopeAdvice::GlobalDefault => {
                    ApplyOperation::ClearWrapper { wrapper }
                }
                ProfileAction::Disable => ApplyOperation::DisableWrapper { wrapper },
                ProfileAction::Enable | ProfileAction::Keep => {
                    ApplyOperation::EnableWrapper { wrapper }
                }
            });
        }
        if !gsa_launch::launch_profile::is_allowed_env_key(&self.name) {
            return None;
        }
        match self.action {
            ProfileAction::Disable => match &self.value {
                Some(val) => Some(ApplyOperation::SetEnv {
                    key: self.name.clone(),
                    value: val.clone(),
                }),
                None if self.scope == ProfileScopeAdvice::GlobalDefault => {
                    Some(ApplyOperation::ClearEnv {
                        key: self.name.clone(),
                    })
                }
                None => Some(ApplyOperation::RemoveEnv {
                    key: self.name.clone(),
                }),
            },
            ProfileAction::Enable | ProfileAction::Keep => {
                self.value.as_ref().map(|val| ApplyOperation::SetEnv {
                    key: self.name.clone(),
                    value: val.clone(),
                })
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestedLaunch {
    /// Complete copy-ready Steam launch options line (env assignments + wrappers + `%command%`).
    pub steam_command: Option<String>,
    /// Copy-ready `KEY=VALUE` lines for manual environment-variable setup.
    pub goverlay_env: Option<String>,
    /// Structured GSA launch profile items split by Global vs Per-game scope.
    pub profile_items: Vec<ProfileItem>,
    /// True when `gsa-run` is already configured in this game's launch chain.
    pub gsa_wrapper_active: bool,
    /// Launcher-specific heading for the one-time `gsa-run` setup command.
    pub gsa_setup_label: Option<String>,
    /// Copy-ready one-time `gsa-run` setup command (for native launchers only; `None` for Flatpak).
    pub gsa_setup_command: Option<String>,
    /// Plain-language note explaining how to add `gsa-run` (including alongside GOverlay `bgmod`).
    pub gsa_setup_note: Option<String>,
    /// Launcher-specific heading when formatting manual launcher-scoped output.
    pub launcher_label: Option<String>,
    /// Copy-ready command/arguments/environment snippet tailored to the game's launcher.
    pub launcher_command: Option<String>,
    /// Concise summary bullets describing each change applied to produce the snippet.
    pub changes: Vec<String>,
}

/// Programmatically decide whether an item belongs in GSA's Global profile (recommended for
/// most games on this system, overridden or unset per game on exceptions) or in this game's
/// Per-Game profile.
pub(crate) fn has_any_anti_cheat(report: &AutomaticReport) -> bool {
    !report.inspection.anti_cheat_hints.is_empty()
        || report
            .inspection
            .mod_hygiene
            .as_ref()
            .is_some_and(|h| !h.anti_cheat_engines.is_empty())
}

pub fn classify_profile_scope(
    name: &str,
    action: ProfileAction,
    report: &AutomaticReport,
) -> (ProfileScopeAdvice, &'static str) {
    let has_anticheat = has_any_anti_cheat(report);
    if action == ProfileAction::Disable {
        if has_anticheat
            && matches!(
                name,
                "PROTON_DLSS_UPGRADE"
                    | "PROTON_FSR4_UPGRADE"
                    | "PROTON_FSR4_RDNA3_UPGRADE"
                    | "PROTON_XESS_UPGRADE"
                    | "PROTON_USE_OPTISCALER"
                    | "PROTON_USE_WOW64"
                    | "PROTON_ENABLE_NVAPI"
            )
        {
            return (
                ProfileScopeAdvice::PerGameOnly,
                "Anti-cheat hints detected — turn off for this game only",
            );
        }
        let is_host_wide_key = matches!(
            name,
            "MESA_SHADER_CACHE_MAX_SIZE"
                | "MESA_SHADER_CACHE_DISABLE"
                | "MESA_VK_WSI_PRESENT_MODE"
                | "__GL_SHADER_DISK_CACHE_SIZE"
                | "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP"
                | "AMD_VULKAN_ICD"
                | "PROTON_USE_NTSYNC"
                | "PROTON_NO_NTSYNC"
                | "PROTON_LOCAL_SHADER_CACHE"
                | "PROTON_ENABLE_WAYLAND"
                | "PROTON_USE_PIPEWIRE"
                | "PROTON_NO_FSYNC"
                | "PROTON_NO_ESYNC"
                | "WINEFSYNC"
                | "WINEESYNC"
                | "WINE_DISABLE_FAST_SYNC"
                | "PROTON_PREFER_SDL"
                | "PROTON_USE_SDL"
                | "PROTON_ENABLE_NVAPI"
                | "PROTON_FORCE_NVAPI"
                | "PROTON_HIDE_NVIDIA_GPU"
                | "PROTON_DISABLE_NVAPI"
                | "DXVK_ENABLE_NVAPI"
                | "DISABLE_DXVK_NVAPI_VKREFLEX"
                | "DXVK_HUD"
                | "DXVK_ASYNC"
                | "DXVK_FRAME_RATE"
                | "DXVK_STATE_CACHE"
                | "RADV_DEBUG"
                | "RADV_PERFTEST"
                | "MANGOHUD"
                | "game-performance"
                | "gamemoderun"
        );
        if is_host_wide_key && is_declared_in_gsa_global(report, name) {
            return (
                ProfileScopeAdvice::GlobalDefault,
                "Configured in Global profile — remove globally so it does not apply to all games",
            );
        }
        return (
            ProfileScopeAdvice::PerGameOnly,
            "Removes or disables an override specific to this game",
        );
    }

    match name {
        "PROTON_USE_NTSYNC" => (
            ProfileScopeAdvice::GlobalDefault,
            "Host kernel supports NTSync — good default for most Proton games; override per game if needed",
        ),
        "PROTON_ENABLE_WAYLAND" => (
            ProfileScopeAdvice::PerGameOnly,
            "Per-game opt-in — Wayland mode can disable Steam Overlay or alter focus/cursor behavior in some titles",
        ),
        "PROTON_LOCAL_SHADER_CACHE" => (
            ProfileScopeAdvice::GlobalDefault,
            "Safe default for most Proton games to isolate per-game shader caches",
        ),
        "PROTON_USE_PIPEWIRE" => (
            ProfileScopeAdvice::PerGameOnly,
            "Per-game opt-in — Wine's PipeWire driver can cause microphone or voice-chat regressions in some titles",
        ),
        "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP" | "__GL_SHADER_DISK_CACHE_SIZE" => (
            ProfileScopeAdvice::GlobalDefault,
            "NVIDIA driver shader cache baseline — helps most games on this GPU",
        ),
        "MESA_SHADER_CACHE_MAX_SIZE" => (
            ProfileScopeAdvice::GlobalDefault,
            "Mesa shader cache baseline — helps most games on this GPU",
        ),
        "AMD_VULKAN_ICD" => (
            ProfileScopeAdvice::GlobalDefault,
            "Host AMD Vulkan driver default — applies cleanly across games",
        ),
        "game-performance" | "gamemoderun" => (
            ProfileScopeAdvice::GlobalDefault,
            "Good performance default for most games — disable per game if another controller manages it",
        ),
        "PROTON_DLSS_UPGRADE"
        | "PROTON_FSR4_UPGRADE"
        | "PROTON_FSR4_RDNA3_UPGRADE"
        | "PROTON_XESS_UPGRADE" => {
            if has_anticheat {
                (
                    ProfileScopeAdvice::PerGameOnly,
                    "Anti-cheat hints detected — configure per game only after checking compatibility",
                )
            } else {
                (
                    ProfileScopeAdvice::PerGameOnly,
                    "Enable per game only on titles that bundle matching upscaler DLLs (avoids copying upscaler files into unrelated prefixes)",
                )
            }
        }
        "VKD3D_CONFIG" => (
            ProfileScopeAdvice::PerGameOnly,
            "Specific to Direct3D 12 games on compatible VKD3D and Vulkan driver combinations",
        ),
        "PROTON_USE_WOW64" | "PROTON_FORCE_LARGE_ADDRESS_AWARE" => (
            ProfileScopeAdvice::PerGameOnly,
            "Specific to 32-bit Windows game executables",
        ),
        "PROTON_DXVK_D3D8" => (
            ProfileScopeAdvice::PerGameOnly,
            "Specific to legacy Direct3D 8 games",
        ),
        "PROTON_ENABLE_HDR" => (
            ProfileScopeAdvice::PerGameOnly,
            "Enable per game only on titles that support HDR output",
        ),
        "PROTON_VKD3D_LOWLATENCY" | "VKD3D_LOW_LATENCY_OFFSET" => (
            ProfileScopeAdvice::PerGameOnly,
            "Per-game latency tuning — can conflict with frame generation on some titles",
        ),
        "MANGOHUD_CONFIG"
        | "MANGOHUD_FPS_LIMIT"
        | "DXVK_CONFIG"
        | "VKD3D_SWAPCHAIN_PRESENT_MODE" => (
            ProfileScopeAdvice::PerGameOnly,
            "Per-game frame pacing and display limit",
        ),
        _ => (
            ProfileScopeAdvice::PerGameOnly,
            "Specific to this game's compatibility or launch configuration",
        ),
    }
}

fn push_profile_item(
    items: &mut Vec<ProfileItem>,
    name: &str,
    value: Option<String>,
    action: ProfileAction,
    report: &AutomaticReport,
) {
    let Some(spec) = gsa_launch::tweak_catalog::find_spec(name) else {
        return;
    };
    if let Some(val) = &value
        && gsa_launch::tweak_catalog::validate_control_value(spec, val).is_err()
    {
        return;
    }
    if items
        .iter()
        .any(|it| it.name == name && it.action == action)
    {
        return;
    }
    let (scope, scope_reason) = classify_profile_scope(name, action, report);
    items.push(ProfileItem {
        name: name.to_owned(),
        value,
        scope,
        action,
        scope_reason,
    });
}

fn gsa_setup_details(
    report: &AutomaticReport,
    has_bgmod: bool,
) -> (Option<String>, Option<String>, Option<String>) {
    if report.integration.installation != InstallationKind::Native
        || validate_profile_id(&report.game.key).is_err()
    {
        return (None, None, None);
    }
    let gsa_cmd = resolve_gsa_run_command();
    match report.integration.launcher {
        Launcher::Steam => {
            let steam_cmd = format!("{gsa_cmd} %command%");
            if has_bgmod {
                (
                    Some("Steam → Properties → General → Launch Options".into()),
                    Some(steam_cmd),
                    Some(
                        "GOverlay is active on this game. Keep your existing bgmod command first and replace %command% with this (for example: \"…/bgmod\" gsa-run %command%). gsa-run automatically detects which game is launched."
                            .into(),
                    ),
                )
            } else {
                (
                    Some("Steam → Properties → General → Launch Options".into()),
                    Some(steam_cmd),
                    Some(
                        "Paste this once into Steam Launch Options. gsa-run automatically detects the game — after that, clicking Apply in GSA updates settings immediately without editing Steam again."
                            .into(),
                    ),
                )
            }
        }
        Launcher::Lutris => (
            Some("Lutris → System options → Command prefix".into()),
            Some(gsa_cmd),
            Some(
                "Add this as Command prefix (for this game, or set it once globally in Lutris → Preferences → System options → Command prefix for all Lutris games). gsa-run automatically detects each game."
                    .into(),
            ),
        ),
        Launcher::Heroic => (
            Some("Heroic → Advanced → Wrapper".into()),
            Some(gsa_cmd.clone()),
            Some(format!(
                "Set Wrapper to `{gsa_cmd}` and leave Arguments empty (for this game, or once globally in Heroic → Settings → Game Defaults → Wrapper for all Heroic games). gsa-run automatically detects each game."
            )),
        ),
        Launcher::Faugus => (
            Some("Faugus → Edit game → Launch arguments".into()),
            Some(gsa_cmd),
            Some(
                "Add this once to Launch arguments in Faugus. gsa-run automatically detects the game — future Apply clicks in GSA take effect immediately."
                    .into(),
            ),
        ),
        Launcher::Bottles => (
            Some("Bottles → Bottle Preferences → Environment Variables".into()),
            Some(gsa_cmd),
            Some(
                "Bottles launches its own runner/environment directly; use this command if overriding launch arguments for this program."
                    .into(),
            ),
        ),
        Launcher::Itch | Launcher::Manual => (None, None, None),
    }
}

fn is_declared_in_gsa_global(report: &AutomaticReport, name: &str) -> bool {
    let env_from_global = report
        .assessment
        .advice_context
        .as_ref()
        .and_then(|ctx| ctx.environment.get(name))
        .is_some_and(|e| e.source == "gsa.global");
    let graphics_from_global = report.configuration.graphics.iter().any(|d| {
        d.key.name() == name && d.origin == Some(gsa_collect::collection::pacing::Origin::GsaGlobal)
    });
    let proton_from_global = report.configuration.proton.iter().any(|d| {
        d.key.name() == name && d.origin == Some(gsa_collect::collection::pacing::Origin::GsaGlobal)
    });
    env_from_global || graphics_from_global || proton_from_global
}

fn format_action_value(target: &str, value: &Value) -> Option<String> {
    match value {
        Value::Boolean(b) => Some(if *b { "1" } else { "0" }.to_owned()),
        Value::Integer(n) => Some(n.to_string()),
        Value::Tokens(tokens) if !tokens.is_empty() => {
            if target == "VKD3D_CONFIG" && tokens.iter().all(|t| graphics_config::is_vkd3d_token(t))
            {
                Some(tokens.join(","))
            } else if target == "RADV_PERFTEST" {
                let joined = tokens.join(",");
                graphics_config::literal(graphics_config::Key::RadvPerftest, &joined)
                    .map(|_| joined)
            } else if target == "DXVK_CONFIG" {
                gsa_launch::env_registry::validate_dxvk_config(&tokens.join(";")).ok()
            } else if tokens.len() == 1
                && ((target == "MESA_SHADER_CACHE_MAX_SIZE"
                    && graphics_config::literal(
                        graphics_config::Key::MesaCacheMaxSize,
                        &tokens[0],
                    )
                    .is_some())
                    || (target == "AMD_VULKAN_ICD"
                        && graphics_config::literal(
                            graphics_config::Key::AmdVulkanIcd,
                            &tokens[0],
                        )
                        .is_some())
                    || (target == "__GL_SHADER_DISK_CACHE_SIZE"
                        && graphics_config::literal(
                            graphics_config::Key::NvidiaCacheSize,
                            &tokens[0],
                        )
                        .is_some())
                    || (target == "VKD3D_SWAPCHAIN_PRESENT_MODE"
                        && gsa_launch::env_registry::vkd3d_swapchain_present_mode(&tokens[0])
                            .is_some()))
            {
                Some(tokens[0].clone())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn is_env_target(name: &str) -> bool {
    proton_config::Key::from_name(name).is_some()
        || graphics_config::Key::from_name(name).is_some()
        || gsa_advice::advice::is_key(name)
        || gsa_launch::env_registry::find_var(name).is_some()
        || matches!(
            name,
            "DXVK_CONFIG"
                | "MANGOHUD"
                | "MANGOHUD_DLSYM"
                | "MANGOHUD_CONFIG"
                | "MANGOHUD_FPS_LIMIT"
                | "ENABLE_VKBASALT"
                | "MESA_VK_WSI_PRESENT_MODE"
        )
}

fn is_wrapper_target(name: &str) -> bool {
    matches!(name, "game-performance" | "gamemoderun" | "mangohud")
}

fn format_shell_assignment(key: &str, value: &str) -> String {
    let needs_quoting = value.is_empty()
        || value.chars().any(|c| {
            !(c.is_ascii_alphanumeric()
                || matches!(c, '_' | '-' | '.' | '/' | ':' | ',' | '+' | '=' | '@'))
        });
    if needs_quoting {
        let escaped = value.replace('\'', "'\\''");
        format!("{key}='{escaped}'")
    } else {
        format!("{key}={value}")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum WrapperStep {
    Named(String),
    Gamescope {
        flags: Vec<String>,
        limits: Vec<(String, String)>,
        mangoapp: bool,
    },
    Fgmod(FgmodInvocation),
    GsaRun {
        profile_id: Option<String>,
        flatpak_bridge: bool,
    },
}

impl WrapperStep {
    fn is_named(&self, target: &str) -> bool {
        matches!(self, Self::Named(name) if name == target)
    }

    fn emit_tokens(&self, out: &mut Vec<String>) {
        match self {
            Self::Named(name) => out.push(name.clone()),
            Self::Gamescope {
                flags,
                limits,
                mangoapp,
            } => {
                out.push("gamescope".into());
                out.extend(flags.iter().cloned());
                for (arg, val) in limits {
                    out.push(arg.clone());
                    out.push(val.clone());
                }
                if *mangoapp {
                    out.push("--mangoapp".into());
                }
                out.push("--".into());
            }
            Self::Fgmod(FgmodInvocation::LocalRelative) => out.push("./fgmod".into()),
            Self::Fgmod(FgmodInvocation::Bare | FgmodInvocation::ExplicitPathRedacted) => {
                out.push("fgmod".into())
            }
            Self::GsaRun {
                profile_id,
                flatpak_bridge,
            } => {
                if *flatpak_bridge {
                    out.extend(
                        gsa_launch::launch_profile::flatpak_run_bridge_command()
                            .split_whitespace()
                            .map(str::to_owned),
                    );
                } else {
                    out.push("gsa-run".into());
                }
                if let Some(id) = profile_id {
                    out.push("--game".into());
                    out.push(id.clone());
                    out.push("--".into());
                }
            }
        }
    }
}

fn seed_pacing_env(report: &AutomaticReport, env: &mut BTreeMap<String, String>) {
    use pacing::{OptionKey, Selection, Source, Value as PVal};
    let format_rates = |rates: &[f64]| -> String {
        rates
            .iter()
            .map(|r| {
                if (r.fract()).abs() < f64::EPSILON {
                    format!("{}", *r as i64)
                } else {
                    r.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(",")
    };
    let format_ints = |ints: &[i32]| -> String {
        ints.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",")
    };
    let format_choice = |choice: pacing::Choice| -> &'static str {
        use pacing::Choice::*;
        match choice {
            Auto => "auto",
            Enabled => "true",
            Disabled => "false",
            Early => "early",
            Late => "late",
            Fifo => "fifo",
            Relaxed => "fifo_relaxed",
            Immediate => "immediate",
            Mailbox => "mailbox",
            SharedDemandRefresh => "shared_demand_refresh",
            SharedContinuousRefresh => "shared_continuous_refresh",
            FifoLatestReady => "fifo_latest_ready",
        }
    };
    let mut mango_tokens = Vec::new();
    let mut dxvk_tokens = Vec::new();
    for layer in &report.configuration.pacing {
        if layer.selection != Selection::Configured || layer.issue.is_some() {
            continue;
        }
        match layer.source {
            Source::MangoFpsEnvironment => {
                if let Some(decl) = layer
                    .declarations
                    .iter()
                    .rev()
                    .find(|d| d.option == OptionKey::MangoFpsEnvironment)
                    && let PVal::Rates(rates) = &decl.value
                    && !rates.is_empty()
                {
                    env.insert("MANGOHUD_FPS_LIMIT".into(), format_rates(rates));
                }
            }
            Source::MangoEnvironment => {
                for decl in &layer.declarations {
                    let key = match decl.option {
                        OptionKey::MangoFpsLimit => "fps_limit",
                        OptionKey::MangoMethod => "fps_limit_method",
                        OptionKey::MangoVsync => "vsync",
                        OptionKey::MangoGlVsync => "gl_vsync",
                        OptionKey::MangoPresentMode => "vulkan_present_mode",
                        OptionKey::MangoPreset => "preset",
                        _ => continue,
                    };
                    let val = match &decl.value {
                        PVal::Rates(r) if !r.is_empty() => format_rates(r),
                        PVal::Integers(i) if !i.is_empty() => format_ints(i),
                        PVal::Choice(c) => format_choice(*c).into(),
                        _ => continue,
                    };
                    mango_tokens.push(format!("{key}={val}"));
                }
            }
            Source::DxvkEnvironment => {
                for decl in &layer.declarations {
                    let key = match decl.option {
                        OptionKey::DxgiMaxFrameRate => "dxgi.maxFrameRate",
                        OptionKey::D3d9MaxFrameRate => "d3d9.maxFrameRate",
                        OptionKey::DxvkMaxFrameRate => "dxvk.maxFrameRate",
                        OptionKey::DxgiMaxFrameLatency => "dxgi.maxFrameLatency",
                        OptionKey::D3d9MaxFrameLatency => "d3d9.maxFrameLatency",
                        OptionKey::DxgiSyncInterval => "dxgi.syncInterval",
                        OptionKey::D3d9PresentInterval => "d3d9.presentInterval",
                        OptionKey::DxvkLatencySleep => "dxvk.latencySleep",
                        OptionKey::DxvkDisableNvLowLatency2 => "dxvk.disableNvLowLatency2",
                        _ => continue,
                    };
                    let val = match &decl.value {
                        PVal::Rates(r) if !r.is_empty() => format_rates(r),
                        PVal::Integers(i) if !i.is_empty() => format_ints(i),
                        PVal::Choice(c) => format_choice(*c).into(),
                        _ => continue,
                    };
                    dxvk_tokens.push(format!("{key}={val}"));
                }
            }
            _ => (),
        }
    }
    if !mango_tokens.is_empty() {
        env.insert("MANGOHUD_CONFIG".into(), mango_tokens.join(","));
    }
    if !dxvk_tokens.is_empty() {
        env.insert("DXVK_CONFIG".into(), dxvk_tokens.join(";"));
    }
}

/// Build a combined, copyable launch configuration from reviewed findings and verified baselines.
/// Returns `None` if the assessment is incomplete or has no actionable modifications or concrete baseline.
pub fn build(report: &AutomaticReport) -> Option<SuggestedLaunch> {
    if !finalizable(report) {
        return None;
    }
    let advice = report.assessment.advice.as_ref()?;
    let actionable: Vec<_> = advice
        .findings
        .iter()
        .filter(|f| {
            f.review.is_some()
                && f.action.as_ref().is_some_and(|a| {
                    matches!(
                        a.operation,
                        Operation::Set | Operation::RemoveDeclaration | Operation::Keep
                    )
                })
        })
        .collect();
    if actionable.is_empty() {
        return None;
    }

    // Seed with existing allowlisted, resolved, non-private per-game declarations.
    // On Faugus, keep global `envar.json` / `config.json` settings out of per-game
    // `Launch arguments` so copying per-game arguments does not duplicate globals.
    let faugus_global_origin = |origin: Option<pacing::Origin>| {
        report.integration.launcher == Launcher::Faugus
            && matches!(
                origin,
                Some(pacing::Origin::FaugusEnvironment | pacing::Origin::FaugusGlobalSettings)
            )
    };
    let mut env: BTreeMap<String, String> = BTreeMap::new();
    for s in proton_config::settings(report) {
        if !s.disabled
            && s.resolved
            && !faugus_global_origin(s.origin)
            && let Some(val) = s.value
        {
            env.insert(s.key.name().to_owned(), val);
        }
    }
    for s in graphics_config::settings(report) {
        if !s.disabled
            && s.resolved
            && !faugus_global_origin(s.origin)
            && !s.key.private_path()
            && let Some(val) = s.value
            && !val.is_empty()
        {
            env.insert(s.key.name().to_owned(), val);
        }
    }
    for (key, decl) in &report.configuration.nvapi.declarations {
        if !env.contains_key(key)
            && is_env_target(key)
            && !(report.integration.launcher == Launcher::Faugus
                && matches!(
                    decl.source.as_str(),
                    "faugus.environment" | "faugus.global_settings"
                ))
            && let NvapiValue::Integer(n) = decl.value
        {
            env.insert(key.clone(), n.to_string());
        }
    }
    seed_pacing_env(report, &mut env);
    if let Some(ctx) = &report.assessment.advice_context {
        for (key, decl) in &ctx.environment {
            if !env.contains_key(key)
                && proton_config::Key::from_name(key).is_none()
                && graphics_config::Key::from_name(key).is_none()
                && is_env_target(key)
                && !(report.integration.launcher == Launcher::Faugus
                    && matches!(
                        decl.source.as_str(),
                        "faugus.environment" | "faugus.global_settings"
                    ))
            {
                match &decl.value {
                    Value::Integer(n) => {
                        env.insert(key.clone(), n.to_string());
                    }
                    Value::Boolean(b) => {
                        env.insert(key.clone(), if *b { "1" } else { "0" }.to_owned());
                    }
                    _ => (),
                }
            }
        }
    }

    // Preserve known safe launch wrappers in chain order.
    let mut wrappers: Vec<WrapperStep> = Vec::new();
    let mut has_bgmod = false;
    let mut has_redacted_fgmod = false;
    let mut omitted_tampered_flags = false;
    for (idx, wrapper) in report.launch.chain.wrappers.iter().enumerate() {
        match wrapper {
            Wrapper::GamePerformance => {
                wrappers.push(WrapperStep::Named("game-performance".into()))
            }
            Wrapper::Gamemode => wrappers.push(WrapperStep::Named("gamemoderun".into())),
            Wrapper::Mangohud => wrappers.push(WrapperStep::Named("mangohud".into())),
            Wrapper::DlssSwapper => wrappers.push(WrapperStep::Named("dlss-swapper".into())),
            Wrapper::Gamescope => {
                if let Some(inv) = report
                    .launch
                    .chain
                    .gamescope
                    .iter()
                    .find(|g| g.wrapper_index == idx)
                {
                    let (flags, dropped) =
                        gsa_collect::collection::safe_gamescope_flags(&inv.flags);
                    if dropped {
                        omitted_tampered_flags = true;
                    }
                    wrappers.push(WrapperStep::Gamescope {
                        flags,
                        limits: inv
                            .limits
                            .iter()
                            .filter(|l| l.value <= 65536)
                            .take(64)
                            .map(|l| (l.kind.argument().to_owned(), l.value.to_string()))
                            .collect(),
                        mangoapp: inv.mangoapp_requested,
                    });
                } else {
                    wrappers.push(WrapperStep::Gamescope {
                        flags: Vec::new(),
                        limits: Vec::new(),
                        mangoapp: false,
                    });
                }
            }
            Wrapper::GoverlayFgmod => {
                let kind = report
                    .launch
                    .chain
                    .fgmod_invocation
                    .unwrap_or(FgmodInvocation::Bare);
                if kind == FgmodInvocation::ExplicitPathRedacted {
                    has_redacted_fgmod = true;
                }
                wrappers.push(WrapperStep::Fgmod(kind));
            }
            Wrapper::Goverlay => {
                has_bgmod = true;
            }
            Wrapper::GsaRun => {
                let id = report
                    .launch
                    .chain
                    .gsa_profile_id
                    .clone()
                    .filter(|id| id != &report.game.key && validate_profile_id(id).is_ok());
                wrappers.push(WrapperStep::GsaRun {
                    profile_id: id,
                    flatpak_bridge: std::path::Path::new("/.flatpak-info").exists(),
                });
            }
            Wrapper::Env => (),
        }
    }
    let mut trailing_args = Vec::new();
    let mut omitted_tampered_trailing = false;
    for arg in &report.launch.chain.trailing_args {
        if trailing_args.len() < 32 && gsa_collect::collection::safe_trailing_arg(arg, true) {
            trailing_args.push(arg.clone());
        } else {
            omitted_tampered_trailing = true;
        }
    }

    let mut changes = Vec::new();
    let mut keep_notes = Vec::new();
    let mut profile_mod_items = Vec::new();
    let mut profile_keep_items = Vec::new();
    for finding in actionable {
        let Some(act) = &finding.action else {
            continue;
        };
        let target = act.target.as_str();
        match act.operation {
            Operation::Set => {
                if target == "steam.wrapper_position" {
                    let tool = steam_wrappers::Edit::from_capture(report, &finding.rule_id)
                        .and_then(|edit| match edit {
                            steam_wrappers::Edit::Place(arg) => Some(arg),
                            steam_wrappers::Edit::Overlay { .. } => None,
                        });
                    if let Some(arg) = tool {
                        let name = match arg.wrapper() {
                            Wrapper::Gamemode => "gamemoderun",
                            Wrapper::Mangohud => "mangohud",
                            Wrapper::Gamescope => "gamescope",
                            _ => "wrapper",
                        };
                        if arg.wrapper() == Wrapper::Gamescope {
                            if !wrappers
                                .iter()
                                .any(|w| matches!(w, WrapperStep::Gamescope { .. }))
                            {
                                wrappers.push(WrapperStep::Gamescope {
                                    flags: Vec::new(),
                                    limits: Vec::new(),
                                    mangoapp: false,
                                });
                            }
                        } else if !wrappers.iter().any(|w| w.is_named(name)) {
                            wrappers.push(WrapperStep::Named(name.into()));
                        }
                        if arg.after_game_command {
                            trailing_args.retain(|t| t != name && t != "--");
                        }
                        changes.push(format!("Move {name} before %command%"));
                    } else if let Some(Value::Tokens(tokens)) = &act.value {
                        for tok in tokens {
                            if is_wrapper_target(tok) && !wrappers.iter().any(|w| w.is_named(tok)) {
                                wrappers.push(WrapperStep::Named(tok.clone()));
                                changes.push(format!("Move {tok} before %command%"));
                            } else if tok == "gamescope"
                                && !wrappers
                                    .iter()
                                    .any(|w| matches!(w, WrapperStep::Gamescope { .. }))
                            {
                                wrappers.push(WrapperStep::Gamescope {
                                    flags: Vec::new(),
                                    limits: Vec::new(),
                                    mangoapp: false,
                                });
                                changes.push("Move gamescope before %command%".into());
                            }
                        }
                    }
                } else if target == "gamescope.overlay" {
                    wrappers.retain(|w| !w.is_named("mangohud"));
                    for w in &mut wrappers {
                        if let WrapperStep::Gamescope { mangoapp, .. } = w {
                            *mangoapp = true;
                        }
                    }
                    changes
                        .push("Replace separate mangohud wrapper with gamescope --mangoapp".into());
                } else if target == "launcher.gamemode" {
                    changes.push("Enable GameMode in launcher settings".into());
                } else if is_wrapper_target(target) {
                    if !wrappers.iter().any(|w| w.is_named(target)) {
                        if matches!(target, "game-performance" | "gamemoderun") {
                            wrappers.insert(0, WrapperStep::Named(target.to_owned()));
                        } else {
                            wrappers.push(WrapperStep::Named(target.to_owned()));
                        }
                    }
                    push_profile_item(
                        &mut profile_mod_items,
                        target,
                        None,
                        ProfileAction::Enable,
                        report,
                    );
                    changes.push(format!("Add {target} wrapper"));
                } else if is_env_target(target)
                    && let Some(val) = act
                        .value
                        .as_ref()
                        .and_then(|v| format_action_value(target, v))
                {
                    let formatted = if matches!(
                        target,
                        "MESA_SHADER_CACHE_DISABLE" | "LIBGL_ALWAYS_SOFTWARE"
                    ) && matches!(act.value, Some(Value::Boolean(false)))
                    {
                        "false".to_owned()
                    } else {
                        val
                    };
                    env.insert(target.to_owned(), formatted.clone());
                    let item_action = if formatted == "0" || formatted == "false" {
                        ProfileAction::Disable
                    } else {
                        ProfileAction::Enable
                    };
                    push_profile_item(
                        &mut profile_mod_items,
                        target,
                        Some(formatted.clone()),
                        item_action,
                        report,
                    );
                    changes.push(format!("Set {target}={formatted}"));
                }
            }
            Operation::RemoveDeclaration => {
                if target == "launcher.gamemode" {
                    changes.push("Disable GameMode in launcher settings".into());
                } else if is_wrapper_target(target) {
                    wrappers.retain(|w| !w.is_named(target));
                    push_profile_item(
                        &mut profile_mod_items,
                        target,
                        None,
                        ProfileAction::Disable,
                        report,
                    );
                    changes.push(format!("Remove {target} wrapper"));
                } else if let Some(Value::Tokens(tokens)) = &act.value {
                    for token in tokens {
                        if is_env_target(token) {
                            env.remove(token);
                            push_profile_item(
                                &mut profile_mod_items,
                                token,
                                None,
                                ProfileAction::Disable,
                                report,
                            );
                            changes.push(format!("Remove {token}"));
                        }
                    }
                } else if is_env_target(target) {
                    env.remove(target);
                    push_profile_item(
                        &mut profile_mod_items,
                        target,
                        None,
                        ProfileAction::Disable,
                        report,
                    );
                    changes.push(format!("Remove {target}"));
                }
            }
            Operation::Keep => {
                if let Some(val) = env.get(target) {
                    push_profile_item(
                        &mut profile_keep_items,
                        target,
                        Some(val.clone()),
                        ProfileAction::Keep,
                        report,
                    );
                    keep_notes.push(format!("Verified baseline: keep {target}={val}"));
                } else if wrappers.iter().any(|w| w.is_named(target)) {
                    push_profile_item(
                        &mut profile_keep_items,
                        target,
                        None,
                        ProfileAction::Keep,
                        report,
                    );
                    keep_notes.push(format!("Verified baseline: keep {target} wrapper"));
                } else if target == "game-performance"
                    && gsa_collect::collection::environment::goverlay_game_performance_enabled(
                        report,
                    )
                {
                    push_profile_item(
                        &mut profile_keep_items,
                        target,
                        None,
                        ProfileAction::Keep,
                        report,
                    );
                    keep_notes.push("Verified baseline: keep game-performance (GOverlay)".into());
                } else if target == "launcher.gamemode" {
                    keep_notes.push(
                        "Verified baseline: keep GameMode enabled in launcher settings".into(),
                    );
                } else if is_env_target(target) || is_wrapper_target(target) {
                    keep_notes.push(format!("Verified baseline: leave {target} unset"));
                }
            }
            Operation::Trial => (),
        }
    }

    let mut wrapper_tokens = Vec::new();
    for step in &wrappers {
        step.emit_tokens(&mut wrapper_tokens);
    }

    let mut seen_changes = std::collections::BTreeSet::new();
    changes.retain(|item| seen_changes.insert(item.clone()));

    let has_modifications = !changes.is_empty();
    let has_concrete_content =
        !env.is_empty() || !wrapper_tokens.is_empty() || !trailing_args.is_empty();
    if !has_modifications && (keep_notes.is_empty() || !has_concrete_content) {
        return None;
    }
    if !has_modifications {
        changes = keep_notes;
    }

    let is_steam = report.integration.launcher == Launcher::Steam;
    if has_redacted_fgmod {
        changes.push(if is_steam {
            "Preserve your existing fgmod wrapper path before %command%".into()
        } else {
            "Preserve your existing fgmod wrapper path".into()
        });
    }
    if has_bgmod {
        changes.push(if is_steam {
            "Preserve your GOverlay bgmod wrapper before %command% or copy [Env] lines into GOverlay"
                .into()
        } else {
            "Preserve your GOverlay bgmod wrapper or copy [Env] lines into GOverlay".into()
        });
    }
    if report
        .assessment
        .advice_context
        .as_ref()
        .is_some_and(|c| c.environment.contains_key("WINEDLLOVERRIDES"))
    {
        changes
            .push("Preserve your existing WINEDLLOVERRIDES declaration in launch options".into());
    }
    if report.launch.chain.omitted_trailing_args || omitted_tampered_trailing {
        changes.push(if is_steam {
            "Preserve your existing game arguments after %command%".into()
        } else {
            "Preserve your existing game arguments".into()
        });
    }
    if omitted_tampered_flags {
        changes.push(
            "Preserve your valid gamescope options (unsupported or private flags omitted)".into(),
        );
    }
    let mut final_seen = std::collections::BTreeSet::new();
    changes.retain(|item| final_seen.insert(item.clone()));

    let env_assignments: Vec<String> = env.iter().map(|(k, v)| format!("{k}={v}")).collect();
    let goverlay_env = (!env_assignments.is_empty()).then(|| env_assignments.join("\n"));

    let shell_env: Vec<String> = env
        .iter()
        .map(|(k, v)| format_shell_assignment(k, v))
        .collect();

    // Build Steam-style launch line only for Steam / Manual launchers.
    let steam_command = if matches!(
        report.integration.launcher,
        Launcher::Steam | Launcher::Manual
    ) && has_concrete_content
    {
        let mut parts = shell_env.clone();
        parts.extend(wrapper_tokens.iter().cloned());
        parts.push("%command%".into());
        parts.extend(trailing_args.iter().cloned());
        Some(parts.join(" "))
    } else {
        None
    };

    let (launcher_label, launcher_command) = match report.integration.launcher {
        Launcher::Steam => (
            steam_command
                .as_ref()
                .map(|_| "Steam Launch Options".to_owned()),
            steam_command.clone(),
        ),
        Launcher::Faugus => {
            if has_concrete_content {
                let mut parts = shell_env;
                parts.extend(wrapper_tokens);
                parts.extend(trailing_args);
                (
                    Some("Faugus Launch Arguments".to_owned()),
                    Some(parts.join(" ")),
                )
            } else {
                (None, None)
            }
        }
        Launcher::Lutris => (
            goverlay_env
                .as_ref()
                .map(|_| "Lutris Environment Variables".to_owned()),
            goverlay_env.clone(),
        ),
        Launcher::Heroic => (
            goverlay_env
                .as_ref()
                .map(|_| "Heroic Environment Variables".to_owned()),
            goverlay_env.clone(),
        ),
        Launcher::Bottles => (
            goverlay_env
                .as_ref()
                .map(|_| "Bottles Environment Variables".to_owned()),
            goverlay_env.clone(),
        ),
        Launcher::Itch | Launcher::Manual => (None, None),
    };

    let mut profile_items = if has_modifications {
        profile_mod_items
    } else {
        profile_keep_items
    };
    profile_items.sort_by(|a, b| (a.scope, a.action, &a.name).cmp(&(b.scope, b.action, &b.name)));

    let gsa_wrapper_active = report.launch.chain.wrappers.contains(&Wrapper::GsaRun);
    let (gsa_setup_label, gsa_setup_command, gsa_setup_note) = gsa_setup_details(report, has_bgmod);

    Some(SuggestedLaunch {
        steam_command,
        goverlay_env,
        profile_items,
        gsa_wrapper_active,
        gsa_setup_label,
        gsa_setup_command,
        gsa_setup_note,
        launcher_label,
        launcher_command,
        changes,
    })
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod m2_tests {
    use super::*;
    use crate::{
        advice,
        collection::{ChainStatus, HostCapabilities, Method, Observation, pacing::Selection},
        model::FactKind,
    };

    #[test]
    fn profile_items_align_strictly_with_tweak_catalog_and_gsa_run() {
        let mut r = gsa_advice::test_fixtures::advice_report_fixture(999_999, false);
        r.launch.chain.status = ChainStatus::Supported;
        r.launch.chain.wrappers = vec![Wrapper::GsaRun];
        r.evidence.observations.push(Observation {
            source: "steam.launch_options".into(),
            method: Method::Configuration,
            kind: FactKind::Configured,
            sha256: Some("0".repeat(64)),
        });
        r.system.host_capabilities = Some(HostCapabilities {
            ntsync_device: true,
            ..Default::default()
        });
        r.runner.capabilities = Some(gsa_collect::collection::RunnerCapabilities {
            script_scanned: true,
            supported_vars: vec!["PROTON_USE_NTSYNC".into()],
        });
        // Non-catalog private-path key VKD3D_SHADER_CACHE_PATH=0 triggers RemoveDeclaration
        // in graphics.vkd3d_shader_cache, and MESA_SHADER_CACHE_DISABLE=true triggers Set(false).
        r.system.gpus = vec![gsa_collect::collection::Gpu {
            vendor: gsa_core::model::GpuVendor::Amd,
            pci_device: "744c".into(),
            name: None,
            driver: Some("amdgpu".into()),
            driver_version: None,
        }];
        graphics_config::record(
            &mut r.configuration.graphics,
            "MESA_SHADER_CACHE_DISABLE",
            "true",
            "steam.launch_options",
            Selection::Configured,
        );
        r.assessment.advice = Some(advice::assess(&r, false).unwrap());

        let built = build(&r).expect("should synthesize launch");
        assert!(built.gsa_wrapper_active);
        assert!(built.profile_items.iter().all(|it| {
            gsa_launch::tweak_catalog::find_spec(&it.name).is_some()
                && it.to_apply_operation().is_some()
        }));

        let mesa_item = built
            .profile_items
            .iter()
            .find(|it| it.name == "MESA_SHADER_CACHE_DISABLE")
            .expect("MESA_SHADER_CACHE_DISABLE profile item");
        assert_eq!(mesa_item.action, ProfileAction::Disable);
        assert_eq!(mesa_item.value.as_deref(), Some("false"));
        assert_eq!(
            mesa_item.to_apply_operation(),
            Some(ApplyOperation::SetEnv {
                key: "MESA_SHADER_CACHE_DISABLE".into(),
                value: "false".into(),
            })
        );

        // Calling push_profile_item with a non-catalog key (e.g. VKD3D_SHADER_CACHE_PATH or mangohud)
        // must be ignored cleanly rather than producing an un-applicable ProfileItem.
        let mut items = Vec::new();
        push_profile_item(
            &mut items,
            "VKD3D_SHADER_CACHE_PATH",
            None,
            ProfileAction::Disable,
            &r,
        );
        push_profile_item(&mut items, "mangohud", None, ProfileAction::Enable, &r);
        assert!(items.is_empty());
    }

    #[test]
    fn format_shell_assignment_quotes_single_quotes_and_metacharacters() {
        assert_eq!(format_shell_assignment("FOO", "bar"), "FOO=bar");
        assert_eq!(
            format_shell_assignment("MANGOHUD_CONFIG", "fps_limit=60,no_display"),
            "MANGOHUD_CONFIG=fps_limit=60,no_display"
        );
        assert_eq!(format_shell_assignment("FOO", ""), "FOO=''");
        assert_eq!(format_shell_assignment("FOO", "a'b"), "FOO='a'\\''b'");
        assert_eq!(
            format_shell_assignment("FOO", "$(whoami); rm -rf /"),
            "FOO='$(whoami); rm -rf /'"
        );
        assert_eq!(
            format_shell_assignment("FOO", "\"quoted\" `cmd` $HOME\nline2"),
            "FOO='\"quoted\" `cmd` $HOME\nline2'"
        );
    }

    #[test]
    fn global_mismatched_mesa_cache_scopes_disable_globally_and_emits_clear_env() {
        let make_report = |source: &'static str| {
            let mut r = gsa_advice::test_fixtures::advice_report_fixture(999_999, false);
            r.launch.chain.status = ChainStatus::Supported;
            r.launch.chain.wrappers = vec![Wrapper::GsaRun];
            r.evidence.observations.push(Observation {
                source: "steam.launch_options".into(),
                method: Method::Configuration,
                kind: FactKind::Configured,
                sha256: Some("0".repeat(64)),
            });
            if source != "steam.launch_options" {
                r.evidence.observations.push(Observation {
                    source: source.into(),
                    method: Method::Configuration,
                    kind: FactKind::Configured,
                    sha256: Some("1".repeat(64)),
                });
            }
            r.system.gpus = vec![gsa_collect::collection::Gpu {
                vendor: gsa_core::model::GpuVendor::Nvidia,
                pci_device: "2684".into(),
                name: None,
                driver: Some("nvidia".into()),
                driver_version: Some("570.124".into()),
            }];
            r.system.host_capabilities = Some(HostCapabilities::default());
            graphics_config::record(
                &mut r.configuration.graphics,
                "MESA_SHADER_CACHE_MAX_SIZE",
                "12G",
                source,
                Selection::Configured,
            );
            r.assessment.advice = Some(advice::assess(&r, false).unwrap());
            r
        };

        // Declared in gsa.global -> GlobalDefault + Disable -> ClearEnv (clean removal from global.json)
        let global_report = make_report("gsa.global");
        let global_built = build(&global_report).expect("global report builds launch");
        let global_item = global_built
            .profile_items
            .iter()
            .find(|it| it.name == "MESA_SHADER_CACHE_MAX_SIZE")
            .expect("MESA_SHADER_CACHE_MAX_SIZE item in global report");
        assert_eq!(global_item.action, ProfileAction::Disable);
        assert_eq!(global_item.scope, ProfileScopeAdvice::GlobalDefault);
        assert_eq!(
            global_item.to_apply_operation(),
            Some(ApplyOperation::ClearEnv {
                key: "MESA_SHADER_CACHE_MAX_SIZE".into(),
            })
        );

        // Declared per-game in steam.launch_options -> PerGameOnly + Disable -> RemoveEnv
        let game_report = make_report("steam.launch_options");
        let game_built = build(&game_report).expect("per-game report builds launch");
        let game_item = game_built
            .profile_items
            .iter()
            .find(|it| it.name == "MESA_SHADER_CACHE_MAX_SIZE")
            .expect("MESA_SHADER_CACHE_MAX_SIZE item in per-game report");
        assert_eq!(game_item.action, ProfileAction::Disable);
        assert_eq!(game_item.scope, ProfileScopeAdvice::PerGameOnly);
        assert_eq!(
            game_item.to_apply_operation(),
            Some(ApplyOperation::RemoveEnv {
                key: "MESA_SHADER_CACHE_MAX_SIZE".into(),
            })
        );
    }
}
