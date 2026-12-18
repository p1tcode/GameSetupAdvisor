//! Ordered, allowlisted configuration declarations; never proof of runtime use.
use super::{AutomaticReport, ChainStatus, Launcher, Method, Wrapper};
use gsa_core::model::{Diagnostic, EnvironmentKey, SettingValue};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", schemars(rename = "EnvironmentSource"))]
pub enum Source {
    SteamLaunchOptions,
    GoverlayConfig,
    GsaGlobal,
    GsaGame,
    FaugusGlobalSettings,
    FaugusGameSettings,
    FaugusEnvironment,
    FaugusArguments,
    LutrisSystem,
    LutrisRunner,
    LutrisGame,
    HeroicGlobal,
    HeroicGame,
    BottlesEnvironment,
}
impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Self::SteamLaunchOptions => "Steam launch options",
            Self::GoverlayConfig => "GOverlay config",
            Self::GsaGlobal => "GSA global profile",
            Self::GsaGame => "GSA per-game profile",
            Self::FaugusGlobalSettings => "Faugus global switches",
            Self::FaugusGameSettings => "Faugus game switches",
            Self::FaugusEnvironment => "Faugus global environment",
            Self::FaugusArguments => "Faugus launch arguments",
            Self::LutrisSystem => "Lutris system settings",
            Self::LutrisRunner => "Lutris runner settings",
            Self::LutrisGame => "Lutris game settings",
            Self::HeroicGlobal => "Heroic global environment list",
            Self::HeroicGame => "Heroic game environment list",
            Self::BottlesEnvironment => "Bottles environment variables",
        }
    }
    fn id(self) -> &'static str {
        match self {
            Self::SteamLaunchOptions => "steam.launch_options",
            Self::GoverlayConfig => "goverlay.selected_config",
            Self::GsaGlobal => "gsa.global",
            Self::GsaGame => "gsa.game",
            Self::FaugusGlobalSettings => "faugus.global_settings",
            Self::FaugusGameSettings => "faugus.game_settings",
            Self::FaugusEnvironment => "faugus.environment",
            Self::FaugusArguments => "faugus.launch_arguments",
            Self::LutrisSystem => "lutris.system",
            Self::LutrisRunner => "lutris.runner",
            Self::LutrisGame => "lutris.game",
            Self::HeroicGlobal => "heroic.global",
            Self::HeroicGame => "heroic.game",
            Self::BottlesEnvironment => "bottles.environment",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(rename = "EnvironmentLayer"))]
pub struct Layer {
    pub source: Source,
    pub values: BTreeMap<EnvironmentKey, SettingValue>,
}

pub(super) fn record(layers: &mut Vec<Layer>, assignments: &[String], source: &str) {
    let source = match source {
        "steam.launch_options" | "steam.shortcuts_launch_options" => Source::SteamLaunchOptions,
        "goverlay.selected_config" => Source::GoverlayConfig,
        "gsa.global" => Source::GsaGlobal,
        "gsa.game" => Source::GsaGame,
        "faugus.global_settings" => Source::FaugusGlobalSettings,
        "faugus.game_settings" => Source::FaugusGameSettings,
        "faugus.environment" => Source::FaugusEnvironment,
        "faugus.launch_arguments" => Source::FaugusArguments,
        "lutris.system" => Source::LutrisSystem,
        "lutris.runner" => Source::LutrisRunner,
        "lutris.game" => Source::LutrisGame,
        "heroic.global" => Source::HeroicGlobal,
        "heroic.game" => Source::HeroicGame,
        "bottles.environment" => Source::BottlesEnvironment,
        _ => return,
    };
    let parsed = gsa_core::launch::parse("", assignments);
    if parsed.diagnostics.contains(&Diagnostic::InputTooLarge) {
        return;
    }
    let values: BTreeMap<_, _> = parsed
        .environment
        .into_iter()
        .filter_map(|(key, fact)| fact.value.map(|value| (key, value)))
        .collect();
    if !values.is_empty() {
        layers.push(Layer { source, values });
    }
}

