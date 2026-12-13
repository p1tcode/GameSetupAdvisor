//! Immutable redacted automatic assessments and offline history operations.
#![cfg_attr(not(test), warn(clippy::unwrap_used, clippy::expect_used))]
mod compare;
mod model;
mod store;
pub use compare::{compare, comparison_text};
pub use model::*;
#[doc(hidden)]
pub use store::SnapshotLookup;
pub use store::Store;

use gsa_collect::{catalog::Catalog, collection};
use gsa_core::model::SchemaVersion;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_ms() -> Result<u64, &'static str> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "system clock precedes the Unix epoch")?
        .as_millis()
        .try_into()
        .map_err(|_| "system clock is out of range")
}
/// Recursively sort all JSON object keys lexicographically so canonical encoding
/// remains deterministic even when `serde_json/preserve_order` is active.
pub fn sort_json_keys(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Array(items) => {
            for item in items {
                sort_json_keys(item);
            }
        }
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(String, serde_json::Value)> =
                std::mem::take(map).into_iter().collect();
            entries.sort_by(|(a, _), (b, _)| a.cmp(b));
            for (key, mut child) in entries {
                sort_json_keys(&mut child);
                map.insert(key, child);
            }
        }
        _ => {}
    }
}

pub(crate) fn canonical_sorted_value(
    value: &impl Serialize,
) -> Result<serde_json::Value, &'static str> {
    // Round-trip via serde_json::Value and sort object keys recursively so
    // canonical bytes match regardless of struct-field order or preserve_order.
    let mut v = serde_json::to_value(value).map_err(|_| "cannot encode snapshot data")?;
    sort_json_keys(&mut v);
    Ok(v)
}

pub(crate) fn encode_sorted_value(value: &serde_json::Value) -> Result<Vec<u8>, &'static str> {
    serde_json::to_vec(value).map_err(|_| "cannot encode snapshot data")
}

pub(crate) fn hash_sorted_value(value: &serde_json::Value) -> Result<Id, &'static str> {
    Id::try_from(format!("{:x}", Sha256::digest(encode_sorted_value(value)?)))
}

fn canonical(value: &impl Serialize) -> Result<Vec<u8>, &'static str> {
    encode_sorted_value(&canonical_sorted_value(value)?)
}
fn hash(value: &impl Serialize) -> Result<Id, &'static str> {
    hash_sorted_value(&canonical_sorted_value(value)?)
}
impl Snapshot {
    pub fn new(capture: Capture) -> Result<Self, &'static str> {
        let snapshot = Self {
            schema_version: SchemaVersion::V1,
            envelope: SnapshotEnvelope::Snapshot,
            id: hash(&capture)?,
            capture,
        };
        snapshot.validate()?;
        Ok(snapshot)
    }
    pub(crate) fn validate_metadata(&self) -> Result<(), &'static str> {
        if self.capture.key.game.to_string() != self.capture.report.game.key
            || self.capture.key.profile.to_string() != "automatic"
            || self.capture.finished_unix_ms < self.capture.started_unix_ms
        {
            return Err("snapshot identity, capture interval or content hash mismatch");
        }
        Ok(())
    }
    pub fn validate(&self) -> Result<(), &'static str> {
        self.validate_metadata()?;
        if self.id != hash(&self.capture)? {
            return Err("snapshot identity, capture interval or content hash mismatch");
        }
        Ok(())
    }
}

pub fn text(snapshot: &Snapshot) -> String {
    text_with_renderer(snapshot, gsa_advice::collection_text)
}

pub fn text_with_renderer(
    snapshot: &Snapshot,
    render_report: impl FnOnce(&collection::AutomaticReport) -> String,
) -> String {
    format!(
        "Snapshot: {}\nCaptured: {}..{} Unix ms\nProfile: {}\n{}",
        snapshot.id,
        snapshot.capture.started_unix_ms,
        snapshot.capture.finished_unix_ms,
        snapshot.capture.key.profile,
        render_report(&snapshot.capture.report)
    )
}
/// Level 0: reuse captured facts with current catalogs; no collection or writes.
pub fn reassess(snapshot: &Snapshot) -> Result<Reassessment, &'static str> {
    snapshot.validate()?;
    let report = &snapshot.capture.report;
    let catalog = Catalog::builtin()?;
    let native = report.native_scope();
    let settings = Vec::new();
    let (nvapi, nvapi_sources) = collection::nvapi::assess_scoped(
        &report.inspection.binaries,
        report.configuration.nvapi.declarations.clone(),
        native,
    )?;
    let mut sources = catalog.sources.clone();
    sources.extend(nvapi_sources);
    Ok(Reassessment {
        schema_version: SchemaVersion::V1,
        envelope: ReassessmentEnvelope::SnapshotReassessment,
        based_on: snapshot.id.clone(),
        key: snapshot.capture.key.clone(),
        captured_status: report.status,
        execution: report.runner.execution.clone(),
        tool_version: gsa_core::VERSION.into(),
        knowledge_version: catalog.version,
        knowledge_sha256: Catalog::builtin_hash(),
        settings,
        nvapi,
        sources,
        advice: Some(gsa_advice::advice::assess(report, false)?),
    })
}
#[cfg(feature = "schema")]
pub fn schema() -> schemars::Schema {
    let mut schema = schemars::schema_for!(Snapshot);
    // Embedded reports share this root's definitions. Their standalone $id
    // would otherwise redirect local references to a nonexistent inner $defs.
    if let Some(serde_json::Value::Object(definitions)) =
        schema.as_object_mut().and_then(|o| o.get_mut("$defs"))
    {
        for definition in definitions.values_mut() {
            if let Some(object) = definition.as_object_mut() {
                object.remove("$id");
            }
        }
    }
    schema
}
#[cfg(feature = "schema")]
pub fn comparison_schema() -> schemars::Schema {
    schemars::schema_for!(Comparison)
}
#[cfg(feature = "schema")]
pub fn reassessment_schema() -> schemars::Schema {
    schemars::schema_for!(Reassessment)
}

#[cfg(test)]
mod tests;
