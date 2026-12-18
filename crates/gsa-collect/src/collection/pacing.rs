//! Configured pacing inputs, never an effective FPS or runtime component claim.
mod collect;
mod environment;
mod presets;
use super::CollectionIssue;
#[doc(hidden)]
pub use collect::collect;
#[doc(hidden)]
pub use environment::record;

/// Validate raw `MangoHud.conf` bytes against the bounded MangoHud pacing parser.
#[doc(hidden)]
pub fn validate_mangohud_conf_bytes(bytes: &[u8]) -> Result<(), CollectionIssue> {
    let text = std::str::from_utf8(bytes).map_err(|_| CollectionIssue::UnsupportedFormat)?;
    collect::parse(text, Source::MangoGlobal, None).map(|_| ())
}

/// Returns `true` when `layer` is an editable `MangoHud.conf` or GOverlay `bgmod.conf`
/// layer containing a positive `fps_limit` / `MANGOHUD_FPS_LIMIT` declaration.
pub fn is_cleanup_eligible_layer(layer: &Layer) -> bool {
    if layer.issue.is_some() {
        return false;
    }
    let has_positive_limit = layer.declarations.iter().any(|d| {
        matches!(
            d.option,
            OptionKey::MangoFpsLimit | OptionKey::MangoFpsEnvironment
        ) && matches!(&d.value, Value::Rates(rates) if rates.first().is_some_and(|v| *v > 0.0))
    });
    if !has_positive_limit {
        return false;
    }
    matches!(
        layer.source,
        Source::MangoGlobal
            | Source::MangoExplicit
            | Source::MangoExecutableDirectory
            | Source::MangoApplication
    ) || (layer.origin == Some(Origin::GoverlayConfig)
        && matches!(
            layer.source,
            Source::MangoEnvironment | Source::MangoFpsEnvironment
        ))
}

/// Return distinct cleanup-eligible pacing sources in collection order.
pub fn cleanup_eligible_sources(layers: &[Layer]) -> Vec<Source> {
    let mut out = Vec::new();
    for layer in layers {
        if is_cleanup_eligible_layer(layer) && !out.contains(&layer.source) {
            out.push(layer.source);
        }
    }
    out
}
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

macro_rules! vocabulary {
    ($name:ident, $schema:literal { $($variant:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
        #[cfg_attr(feature = "schema", derive(JsonSchema))]
        #[serde(rename_all = "snake_case")]
        #[cfg_attr(feature = "schema", schemars(rename = $schema))]
        pub enum $name { $($variant),+ }
    };
}
vocabulary!(Source, "PacingSource" {
    MangoEnvironment,
    MangoFpsEnvironment,
    MangoExplicit,
    MangoGlobal,
    MangoSystem,
    MangoApplication,
    MangoExecutableDirectory,
    MangoPresetExplicit,
    MangoPresetCandidate,
    DxvkEnvironment,
    DxvkFpsEnvironment,
    Vkd3dFpsEnvironment,
    DxvkExplicit,
    DxvkInstallationCandidate
});
vocabulary!(Selection, "PacingSelection" {
    Configured,
    Candidate,
    Bypassed,
    Disabled
});
vocabulary!(Origin, "PacingOrigin" {
    SteamLaunchOptions,
    GoverlayConfig,
    GsaGlobal,
    GsaGame,
    FaugusEnvironment,
    FaugusArguments,
    FaugusGlobalSettings,
    FaugusGameSettings,
    LutrisGame,
    LutrisSystem,
    LutrisRunner,
    HeroicGame,
    HeroicGlobal,
    BottlesEnvironment,
    BottlesBottle
});
vocabulary!(Scope, "PacingScope" {
    Global,
    MatchingExecutable,
    OtherExecutable,
    UnknownExecutable
});
vocabulary!(OptionKey, "PacingOptionKey" {
    MangoFpsLimit,
    MangoFpsEnvironment,
    MangoMethod,
    MangoVsync,
    MangoGlVsync,
    MangoPresentMode,
    MangoPreset,
    DxgiMaxFrameRate,
    D3d9MaxFrameRate,
    DxvkMaxFrameRate,
    DxvkFpsEnvironment,
    Vkd3dFpsEnvironment,
    DxgiMaxFrameLatency,
    D3d9MaxFrameLatency,
    DxgiSyncInterval,
    D3d9PresentInterval,
    DxvkLatencySleep,
    DxvkDisableNvLowLatency2
});
vocabulary!(Choice, "PacingChoice" {
    Auto,
    Enabled,
    Disabled,
    Early,
    Late,
    Fifo,
    Relaxed,
    Immediate,
    Mailbox,
    SharedDemandRefresh,
    SharedContinuousRefresh,
    FifoLatestReady
});

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
#[cfg_attr(feature = "schema", schemars(rename = "PacingValue"))]
pub enum Value {
    Rates(Vec<f64>),
    Integers(Vec<i32>),
    Choice(Choice),
    Unknown,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "PacingDeclaration"))]
