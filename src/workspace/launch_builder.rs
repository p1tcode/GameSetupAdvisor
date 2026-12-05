//! Synthesizes actionable per-game advice into ready-to-copy Steam Launch Options,
//! launcher-specific commands/variables, and GOverlay `[Env]` snippets using only
//! allowlisted keys and literal values.
use super::finalizable;
use crate::{
    advice::{Operation, Value, steam_wrappers},
    collection::{
        AutomaticReport, FgmodInvocation, Launcher, NvapiValue, Wrapper, graphics_config, pacing,
        proton_config,
    },
};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GoverlayScopeAdvice {
    /// Good baseline for most games on this PC — set once in GOverlay's Global profile
    /// and disable per game only for exceptions.
    GlobalDefault,
    /// Specific to this game's API, binary, anti-cheat, or current override —
    /// configure in this game's Per-Game profile only.
    PerGameOnly,
}

impl GoverlayScopeAdvice {
    pub const fn label(self) -> &'static str {
        match self {
            Self::GlobalDefault => "All games (global)",
            Self::PerGameOnly => "This game only",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GoverlayAction {
    Enable,
    Disable,
    Keep,
}

impl GoverlayAction {
    pub const fn toggle_verb(self) -> &'static str {
        match self {
            Self::Enable => "Turn on",
            Self::Disable => "Turn off",
            Self::Keep => "Keep on",
        }
    }

    pub const fn variable_verb(self) -> &'static str {
        match self {
            Self::Enable => "Add",
            Self::Disable => "Remove",
            Self::Keep => "Keep",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GoverlayControlKind {
    /// Built-in switch in GOverlay's UI — flip the toggle instead of typing a custom variable.
    PremadeToggle { location: &'static str },
    /// No built-in switch in GOverlay — add one by one as a custom environment variable.
    CustomVariable,
}

impl GoverlayControlKind {
    pub const fn is_premade(self) -> bool {
        matches!(self, Self::PremadeToggle { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GoverlayItem {
    /// Environment variable name or wrapper command (e.g. `PROTON_USE_NTSYNC` or `game-performance`).
    pub name: String,
    /// Literal value for env vars (e.g. `1`, `descriptor_heap`), or `None` for wrapper/removal.
    pub value: Option<String>,
    /// Whether GOverlay exposes a built-in toggle or requires adding a custom variable manually.
    pub control: GoverlayControlKind,
    /// Programmatic recommendation: set globally for most games vs only for this game.
    pub scope: GoverlayScopeAdvice,
    /// Enable, Disable/Remove, or Keep.
    pub action: GoverlayAction,
    /// Short, plain-language explanation of the scope decision.
    pub scope_reason: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SuggestedLaunch {
    /// Complete copy-ready Steam launch options line (env assignments + wrappers + `%command%`).
    pub steam_command: Option<String>,
    /// Copy-ready `[Env]` key=value lines for GOverlay `bgmod.conf`, Lutris, or Heroic.
    pub goverlay_env: Option<String>,
    /// Structured GOverlay setup items split by Global vs Per-game scope and built-in toggle vs custom variable.
    pub goverlay_items: Vec<GoverlayItem>,
    /// Launcher-specific heading when formatting launcher-scoped output.
    pub launcher_label: Option<String>,
    /// Copy-ready command/arguments/environment snippet tailored to the game's launcher.
    pub launcher_command: Option<String>,
    /// Concise summary bullets describing each change applied to produce the snippet.
    pub changes: Vec<String>,
}

/// Classify whether GOverlay exposes a built-in UI toggle for `name` (and optional `value`)
/// or whether the user must add it one-by-one as a custom environment variable.
pub fn goverlay_control_kind(name: &str, value: Option<&str>) -> GoverlayControlKind {
    match name {
        "game-performance" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Performance → game-performance",
        },
        "gamemoderun" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Performance → GameMode",
        },
        "mangohud" => GoverlayControlKind::PremadeToggle {
            location: "MangoHud → Enabled",
        },
        "PROTON_USE_NTSYNC" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Proton → NTSync",
        },
        "PROTON_ENABLE_WAYLAND" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Proton → Wayland",
        },
        "PROTON_ENABLE_HDR" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Proton → HDR",
        },
        "PROTON_USE_WOW64" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Proton → WoW64",
        },
        "PROTON_FORCE_LARGE_ADDRESS_AWARE" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Proton → Large Address Aware",
        },
        "PROTON_LOCAL_SHADER_CACHE" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Proton → Local Shader Cache",
        },
        "PROTON_DLSS_UPGRADE" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Upscaling → DLSS Upgrade",
        },
        "PROTON_FSR4_UPGRADE" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Upscaling → FSR4 Upgrade",
        },
        "PROTON_XESS_UPGRADE" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Upscaling → XeSS Upgrade",
        },
        "PROTON_VKD3D_LOWLATENCY" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Low Latency → VKD3D Low Latency",
        },
        "VKD3D_CONFIG" if value == Some("descriptor_heap") => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Experimental → VKD3D Descriptor Heap",
        },
        "PROTON_ENABLE_NVAPI" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → NVIDIA → NVAPI",
        },
        "PROTON_DISABLE_NVAPI" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → NVIDIA → Disable NVAPI",
        },
        "PROTON_HIDE_NVIDIA_GPU" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → NVIDIA → Hide NVIDIA GPU",
        },
        "PROTON_USE_WINED3D" => GoverlayControlKind::PremadeToggle {
            location: "Tweaks → Renderer → WineD3D",
        },
        _ => GoverlayControlKind::CustomVariable,
    }
}

