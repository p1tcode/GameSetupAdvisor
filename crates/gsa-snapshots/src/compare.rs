use super::*;
use gsa_collect::collection::AutomaticReport;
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
    if let Some(saved) = gsa_collect::collection::cyberpunk::saved(report) {
        put!(Configuration, "cyberpunk.frame_generation", saved.display());
    }
    put!(Configuration, "launch_chain", report.launch.chain);
    if !report.launch.wrapper_files.is_empty() {
        put!(Components, "wrapper_files", report.launch.wrapper_files);
    }
    if !report.launch.environment_layers.is_empty() {
        put!(
            Configuration,
            "environment_layers",
            report.launch.environment_layers
        );
    }
    if !report.configuration.pacing.is_empty() {
        put!(Configuration, "pacing", report.configuration.pacing);
    }
    if !report.configuration.graphics.is_empty() {
        put!(
            Configuration,
            "graphics_configuration",
            report.configuration.graphics
        );
    }
    if !report.configuration.proton.is_empty() {
        put!(
            Configuration,
            "proton_configuration",
            report.configuration.proton
        );
    }
    if !report.launch.goverlay_profiles.is_empty() {
        put!(
            Configuration,
            "goverlay_profiles",
            report.launch.goverlay_profiles
        );
    }
    if report.launch.launcher_configuration.is_some() {
        put!(
            Configuration,
            "launcher_configuration",
            report.launch.launcher_configuration
        );
    }
    if report.inspection.session_log.is_some() {
        put!(
            Coverage,
            "historical_session_log",
            report.inspection.session_log
        );
    }
    if report.inspection.goal.target_fps.is_some() {
        put!(
            Coverage,
            "user_goal.target_fps",
            report.inspection.goal.target_fps
        );
    }
    if report.inspection.goal.maximum_fps {
        put!(
            Coverage,
            "user_goal.maximum_fps",
            report.inspection.goal.maximum_fps
        );
    }
    if let Some(controllers) = &report.inspection.controllers {
        put!(
            Configuration,
            "controllers.gamemode_configs",
            controllers.gamemode_configs
        );
        put!(Coverage, "controllers.observed", controllers.observed);
        if !controllers.name_only.is_empty() {
            put!(Coverage, "controllers.name_only", controllers.name_only);
        }
        put!(Coverage, "controllers.scan_issue", controllers.scan_issue);
        if !controllers.ananicy_configs.is_empty() {
            put!(
                Configuration,
                "controllers.ananicy_configs",
                controllers.ananicy_configs
            );
        }
        if let Some(rules) = &controllers.game_rules {
            put!(
                Configuration,
                "controllers.game_rules.matches",
                rules.matches
            );
            put!(
                Coverage,
                "controllers.game_rules.files_read",
                rules.files_read
            );
            put!(
                Coverage,
                "controllers.game_rules.rules_issue",
                rules.rules_issue
            );
            put!(
                Coverage,
                "controllers.game_rules.game_scan_issue",
                rules.game_scan_issue
            );
        }
        if let Some(power) = &controllers.power {
            put!(Configuration, "controllers.power.gamemode", power.gamemode);
            put!(
                Components,
                "controllers.power.game_performance",
                power.game_performance
            );
            put!(
                System,
                "controllers.power.cpu_policies",
                sorted(&power.policies)?
            );
            put!(
                Coverage,
                "controllers.power.wrapper_issue",
                power.wrapper_issue
            );
            put!(
                Coverage,
                "controllers.power.policies_issue",
                power.policies_issue
            );
        }
        if let Some(falcond) = &controllers.falcond {
            put!(
                Configuration,
                "controllers.falcond.enable_performance_mode",
                falcond.enable_performance_mode
            );
            put!(
                Configuration,
                "controllers.falcond.profile_mode",
                falcond.profile_mode
            );
            put!(
                Configuration,
                "controllers.falcond.matches",
                falcond.matches
            );
            put!(
                Configuration,
                "controllers.falcond.proton_fallback",
                falcond.proton_fallback
            );
            put!(
                Coverage,
                "controllers.falcond.files_read",
                falcond.files_read
            );
            put!(
                Coverage,
                "controllers.falcond.config_issue",
                falcond.config_issue
            );
            put!(
                Coverage,
                "controllers.falcond.profiles_issue",
                falcond.profiles_issue
            );
            put!(
                Coverage,
                "controllers.falcond.game_scan_issue",
                falcond.game_scan_issue
            );
        }
    }
    put!(Configuration, "runner_selection", report.runner.selection);
    if !report.runner.components.is_empty() {
        put!(Configuration, "runner_components", report.runner.components);
    }
    put!(Configuration, "execution", report.runner.execution);
    if let Some(context) = &report.assessment.advice_context {
        put!(Configuration, "advice_context", context);
    }
    for (key, fact) in &report.launch.facts.environment {
        let key_text = value(key)?;
        let key_text = key_text.as_str().ok_or("invalid environment key")?;
        put!(
            Configuration,
            format!("environment.{key_text}"),
            json!({"fact":fact,"source":report.launch.setting_sources.get(key)})
        );
    }
    for (field, data) in [
        ("runner", value(&report.launch.facts.runner)?),
        ("vkd3d", value(&report.launch.facts.vkd3d)?),
        ("runner_script", value(&report.launch.facts.runner_script)?),
        (
            "bundled_low_latency",
            value(&report.launch.facts.bundled_low_latency)?,
        ),
        ("features", value(&report.launch.facts.features)?),
        ("declared_system", value(&report.launch.facts.system)?),
    ] {
        put!(Configuration, field, data);
    }
    for (name, map) in [
        ("tools", value(&report.configuration.tools)?),
        ("game", value(&report.configuration.game_declarations)?),
        ("nvapi", value(&report.configuration.nvapi.declarations)?),
    ] {
        for (key, v) in map.as_object().ok_or("invalid declaration map")? {
            put!(Configuration, format!("{name}.{key}"), v);
        }
    }
    put!(System, "kernel", report.system.kernel);
    put!(System, "session", report.system.session);
    // A PCI name-database update changes labels, not installed hardware or drivers.
    let mut gpus = report.system.gpus.clone();
    for gpu in &mut gpus {
        gpu.name = None;
    }
    put!(System, "gpus", sorted(&gpus)?);
    if let Some(inventory) = &report.system.pci_inventory {
        put!(Coverage, "pci_inventory", inventory);
    }
    put!(
        System,
        "vulkan_manifest_api_versions",
        sorted(&report.system.vulkan_manifest_api_versions)?
    );
    if !report.system.vulkan_devices.is_empty() {
        put!(
            System,
            "vulkan_devices",
            sorted(&report.system.vulkan_devices)?
        );
    }
    if let Some(defaults) = &report.runner.app_defaults {
        put!(Components, "runner_app_defaults", defaults);
    }
    if !report.runner.local_protonfixes.is_empty() {
        put!(
            Components,
            "local_protonfixes",
            report.runner.local_protonfixes
        );
    }
    if let Some(caps) = &report.runner.capabilities {
        put!(Components, "runner_capabilities", caps);
    }
    if let Some(caps) = &report.system.host_capabilities {
        put!(System, "host_capabilities", caps);
    }
    if let Some(telemetry) = &report.system.telemetry {
        put!(System, "telemetry", telemetry);
    }
    if !report.inspection.anti_cheat_hints.is_empty() {
        put!(
            Components,
            "anti_cheat_hints",
            sorted(&report.inspection.anti_cheat_hints)?
        );
    }
    if let Some(mod_hygiene) = &report.inspection.mod_hygiene {
        put!(Components, "mod_hygiene", mod_hygiene);
    }

    // Anonymous slots are scan positions, not persistent file identities. Match
    // included inventory by area/role/content hash and preserve multiplicity.
    let mut counts: BTreeMap<String, (Value, u32)> = BTreeMap::new();
    let mut issues: BTreeMap<String, u32> = BTreeMap::new();
    let mut nvapi = Vec::new();
    for binary in &report.inspection.binaries {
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
                    .configuration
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
    put!(Coverage, "gaps", sorted(&report.evidence.coverage)?);
    put!(Coverage, "diagnostics", report.launch.facts.diagnostics);
    put!(Coverage, "integration", report.integration);
    let observations: Vec<_> = report
        .evidence
        .observations
        .iter()
        .map(|o| json!({"source":o.source,"method":o.method,"kind":o.kind}))
        .collect();
    put!(Coverage, "observed_sources", sorted(&observations)?);
    put!(Knowledge, "tool_version", report.tool_version);
    put!(
        Knowledge,
        "settings_catalog",
        json!({"version":report.knowledge.version,"sha256":report.knowledge.sha256})
    );
    put!(
        Knowledge,
        "nvapi_catalog",
        json!({"version":report.configuration.nvapi.catalog_version,"sha256":report.configuration.nvapi.catalog_sha256,"reference_release":report.configuration.nvapi.reference_release})
    );
    put!(Assessment, "nvapi.identity", sorted(&nvapi)?);
    put!(
        Assessment,
        "nvapi.context",
        sorted(&report.configuration.nvapi.features)?
    );
    put!(Knowledge, "sources", sorted(&report.knowledge.sources)?);
    if let Some(advice) = &report.assessment.advice {
        put!(
            Knowledge,
            "advice_catalog",
            json!({"version":advice.catalog_version,"sha256":advice.catalog_sha256,"sources":advice.sources})
        );
        let mut grouped: BTreeMap<&str, Vec<&gsa_core::advice_model::Finding>> = BTreeMap::new();
        for finding in &advice.findings {
            grouped
                .entry(finding.rule_id.as_str())
                .or_default()
                .push(finding);
        }
        for (rule_id, mut findings) in grouped {
            if findings.len() == 1 {
                put!(Assessment, format!("advice.{rule_id}"), findings[0]);
            } else {
                findings.sort_by(|a, b| {
                    let target_a = a.action.as_ref().map(|act| act.target.as_str());
                    let target_b = b.action.as_ref().map(|act| act.target.as_str());
                    target_a.cmp(&target_b).then_with(|| a.title.cmp(&b.title))
                });
                put!(Assessment, format!("advice.{rule_id}"), findings);
            }
        }
    }
    for setting in &report.assessment.settings {
        put!(Assessment, setting.rule_id, setting);
    }
    put!(
        Assessment,
        "nvapi.recommendation",
        report.configuration.nvapi.recommendation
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
        report.before_status.as_str(),
        report.after,
        report.after_status.as_str(),
    );
    if report.changes.is_empty() {
        out.push_str("No comparable evidence changes.\n");
    }
    for change in &report.changes {
        let field =
            serde_json::to_string(&change.field).unwrap_or_else(|_| format!("{:?}", change.field));
        let _ = writeln!(
            out,
            "\n{} — {}\n  before: {}\n  after: {}",
            change.area.as_str(),
            field,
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