pub struct Declaration {
    pub option: OptionKey,
    pub value: Value,
    /// Anonymous section number; names and paths never leave collection.
    pub section: u16,
    pub scope: Scope,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "PacingLayer"))]
pub struct Layer {
    pub source: Source,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<Origin>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<Preset>,
    pub selection: Selection,
    pub declarations: Vec<Declaration>,
    pub issue: Option<CollectionIssue>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "MangoPresetContext"))]
pub struct Preset {
    pub number: i32,
    pub inherits_builtin: bool,
}

impl Source {
    pub fn mango(self) -> bool {
        matches!(
            self,
            Self::MangoEnvironment
                | Self::MangoFpsEnvironment
                | Self::MangoExplicit
                | Self::MangoGlobal
                | Self::MangoSystem
                | Self::MangoApplication
                | Self::MangoExecutableDirectory
                | Self::MangoPresetExplicit
                | Self::MangoPresetCandidate
        )
    }
    pub fn preset(self) -> bool {
        matches!(self, Self::MangoPresetExplicit | Self::MangoPresetCandidate)
    }
    fn same_family(self, other: Self) -> bool {
        if self == Self::Vkd3dFpsEnvironment || other == Self::Vkd3dFpsEnvironment {
            self == other
        } else {
            self.mango() == other.mango()
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            Self::MangoEnvironment => "mangohud.environment",
            Self::MangoFpsEnvironment => "mangohud.fps_environment",
            Self::MangoExplicit => "mangohud.explicit_config",
            Self::MangoGlobal => "mangohud.user_candidate",
            Self::MangoSystem => "mangohud.system_candidate",
            Self::MangoApplication => "mangohud.application_candidate",
            Self::MangoExecutableDirectory => "mangohud.executable_directory_candidate",
            Self::MangoPresetExplicit => "mangohud.explicit_presets",
            Self::MangoPresetCandidate => "mangohud.user_presets_candidate",
            Self::DxvkEnvironment => "dxvk.environment",
            Self::DxvkFpsEnvironment => "dxvk.fps_environment",
            Self::Vkd3dFpsEnvironment => "vkd3d.fps_environment",
            Self::DxvkExplicit => "dxvk.explicit_config",
            Self::DxvkInstallationCandidate => "dxvk.installation_candidate",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::MangoEnvironment => "Launcher MANGOHUD_CONFIG",
            Self::MangoFpsEnvironment => "Launcher MANGOHUD_FPS_LIMIT",
            Self::MangoExplicit => "Explicit MangoHud file",
            Self::MangoGlobal => "User MangoHud file",
            Self::MangoSystem => "System MangoHud file",
            Self::MangoApplication => "Per-application MangoHud file",
            Self::MangoExecutableDirectory => "Executable-directory MangoHud file",
            Self::MangoPresetExplicit => "Explicit MangoHud presets file",
            Self::MangoPresetCandidate => "User MangoHud presets file",
            Self::DxvkEnvironment => "Launcher DXVK_CONFIG",
            Self::DxvkFpsEnvironment => "Launcher DXVK_FRAME_RATE",
            Self::Vkd3dFpsEnvironment => "Launcher VKD3D_FRAME_RATE",
            Self::DxvkExplicit => "Explicit DXVK file",
            Self::DxvkInstallationCandidate => "Installation-directory dxvk.conf",
        }
    }
    pub fn reference(self) -> &'static str {
        if self == Self::Vkd3dFpsEnvironment {
            "C022 · VKD3D-Proton frame-rate environment reference\nhttps://github.com/HansKristian-Work/vkd3d-proton/blob/0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506/README.md#frame-rate-limit\nRevision: 0bb64c56c8f0dcc11ecc0f6c56e00e4f7bd8d506"
        } else if self == Self::DxvkFpsEnvironment {
            "C025 / R001 · DXVK 3.0 removed DXVK_FRAME_RATE\nhttps://github.com/doitsujin/dxvk/releases/tag/v3.0\nRevision: 97fe0c66f89d3c8977578e1b500907306d4af536"
        } else if self.mango() {
            "C016 · MangoHud 0.8.4 format reference\nhttps://github.com/flightlessmango/MangoHud/tree/992103e4fb744897826de04ea00a2f71e7018214\nRevision: 992103e4fb744897826de04ea00a2f71e7018214"
        } else {
            "C017 · DXVK 3.1.1 format reference\nhttps://github.com/doitsujin/dxvk/tree/b1a1c99ab52b687cf950d62c88bc2fa316b41663\nRevision: b1a1c99ab52b687cf950d62c88bc2fa316b41663"
        }
    }
}
impl Selection {
    pub fn label(self) -> &'static str {
        match self {
            Self::Configured => "configured source",
            Self::Candidate => "candidate; selection unverified",
            Self::Bypassed => "bypassed by MANGOHUD_CONFIG; file not read",
            Self::Disabled => "saved only; GOverlay Tweaks is off",
        }
    }
}
impl OptionKey {
    pub fn key(self) -> &'static str {
        match self {
            Self::MangoFpsLimit => "fps_limit",
            Self::MangoFpsEnvironment => "MANGOHUD_FPS_LIMIT",
            Self::MangoMethod => "fps_limit_method",
            Self::MangoVsync => "vsync",
            Self::MangoGlVsync => "gl_vsync",
            Self::MangoPresentMode => "vulkan_present_mode",
            Self::MangoPreset => "preset",
            Self::DxgiMaxFrameRate => "dxgi.maxFrameRate",
            Self::D3d9MaxFrameRate => "d3d9.maxFrameRate",
            Self::DxvkMaxFrameRate => "dxvk.maxFrameRate",
            Self::DxvkFpsEnvironment => "DXVK_FRAME_RATE",
            Self::Vkd3dFpsEnvironment => "VKD3D_FRAME_RATE",
            Self::DxgiMaxFrameLatency => "dxgi.maxFrameLatency",
            Self::D3d9MaxFrameLatency => "d3d9.maxFrameLatency",
            Self::DxgiSyncInterval => "dxgi.syncInterval",
            Self::D3d9PresentInterval => "d3d9.presentInterval",
            Self::DxvkLatencySleep => "dxvk.latencySleep",
            Self::DxvkDisableNvLowLatency2 => "dxvk.disableNvLowLatency2",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::MangoFpsLimit => "MangoHud · Frame-limit choices",
            Self::MangoFpsEnvironment => "MangoHud · Initial cap override",
            Self::MangoMethod => "MangoHud · Limiter timing",
            Self::MangoVsync => "MangoHud · Vulkan vertical sync",
            Self::MangoGlVsync => "MangoHud · OpenGL vertical sync",
            Self::MangoPresentMode => "MangoHud · Vulkan present mode",
            Self::MangoPreset => "MangoHud · Preset choices",
            Self::DxgiMaxFrameRate => "DXVK · DXGI frame limit",
            Self::D3d9MaxFrameRate => "DXVK · D3D9 frame limit",
            Self::DxvkMaxFrameRate => "DXVK · General frame limit",
            Self::DxvkFpsEnvironment => "DXVK_FRAME_RATE · Legacy frame limit",
            Self::Vkd3dFpsEnvironment => "VKD3D_FRAME_RATE · DirectX 12 frame limit",
            Self::DxgiMaxFrameLatency => "DXVK · DXGI frame latency",
            Self::D3d9MaxFrameLatency => "DXVK · D3D9 frame latency",
            Self::DxgiSyncInterval => "DXVK · DXGI sync interval",
            Self::D3d9PresentInterval => "DXVK · D3D9 present interval",
            Self::DxvkLatencySleep => "DXVK · Latency sleep",
            Self::DxvkDisableNvLowLatency2 => "DXVK · Disable NVIDIA low latency 2",
        }
    }
    pub fn display(self, value: &Value) -> String {
        match value {
            Value::Unknown => "Unknown value".into(),
            Value::Choice(choice) => match choice {
                Choice::Auto => "Auto",
                Choice::Enabled => "Enabled",
                Choice::Disabled => "Disabled",
                Choice::Early => "Early",
                Choice::Late => "Late",
                Choice::Fifo => "FIFO",
                Choice::Relaxed => "Relaxed FIFO",
                Choice::Immediate => "Immediate",
                Choice::Mailbox => "Mailbox",
                Choice::SharedDemandRefresh => "Shared demand refresh",
                Choice::SharedContinuousRefresh => "Shared continuous refresh",
                Choice::FifoLatestReady => "FIFO latest ready",
            }
            .into(),
            Value::Integers(values) => values
                .iter()
                .take(32)
                .map(i32::to_string)
                .collect::<Vec<_>>()
                .join(" / "),
            Value::Rates(values) => values
                .iter()
                .take(32)
                .map(|n| {
                    if !n.is_finite() || n.abs() > 65536.0 {
                        return "Unknown value".into();
                    }
                    if self == Self::DxvkFpsEnvironment {
                        format!("{n} · legacy setting")
                    } else if matches!(
                        self,
                        Self::MangoFpsLimit | Self::MangoFpsEnvironment | Self::Vkd3dFpsEnvironment
                    ) {
                        if *n == 0.0 {
                            if self == Self::Vkd3dFpsEnvironment {
                                "No cap from this limiter (0)"
                            } else {
                                "Unlimited"
                            }
                            .into()
                        } else {
                            format!("{n} FPS")
                        }
                    } else if *n == 0.0 {
                        "Default (0)".into()
                    } else if *n == -1.0 {
                        "Disabled (-1)".into()
                    } else if *n < 0.0 {
                        format!("{} FPS · conditional", -n)
                    } else {
                        format!("{n} FPS")
                    }
                })
                .collect::<Vec<_>>()
                .join(" / "),
        }
    }
}

