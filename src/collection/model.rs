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
    StaticPe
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
pub struct Gpu {
    pub vendor: GpuVendor,
    pub pci_device: String,
    pub driver: Option<String>,
    pub driver_version: Option<String>,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct System {
    pub gpus: Vec<Gpu>,
    pub kernel: Option<String>,
    pub session: Option<String>,
    pub vulkan_manifest_api_versions: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Binary {
    pub area: Area,
    pub role: String,
    pub result: FileReport,
}

#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(extend("$id" = "https://p1tcode.github.io/GameSetupAdvisor/schemas/automatic-v2.json"))]
pub struct AutomaticReport {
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
    pub system: System,
    pub configured_tools: BTreeMap<String, SettingValue>,
    pub game_declarations: BTreeMap<String, SettingValue>,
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
    GamePerformance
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
#[derive(Clone, Default, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LaunchChain {
    pub status: ChainStatus,
    pub wrappers: Vec<Wrapper>,
}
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
