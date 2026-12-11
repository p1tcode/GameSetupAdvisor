use std::collections::BTreeSet;

#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::guard::GuardSummary;
use gsa_core::model::{AnalysisStatus, GameId, SchemaVersion, Tool};

macro_rules! vocabulary {
    ($name:ident { $($variant:ident),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
        #[cfg_attr(feature = "schema", derive(JsonSchema))]
        #[serde(rename_all = "snake_case")]
        pub enum $name { $($variant),+ }
    };
}

vocabulary!(Envelope { StaticInspection });
vocabulary!(Level1Policy { Block });
vocabulary!(EvidenceKind { Included });
vocabulary!(Unknown { Unknown });
vocabulary!(PeFormat { Pe32, Pe32Plus });
vocabulary!(Architecture {
    X86,
    X86_64,
    Arm,
    Aarch64,
    Unknown
});
vocabulary!(Library {
    D3d8,
    D3d9,
    D3d10,
    D3d11,
    D3d12,
    Dxgi,
    OpenGl,
    Vulkan,
    Nvapi,
    Nvngx,
    Streamline
});
vocabulary!(Symbol {
    D3d11CreateDevice,
    D3d12CreateDevice,
    CreateDxgiFactory,
    VkGetInstanceProcAddr,
    NvApiQueryInterface,
    NvngxD3d12Init,
    SlInit
});
vocabulary!(FileIssue {
    UnreadableOrUnsafePath,
    TooLarge,
    NotRegular,
    Changed,
    UnsupportedFormat,
    MalformedPe,
    ParserLimit,
    WorkerFailed,
    WorkerTimeout,
    WorkerOutputLimit,
    WorkerProtocol,
    Cancelled
});
vocabulary!(CoverageGap {
    ExplicitSelectionsOnly,
    LauncherChainsUnverified,
    DelayImportsNotInspected,
    RuntimeUseUnknown,
    ComponentIdentityUnknown,
    PartialProcessInsight,
    FileIncomplete,
    GuardStopped
});

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FixedVersion {
    pub file: [u16; 4],
    pub product: [u16; 4],
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PeEvidence {
    pub format: PeFormat,
    pub architecture: Architecture,
    pub kind: EvidenceKind,
    pub import_count: u32,
    pub export_count: u32,
    pub imported_libraries: BTreeSet<Library>,
    pub imported_symbols: BTreeSet<Symbol>,
    pub exported_symbols: BTreeSet<Symbol>,
    pub fixed_version: Option<FixedVersion>,
    pub configured_use: Unknown,
    pub runtime_use: Unknown,
    pub component_identity: Unknown,
}

/// Content hash validation also applies to untrusted worker responses.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[cfg_attr(feature = "schema", schemars(with = "String", extend("pattern" = "^[0-9a-f]{64}$")))]
pub struct Digest(String);
impl Digest {
    pub fn as_str(&self) -> &str {
        &self.0
    }
    pub(super) fn finish(hash: sha2::Sha256) -> Self {
        use sha2::Digest as _;
        Self(format!("{:x}", hash.finalize()))
    }
}
impl<'de> Deserialize<'de> for Digest {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.len() != 64
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(serde::de::Error::custom("invalid content digest"));
        }
        Ok(Self(text))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FileIdentity {
    pub device: u64,
    pub inode: u64,
    pub size: u64,
    pub modified_seconds: i64,
    pub modified_nanoseconds: i64,
    pub changed_seconds: i64,
    pub changed_nanoseconds: i64,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct FileReport {
    /// One-based position in the explicit selection list; rendered as `$GAME/<file-N>`.
    pub slot: u32,
    pub identity: Option<FileIdentity>,
    pub sha256: Option<Digest>,
    pub evidence: Option<PeEvidence>,
    pub issue: Option<FileIssue>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct InspectionReport {
    pub schema_version: SchemaVersion,
    pub envelope: Envelope,
    pub tool: Tool,
    pub game_id: GameId,
    pub profile_id: GameId,
    pub status: AnalysisStatus,
    pub level1_while_running: Level1Policy,
    pub guard: GuardSummary,
    pub files: Vec<FileReport>,
    pub coverage: BTreeSet<CoverageGap>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Packet {
    pub protocol: SchemaVersion,
    pub identity: Option<FileIdentity>,
    pub sha256: Option<Digest>,
    pub evidence: Option<PeEvidence>,
    pub issue: Option<FileIssue>,
}