/// Shared CLI/desktop projection. Precedence describes declarations, not runtime use.
pub struct Setting {
    pub option: OptionKey,
    pub current: String,
    pub uncertain: bool,
    /// Resolved declaration only. It still does not establish runtime participation.
    pub resolved: Option<Value>,
    /// Sanitized single numeric declaration, including candidate/saved-only values.
    /// This is a displayed assignment, not proof that the declaration is selected.
    pub literal: Option<String>,
    pub origin: Option<Origin>,
    pub note: Option<&'static str>,
    pub facts: Vec<String>,
}
pub fn settings(layers: &[Layer]) -> Vec<Setting> {
    let keys: BTreeSet<_> = layers
        .iter()
        .flat_map(|l| &l.declarations)
        .map(|d| d.option)
        .collect();
    keys.into_iter()
        .map(|option| setting(option, layers))
        .collect()
}

fn setting(option: OptionKey, layers: &[Layer]) -> Setting {
    if matches!(
        option,
        OptionKey::DxvkFpsEnvironment | OptionKey::Vkd3dFpsEnvironment
    ) {
        return environment::setting(option, layers);
    }
    let entries: Vec<_> = layers
        .iter()
        .flat_map(|l| {
            l.declarations
                .iter()
                .filter(move |d| d.option == option)
                .map(move |d| (l, d))
        })
        .collect();
    let relevant: Vec<_> = entries
        .iter()
        .copied()
        .filter(|(l, d)| {
            !matches!(l.selection, Selection::Bypassed | Selection::Disabled)
                && l.issue.is_none()
                && !l.source.preset()
                && l.preset.is_none()
                && d.scope != Scope::OtherExecutable
        })
        .collect();
    // Environment starts with global scope and follows the file in both researched formats.
    let mut environment_values = relevant.iter().filter(|(l, d)| {
        matches!(
            l.source,
            Source::MangoEnvironment | Source::MangoFpsEnvironment | Source::DxvkEnvironment
        ) && d.scope != Scope::UnknownExecutable
    });
    // MangoHud initializes its preset list from the first inline preset option.
    // Other supported keys use the final declaration in the applicable layer.
    let environment = if option == OptionKey::MangoPreset {
        environment_values.next()
    } else {
        environment_values.next_back()
    };
    let selected = environment.copied().or_else(|| relevant.last().copied());
    let unresolved_section = relevant.iter().any(|(l, d)| {
        d.scope == Scope::UnknownExecutable && environment.is_none_or(|(e, _)| l.source == e.source)
    });
    let candidate_sources: BTreeSet<_> = relevant.iter().map(|(l, _)| l.source).collect();
    let unresolved_environment = entries.iter().any(|(l, _)| l.issue.is_some())
        || layers.iter().any(|l| {
            l.issue.is_some()
                && matches!(l.source, Source::MangoEnvironment | Source::DxvkEnvironment)
                && entries
                    .first()
                    .is_some_and(|(e, _)| e.source.same_family(l.source))
        });
    let (current, uncertain) = if unresolved_environment {
        ("Configuration unresolved".into(), true)
    } else if unresolved_section {
        ("Executable section unresolved".into(), true)
    } else if let Some((layer, declaration)) = selected {
        if environment.is_none() && candidate_sources.len() > 1 {
            ("Multiple candidate values".into(), true)
        } else {
            let candidate = layer.selection == Selection::Candidate;
            (
                format!(
                    "{}{}",
                    option.display(&declaration.value),
                    if candidate { " · candidate" } else { "" }
                ),
                candidate || declaration.value == Value::Unknown,
            )
        }
    } else {
        (
            if entries.iter().any(|(l, _)| l.source.preset()) {
                "Preset choices only"
            } else {
                "No applicable value collected"
            }
            .into(),
            true,
        )
    };
    let mut facts = vec![format!("Option: {}", option.key()), format!("Configured: {current}"), "Declarations below are in collection order; later declarations override earlier ones only within the same applicable source/section. No FPS measurement or active limiter is inferred.".into()];
    for (layer, declaration) in entries {
        facts.push(format!(
            "{} · {} · {}: {}",
            layer.source.label(),
            layer.selection.label(),
            layer.preset.as_ref().map_or_else(
                || format!("section {} ({:?})", declaration.section, declaration.scope),
                |preset| format!(
                    "preset {}{}",
                    preset.number,
                    if preset.inherits_builtin {
                        " + built-in inheritance"
                    } else {
                        ""
                    }
                )
            ),
            option.display(&declaration.value)
        ));
    }
    for layer in layers
        .iter()
        .filter(|l| selected.is_some_and(|(s, _)| s.source.same_family(l.source)))
    {
        if layer.selection == Selection::Bypassed {
            facts.push(format!(
                "{}: {}",
                layer.source.label(),
                layer.selection.label()
            ));
        }
        if let Some(issue) = layer.issue {
            let preset = layer
                .preset
                .as_ref()
                .map_or_else(String::new, |p| format!(" · preset {}", p.number));
            facts.push(format!("{}{preset}: {:?}", layer.source.label(), issue));
        }
    }
    if let Some((layer, _)) = selected {
        facts.push(layer.source.reference().into());
        facts.push(if layer.source.mango() {
                "FPS and preset lists are selectable; the active choice, inherited environment, installed MangoHud version and runtime participation are not collected. Custom preset declarations are candidates; main configuration and environment can override them. Built-in inheritance is not evaluated. MANGOHUD_FPS_LIMIT prepends an initial choice in the referenced version. Unlimited disables only this limiter. Mangoapp has a separate process environment that is not resolved."
            } else {
                "DXVK_CONFIG overrides matching file keys. Default dxvk.conf is relative to the game's actual working directory; an installation-directory file is only a candidate. Executable section names are private. Renderer, installed DXVK version, built-in app profiles and runtime participation are not established; these settings do not describe VKD3D/D3D12."
            }.into());
    }
    if environment.is_some() {
        facts.push("Launcher environment supplies the shown declaration after file configuration. Uncollected inherited environment and runtime changes may still affect it.".into());
    }
    if option == OptionKey::MangoPreset && environment.is_some() {
        facts.push("MANGOHUD_CONFIG uses its first preset declaration in the referenced version. Later inline preset declarations are retained here but do not replace that list. Custom preset declarations are shown separately; the active preset remains unknown.".into());
    }
    if layers.iter().any(|l| l.source.preset()) {
        facts.push("Custom preset values are selectable candidates, never an effective cap. Main-file and inline settings may override them. Missing custom sections can fall back to built-in presets; missing or unreadable files are not evidence that MangoHud is broken. C016 preset format and precedence: https://github.com/flightlessmango/MangoHud/blob/992103e4fb744897826de04ea00a2f71e7018214/src/overlay_params.cpp".into());
    }
    if matches!(option, OptionKey::MangoVsync | OptionKey::MangoPresentMode) {
        facts.push("In the referenced MangoHud version, vulkan_present_mode takes precedence over vsync when configured. This does not establish the application's graphics API.".into());
    }
    let displayed = (!unresolved_environment
        && !unresolved_section
        && (environment.is_some() || candidate_sources.len() == 1))
        .then_some(selected)
        .flatten();
    let literal = displayed.and_then(|(_, declaration)| match &declaration.value {
        Value::Rates(rates)
            if rates.len() == 1 && rates[0].is_finite() && rates[0].abs() <= 65536.0 =>
        {
            Some(rates[0].to_string())
        }
        _ => None,
    });
    Setting {
        option,
        current,
        uncertain,
        literal,
        origin: None,
        note: displayed
            .filter(|(layer, _)| layer.selection == Selection::Candidate)
            .map(|_| "Saved value · use unverified"),
        resolved: if uncertain {
            None
        } else {
            selected.map(|(_, d)| d.value.clone())
        },
        facts,
    }
}

