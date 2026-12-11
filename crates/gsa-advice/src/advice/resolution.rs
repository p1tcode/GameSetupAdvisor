//! Same-target and conflict-group action resolver for proactive and declarative advice.
use super::catalog::Catalog;
use gsa_core::advice_model::{Action, Finding, Operation, Status};
use gsa_launch::env_registry;
use std::collections::BTreeMap;

fn conflict_bucket(finding: &Finding, action: &Action, catalog: &Catalog) -> Option<String> {
    if matches!(action.operation, Operation::Keep | Operation::Trial) {
        return None;
    }
    let rule = catalog.rules.iter().find(|r| r.id == finding.rule_id);
    if let Some(group) = rule.and_then(|r| r.conflict_group.as_deref()) {
        return if action.operation == Operation::RemoveDeclaration {
            Some(format!("target:{}", action.target))
        } else {
            Some(format!("group:{group}"))
        };
    }
    if let Some(group) = env_registry::conflict_group_for(&action.target) {
        return if action.operation == Operation::RemoveDeclaration {
            Some(format!("target:{}", action.target))
        } else {
            Some(format!("group:{group}"))
        };
    }
    if !action.target.is_empty() {
        return Some(format!("target:{}", action.target));
    }
    None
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
        let Some(bucket) = conflict_bucket(finding, action, catalog) else {
            continue;
        };
        let prio = rule_priority(&finding.rule_id, catalog);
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
        let Some(bucket) = conflict_bucket(finding, action, catalog) else {
            continue;
        };
        let Some(&(winner_idx, _, ref winner_id)) = best_by_bucket.get(&bucket) else {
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
            losers.push((idx, winner_id.clone(), action.target.clone()));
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