/// Programmatically decide whether an item belongs in GOverlay's Global profile (recommended for
/// most games on this system, disabled per game on exceptions) or in this game's Per-Game profile.
pub fn classify_goverlay_scope(
    name: &str,
    action: GoverlayAction,
    report: &AutomaticReport,
) -> (GoverlayScopeAdvice, &'static str) {
    let has_anticheat = !report.anti_cheat_hints.is_empty();
    if action == GoverlayAction::Disable {
        if has_anticheat
            && matches!(
                name,
                "PROTON_DLSS_UPGRADE"
                    | "PROTON_FSR4_UPGRADE"
                    | "PROTON_XESS_UPGRADE"
                    | "PROTON_ENABLE_NVAPI"
            )
        {
            return (
                GoverlayScopeAdvice::PerGameOnly,
                "Anti-cheat hints detected — turn off for this game only",
            );
        }
        return (
            GoverlayScopeAdvice::PerGameOnly,
            "Removes or disables an override specific to this game",
        );
    }

    match name {
        "PROTON_USE_NTSYNC" => (
            GoverlayScopeAdvice::GlobalDefault,
            "Host kernel supports NTSync — good default for most Proton games; turn off per game if needed",
        ),
        "PROTON_ENABLE_WAYLAND" => (
            GoverlayScopeAdvice::GlobalDefault,
            "Wayland session default — disable per game only if a title has cursor or focus quirks",
        ),
        "PROTON_LOCAL_SHADER_CACHE" => (
            GoverlayScopeAdvice::GlobalDefault,
            "Safe default for most Proton games to isolate per-game shader caches",
        ),
        "PROTON_USE_PIPEWIRE" => (
            GoverlayScopeAdvice::GlobalDefault,
            "Host uses PipeWire — good default for most Proton games; turn off per game if a title has audio quirks",
        ),
        "__GL_SHADER_DISK_CACHE_SKIP_CLEANUP" | "__GL_SHADER_DISK_CACHE_SIZE" => (
            GoverlayScopeAdvice::GlobalDefault,
            "NVIDIA driver shader cache baseline — helps most games on this GPU",
        ),
        "MESA_SHADER_CACHE_MAX_SIZE" => (
            GoverlayScopeAdvice::GlobalDefault,
            "Mesa shader cache baseline — helps most games on this GPU",
        ),
        "AMD_VULKAN_ICD" => (
            GoverlayScopeAdvice::GlobalDefault,
            "Host AMD Vulkan driver default — applies cleanly across games",
        ),
        "game-performance" | "gamemoderun" => (
            GoverlayScopeAdvice::GlobalDefault,
            "Good performance default for most games — turn off per game if another controller manages it",
        ),
        "PROTON_DLSS_UPGRADE" | "PROTON_FSR4_UPGRADE" | "PROTON_XESS_UPGRADE" => {
            if has_anticheat {
                (
                    GoverlayScopeAdvice::PerGameOnly,
                    "Anti-cheat hints detected — configure per game only after checking compatibility",
                )
            } else {
                (
                    GoverlayScopeAdvice::GlobalDefault,
                    "Good default for single-player games — turn off per game for strict anti-cheat titles",
                )
            }
        }
        "VKD3D_CONFIG" => (
            GoverlayScopeAdvice::PerGameOnly,
            "Specific to Direct3D 12 games on compatible VKD3D and Vulkan driver combinations",
        ),
        "PROTON_USE_WOW64" | "PROTON_FORCE_LARGE_ADDRESS_AWARE" => (
            GoverlayScopeAdvice::PerGameOnly,
            "Specific to 32-bit Windows game executables",
        ),
        "PROTON_DXVK_D3D8" => (
            GoverlayScopeAdvice::PerGameOnly,
            "Specific to legacy Direct3D 8 games",
        ),
        "PROTON_ENABLE_HDR" => (
            GoverlayScopeAdvice::PerGameOnly,
            "Enable per game only on titles that support HDR output",
        ),
        "PROTON_VKD3D_LOWLATENCY" | "VKD3D_LOW_LATENCY_OFFSET" => (
            GoverlayScopeAdvice::PerGameOnly,
            "Per-game latency tuning — can conflict with frame generation on some titles",
        ),
        "MANGOHUD_CONFIG" | "MANGOHUD_FPS_LIMIT" | "DXVK_CONFIG" => (
            GoverlayScopeAdvice::PerGameOnly,
            "Per-game frame pacing and display limit",
        ),
        _ => (
            GoverlayScopeAdvice::PerGameOnly,
            "Specific to this game's compatibility or launch configuration",
        ),
    }
}