/// Format active `DXVK_CONFIG` environment declarations from collected pacing layers as
/// `key=value` tokens. Returns `None` if an active `DXVK_CONFIG` layer had a collection issue.
pub fn active_dxvk_env_tokens(layers: &[Layer]) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    for layer in layers {
        if layer.source != Source::DxvkEnvironment || layer.selection != Selection::Configured {
            continue;
        }
        if layer.issue.is_some() {
            return None;
        }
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
                Value::Rates(rates) if !rates.is_empty() => rates
                    .iter()
                    .map(|r| {
                        if (r.fract()).abs() < f64::EPSILON {
                            format!("{}", *r as i64)
                        } else {
                            r.to_string()
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(","),
                Value::Integers(ints) if !ints.is_empty() => ints
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join(","),
                Value::Choice(c) => match c {
                    Choice::Auto => "auto",
                    Choice::Enabled => "true",
                    Choice::Disabled => "false",
                    Choice::Early => "early",
                    Choice::Late => "late",
                    Choice::Fifo => "fifo",
                    Choice::Relaxed => "fifo_relaxed",
                    Choice::Immediate => "immediate",
                    Choice::Mailbox => "mailbox",
                    Choice::SharedDemandRefresh => "shared_demand_refresh",
                    Choice::SharedContinuousRefresh => "shared_continuous_refresh",
                    Choice::FifoLatestReady => "fifo_latest_ready",
                }
                .into(),
                _ => continue,
            };
            tokens.push(format!("{key}={val}"));
        }
    }
    Some(tokens)
}

