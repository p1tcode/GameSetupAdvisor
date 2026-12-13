//! Same-target and conflict-group action resolver for proactive and declarative advice.
use super::catalog::Catalog;
use gsa_core::advice_model::{Action, Finding, Operation, Status};
use gsa_launch::env_registry;
use std::collections::BTreeMap;

fn conflict_buckets(finding: &Finding, action: &Action, catalog: &Catalog) -> Vec<String> {
    if matches!(action.operation, Operation::Keep | Operation::Trial) {
        return Vec::new();
    }
    let mut buckets = Vec::with_capacity(2);
    if !action.target.is_empty() {
        buckets.push(format!("target:{}", action.target));
    }
    if action.operation != Operation::RemoveDeclaration {
        let rule = catalog.rules.iter().find(|r| r.id == finding.rule_id);
        let group = rule
            .and_then(|r| r.conflict_group.as_deref())
            .or_else(|| env_registry::conflict_group_for(&action.target));
        if let Some(group) = group {
            buckets.push(format!("group:{group}"));
        }
    }
    buckets
}

fn rule_priority(rule_id: &str, catalog: &Catalog) -> i32 {
    catalog
        .rules
        .iter()
        .find(|r| r.id == rule_id)
        .map_or(0, |r| r.priority)
}

/// Resolve conflicting actionable mutations targeting the same setting or conflict group.
/// When two rules propose conflicting changes for the same target/group, the higher-priority
/// rule retains its actionable change and lower-priority findings are downgraded cleanly.
pub(crate) fn resolve_conflicts(findings: &mut [Finding], catalog: &Catalog) {
    let mut best_by_bucket: BTreeMap<String, (usize, i32, String)> = BTreeMap::new();

    for (idx, finding) in findings.iter().enumerate() {
        let Some(action) = finding.action.as_ref() else {
            continue;
        };
        if !matches!(
            action.operation,
            Operation::Set | Operation::RemoveDeclaration
        ) {
            continue;
        }
        let prio = rule_priority(&finding.rule_id, catalog);
        for bucket in conflict_buckets(finding, action, catalog) {
            match best_by_bucket.get(&bucket) {
                Some(&(best_idx, best_prio, _)) => {
                    let best_finding = &findings[best_idx];
                    let wins = prio > best_prio
                        || (prio == best_prio && finding.rule_id < best_finding.rule_id);
                    if wins {
                        best_by_bucket.insert(bucket, (idx, prio, finding.rule_id.clone()));
                    }
                }
                None => {
                    best_by_bucket.insert(bucket, (idx, prio, finding.rule_id.clone()));
                }
            }
        }
    }

    // Also identify which indices are losers due to conflict with a higher-priority winner
    // whose operation or target value differs.
    let mut losers: Vec<(usize, String, String)> = Vec::new();
    for (idx, finding) in findings.iter().enumerate() {
        let Some(action) = finding.action.as_ref() else {
            continue;
        };
        if !matches!(
            action.operation,
            Operation::Set | Operation::RemoveDeclaration
        ) {
            continue;
        }
        let mut winning_conflict: Option<(i32, String)> = None;
        for bucket in conflict_buckets(finding, action, catalog) {
            let Some(&(winner_idx, winner_prio, ref winner_id)) = best_by_bucket.get(&bucket)
            else {
                continue;
            };
            if winner_idx == idx {
                continue;
            }
            let winner_action = findings[winner_idx].action.as_ref();
            let same_mutation = winner_action.is_some_and(|wa| {
                wa.target == action.target
                    && wa.operation == action.operation
                    && (wa.value == action.value || wa.operation == Operation::RemoveDeclaration)
            });
            if !same_mutation {
                let replace = winning_conflict.as_ref().is_none_or(|(p, id)| {
                    winner_prio > *p || (winner_prio == *p && winner_id < id)
                });
                if replace {
                    winning_conflict = Some((winner_prio, winner_id.clone()));
                }
            }
        }
        if let Some((_, winner_id)) = winning_conflict {
            losers.push((idx, winner_id, action.target.clone()));
        }
    }

    for (idx, winner_id, target) in losers {
        let finding = &mut findings[idx];
        finding.status = Status::Conditional;
        finding.basis.push(format!(
            "Another recommendation ({winner_id}) already addresses {target} with higher priority."
        ));
        finding.limitations.push(format!(
            "Follow {winner_id} first before making separate changes to {target}."
        ));
        finding.action = Some(Action {
            operation: Operation::Keep,
            target: target.clone(),
            value: None,
            instruction: format!(
                "No separate change needed here; follow the higher-priority recommendation ({winner_id}) for {target}."
            ),
            conditions: vec![format!("Superseded by {winner_id} on {target}.")],
            rollback: None,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gsa_core::advice_model::Value;
    use gsa_core::model::EvidenceStrength;

    #[test]
    fn resolve_conflicts_reconciles_set_vs_remove_on_same_target_with_conflict_group() {
        let catalog = Catalog::builtin_cached().expect("builtin catalog");
        // Both findings target PROTON_USE_NTSYNC (which belongs to a conflict_group).
        let mut findings = vec![
            Finding {
                rule_id: "proton.ntsync".into(),
                rule_version: 1,
                title: "Enable NTSync".into(),
                status: Status::Recommended,
                review: None,
                evidence_strength: EvidenceStrength::A,
                rationale: "Set NTSync".into(),
                basis: Vec::new(),
                limitations: Vec::new(),
                missing: Vec::new(),
                sources: Vec::new(),
                related_cases: Vec::new(),
                action: Some(Action {
                    operation: Operation::Set,
                    target: "PROTON_USE_NTSYNC".into(),
                    value: Some(Value::Integer(1)),
                    instruction: "Set PROTON_USE_NTSYNC=1".into(),
                    conditions: Vec::new(),
                    rollback: None,
                }),
                proposed_action: None,
            },
            Finding {
                rule_id: "synthetic.remove_ntsync".into(),
                rule_version: 1,
                title: "Remove NTSync".into(),
                status: Status::Recommended,
                review: None,
                evidence_strength: EvidenceStrength::A,
                rationale: "Remove NTSync".into(),
                basis: Vec::new(),
                limitations: Vec::new(),
                missing: Vec::new(),
                sources: Vec::new(),
                related_cases: Vec::new(),
                action: Some(Action {
                    operation: Operation::RemoveDeclaration,
                    target: "PROTON_USE_NTSYNC".into(),
                    value: None,
                    instruction: "Remove PROTON_USE_NTSYNC".into(),
                    conditions: Vec::new(),
                    rollback: None,
                }),
                proposed_action: None,
            },
        ];

        resolve_conflicts(&mut findings, catalog);
        assert_eq!(
            findings[0].action.as_ref().unwrap().operation,
            Operation::Set
        );
        assert_eq!(
            findings[1].action.as_ref().unwrap().operation,
            Operation::Keep,
            "lower-priority RemoveDeclaration on same target must be downgraded against Set"
        );
    }
}
