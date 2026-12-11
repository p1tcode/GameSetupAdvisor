use gsa_collect::collection::{AutomaticReport, NvapiReport};
use gsa_core::model::*;
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Full lowercase SHA-256-shaped identifier; never accepted as a path.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(feature = "schema", schemars(with = "String", extend("pattern" = "^[0-9a-f]{64}$")))]
pub struct Id(String);
impl TryFrom<String> for Id {
    type Error = &'static str;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(
                "snapshot ID must be the full 64-character lowercase hexadecimal identifier",
            );
        }
        Ok(Self(value))
    }
}
impl From<Id> for String {
    fn from(value: Id) -> Self {
        value.0
    }
}
impl std::fmt::Display for Id {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ComparisonKey {
    /// Random per-XDG-data installation token, not a hardware ID or hostname.
    pub local_instance: Id,
    pub game: GameId,
    pub profile: GameId,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub key: ComparisonKey,
    pub started_unix_ms: u64,
    pub finished_unix_ms: u64,
    pub report: AutomaticReport,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum SnapshotEnvelope {
    Snapshot,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(extend("$id" = "https://p1tcode.github.io/GameSetupAdvisor/schemas/snapshot-v1.json")))]
pub struct Snapshot {
    pub schema_version: SchemaVersion,
    pub envelope: SnapshotEnvelope,
    /// SHA-256 of the canonical Capture object (including capture times and key).
    pub id: Id,
    pub capture: Capture,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum UserMark {
    WorkedWell,
    Unmarked,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum MarkBasis {
    UserExperience,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Mark {
    pub schema_version: SchemaVersion,
    pub snapshot: Id,
    pub value: UserMark,
    pub basis: MarkBasis,
    pub updated_unix_ms: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub id: Id,
    pub key: ComparisonKey,
    pub finished_unix_ms: u64,
    pub status: AnalysisStatus,
    pub mark: Option<Mark>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ChangeArea {
    Configuration,
    Components,
    System,
    Coverage,
    Knowledge,
    Assessment,
}
impl ChangeArea {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Configuration => "configuration",
            Self::Components => "components",
            Self::System => "system",
            Self::Coverage => "coverage",
            Self::Knowledge => "knowledge",
            Self::Assessment => "assessment",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub area: ChangeArea,
    pub field: String,
    pub before: Option<Value>,
    pub after: Option<Value>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ComparisonEnvelope {
    SnapshotComparison,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(extend("$id" = "https://p1tcode.github.io/GameSetupAdvisor/schemas/comparison-v1.json")))]
pub struct Comparison {
    pub schema_version: SchemaVersion,
    pub envelope: ComparisonEnvelope,
    pub before: Id,
    pub after: Id,
    pub key: ComparisonKey,
    pub before_status: AnalysisStatus,
    pub after_status: AnalysisStatus,
    /// Recorded setup fields differ; this can also reflect newly available evidence.
    pub setup_changed: bool,
    pub coverage_changed: bool,
    pub knowledge_changed: bool,
    pub changes: Vec<Change>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ReassessmentEnvelope {
    SnapshotReassessment,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", schemars(extend("$id" = "https://p1tcode.github.io/GameSetupAdvisor/schemas/reassessment-v1.json")))]
pub struct Reassessment {
    pub schema_version: SchemaVersion,
    pub envelope: ReassessmentEnvelope,
    pub based_on: Id,
    pub key: ComparisonKey,
    pub captured_status: AnalysisStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution: Option<gsa_collect::collection::Execution>,
    pub tool_version: String,
    pub knowledge_version: String,
    pub knowledge_sha256: String,
    pub settings: Vec<SettingReport>,
    pub nvapi: NvapiReport,
    pub sources: Vec<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advice: Option<gsa_advice::advice::Report>,
}