/// Returns `true` when the effective configured DXVK pacing declaration disables VSync
/// (`dxgi.syncInterval=0` or `d3d9.presentInterval=0`) via `DXVK_CONFIG` or an explicit `dxvk.conf`.
pub fn dxvk_sync_interval_disabled(layers: &[Layer]) -> bool {
    let mut dxgi_sync: Option<&Value> = None;
    let mut d3d9_sync: Option<&Value> = None;
    for layer in layers {
        if !matches!(layer.source, Source::DxvkEnvironment | Source::DxvkExplicit)
            || layer.selection != Selection::Configured
            || layer.issue.is_some()
        {
            continue;
        }
        for decl in &layer.declarations {
            match decl.option {
                OptionKey::DxgiSyncInterval => dxgi_sync = Some(&decl.value),
                OptionKey::D3d9PresentInterval => d3d9_sync = Some(&decl.value),
                _ => (),
            }
        }
    }
    matches!(dxgi_sync, Some(Value::Integers(v)) if v.as_slice() == [0])
        || (dxgi_sync.is_none()
            && matches!(d3d9_sync, Some(Value::Integers(v)) if v.as_slice() == [0]))
}

/// Effective Vulkan FIFO (VSync) override declared by configured MangoHud layers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MangoFifoEffect {
    ForcesFifo,
    AvoidsFifo,
}