pub fn name(key: EnvironmentKey) -> &'static str {
    match key {
        EnvironmentKey::UseWined3d => "PROTON_USE_WINED3D",
        EnvironmentKey::Vkd3dLowLatency => "PROTON_VKD3D_LOWLATENCY",
        EnvironmentKey::LowLatencyOffset => "VKD3D_LOW_LATENCY_OFFSET",
        EnvironmentKey::CompatConfig => "STEAM_COMPAT_CONFIG",
    }
}
pub fn setting_key(setting: gsa_core::model::SettingId) -> EnvironmentKey {
    match setting {
        gsa_core::model::SettingId::ProtonUseWined3d => EnvironmentKey::UseWined3d,
        gsa_core::model::SettingId::ProtonVkd3dLowLatency => EnvironmentKey::Vkd3dLowLatency,
        gsa_core::model::SettingId::Vkd3dLowLatencyOffset => EnvironmentKey::LowLatencyOffset,
    }
}
pub fn check_label(setting: &gsa_core::model::SettingReport) -> &'static str {
    use gsa_core::model::{Requirement, SettingId};
    match setting.setting {
        SettingId::ProtonUseWined3d => "WineD3D rendering",
        SettingId::ProtonVkd3dLowLatency
            if setting
                .prerequisites
                .contains(&Requirement::SavedFrameGeneration) =>
        {
            "Low latency with frame generation"
        }
        SettingId::ProtonVkd3dLowLatency => "Low-latency integration",
        SettingId::Vkd3dLowLatencyOffset => "Low-latency timing offset",
    }
}

#[doc(hidden)]
pub fn selected_steam_sources_read(report: &AutomaticReport) -> bool {
    resolved(report) && selected_steam_files_read(report)
}

/// Provenance of the saved files. This alone does not resolve wrapper behavior.
#[doc(hidden)]
pub fn selected_steam_files_read(report: &AutomaticReport) -> bool {
    let read =
        |source| {
            report.evidence.observations.iter().any(|o| {
                o.source == source && o.method == Method::Configuration && o.sha256.is_some()
            }) && !report.evidence.coverage.iter().any(|g| g.source == source)
        };
    report.integration.launcher == Launcher::Steam
        && (read("steam.launch_options") || read("steam.shortcuts"))
        && !report.evidence.coverage.iter().any(|g| {
            matches!(
                g.source.as_str(),
                "steam.accounts"
                    | "steam.account_selection"
                    | "selected_configuration"
                    | "gsa.launch_profile"
                    | "gsa.global_profile"
                    | "gsa.game_profile"
            )
        })
        && (!report.launch.chain.wrappers.contains(&Wrapper::Goverlay)
            || read("goverlay.selected_config"))
}

/// Absence is scoped to the successfully read, selected configuration.
pub fn unset_in_selected_sources(report: &AutomaticReport, key: EnvironmentKey) -> bool {
    selected_steam_sources_read(report)
        && report
            .launch
            .facts
            .environment
            .get(&key)
            .and_then(|f| f.value.as_ref())
            .is_none()
        && !report.launch.setting_sources.contains_key(&key)
        && declarations(report, key).is_empty()
}

pub fn unset_detail(report: &AutomaticReport) -> &'static str {
    if report.launch.chain.wrappers.contains(&Wrapper::Goverlay) {
        "No enabled override found in the collected Steam launch options or selected GOverlay config. Inherited environment, runner defaults and wrapper runtime changes are unverified; this does not mean the feature is off."
    } else {
        "No explicit override found in the collected Steam launch options. Inherited environment, runner defaults and wrapper runtime changes are unverified; this does not mean the feature is off."
    }
}

