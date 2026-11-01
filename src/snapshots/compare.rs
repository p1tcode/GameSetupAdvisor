use super::*;
use crate::collection::AutomaticReport;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

type Projection = BTreeMap<(ChangeArea, String), Value>;
fn value(v: &impl Serialize) -> Result<Value, &'static str> {
    serde_json::to_value(v).map_err(|_| "cannot normalize snapshot comparison")
}
fn sorted(v: &impl Serialize) -> Result<Value, &'static str> {
    let Value::Array(mut values) = value(v)? else {
        return Err("invalid comparison sequence");
    };
    values.sort_by_key(Value::to_string);
    Ok(Value::Array(values))
}
fn projection(report: &AutomaticReport) -> Result<Projection, &'static str> {
    use ChangeArea::*;
    let mut p = BTreeMap::new();
    macro_rules! put {
        ($area:expr, $field:expr, $value:expr) => {
            p.insert(($area, $field.to_string()), value(&$value)?);
        };
    }
    put!(Configuration, "game.build", report.game.build);
    put!(Configuration, "launch_chain", report.launch_chain);
    put!(Configuration, "runner_selection", report.runner_selection);
    put!(Configuration, "execution", report.execution);
    if let Some(context) = &report.advice_context {
        put!(Configuration, "advice_context", context);
    }
    for (key, fact) in &report.facts.environment {
        let key_text = value(key)?;
        let key_text = key_text.as_str().ok_or("invalid environment key")?;
        put!(
            Configuration,
            format!("environment.{key_text}"),
            json!({"fact":fact,"source":report.setting_sources.get(key)})
        );
    }
    for (field, data) in [
        ("runner", value(&report.facts.runner)?),
        ("vkd3d", value(&report.facts.vkd3d)?),
        ("runner_script", value(&report.facts.runner_script)?),
        (
            "bundled_low_latency",
            value(&report.facts.bundled_low_latency)?,
        ),
        ("features", value(&report.facts.features)?),
        ("declared_system", value(&report.facts.system)?),
    ] {
        put!(Configuration, field, data);
    }
    for (name, map) in [
        ("tools", value(&report.configured_tools)?),
        ("game", value(&report.game_declarations)?),
        ("nvapi", value(&report.nvapi.declarations)?),
    ] {
        for (key, v) in map.as_object().ok_or("invalid declaration map")? {
            put!(Configuration, format!("{name}.{key}"), v);
        }
    }
    put!(System, "kernel", report.system.kernel);
    put!(System, "session", report.system.session);
    put!(System, "gpus", sorted(&report.system.gpus)?);
    put!(
        System,
        "vulkan_manifest_api_versions",
        sorted(&report.system.vulkan_manifest_api_versions)?
    );

    // Anonymous slots are scan positions, not persistent file identities. Match
    // included inventory by area/role/content hash and preserve multiplicity.
    let mut counts: BTreeMap<String, (Value, u32)> = BTreeMap::new();
    let mut issues: BTreeMap<String, u32> = BTreeMap::new();
    let mut nvapi = Vec::new();
    for binary in &report.binaries {
        let file = &binary.result;
        let area = value(&binary.area)?;
        let area = area.as_str().ok_or("invalid binary area")?;
        if file.issue.is_none()
            && let (Some(hash), Some(evidence)) = (&file.sha256, &file.evidence)
        {
            let key = format!("inventory.{area}.{}.{}", binary.role, hash.as_str());
            let entry = counts.entry(key).or_insert((json!({"architecture":evidence.architecture,"fixed_version":evidence.fixed_version,"size":file.identity.as_ref().map(|i|i.size)}),0));
            entry.1 += 1;
            if binary.role == "nvapi_component" {
                let identified = report
                    .nvapi
                    .copies
                    .iter()
                    .find(|c| c.area == binary.area && c.slot == file.slot)
                    .and_then(|c| c.exact_release_artifact.as_ref());
                nvapi.push(json!({"area":binary.area,"sha256":hash,"identity":identified}));
            }
        } else {
            let key = format!("{area}.{}.{}", binary.role, value(&file.issue)?);
            *issues.entry(key).or_default() += 1;
        }
    }
    for (key, (metadata, count)) in counts {
        put!(Components, key, json!({"metadata":metadata,"copies":count}));
    }
    put!(Coverage, "binary_issues", issues);
    put!(Coverage, "status", report.status);
    put!(
        Coverage,
        "guard",
        json!({"state":report.guard.state,"reason":report.guard.reason,"partial_process_insight":report.guard.partial_insight_processes > 0})
    );
    put!(Coverage, "gaps", sorted(&report.coverage)?);
    put!(Coverage, "diagnostics", report.facts.diagnostics);
    put!(Coverage, "integration", report.integration);
    let observations: Vec<_> = report
        .observations
        .iter()
        .map(|o| json!({"source":o.source,"method":o.method,"kind":o.kind}))
        .collect();
    put!(Coverage, "observed_sources", sorted(&observations)?);
    put!(Knowledge, "tool_version", report.tool_version);
    put!(
        Knowledge,
        "settings_catalog",
        json!({"version":report.knowledge_version,"sha256":report.knowledge_sha256})
    );
    put!(
        Knowledge,
        "nvapi_catalog",
        json!({"version":report.nvapi.catalog_version,"sha256":report.nvapi.catalog_sha256,"reference_release":report.nvapi.reference_release})
    );
    put!(Assessment, "nvapi.identity", sorted(&nvapi)?);
    put!(Assessment, "nvapi.context", sorted(&report.nvapi.features)?);
    put!(Knowledge, "sources", sorted(&report.sources)?);
    if let Some(advice) = &report.advice {
        put!(
            Knowledge,
            "advice_catalog",
            json!({"version":advice.catalog_version,"sha256":advice.catalog_sha256,"sources":advice.sources})
        );
        for finding in &advice.findings {
            put!(Assessment, format!("advice.{}", finding.rule_id), finding);
        }
    }
    for setting in &report.settings {
        put!(Assessment, setting.rule_id, setting);
    }
    put!(
        Assessment,
        "nvapi.recommendation",
        report.nvapi.recommendation
    );
    Ok(p)
}