/// Evaluates whether configured MangoHud layers override Vulkan swapchain presentation to force
/// or avoid `VK_PRESENT_MODE_FIFO_KHR`. Per MangoHud's documented precedence,
/// `vulkan_present_mode` overrides `vsync` (`0`=adaptive/relaxed, `1`=off/immediate,
/// `2`=mailbox, `3`=on/FIFO, `-1`=application default).
pub fn mango_vulkan_fifo_effect(layers: &[Layer]) -> Option<MangoFifoEffect> {
    let mut present_mode: Option<Choice> = None;
    let mut vsync: Option<i32> = None;
    for layer in layers {
        if !layer.source.mango()
            || layer.source.preset()
            || layer.selection != Selection::Configured
            || layer.issue.is_some()
        {
            continue;
        }
        for decl in &layer.declarations {
            match (decl.option, &decl.value) {
                (OptionKey::MangoPresentMode, Value::Choice(choice)) => {
                    present_mode = Some(*choice);
                }
                (OptionKey::MangoVsync, Value::Integers(v)) if v.len() == 1 => {
                    vsync = Some(v[0]);
                }
                _ => (),
            }
        }
    }
    if let Some(choice) = present_mode {
        return match choice {
            Choice::Fifo => Some(MangoFifoEffect::ForcesFifo),
            Choice::Immediate
            | Choice::Mailbox
            | Choice::Relaxed
            | Choice::FifoLatestReady
            | Choice::SharedDemandRefresh
            | Choice::SharedContinuousRefresh => Some(MangoFifoEffect::AvoidsFifo),
            _ => None,
        };
    }
    match vsync {
        Some(3) => Some(MangoFifoEffect::ForcesFifo),
        Some(0..=2) => Some(MangoFifoEffect::AvoidsFifo),
        _ => None,
    }
}