/// True when any selected GOverlay profile has Tweaks enabled and requests `game-performance`.
pub fn goverlay_game_performance_enabled(report: &AutomaticReport) -> bool {
    report.launch.goverlay_profiles.iter().any(|profile| {
        profile.selected.tweaks_enabled
            && profile
                .selected
                .game_performance
                .is_some_and(GoverlayPerformance::present)
    })
}

pub fn unset_label(report: &AutomaticReport, key: EnvironmentKey) -> &'static str {
    if report.launch.goverlay_profiles.iter().any(|profile| {
        !profile.selected.tweaks_enabled && profile.selected.values.contains_key(&key)
    }) {
        "Tweaks disabled"
    } else {
        "No override set"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GoverlayScope {
    PerGame,
    Global,
    BesideWrapper,
}
impl GoverlayScope {
    pub fn label(self) -> &'static str {
        match self {
            Self::PerGame => "Per-game profile",
            Self::Global => "Global profile",
            Self::BesideWrapper => "Config beside wrapper",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GoverlaySaved {
    pub tweaks_enabled: bool,
    /// Allowlisted saved declarations, including those behind a disabled gate.
    pub values: BTreeMap<EnvironmentKey, SettingValue>,
    /// None means an older capture did not collect this control, not absence.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_performance: Option<GoverlayPerformance>,
    /// Saved UI switch, not an implicit launch request. Older captures omit it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gamemode: Option<GoverlayGamemode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GoverlayGamemode {
    NotSet,
    On,
    Off,
    OtherValue,
}
impl GoverlayGamemode {
    pub fn value(self) -> Option<&'static str> {
        match self {
            Self::On => Some("1"),
            Self::Off => Some("0"),
            Self::NotSet | Self::OtherValue => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::On => "gamemode=1",
            Self::Off => "gamemode=0",
            Self::NotSet => "gamemode: not saved",
            Self::OtherValue => "gamemode: unrecognized value (withheld)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum GoverlayPerformance {
    NotSet,
    FlagOrOne,
    Zero,
    OtherValue,
}
impl GoverlayPerformance {
    pub fn present(self) -> bool {
        self != Self::NotSet
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::NotSet => "Not set",
            Self::FlagOrOne => "game-performance (bare entry or =1)",
            Self::Zero => "game-performance=0",
            Self::OtherValue => "game-performance (value withheld)",
        }
    }
    pub fn note(self, tweaks: bool) -> &'static str {
        if !self.present() {
            "No wrapper request in this profile"
        } else if !tweaks {
            "Tweaks off · saved wrapper request disabled"
        } else if self == Self::Zero {
            "Tweaks on · =0 still requests this wrapper"
        } else {
            "Tweaks on · wrapper requested by this profile"
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GoverlayProfile {
    pub scope: GoverlayScope,
    pub selected: GoverlaySaved,
    /// Comparison only. Never fed into launch facts, precedence or advice.
    pub unselected_global: Option<GoverlaySaved>,
}
impl GoverlayProfile {
    pub fn summary(&self) -> String {
        if !self.selected.tweaks_enabled
            && (!self.selected.values.is_empty()
                || self
                    .selected
                    .game_performance
                    .is_some_and(GoverlayPerformance::present))
        {
            return "Tweaks off · Saved tweaks are not passed".into();
        }
        if let Some(global) = &self.unselected_global {
            let mut differences = self
                .selected
                .values
                .keys()
                .chain(global.values.keys())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .filter(|key| self.selected.values.get(key) != global.values.get(key))
                .count();
            if let (Some(selected), Some(global)) =
                (self.selected.game_performance, global.game_performance)
                && selected != global
            {
                differences += 1;
            }
            if let (Some(selected), Some(global)) = (self.selected.gamemode, global.gamemode)
                && selected != global
            {
                differences += 1;
            }
            match differences {
                0 if self.selected.tweaks_enabled != global.tweaks_enabled => {
                    "Tweaks gate differs from global".into()
                }
                0 => "Global profile is separate".into(),
                1 => "1 saved option differs from global".into(),
                count => format!("{count} saved options differ from global"),
            }
        } else {
            "Selected by launch wrapper".into()
        }
    }
    pub fn facts(&self, key: Option<EnvironmentKey>) -> Vec<String> {
        let mut facts = vec![format!(
            "GOverlay selected config: {} · Tweaks {}.",
            self.scope.label(),
            if self.selected.tweaks_enabled {
                "enabled"
            } else {
                "disabled"
            }
        )];
        if self.scope == GoverlayScope::PerGame {
            facts.push("The collected wrapper path selects a per-game config. The audited GOverlay layout does not merge the global [Env] section into this profile. Installed wrapper behavior is unverified.".into());
        }
        if let Some(global) = &self.unselected_global {
            facts.push(format!(
                "GOverlay global profile: not selected by this wrapper · Tweaks {}.",
                if global.tweaks_enabled {
                    "enabled"
                } else {
                    "disabled"
                }
            ));
        }
        if key.is_none() {
            for (label, saved) in [
                ("Selected profile", Some(&self.selected)),
                (
                    "Global profile (comparison only)",
                    self.unselected_global.as_ref(),
                ),
            ] {
                if let Some(control) = saved.and_then(|saved| saved.gamemode) {
                    facts.push(format!(
                        "{label}: {} · saved GameMode checkbox, not an implicit wrapper request.",
                        control.label()
                    ));
                }
                if let Some(saved) = saved
                    && let Some(control) = saved.game_performance
                {
                    facts.push(format!(
                        "{label}: {} · {}.",
                        control.label(),
                        control.note(saved.tweaks_enabled)
                    ));
                }
            }
            if self
                .selected
                .game_performance
                .is_some_and(GoverlayPerformance::present)
            {
                facts.push("In C006's wrapper, the presence of game-performance in [Env] requests the wrapper when Tweaks is enabled; even game-performance=0 counts as present. It is a wrapper control, not an environment variable. Removing the entry disables this request without changing unrelated tweaks. Installed wrapper behavior and backend participation remain unverified.".into());
            }
        }
        for k in [
            EnvironmentKey::UseWined3d,
            EnvironmentKey::Vkd3dLowLatency,
            EnvironmentKey::LowLatencyOffset,
            EnvironmentKey::CompatConfig,
        ] {
            if key.is_some_and(|wanted| k != wanted) {
                continue;
            }
            let saved = |config: &GoverlaySaved| {
                config
                    .values
                    .get(&k)
                    .map(|v| assignment(k, v))
                    .unwrap_or_else(|| "Not set".into())
            };
            if let Some(global) = &self.unselected_global {
                facts.push(format!(
                    "{}: selected profile {} · global profile {} (comparison only).",
                    name(k),
                    saved(&self.selected),
                    saved(global)
                ));
            } else if self.selected.values.contains_key(&k) {
                facts.push(format!(
                    "{}: saved {} in selected profile{}.",
                    name(k),
                    saved(&self.selected),
                    if self.selected.tweaks_enabled {
                        ""
                    } else {
                        "; Tweaks disabled"
                    }
                ));
            }
        }
        facts.push("Source: C006\nhttps://github.com/benjamimgois/goverlay/blob/1e7284a695bc3e6097b37f4d10edc52515f72d27/bgmod.lpr\nRevision: 1e7284a695bc3e6097b37f4d10edc52515f72d27".into());
        facts
    }
}
pub fn declarations(report: &AutomaticReport, key: EnvironmentKey) -> Vec<(Source, &SettingValue)> {
    report
        .launch
        .environment_layers
        .iter()
        .filter_map(|layer| layer.values.get(&key).map(|value| (layer.source, value)))
        .collect()
}
pub fn value(value: &SettingValue) -> String {
    match value {
        SettingValue::Boolean(true) => "On".into(),
        SettingValue::Boolean(false) => "Off".into(),
        SettingValue::Unknown => "Unknown".into(),
        SettingValue::Integer(n) => n.to_string(),
        SettingValue::CompatFlags(flags) => {
            if flags.is_empty() {
                "No flags".into()
            } else {
                flags
                    .iter()
                    .map(gsa_core::reports::code)
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
    }
}

/// Literal syntax for supported values only; never reconstruct unknown input.
pub fn scalar(value: &SettingValue) -> Option<String> {
    match value {
        SettingValue::Boolean(on) => Some(u8::from(*on).to_string()),
        SettingValue::Integer(n) => Some(n.to_string()),
        SettingValue::CompatFlags(flags) => Some(
            flags
                .iter()
                .map(|flag| match flag {
                    gsa_core::model::CompatFlag::Wined3d => "wined3d",
                    gsa_core::model::CompatFlag::Vkd3dLowLatency => "vkd3dlowlatency",
                    gsa_core::model::CompatFlag::DxvkLowLatency => "dxvklowlatency",
                    gsa_core::model::CompatFlag::NoFsync => "nofsync",
                    gsa_core::model::CompatFlag::NoEsync => "noesync",
                    gsa_core::model::CompatFlag::NoNtsync => "nontsync",
                    gsa_core::model::CompatFlag::UseNtsync => "usentsync",
                    gsa_core::model::CompatFlag::NoD3d11 => "nod3d11",
                    gsa_core::model::CompatFlag::NoD3d10 => "nod3d10",
                    gsa_core::model::CompatFlag::DxvkD3d8 => "dxvkd3d8",
                    gsa_core::model::CompatFlag::ForceLargeAddressAware => "forcelgadd",
                    gsa_core::model::CompatFlag::HeapDelayFree => "heapdelayfree",
                    gsa_core::model::CompatFlag::HeapZeroMemory => "heapzeromemory",
                    gsa_core::model::CompatFlag::HideNvidiaGpu => "hidenvidia",
                    gsa_core::model::CompatFlag::DisableNvapi => "disablenvapi",
                    gsa_core::model::CompatFlag::ForceNvapi => "forcenvapi",
                    gsa_core::model::CompatFlag::EnableNvapi => "enablenvapi",
                    gsa_core::model::CompatFlag::EnableWayland => "enablewayland",
                    gsa_core::model::CompatFlag::UseWayland => "usewayland",
                    gsa_core::model::CompatFlag::EnableHdr => "enablehdr",
                    gsa_core::model::CompatFlag::UseSdl => "usesdl",
                    gsa_core::model::CompatFlag::PreferSdl => "prefersdl",
                    gsa_core::model::CompatFlag::UsePipewire => "usepipewire",
                    gsa_core::model::CompatFlag::UseWow64 => "usewow64",
                    gsa_core::model::CompatFlag::LocalShaderCache => "localshadercache",
                    gsa_core::model::CompatFlag::NoSteamInput => "nosteaminput",
                    gsa_core::model::CompatFlag::NoWmDecoration => "nowmdecoration",
                    gsa_core::model::CompatFlag::MediaForceGst => "mediaforcegst",
                    gsa_core::model::CompatFlag::NoXim => "noxim",
                    gsa_core::model::CompatFlag::NoWriteWatch => "nowritewatch",
                    gsa_core::model::CompatFlag::NoOpengl => "noopengl",
                    gsa_core::model::CompatFlag::Seccomp => "seccomp",
                    gsa_core::model::CompatFlag::DisableLsteamclient => "disablelsteamclient",
                    gsa_core::model::CompatFlag::CoCreateAll => "cocreateall",
                    gsa_core::model::CompatFlag::Log => "log",
                    gsa_core::model::CompatFlag::NvidiaLibs => "nvidialibs",
                    gsa_core::model::CompatFlag::NvidiaLibsNo32bit => "nvidialibsno32bit",
                    gsa_core::model::CompatFlag::DlssUpgrade => "dlssupgrade",
                    gsa_core::model::CompatFlag::Fsr4Upgrade => "fsr4upgrade",
                    gsa_core::model::CompatFlag::Fsr4Rdna3Upgrade => "fsr4rdna3upgrade",
                    gsa_core::model::CompatFlag::XessUpgrade => "xessupgrade",
                    gsa_core::model::CompatFlag::MlfgUpgrade => "mlfgupgrade",
                    gsa_core::model::CompatFlag::UseOptiscaler => "useoptiscaler",
                })
                .collect::<Vec<_>>()
                .join(","),
        ),
        SettingValue::Unknown => None,
    }
}

pub fn assignment(key: EnvironmentKey, value: &SettingValue) -> String {
    scalar(value).map_or_else(
        || format!("{}: value not understood", name(key)),
        |value| format!("{}={value}", name(key)),
    )
}

pub struct Overlap {
    pub key: EnvironmentKey,
    pub declarations: Vec<String>,
    /// None means at least one declaration has an unsupported value.
    pub matching: Option<bool>,
    pub configured: Option<String>,
    /// Configuration management only; this never selects a tuning value.
    pub guidance: String,
}

#[doc(hidden)]
pub fn resolved(report: &AutomaticReport) -> bool {
    report.launch.chain.status == ChainStatus::Supported
        && !report
            .launch
            .wrapper_files
            .iter()
            .any(super::wrappers::WrapperFile::blocks_setup)
        && ![
            Diagnostic::UnsupportedLaunchSyntax,
            Diagnostic::InputTooLarge,
            Diagnostic::WrapperEffectsUnverified,
        ]
        .iter()
        .any(|d| report.launch.facts.diagnostics.contains(d))
        && matches!(
            report.status,
            gsa_core::model::AnalysisStatus::Completed | gsa_core::model::AnalysisStatus::Partial
        )
        && report.guard.state == crate::guard::GuardState::Completed
        && report.guard.reason.is_none()
}

pub fn overlaps(report: &AutomaticReport) -> Vec<Overlap> {
    let resolved = super::launcher_config::saved_order_known(report);
    [
        EnvironmentKey::UseWined3d,
        EnvironmentKey::Vkd3dLowLatency,
        EnvironmentKey::LowLatencyOffset,
        EnvironmentKey::CompatConfig,
    ]
    .into_iter()
    .filter_map(|key| {
        let declarations = declarations(report, key);
        if declarations.len() < 2 {
            return None;
        }
        let (source, last) = declarations.last().copied()?;
        let matching = declarations
            .iter()
            .all(|(_, v)| **v != SettingValue::Unknown)
            .then(|| declarations.iter().all(|(_, v)| *v == last));
        let configured = (resolved
            && matching.is_some()
            && report
                .launch.facts
                .environment
                .get(&key)
                .and_then(|f| f.value.as_ref())
                == Some(last)
            && report
                .launch.setting_sources
                .get(&key)
                .is_some_and(|s| {
                    s == source.id()
                        || (source == Source::SteamLaunchOptions
                            && s == "steam.shortcuts_launch_options")
                }))
        .then(|| format!("{} · {}", assignment(key, last), source.label()));
        let guidance = if configured.is_none() {
            "Compare the saved declarations; their precedence could not be established.".into()
        } else if report.launch.launcher_configuration.is_some() {
            format!("{} supplies the last saved value. Preserve shared profiles when reviewing duplicates.", source.label())
        } else if matching == Some(true) {
            format!(
                "Optional cleanup: keep {} in one configuration source.",
                assignment(key, last)
            )
        } else {
            format!(
                "To change this value, edit {}. It takes precedence over the earlier declaration.",
                source.label()
            )
        };
        Some(Overlap {
            key,
            declarations: declarations
                .iter()
                .map(|(source, v)| format!("{}: {}", source.label(), assignment(key, v)))
                .collect(),
            matching,
            configured,
            guidance,
        })
    })
    .collect()
}
