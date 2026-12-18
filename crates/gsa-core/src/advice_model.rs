use crate::model::{EvidenceStrength, FactKind};
#[cfg(feature = "schema")]
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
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
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Declaration {
    pub value: Value,
    pub source: String,
    pub kind: FactKind,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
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
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub url: String,
    pub revision: String,
    pub checked: String,
    pub strength: EvidenceStrength,
    pub scope: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub reviewer: String,
    pub date: String,
    pub source_revisions: BTreeMap<String, String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Keep,
    Set,
    RemoveDeclaration,
    Trial,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Action {
    pub operation: Operation,
    pub target: String,
    pub value: Option<Value>,
    pub instruction: String,
    pub conditions: Vec<String>,
    pub rollback: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Recommended,
    Conditional,
    NeedsEvidence,
    CollectionIncomplete,
}

impl Status {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Recommended => "recommended",
            Self::Conditional => "conditional",
            Self::NeedsEvidence => "needs_evidence",
            Self::CollectionIncomplete => "collection_incomplete",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Match {
    Matches,
    Differs,
    Unknown,
}

impl Match {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Matches => "matches",
            Self::Differs => "differs",
            Self::Unknown => "unknown",
        }
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Comparison {
    pub dimension: String,
    pub reported: String,
    pub collected: Option<String>,
    pub comparison: Match,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RelatedCase {
    pub id: String,
    pub source: String,
    pub outcome: String,
    pub comparisons: Vec<Comparison>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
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
#[derive(Clone, Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Report {
    pub catalog_version: String,
    pub catalog_sha256: String,
    pub preview: bool,
    pub findings: Vec<Finding>,
    pub sources: Vec<Source>,
}

use std::fmt::Write;

pub fn advice_text(report: &Report) -> String {
    let mut out = String::new();
    if report.preview {
        out.push_str(
            "\nSetup advice with DRAFT ADVICE PREVIEW — drafts are not approved recommendations.\n",
        );
    } else {
        out.push_str("\nSetup advice:\n");
    }
    if report.findings.is_empty() {
        out.push_str(
            "  No matching advice candidates in this catalog for the captured game/platform.\n",
        );
    }
    for f in &report.findings {
        let _ = writeln!(
            out,
            "  {} [{}] — {} v{}",
            f.title,
            f.status.as_str(),
            f.rule_id,
            f.rule_version
        );
        if f.status == Status::Draft && !report.preview {
            out.push_str("    Pending source/applicability review; no published action.\n");
            continue;
        }
        if let Some(a) = f.action.as_ref().or(f.proposed_action.as_ref()) {
            let _ = writeln!(
                out,
                "    {}: {}",
                if f.action.is_some() {
                    "Action"
                } else {
                    "Proposed action"
                },
                a.instruction
            );
            if let Some(value) = &a.value {
                let _ = writeln!(
                    out,
                    "    Target: {} | proposed value: {}",
                    a.target,
                    match value {
                        Value::Boolean(value) => value.to_string(),
                        Value::Integer(n) => n.to_string(),
                        Value::Tokens(tokens) if a.target == "steam.wrapper_position" =>
                            tokens.join(" "),
                        Value::Tokens(tokens) => tokens.join(","),
                        Value::Unknown => "unknown".into(),
                    }
                );
            }
            for condition in &a.conditions {
                let _ = writeln!(out, "    Condition: {condition}");
            }
            if let Some(rollback) = &a.rollback {
                let _ = writeln!(out, "    Undo: {rollback}");
            }
        }
        let _ = writeln!(out, "    Why: {}", f.rationale);
        for b in &f.basis {
            let _ = writeln!(out, "    Collected basis: {b}");
        }
        for m in &f.missing {
            let _ = writeln!(out, "    Missing for this decision: {m}");
        }
        for l in &f.limitations {
            let _ = writeln!(out, "    Limit: {l}");
        }
        for c in &f.related_cases {
            let _ = writeln!(
                out,
                "    Related case {} ({}): {}",
                c.id, c.source, c.outcome
            );
            for d in &c.comparisons {
                let _ = writeln!(
                    out,
                    "      {} [{}]: reported {}; collected {}",
                    d.dimension,
                    d.comparison.as_str(),
                    d.reported,
                    d.collected.as_deref().unwrap_or("not established")
                );
            }
        }
        let _ = writeln!(
            out,
            "    Sources: {} | evidence strength: {:?} (not measured on this machine)",
            f.sources.join(", "),
            f.evidence_strength
        );
    }
    if report.preview || report.findings.iter().any(|f| f.action.is_some()) {
        for s in report
            .sources
            .iter()
            .filter(|s| report.findings.iter().any(|f| f.sources.contains(&s.id)))
        {
            let _ = writeln!(
                out,
                "  {}: {}\n    {} | checked {}\n    Scope: {}",
                s.id, s.url, s.revision, s.checked, s.scope
            );
        }
    }
    let _ = writeln!(
        out,
        "  Advice catalog: {} | sha256: {}",
        report.catalog_version, report.catalog_sha256
    );
    out
}

pub fn is_advice_key(key: &str) -> bool {
    gsa_launch::env_registry::is_advice_key(key)
}

/// Closed, bounded scalar/token allowlists. Never retain a raw value or command.
pub fn parse_advice_declaration(key: &str, raw: &str, source: &str) -> Option<Declaration> {
    if !is_advice_key(key) {
        return None;
    }
    let value = if matches!(key, "WINEDLLOVERRIDES" | "VKD3D_FILTER_DEVICE_NAME") {
        // Only its presence is relevant. DLL names and override text stay private.
        Value::Unknown
    } else if key == "VKD3D_CONFIG" {
        gsa_launch::env_registry::vkd3d_config_tokens(raw)
            .filter(|tokens| !tokens.is_empty())
            .map(|tokens| Value::Tokens(tokens.into_iter().map(str::to_owned).collect()))
            .unwrap_or(Value::Unknown)
    } else if key == "VKD3D_SWAPCHAIN_PRESENT_MODE" {
        gsa_launch::env_registry::vkd3d_swapchain_present_mode(raw)
            .map(|canonical| Value::Tokens(vec![canonical.to_owned()]))
            .unwrap_or(Value::Unknown)
    } else if matches!(
        key,
        "MESA_SHADER_CACHE_MAX_SIZE"
            | "__GL_SHADER_DISK_CACHE_SIZE"
            | "AMD_VULKAN_ICD"
            | "DXVK_FILTER_DEVICE_NAME"
            | "MESA_VK_WSI_PRESENT_MODE"
            | "VKD3D_FEATURE_LEVEL"
            | "VKD3D_DISABLE_EXTENSIONS"
            | "DXVK_NVAPI_DRS_SETTINGS"
            | "NVPRESENT_QUEUE_FAMILY"
            | "SDL_VIDEO_DRIVER"
            | "SDL_AUDIO_DRIVER"
            | "SDL_VIDEODRIVER"
    ) {
        gsa_launch::env_registry::graphics_literal(key, raw)
            .map(|v| Value::Tokens(vec![v]))
            .unwrap_or(Value::Unknown)
    } else if key == "PROTON_FSR4_MODEL" {
        gsa_launch::env_registry::proton_fsr4_model(raw)
            .map(|v| Value::Tokens(vec![v.to_owned()]))
            .unwrap_or(Value::Unknown)
    } else if key == "WINE_AUDIO_DRIVER" {
        gsa_launch::env_registry::wine_audio_driver(raw)
            .map(|v| Value::Tokens(vec![v.to_owned()]))
            .unwrap_or(Value::Unknown)
    } else if matches!(key, "WAYLANDDRV_PRIMARY_MONITOR" | "PROTON_WAYLAND_MONITOR") {
        gsa_launch::env_registry::validate_connector_name(raw)
            .ok()
            .map(|v| Value::Tokens(vec![v]))
            .unwrap_or(Value::Unknown)
    } else if key == "WINEDEBUG" {
        gsa_launch::env_registry::validate_winedebug(raw)
            .ok()
            .map(|v| Value::Tokens(vec![v]))
            .unwrap_or(Value::Unknown)
    } else if matches!(
        key,
        "PROTON_DLSS_UPGRADE"
            | "PROTON_FSR4_UPGRADE"
            | "PROTON_FSR4_RDNA3_UPGRADE"
            | "PROTON_XESS_UPGRADE"
            | "PROTON_MLFG_UPGRADE"
    ) {
        match gsa_launch::env_registry::validate_bool_or_version_pin(raw) {
            Ok(val) if val == "0" => Value::Integer(0),
            Ok(val) if val == "1" => Value::Integer(1),
            Ok(pin) => Value::Tokens(vec![pin]),
            Err(_) => Value::Unknown,
        }
    } else if key == "VKD3D_LOW_LATENCY_OFFSET" {
        crate::launch::decimal_integer(raw)
            .filter(|n| (-1..=65536).contains(n))
            .map(Value::Integer)
            .unwrap_or(Value::Unknown)
    } else {
        raw.parse::<i32>()
            .ok()
            .filter(|n| (-1..=65536).contains(n))
            .map(Value::Integer)
            .unwrap_or(Value::Unknown)
    };
    Some(Declaration {
        value,
        source: source.into(),
        kind: FactKind::Configured,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_advice_declaration_covers_track1_and_track4_keys() {
        assert_eq!(
            parse_advice_declaration("DXVK_FILTER_DEVICE_NAME", "NVIDIA GeForce RTX 4090", "test")
                .unwrap()
                .value,
            Value::Tokens(vec!["NVIDIA GeForce RTX 4090".into()])
        );
        assert_eq!(
            parse_advice_declaration("DXVK_FILTER_DEVICE_NAME", "bad;cmd", "test")
                .unwrap()
                .value,
            Value::Unknown
        );
        assert_eq!(
            parse_advice_declaration("MANGOHUD", "1", "test")
                .unwrap()
                .value,
            Value::Integer(1)
        );
        assert_eq!(
            parse_advice_declaration("MANGOHUD_DLSYM", "1", "test")
                .unwrap()
                .value,
            Value::Integer(1)
        );
        assert_eq!(
            parse_advice_declaration("ENABLE_VKBASALT", "1", "test")
                .unwrap()
                .value,
            Value::Integer(1)
        );
        assert_eq!(
            parse_advice_declaration("MESA_VK_WSI_PRESENT_MODE", "MAILBOX", "test")
                .unwrap()
                .value,
            Value::Tokens(vec!["mailbox".into()])
        );
        assert_eq!(
            parse_advice_declaration("PROTON_DLSS_UPGRADE", "310.2.1", "test")
                .unwrap()
                .value,
            Value::Tokens(vec!["310.2.1".into()])
        );
        assert_eq!(
            parse_advice_declaration("PROTON_DLSS_UPGRADE", "1", "test")
                .unwrap()
                .value,
            Value::Integer(1)
        );
        assert_eq!(
            parse_advice_declaration("PROTON_FSR4_MODEL", "INT8_LITE", "test")
                .unwrap()
                .value,
            Value::Tokens(vec!["int8_lite".into()])
        );
        assert_eq!(
            parse_advice_declaration("PROTON_VKD3D_HEAP", "1", "test")
                .unwrap()
                .value,
            Value::Integer(1)
        );
        assert_eq!(
            parse_advice_declaration("NVPRESENT_ENABLE_SMOOTH_MOTION", "1", "test")
                .unwrap()
                .value,
            Value::Integer(1)
        );
        assert!(parse_advice_declaration("GAMEID", "umu-123", "test").is_none());
        assert!(parse_advice_declaration("STORE", "gog", "test").is_none());
    }
}
