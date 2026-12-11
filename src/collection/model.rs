use crate::{guard::GuardSummary, inspection::FileReport, model::*};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf};

macro_rules! vocabulary {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord)]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }
    };
}
vocabulary!(Launcher {
    Steam,
    Faugus,
    Lutris,
    Heroic,
    Manual
});
vocabulary!(InstallationKind {
    Native,
    Flatpak,
    Manual
});
vocabulary!(IntegrationPolicy {
    Auto,
    Enabled,
    Disabled
});
vocabulary!(CollectionIssue {
    Missing,
    Unreadable,
    UnsafePath,
    Changed,
    TooLarge,
    Limit,
    UnsupportedFormat,
    Cancelled,
    Ambiguous,
    GameMismatch,
    UnexpectedLogHeader,
    UnknownVersion,
    UnsupportedChain,
    NotCollected,
    SelectionLimit,
    RuntimeUnknown,
    ComponentIdentityUnknown,
    LauncherChainsUnverified
});
vocabulary!(Area {
    Discovery,
    Launcher,
    Runner,
    Prefix,
    Game,
    System,
    Tools
});
vocabulary!(Method {
    Index,
    Configuration,
    Sysfs,
    Environment,
    StaticPe,
    VulkanProbe
});
vocabulary!(DiscoveryEnvelope { Discovery });
vocabulary!(AutomaticEnvelope {
    AutomaticAssessment
});
vocabulary!(AutomaticSchemaVersion { V2 });

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Gap {
    pub area: Area,
    pub source: String,
    pub issue: CollectionIssue,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Observation {
    pub source: String,
    pub method: Method,
    pub kind: FactKind,
    pub sha256: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    pub id: String,
    pub launcher: Launcher,
    pub installation: InstallationKind,
    pub policy: IntegrationPolicy,
    pub detected: bool,
    pub format: String,
}

// Paths and launcher-local identifiers stay in memory, never in reports or Debug.
#[derive(Clone)]
pub struct Game {
    pub key: String,
    pub title: String,
    pub instance: Instance,
    pub(crate) installation: PathBuf,
    pub(crate) launcher_root: PathBuf,
    pub(crate) config_root: PathBuf,
    pub(crate) index: PathBuf,
    pub(crate) local_id: String,
    pub(crate) executable: Option<PathBuf>,
    pub(crate) build: Option<String>,
    pub(crate) support_tool: bool,
    pub(crate) library_index: Option<super::lutris_library::Index>,
}

impl Game {
    /// Returns the non-zero Steam AppID when this game belongs to Steam.
    pub fn steam_app_id(&self) -> Option<u32> {
        (self.instance.launcher == Launcher::Steam)
            .then(|| self.local_id.parse::<u32>().ok().filter(|&id| id > 0))
            .flatten()
    }

    /// Build a strictly local, never-exported lookup record for `gsa-run` auto-detection.
    pub(crate) fn lookup_entry(&self) -> Option<crate::launch_profile::GsaLookupEntry> {
        if self.instance.installation != InstallationKind::Native {
            return None;
        }
        let launcher = match self.instance.launcher {
            Launcher::Steam => "steam",
            Launcher::Lutris => "lutris",
            Launcher::Heroic => "heroic",
            Launcher::Faugus => "faugus",
            Launcher::Manual => return None,
        };
        let entry = crate::launch_profile::GsaLookupEntry {
            launcher: launcher.to_owned(),
            local_id: self.local_id.clone(),
            install_dir: self.installation.to_string_lossy().into_owned(),
            executable: self
                .executable
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned()),
            prefix_dir: None,
        };
        entry.validate().ok()?;
        Some(entry)
    }

    /// Build a strictly local, never-exported opt-in launcher setup target for Lutris, Heroic, or Faugus.
    /// Returns `None` for Steam (manual setup) and Flatpak/Manual installations.
    pub(crate) fn launcher_target(&self) -> Option<crate::launcher_setup::LauncherTarget> {
        use crate::{guard::physical_syntax, launcher_setup::LauncherTarget};
        if self.instance.installation != InstallationKind::Native {
            return None;
        }
        match self.instance.launcher {
            Launcher::Lutris => {
                let system_yaml = self.launcher_root.join("system.yml");
                if physical_syntax(&self.index) && physical_syntax(&system_yaml) {
                    Some(LauncherTarget::Lutris {
                        game_yaml: self.index.clone(),
                        system_yaml,
                    })
                } else {
                    None
                }
            }
            Launcher::Heroic => {
                if self.local_id.is_empty()
                    || self.local_id.contains(['/', '\\'])
                    || self.local_id == "."
                    || self.local_id == ".."
                {
                    return None;
                }
                let game_json = self
                    .config_root
                    .join("GamesConfig")
                    .join(format!("{}.json", self.local_id));
                let global_json = self.config_root.join("config.json");
                if physical_syntax(&game_json) && physical_syntax(&global_json) {
                    Some(LauncherTarget::Heroic {
                        local_id: self.local_id.clone(),
                        game_json,
                        global_json,
                    })
                } else {
                    None
                }
            }
            Launcher::Faugus => {
                if !self.local_id.is_empty() && physical_syntax(&self.index) {
                    Some(LauncherTarget::Faugus {
                        local_id: self.local_id.clone(),
                        games_json: self.index.clone(),
                    })
                } else {
                    None
                }
            }
            Launcher::Steam | Launcher::Manual => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GameSummary {
    pub key: String,
    pub title: String,
    pub instance: String,
    pub build: Option<String>,
}
impl From<&Game> for GameSummary {
    fn from(game: &Game) -> Self {
        Self {
            key: game.key.clone(),
            title: game.title.clone(),
            instance: game.instance.id.clone(),
            build: game.build.clone(),
        }
    }
}

#[derive(Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("$id" = "https://p1tcode.github.io/GameSetupAdvisor/schemas/discovery-v1.json"))]
pub struct DiscoveryReport {
    pub schema_version: SchemaVersion,
    pub envelope: DiscoveryEnvelope,
    pub tool: Tool,
    pub tool_version: String,
    pub instances: Vec<Instance>,
    pub games: Vec<GameSummary>,
    pub support_tools: Vec<GameSummary>,
    pub coverage: Vec<Gap>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GpuName {
    /// Display label from the installed PCI ID database, not driver capabilities.
    #[schemars(length(min = 1, max = 160))]
    pub label: String,
    pub source: GpuNameSource,
}
vocabulary!(GpuNameSource {
    Hwdata,
    Misc,
    Share
});

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Gpu {
    pub vendor: GpuVendor,
    pub pci_device: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<GpuName>,
    pub driver: Option<String>,
    pub driver_version: Option<String>,
}
vocabulary!(DistroFamily {
    Cachyos,
    Bazzite,
    Nobara,
    Steamos,
    Arch,
    Fedora,
    Ubuntu,
    Debian,
    Opensuse,
    Other
});

vocabulary!(AntiCheatHint {
    EasyAntiCheat,
    BattlEye,
    GameGuard,
    Ace,
    Vac,
    DenuvoAntiCheat
});

impl AntiCheatHint {
    pub fn label(&self) -> &'static str {
        match self {
            Self::EasyAntiCheat => "Easy Anti-Cheat",
            Self::BattlEye => "BattlEye",
            Self::GameGuard => "nProtect GameGuard",
            Self::Ace => "Anti-Cheat Expert (ACE)",
            Self::Vac => "Valve Anti-Cheat (VAC)",
            Self::DenuvoAntiCheat => "Denuvo Anti-Cheat",
        }
    }
}

#[derive(
    Clone, Copy, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "snake_case")]
pub enum ModArtifactKind {
    ProxyDll,
    #[serde(rename = "optiscaler")]
    OptiScaler,
    AsiInjector,
    #[serde(rename = "reshade")]
    ReShade,
    Fgmod,
    InjectedUpscaler,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModArtifact {
    pub kind: ModArtifactKind,
    #[schemars(length(min = 1, max = 256))]
    pub relative_path: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub is_directory: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ModHygieneReport {
    pub conflict_detected: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub anti_cheat_engines: Vec<AntiCheatHint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 64))]
    pub artifacts: Vec<ModArtifact>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostCapabilities {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distro: Option<DistroFamily>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ntsync_device: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sched_ext_active: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pipewire_present: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub game_performance_installed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gamemoderun_installed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mangohud_installed: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gamescope_installed: bool,
}

impl HostCapabilities {
    pub fn is_empty(&self) -> bool {
        self.distro.is_none()
            && !self.ntsync_device
            && !self.sched_ext_active
            && !self.pipewire_present
            && !self.game_performance_installed
            && !self.gamemoderun_installed
            && !self.mangohud_installed
            && !self.gamescope_installed
    }
}

#[derive(Default, Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct System {
    pub gpus: Vec<Gpu>,
    pub kernel: Option<String>,
    pub session: Option<String>,
    pub vulkan_manifest_api_versions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pci_inventory: Option<PciInventory>,
    /// Bounded, unprivileged user-space Vulkan probe facts; absent in older v2 captures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16))]
    pub vulkan_devices: Vec<super::vulkan_probe::VulkanDevice>,
    /// Read-only host kernel, distro, and standard tool presence; absent in older v2 captures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_capabilities: Option<HostCapabilities>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PciInventory {
    pub devices_checked: u16,
    /// Complete for the bounded host PCI inventory, not a Vulkan device enumeration.
    pub complete: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Binary {
    pub area: Area,
    pub role: String,
    pub result: FileReport,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunnerCapabilities {
    /// True when the runner's `proton` entry script was read and scanned cleanly.
    pub script_scanned: bool,
    /// Allowlisted `PROTON_*` variable names referenced by the selected `proton` script.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supported_vars: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunnerAppDefaults {
    /// Bounded static source where the per-AppID default was observed (never executed).
    pub source: String,
    /// Allowlisted `VKD3D_CONFIG` tokens statically declared for this App ID.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vkd3d_config_tokens: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProtonfixEnvVar {
    #[schemars(length(min = 1, max = 64))]
    pub key: String,
    #[schemars(length(max = 128))]
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProtonfixSummary {
    pub has_fix: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vkd3d_config_tokens: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub env_vars: Vec<ProtonfixEnvVar>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protontricks: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub winedll_overrides: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LocalProtonfix {
    #[schemars(length(min = 1, max = 64))]
    pub source_kind: String,
    pub app_id: u32,
    pub workarounds: ProtonfixSummary,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct D3d12CrashEvidence {
    /// Number of Unreal Engine crash contexts in this prefix faulting inside `d3d12core`.
    pub d3d12core_crash_count: u32,
    /// Sanitized crash error classification (e.g. `EXCEPTION_ACCESS_VIOLATION`); never raw addresses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 64))]
    pub error_kind: Option<String>,
    /// Sanitized Unreal Engine version (e.g. `5.5.4`), if observed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(length(min = 1, max = 32))]
    pub engine_version: Option<String>,
    /// Bounded static source identifier (e.g. `unreal_crash_context`).
    #[schemars(length(min = 1, max = 64))]
    pub source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("$id" = "https://p1tcode.github.io/GameSetupAdvisor/schemas/automatic-v2.json"))]
pub struct AutomaticReport {
    /// Packaged source metadata only; absent in older v2 reports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 3))]
    pub runner_components: Vec<super::graphics::Metadata>,
    /// Static per-AppID defaults observed in runner scripts or protonfixes; absent in older captures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_app_defaults: Option<RunnerAppDefaults>,
    /// Local umu-protonfixes / compatibility-tool gamefix workarounds for the game's Steam AppID.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 16))]
    pub local_protonfixes: Vec<LocalProtonfix>,
    /// Allowlisted `PROTON_*` variables referenced by the selected runner's `proton` script.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_capabilities: Option<RunnerCapabilities>,
    /// Read-only anti-cheat presence hints observed during game directory inspection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 8))]
    pub anti_cheat_hints: Vec<AntiCheatHint>,
    /// Leftover mod/proxy DLL or injector artifacts alongside anti-cheat markers; absent when clean.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_hygiene: Option<ModHygieneReport>,
    /// Sanitized summary of Unreal Engine `d3d12core` crash contexts observed in the Wine prefix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub d3d12_crash_evidence: Option<D3d12CrashEvidence>,
    pub schema_version: AutomaticSchemaVersion,
    pub envelope: AutomaticEnvelope,
    pub tool: Tool,
    pub tool_version: String,
    pub status: AnalysisStatus,
    pub game: GameSummary,
    pub integration: Instance,
    pub level1_while_running: RunningPolicy,
    pub guard: GuardSummary,
    pub facts: LaunchProfile,
    pub launch_chain: LaunchChain,
    pub runner_selection: Option<RunnerSelection>,
    /// Launcher-declared platform and runtime; absent in earlier automatic v2 captures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<Execution>,
    pub setting_sources: BTreeMap<EnvironmentKey, String>,
    /// Ordered Steam/GOverlay declarations, including overlaps. Empty in older captures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub environment_layers: Vec<super::environment::Layer>,
    /// Selected bgmod profile and an optional, unselected global comparison.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub goverlay_profiles: Vec<super::environment::GoverlayProfile>,
    pub system: System,
    pub configured_tools: BTreeMap<String, SettingValue>,
    /// Ordered, redacted frame-pacing declarations; absent in older v2 captures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pacing: Vec<super::pacing::Layer>,
    /// Ordered GPU/rendering declarations; absent in older automatic v2 captures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 128))]
    pub graphics_configuration: Vec<super::graphics_config::Declaration>,
    /// Literal Proton controls, including nonnumeric spellings. Older captures omit it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 128))]
    pub proton_configuration: Vec<super::proton_config::Declaration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launcher_configuration: Option<super::launcher_config::LauncherConfiguration>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[schemars(length(max = 64))]
    pub wrapper_files: Vec<super::wrappers::WrapperFile>,
    /// Explicitly imported historical log; never promoted into current launch facts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_log: Option<super::session_log::SessionLog>,
    /// Optional read-only controller evidence; omitted by older captures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub controllers: Option<super::controllers::Controllers>,
    /// Explicit user comparison goal, never a detected setting or advice input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 1, max = 1000))]
    pub target_fps: Option<u16>,
    /// Explicit maximum-FPS comparison goal, mutually exclusive with target_fps.
    /// Conflicting goals are retained but never used for a comparison.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub maximum_fps: bool,
    pub game_declarations: BTreeMap<String, SettingValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cyberpunk: Option<super::cyberpunk::Settings>,
    pub observations: Vec<Observation>,
    pub binaries: Vec<Binary>,
    pub nvapi: super::NvapiReport,
    pub coverage: Vec<Gap>,
    pub settings: Vec<SettingReport>,
    pub sources: Vec<Source>,
    pub knowledge_version: String,
    pub knowledge_sha256: String,
    /// Optional in earlier v2 captures; omission preserves their canonical bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advice_context: Option<crate::advice::Context>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advice: Option<crate::advice::Report>,
}

vocabulary!(Wrapper {
    Env,
    Gamemode,
    Mangohud,
    Gamescope,
    Goverlay,
    GoverlayFgmod,
    DlssSwapper,
    GamePerformance,
    GsaRun
});
#[derive(
    Clone, Copy, Default, Debug, Deserialize, Serialize, JsonSchema, PartialEq, Eq, PartialOrd, Ord,
)]
#[serde(rename_all = "snake_case")]
pub enum ChainStatus {
    #[default]
    NotCollected,
    Supported,
    Unsupported,
}
vocabulary!(FgmodInvocation {
    Bare,
    LocalRelative,
    ExplicitPathRedacted
});
#[derive(Clone, Default, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LaunchChain {
    pub status: ChainStatus,
    pub wrappers: Vec<Wrapper>,
    /// Literal Gamescope arguments; absent in older captures. Never runtime evidence.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gamescope: Vec<GamescopeInvocation>,
    /// A tool name occupying the game-argument position in selected Steam options.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_wrapper_argument: Option<SteamWrapperArgument>,
    /// Bounded safe trailing game arguments after `%command%`; omitted when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trailing_args: Vec<String>,
    /// True when trailing arguments after `%command%` were omitted for safety or length limits.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub omitted_trailing_args: bool,
    /// How `fgmod` was invoked (bare name, `./fgmod`, or redacted explicit path).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fgmod_invocation: Option<FgmodInvocation>,
    /// Target GSA launch profile ID when `gsa-run --game <id>` is present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gsa_profile_id: Option<String>,
}

vocabulary!(SteamWrapperSpelling {
    Gamemoderun,
    Mangohud,
    Gamescope,
    GamescopeWithSeparator
});

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SteamWrapperArgument {
    pub spelling: SteamWrapperSpelling,
    pub after_game_command: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GamescopeInvocation {
    /// Zero-based position in `LaunchChain::wrappers`, preserving nested invocations.
    pub wrapper_index: usize,
    pub source: String,
    /// In argument order, including superseded declarations.
    pub limits: Vec<GamescopeLimit>,
    pub mangoapp_requested: bool,
    /// Allowlisted canonicalized Gamescope flags in argument order; absent in older captures.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub flags: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GamescopeLimit {
    pub kind: GamescopeLimitKind,
    pub value: u32,
}

vocabulary!(GamescopeLimitKind {
    Foreground,
    Background,
    RefreshDivisor
});
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RunnerSelection {
    pub name: String,
    pub source: String,
    pub installation_found: bool,
}

#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LaunchPlatform {
    NativeLinux,
    Windows,
    #[default]
    Unknown,
}
#[derive(Clone, Copy, Default, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityKind {
    None,
    SteamLinuxRuntime,
    LinuxCompatibility,
    WindowsCompatibility,
    #[default]
    Unknown,
}
vocabulary!(SteamRuntime {
    Scout,
    Soldier,
    Sniper,
    Steamrt4
});
impl SteamRuntime {
    pub fn app_id(self) -> u32 {
        match self {
            Self::Scout => 1070560,
            Self::Soldier => 1391110,
            Self::Sniper => 1628350,
            Self::Steamrt4 => 4183110,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Scout => "Steam Linux Runtime 1.0 (scout)",
            Self::Soldier => "Steam Linux Runtime 2.0 (soldier)",
            Self::Sniper => "Steam Linux Runtime 3.0 (sniper)",
            Self::Steamrt4 => "Steam Linux Runtime 4.0",
        }
    }
    pub(crate) fn from_app_id(id: u32) -> Option<Self> {
        [Self::Scout, Self::Soldier, Self::Sniper, Self::Steamrt4]
            .into_iter()
            .find(|r| r.app_id() == id)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuntimeSelection {
    pub runtime: SteamRuntime,
    pub source: String,
    /// Installation metadata only, not proof that the runtime can start or is in use.
    pub installation_found: bool,
}
#[derive(Clone, Default, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Execution {
    pub platform: LaunchPlatform,
    pub compatibility: CompatibilityKind,
    pub source: Option<String>,
    /// A native game's selected runtime or a compatibility tool's declared dependency.
    pub steam_runtime: Option<RuntimeSelection>,
}
impl AutomaticReport {
    pub(crate) fn native_scope(&self) -> bool {
        self.execution
            .as_ref()
            .is_some_and(|e| e.platform == LaunchPlatform::NativeLinux)
    }
}

pub(crate) fn gap(gaps: &mut Vec<Gap>, area: Area, source: &str, issue: CollectionIssue) {
    gaps.push(Gap {
        area,
        source: source.into(),
        issue,
    });
}

pub(crate) fn identifier(value: &str) -> Option<String> {
    (!value.is_empty()
        && value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)))
    .then(|| value.to_owned())
}

pub(crate) fn title(value: &str) -> String {
    if value.is_empty()
        || value.len() > 160
        || value
            .chars()
            .any(|c| c.is_control() || "/\\@$=".contains(c))
    {
        "Unnamed game".into()
    } else {
        value.to_owned()
    }
}