pub fn compare(before: &Snapshot, after: &Snapshot) -> Result<Comparison, &'static str> {
    before.validate()?;
    after.validate()?;
    if before.capture.key != after.capture.key {
        return Err("comparison requires the same discovered game, profile and local instance");
    }
    let old = projection(&before.capture.report)?;
    let new = projection(&after.capture.report)?;
    let keys: BTreeSet<_> = old.keys().chain(new.keys()).cloned().collect();
    let changes: Vec<_> = keys
        .into_iter()
        .filter_map(|key| {
            let (before, after) = (old.get(&key), new.get(&key));
            (before != after).then(|| Change {
                area: key.0,
                field: key.1,
                before: before.cloned(),
                after: after.cloned(),
            })
        })
        .collect();
    Ok(Comparison {
        schema_version: SchemaVersion::V1,
        envelope: ComparisonEnvelope::SnapshotComparison,
        before: before.id.clone(),
        after: after.id.clone(),
        key: before.capture.key.clone(),
        before_status: before.capture.report.status,
        after_status: after.capture.report.status,
        setup_changed: changes.iter().any(|c| {
            matches!(
                c.area,
                ChangeArea::Configuration | ChangeArea::Components | ChangeArea::System
            )
        }),
        coverage_changed: changes.iter().any(|c| c.area == ChangeArea::Coverage),
        knowledge_changed: changes.iter().any(|c| c.area == ChangeArea::Knowledge),
        changes,
    })
}

pub fn comparison_text(report: &Comparison) -> String {
    let mut out = format!(
        "Snapshot comparison — {}\nBefore: {} ({})\nAfter: {} ({})\n",
        report.key.game,
        report.before,
        serde_json::to_value(report.before_status)
            .unwrap()
            .as_str()
            .unwrap(),
        report.after,
        serde_json::to_value(report.after_status)
            .unwrap()
            .as_str()
            .unwrap()
    );
    if report.changes.is_empty() {
        out.push_str("No comparable evidence changes.\n");
    }
    for change in &report.changes {
        let area = serde_json::to_value(change.area).unwrap();
        let _ = writeln!(
            out,
            "\n{} — {}\n  before: {}\n  after: {}",
            area.as_str().unwrap(),
            serde_json::to_string(&change.field).unwrap(),
            change
                .before
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_else(|| "not recorded".into()),
            change
                .after
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_else(|| "not recorded".into())
        );
    }
    out.push_str("\nChanges describe recorded evidence, not performance or causality. Missing inventory may reflect coverage; anonymous file slots are not matched across snapshots.\n");
    out
}