#[cfg(test)]
mod cleanup_eligibility_tests {
    use super::*;

    fn layer_with(source: Source, origin: Option<Origin>, option: OptionKey, rate: f64) -> Layer {
        Layer {
            source,
            origin,
            preset: None,
            selection: Selection::Candidate,
            declarations: vec![Declaration {
                option,
                value: Value::Rates(vec![rate]),
                section: 0,
                scope: Scope::Global,
            }],
            issue: None,
        }
    }

    #[test]
    fn identifies_cleanup_eligible_mangohud_and_goverlay_layers() {
        let layers = vec![
            layer_with(Source::MangoGlobal, None, OptionKey::MangoFpsLimit, 60.0),
            layer_with(Source::MangoSystem, None, OptionKey::MangoFpsLimit, 60.0),
            layer_with(Source::MangoGlobal, None, OptionKey::MangoFpsLimit, 0.0),
            layer_with(
                Source::MangoEnvironment,
                Some(Origin::GoverlayConfig),
                OptionKey::MangoFpsLimit,
                120.0,
            ),
            layer_with(
                Source::MangoFpsEnvironment,
                Some(Origin::SteamLaunchOptions),
                OptionKey::MangoFpsEnvironment,
                90.0,
            ),
        ];
        assert!(is_cleanup_eligible_layer(&layers[0]));
        assert!(!is_cleanup_eligible_layer(&layers[1]));
        assert!(!is_cleanup_eligible_layer(&layers[2]));
        assert!(is_cleanup_eligible_layer(&layers[3]));
        assert!(!is_cleanup_eligible_layer(&layers[4]));
        assert_eq!(
            cleanup_eligible_sources(&layers),
            vec![Source::MangoGlobal, Source::MangoEnvironment]
        );
    }
}
