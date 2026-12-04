use crate::model::{EvidenceStrength, FactKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    rename_all = "snake_case",
    tag = "kind",
    content = "value",
    deny_unknown_fields
)]
pub enum Value {
    Boolean(bool),
    Integer(i32),
    Tokens(Vec<String>),
    Unknown,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    pub value: Value,
    pub source: String,
    pub kind: FactKind,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Context {
    /// Public store identity, never an account ID or a title-derived guess.
    pub steam_app_id: Option<u32>,
    pub environment: BTreeMap<String, Declaration>,
    /// This collector checked the per-game Proton switches, aliases and related overrides.
    /// Omission in older captures preserves their original coverage.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub proton_options_checked: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub url: String,
    pub revision: String,
    pub checked: String,
    pub strength: EvidenceStrength,
    pub scope: String,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub reviewer: String,
    pub date: String,
    pub source_revisions: BTreeMap<String, String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Keep,
    Set,
    RemoveDeclaration,
    Trial,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub operation: Operation,
    pub target: String,
    pub value: Option<Value>,
    pub instruction: String,
    pub conditions: Vec<String>,
    pub rollback: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Recommended,
    Conditional,
    NeedsEvidence,
    CollectionIncomplete,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Match {
    Matches,
    Differs,
    Unknown,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    pub dimension: String,
    pub reported: String,
    pub collected: Option<String>,
    pub comparison: Match,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RelatedCase {
    pub id: String,
    pub source: String,
    pub outcome: String,
    pub comparisons: Vec<Comparison>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    pub rule_id: String,
    pub rule_version: u32,
    pub title: String,
    pub status: Status,
    pub review: Option<Review>,
    pub evidence_strength: EvidenceStrength,
    pub basis: Vec<String>,
    pub rationale: String,
    pub limitations: Vec<String>,
    pub missing: Vec<String>,
    pub sources: Vec<String>,
    pub related_cases: Vec<RelatedCase>,
    /// Published advice only. Draft previews never populate this field.
    pub action: Option<Action>,
    /// Explicit review preview only; never an approved recommendation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposed_action: Option<Action>,
}
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub catalog_version: String,
    pub catalog_sha256: String,
    pub preview: bool,
    pub findings: Vec<Finding>,
    pub sources: Vec<Source>,
}