fn push_goverlay_item(
    items: &mut Vec<GoverlayItem>,
    name: &str,
    value: Option<String>,
    action: GoverlayAction,
    report: &AutomaticReport,
) {
    if items
        .iter()
        .any(|it| it.name == name && it.action == action)
    {
        return;
    }
    let control = goverlay_control_kind(name, value.as_deref());
    let (scope, scope_reason) = classify_goverlay_scope(name, action, report);
    items.push(GoverlayItem {
        name: name.to_owned(),
        value,
        control,
        scope,
        action,
        scope_reason,
    });
}

fn format_action_value(target: &str, value: &Value) -> Option<String> {
    match value {
        Value::Boolean(b) => Some(if *b { "1" } else { "0" }.to_owned()),
        Value::Integer(n) => Some(n.to_string()),
        Value::Tokens(tokens) if !tokens.is_empty() => {
            if target == "VKD3D_CONFIG" && tokens.iter().all(|t| graphics_config::is_vkd3d_token(t))
            {
                Some(tokens.join(","))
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
        || crate::advice::is_key(name)
}

fn is_wrapper_target(name: &str) -> bool {
    matches!(name, "game-performance" | "gamemoderun" | "mangohud")
}

fn format_shell_assignment(key: &str, value: &str) -> String {
    if value.contains(['*', '?', '!', ';', ' ']) {
        format!("{key}='{value}'")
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
    for layer in &report.pacing {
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
    let advice = report.advice.as_ref()?;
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
    for (key, decl) in &report.nvapi.declarations {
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
    if let Some(ctx) = &report.advice_context {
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
    for (idx, wrapper) in report.launch_chain.wrappers.iter().enumerate() {
        match wrapper {
            Wrapper::GamePerformance => {
                wrappers.push(WrapperStep::Named("game-performance".into()))
            }
            Wrapper::Gamemode => wrappers.push(WrapperStep::Named("gamemoderun".into())),
            Wrapper::Mangohud => wrappers.push(WrapperStep::Named("mangohud".into())),
            Wrapper::DlssSwapper => wrappers.push(WrapperStep::Named("dlss-swapper".into())),
            Wrapper::Gamescope => {
                if let Some(inv) = report
                    .launch_chain
                    .gamescope
                    .iter()
                    .find(|g| g.wrapper_index == idx)
                {
                    let (flags, dropped) = crate::collection::safe_gamescope_flags(&inv.flags);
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
                    .launch_chain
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
            Wrapper::Env => (),
        }
    }
    let mut trailing_args = Vec::new();
    let mut omitted_tampered_trailing = false;
    for arg in &report.launch_chain.trailing_args {
        if trailing_args.len() < 32 && crate::collection::safe_trailing_arg(arg, true) {
            trailing_args.push(arg.clone());
        } else {
            omitted_tampered_trailing = true;
        }
    }

    let mut changes = Vec::new();
    let mut keep_notes = Vec::new();
    let mut goverlay_mod_items = Vec::new();
    let mut goverlay_keep_items = Vec::new();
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
                    push_goverlay_item(
                        &mut goverlay_mod_items,
                        target,
                        None,
                        GoverlayAction::Enable,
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
                    let gov_action = if formatted == "0"
                        && goverlay_control_kind(target, Some(&formatted)).is_premade()
                    {
                        GoverlayAction::Disable
                    } else {
                        GoverlayAction::Enable
                    };
                    push_goverlay_item(
                        &mut goverlay_mod_items,
                        target,
                        Some(formatted.clone()),
                        gov_action,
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
                    push_goverlay_item(
                        &mut goverlay_mod_items,
                        target,
                        None,
                        GoverlayAction::Disable,
                        report,
                    );
                    changes.push(format!("Remove {target} wrapper"));
                } else if let Some(Value::Tokens(tokens)) = &act.value {
                    for token in tokens {
                        if is_env_target(token) {
                            env.remove(token);
                            push_goverlay_item(
                                &mut goverlay_mod_items,
                                token,
                                None,
                                GoverlayAction::Disable,
                                report,
                            );
                            changes.push(format!("Remove {token}"));
                        }
                    }
                } else if is_env_target(target) {
                    env.remove(target);
                    push_goverlay_item(
                        &mut goverlay_mod_items,
                        target,
                        None,
                        GoverlayAction::Disable,
                        report,
                    );
                    changes.push(format!("Remove {target}"));
                }
            }
            Operation::Keep => {
                if let Some(val) = env.get(target) {
                    push_goverlay_item(
                        &mut goverlay_keep_items,
                        target,
                        Some(val.clone()),
                        GoverlayAction::Keep,
                        report,
                    );
                    keep_notes.push(format!("Verified baseline: keep {target}={val}"));
                } else if wrappers.iter().any(|w| w.is_named(target)) {
                    push_goverlay_item(
                        &mut goverlay_keep_items,
                        target,
                        None,
                        GoverlayAction::Keep,
                        report,
                    );
                    keep_notes.push(format!("Verified baseline: keep {target} wrapper"));
                } else if target == "game-performance"
                    && crate::collection::environment::goverlay_game_performance_enabled(report)
                {
                    push_goverlay_item(
                        &mut goverlay_keep_items,
                        target,
                        None,
                        GoverlayAction::Keep,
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
        .advice_context
        .as_ref()
        .is_some_and(|c| c.environment.contains_key("WINEDLLOVERRIDES"))
    {
        changes
            .push("Preserve your existing WINEDLLOVERRIDES declaration in launch options".into());
    }
    if report.launch_chain.omitted_trailing_args || omitted_tampered_trailing {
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
        Launcher::Manual => (None, None),
    };

    let mut goverlay_items = if has_modifications {
        goverlay_mod_items
    } else {
        goverlay_keep_items
    };
    goverlay_items.sort_by(|a, b| {
        (a.scope, !a.control.is_premade(), a.action, &a.name).cmp(&(
            b.scope,
            !b.control.is_premade(),
            b.action,
            &b.name,
        ))
    });

    Some(SuggestedLaunch {
        steam_command,
        goverlay_env,
        goverlay_items,
        launcher_label,
        launcher_command,
        changes,
    })
}

#[cfg(test)]
mod tests;
