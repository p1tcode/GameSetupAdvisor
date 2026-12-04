use super::*;
use std::fmt::Write;

pub fn text(report: &Report) -> String {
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
        let status = serde_json::to_value(f.status).unwrap();
        let _ = writeln!(
            out,
            "  {} [{}] — {} v{}",
            f.title,
            status.as_str().unwrap(),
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
                let status = serde_json::to_value(d.comparison).unwrap();
                let _ = writeln!(
                    out,
                    "      {} [{}]: reported {}; collected {}",
                    d.dimension,
                    status.as_str().unwrap(),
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
