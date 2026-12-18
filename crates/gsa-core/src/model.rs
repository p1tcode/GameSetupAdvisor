//! Versioned, language-neutral facts and reports. No host collection occurs here.

use std::collections::{BTreeMap, BTreeSet};

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

macro_rules! vocabulary {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
        #[cfg_attr(feature = "schema", derive(JsonSchema))]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }
    };
}

vocabulary!(SchemaVersion { V1 });
vocabulary!(Tool { Gamesetupadvisor });
vocabulary!(AnalysisStatus {
    Completed,
    Partial,
    Blocked,
    Aborted,
    Failed
});

impl AnalysisStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Completed => "completed",
            Self::Partial => "partial",
            Self::Blocked => "blocked",
            Self::Aborted => "aborted",
            Self::Failed => "failed",
        }
    }
}
vocabulary!(Origin {
    Manual,
    Environment,
    LaunchOptions,
    CompatConfig,
    LauncherConfig,
    SystemDetection,
    RunnerMetadata,
    GameConfig,
    BinaryInspection,
    Unavailable
});
vocabulary!(FactKind {
    Included,
    Configured,
    HistoricallyObserved
});
vocabulary!(GraphicsApi {
    D3d11,
    D3d12,
    Vulkan
});
vocabulary!(GpuVendor {
    Nvidia,
    Amd,
    Intel,
    Other
});
vocabulary!(FrameGeneration {
    Disabled,
    Dlss,
    Fsr,
    External
});
vocabulary!(ComponentFamily {
    ValveProton,
    ProtonExperimental,
    CachyosProton,
    GeProton,
    Vkd3dLowLatency,
    Unknown
});
vocabulary!(Diagnostic {
    UnsupportedLaunchSyntax,
    WrapperEffectsUnverified,
    InputTooLarge,
    OmittedEnvironment,
    InvalidValue
});
vocabulary!(SettingId {
    ProtonUseWined3d,
    ProtonVkd3dLowLatency,
    Vkd3dLowLatencyOffset
});
vocabulary!(Assessment {
    Suitable,
    PossibleConflict,
    NotRelevant,
    Unclear
});
vocabulary!(Availability {
    Available,
    Unavailable,
    Unknown
});
vocabulary!(ReviewStatus {
    Draft,
    SourceVerified
});
vocabulary!(EvidenceStrength { A, B, C, D });
vocabulary!(Reason {
    RuleUnreviewed,
    VersionUnknown,
    LaunchUnclear,
    ApiUnknown,
    ApiNotApplicable,
    ComponentUnknown,
    ComponentAbsent,
    FrameGenerationUnknown,
    VariantScopeUnknown,
    IntegrationUnknown,
    IntegrationAbsent,
    DocumentedFrameGenerationLimitation,
    SelectionOnly,
    OffsetRange,
    DefaultUnknown,
    ConfiguredValueUnknown,
    OffsetTuning,
    HardwareUnknown,
    HardwareUnsupported,
    SavedFrameGenerationExcludesLowLatency,
    SavedFrameGenerationDisabled,
    CollectionInterrupted,
});
vocabulary!(Recommendation {
    InsufficientBasis,
    KeepConfigured,
    KeepDefault,
    ReviewManualDisable
});
vocabulary!(ResolutionOutcome {
    NotActionable,
    Supported,
    Conflict,
    Unresolved
});
vocabulary!(RunningPolicy { Block });
vocabulary!(AnalysisLevel { StoredFacts });
vocabulary!(CoverageState {
    Supplied,
    NotCollected
});
vocabulary!(CoverageArea {
    ManualInput,
    GameFiles,
    LauncherFiles,
    System,
    RuntimeLogs
});
vocabulary!(Requirement {
    PinnedRunner,
    PinnedRunnerScript,
    PinnedComponent,
    GraphicsApi,
    ComponentPresence,
    GameIntegration,
    FrameGenerationVariant,
    GpuVendor,
    SavedFrameGeneration
});

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ValueDomain {
    Boolean,
    Integer {
        minimum: i32,
        maximum: i32,
        unit: String,
    },
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
pub enum EnvironmentKey {
    #[serde(rename = "PROTON_USE_WINED3D")]
    UseWined3d,
    #[serde(rename = "PROTON_VKD3D_LOWLATENCY")]
    Vkd3dLowLatency,
    #[serde(rename = "VKD3D_LOW_LATENCY_OFFSET")]
    LowLatencyOffset,
    #[serde(rename = "STEAM_COMPAT_CONFIG")]
    CompatConfig,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(
    tag = "kind",
    content = "value",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum SettingValue {
    Boolean(bool),
    Integer(i32),
    CompatFlags(BTreeSet<CompatFlag>),
    Unknown,
}

vocabulary!(CompatFlag {
    Wined3d,
    Vkd3dLowLatency,
    DxvkLowLatency,
    NoFsync,
    NoEsync,
    NoNtsync,
    UseNtsync,
    NoD3d11,
    NoD3d10,
    DxvkD3d8,
    ForceLargeAddressAware,
    HeapDelayFree,
    HeapZeroMemory,
    HideNvidiaGpu,
    DisableNvapi,
    ForceNvapi,
    EnableNvapi,
    EnableWayland,
    UseWayland,
    EnableHdr,
    UseSdl,
    PreferSdl,
    UsePipewire,
    UseWow64,
    LocalShaderCache,
    NoSteamInput,
    NoWmDecoration,
    MediaForceGst,
    NoXim,
    NoWriteWatch,
    NoOpengl,
    Seccomp,
    DisableLsteamclient,
    CoCreateAll,
    Log,
    NvidiaLibs,
    NvidiaLibsNo32bit,
    DlssUpgrade,
    Fsr4Upgrade,
    Fsr4Rdna3Upgrade,
    XessUpgrade,
    MlfgUpgrade,
    UseOptiscaler
});

impl CompatFlag {
    pub fn from_token(token: &str) -> Option<Self> {
        match token {
            "wined3d" => Some(Self::Wined3d),
            "vkd3dlowlatency" => Some(Self::Vkd3dLowLatency),
            "dxvklowlatency" => Some(Self::DxvkLowLatency),
            "nofsync" => Some(Self::NoFsync),
            "noesync" => Some(Self::NoEsync),
            "nontsync" => Some(Self::NoNtsync),
            "usentsync" => Some(Self::UseNtsync),
            "nod3d11" => Some(Self::NoD3d11),
            "nod3d10" => Some(Self::NoD3d10),
            "dxvkd3d8" => Some(Self::DxvkD3d8),
            "forcelgadd" => Some(Self::ForceLargeAddressAware),
            "heapdelayfree" => Some(Self::HeapDelayFree),
            "heapzeromemory" => Some(Self::HeapZeroMemory),
            "hidenvidia" => Some(Self::HideNvidiaGpu),
            "disablenvapi" => Some(Self::DisableNvapi),
            "forcenvapi" => Some(Self::ForceNvapi),
            "enablenvapi" => Some(Self::EnableNvapi),
            "enablewayland" => Some(Self::EnableWayland),
            "usewayland" => Some(Self::UseWayland),
            "enablehdr" => Some(Self::EnableHdr),
            "usesdl" => Some(Self::UseSdl),
            "prefersdl" => Some(Self::PreferSdl),
            "usepipewire" => Some(Self::UsePipewire),
            "usewow64" => Some(Self::UseWow64),
            "localshadercache" | "uselocalshadercache" => Some(Self::LocalShaderCache),
            "nosteaminput" => Some(Self::NoSteamInput),
            "nowmdecoration" => Some(Self::NoWmDecoration),
            "mediaforcegst" => Some(Self::MediaForceGst),
            "noxim" => Some(Self::NoXim),
            "nowritewatch" => Some(Self::NoWriteWatch),
            "noopengl" => Some(Self::NoOpengl),
            "seccomp" => Some(Self::Seccomp),
            "disablelsteamclient" => Some(Self::DisableLsteamclient),
            "cocreateall" => Some(Self::CoCreateAll),
            "log" => Some(Self::Log),
            "nvidialibs" => Some(Self::NvidiaLibs),
            "nvidialibsno32bit" => Some(Self::NvidiaLibsNo32bit),
            "dlssupgrade" => Some(Self::DlssUpgrade),
            "fsr4upgrade" => Some(Self::Fsr4Upgrade),
            "fsr4rdna3upgrade" => Some(Self::Fsr4Rdna3Upgrade),
            "xessupgrade" => Some(Self::XessUpgrade),
            "mlfgupgrade" => Some(Self::MlfgUpgrade),
            "useoptiscaler" => Some(Self::UseOptiscaler),
            _ => None,
        }
    }

    pub const fn as_token(self) -> &'static str {
        match self {
            Self::Wined3d => "wined3d",
            Self::Vkd3dLowLatency => "vkd3dlowlatency",
            Self::DxvkLowLatency => "dxvklowlatency",
            Self::NoFsync => "nofsync",
            Self::NoEsync => "noesync",
            Self::NoNtsync => "nontsync",
            Self::UseNtsync => "usentsync",
            Self::NoD3d11 => "nod3d11",
            Self::NoD3d10 => "nod3d10",
            Self::DxvkD3d8 => "dxvkd3d8",
            Self::ForceLargeAddressAware => "forcelgadd",
            Self::HeapDelayFree => "heapdelayfree",
            Self::HeapZeroMemory => "heapzeromemory",
            Self::HideNvidiaGpu => "hidenvidia",
            Self::DisableNvapi => "disablenvapi",
            Self::ForceNvapi => "forcenvapi",
            Self::EnableNvapi => "enablenvapi",
            Self::EnableWayland => "enablewayland",
            Self::UseWayland => "usewayland",
            Self::EnableHdr => "enablehdr",
            Self::UseSdl => "usesdl",
            Self::PreferSdl => "prefersdl",
            Self::UsePipewire => "usepipewire",
            Self::UseWow64 => "usewow64",
            Self::LocalShaderCache => "localshadercache",
            Self::NoSteamInput => "nosteaminput",
            Self::NoWmDecoration => "nowmdecoration",
            Self::MediaForceGst => "mediaforcegst",
            Self::NoXim => "noxim",
            Self::NoWriteWatch => "nowritewatch",
            Self::NoOpengl => "noopengl",
            Self::Seccomp => "seccomp",
            Self::DisableLsteamclient => "disablelsteamclient",
            Self::CoCreateAll => "cocreateall",
            Self::Log => "log",
            Self::NvidiaLibs => "nvidialibs",
            Self::NvidiaLibsNo32bit => "nvidialibsno32bit",
            Self::DlssUpgrade => "dlssupgrade",
            Self::Fsr4Upgrade => "fsr4upgrade",
            Self::Fsr4Rdna3Upgrade => "fsr4rdna3upgrade",
            Self::XessUpgrade => "xessupgrade",
            Self::MlfgUpgrade => "mlfgupgrade",
            Self::UseOptiscaler => "useoptiscaler",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Fact<T> {
    pub value: Option<T>,
    pub origin: Origin,
    pub kind: FactKind,
}

impl<T> Fact<T> {
    pub fn manual(value: Option<T>, kind: FactKind) -> Self {
        Self {
            origin: if value.is_some() {
                Origin::Manual
            } else {
                Origin::Unavailable
            },
            value,
            kind,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ComponentIdentity {
    pub family: ComponentFamily,
    // Version labels are retained privately in VersionLabel, redacted when unrecognized.
    pub version: crate::versions::VersionLabel,
    pub revision: Option<crate::versions::Revision>,
    pub origin: Origin,
}

impl Default for ComponentIdentity {
    fn default() -> Self {
        Self {
            family: ComponentFamily::Unknown,
            version: Default::default(),
            revision: None,
            origin: Origin::Unavailable,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FeatureProfile {
    pub graphics_api: Fact<GraphicsApi>,
    pub frame_generation: Fact<FrameGeneration>,
    pub low_latency_component: Fact<bool>,
    pub low_latency_integration: Fact<bool>,
    pub observed_low_latency: Fact<bool>,
    /// Saved on/off declaration, without inventing a DLSS/FSR variant or runtime use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_frame_generation_enabled: Option<Fact<bool>>,
}

impl Default for FeatureProfile {
    fn default() -> Self {
        Self {
            graphics_api: Fact::manual(None, FactKind::Configured),
            frame_generation: Fact::manual(None, FactKind::Configured),
            low_latency_component: Fact::manual(None, FactKind::Included),
            low_latency_integration: Fact::manual(None, FactKind::Included),
            observed_low_latency: Fact::manual(None, FactKind::HistoricallyObserved),
            saved_frame_generation_enabled: None,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LaunchProfile {
    pub environment: BTreeMap<EnvironmentKey, Fact<SettingValue>>,
    pub diagnostics: BTreeSet<Diagnostic>,
    pub runner: ComponentIdentity,
    pub vkd3d: ComponentIdentity,
    pub features: FeatureProfile,
    pub system: SystemProfile,
    /// Exact source match for the runner's entry script, not its whole source tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_script: Option<ComponentIdentity>,
    /// Included alternate DLL set; does not identify an effective prefix copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundled_low_latency: Option<ComponentIdentity>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SystemProfile {
    pub gpu_vendor: Fact<GpuVendor>,
}

impl Default for SystemProfile {
    fn default() -> Self {
        Self {
            gpu_vendor: Fact::manual(None, FactKind::Included),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", schemars(with = "String", extend("minLength" = 1, "maxLength" = 64, "pattern" = "^[a-z0-9][a-z0-9_-]*$")))]
pub struct GameId(String);

impl TryFrom<String> for GameId {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty()
            || value.len() > 64
            || !value.as_bytes()[0].is_ascii_alphanumeric()
            || !value
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        {
            return Err(
                "game ID must be 1-64 lowercase letters/digits, '-' or '_', starting with a letter/digit",
            );
        }
        Ok(Self(value))
    }
}

impl From<GameId> for String {
    fn from(value: GameId) -> Self {
        value.0
    }
}

impl std::fmt::Display for GameId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registration {
    pub id: GameId,
    pub profile_id: GameId,
    pub installation: crate::privacy::PrivatePath,
    pub profile: LaunchProfile,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RegistrationKey {
    pub game_id: GameId,
    pub profile_id: GameId,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub url: String,
    pub revision: String,
    pub location: String,
    pub checked: String,
    pub strength: EvidenceStrength,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub reviewer: String,
    pub date: String,
    pub source_revisions: BTreeMap<String, crate::versions::Revision>,
    pub frame_generation_variants: Vec<FrameGeneration>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SettingReport {
    pub setting: SettingId,
    pub valid_values: ValueDomain,
    pub prerequisites: Vec<Requirement>,
    pub rule_id: String,
    pub rule_version: u32,
    pub review_status: ReviewStatus,
    pub review: Option<Review>,
    pub availability: Availability,
    pub configured: Fact<SettingValue>,
    pub documented_default: Option<SettingValue>,
    pub assessment: Assessment,
    pub reasons: Vec<Reason>,
    pub recommendation: Recommendation,
    pub sources: Vec<String>,
    /// Absent in earlier reports; ranking never authorizes choosing a conflicting rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution: Option<RuleResolution>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RuleResolution {
    pub policy_version: SchemaVersion,
    /// The rule's proposal before same-setting conflict resolution, not final advice.
    pub candidate: Recommendation,
    pub outcome: ResolutionOutcome,
    /// Weakest referenced source; a source rating does not constitute rule review.
    pub evidence_strength: Option<EvidenceStrength>,
    /// Dense rank among actionable candidates for this setting; equal strength ties.
    pub evidence_rank: Option<u32>,
    pub related_rules: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Coverage {
    pub area: CoverageArea,
    pub state: CoverageState,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub analysis_level: AnalysisLevel,
    pub level1_while_running: RunningPolicy,
    pub redacted: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(extend("$id" = "https://p1tcode.github.io/GameSetupAdvisor/schemas/report-v1.json")))]
pub struct Report {
    pub schema_version: SchemaVersion,
    pub tool: Tool,
    pub tool_version: String,
    pub knowledge_version: String,
    pub knowledge_sha256: String,
    pub status: AnalysisStatus,
    pub game_id: GameId,
    pub profile_id: GameId,
    pub installation: crate::privacy::PrivatePath,
    pub policy: Policy,
    pub facts: LaunchProfile,
    pub coverage: Vec<Coverage>,
    pub settings: Vec<SettingReport>,
    pub sources: Vec<Source>,
}
