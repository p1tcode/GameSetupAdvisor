//! Same-target and conflict-group action resolver for proactive and declarative advice.
use super::catalog::Catalog;
use gsa_core::advice_model::{Action, Finding, Operation, Status, Value};
use gsa_launch::env_registry;
use std::collections::BTreeMap;

fn conflict_buckets(finding: &Finding, action: &Action, catalog: &Catalog) -> Vec<String> {
    if matches!(action.operation, Operation::Keep | Operation::Trial) {
        return Vec::new();
    }
    let mut buckets = Vec::with_capacity(4);
    if !action.target.is_empty() {
        buckets.push(format!("target:{}", action.target));
    }
    // Expand synthetic multi-key removals (e.g. `proton.ntsync_conflicts`,
    // `graphics.leftover_debug_flags`, `proton.unsupported_flags`) so they share
    // target buckets with single-variable findings.
    if action.operation == Operation::RemoveDeclaration
        && let Some(Value::Tokens(tokens)) = &action.value
    {
        for token in tokens {
            if !token.is_empty() && token != &action.target {
                buckets.push(format!("target:{token}"));
            }
        }
    }
    if action.operation != Operation::RemoveDeclaration {
        let rule = catalog.rules.iter().find(|r| r.id == finding.rule_id);
        let group = rule
            .and_then(|r| r.conflict_group.as_deref())
            .or_else(|| env_registry::conflict_group_for(&action.target))
            .or_else(|| {
                matches!(
                    action.target.as_str(),
                    "game-performance" | "gamemoderun" | "launcher.gamemode"
                )
                .then_some("cpu_power_wrapper")
            });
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

fn is_same_mutation(winner: &Action, candidate: &Action) -> bool {
    winner.target == candidate.target
        && winner.operation == candidate.operation
        && (winner.value == candidate.value || winner.operation == Operation::RemoveDeclaration)
}

/// Resolve conflicting actionable mutations targeting the same setting or conflict group.
/// Candidates are evaluated in descending priority order so a downgraded finding never
/// transitively suppresses a third finding in another bucket.
pub(crate) fn resolve_conflicts(findings: &mut Vec<Finding>, catalog: &Catalog) {
    // Deduplicate generic `proton.unsupported_flag` removals BEFORE bucket conflict resolution
    // so trimming an already-covered variable (e.g. PROTON_FSR4_UPGRADE removed by
    // proton.fsr4_upgrade) leaves any remaining unsupported variables (e.g. PROTON_USE_SDL)
    // intact instead of downgrading the whole bundle to Keep.
    let specialized_removed: std::collections::BTreeSet<String> = findings
        .iter()
        .filter(|f| f.rule_id != "proton.unsupported_flag")
        .filter_map(|f| f.action.as_ref())
        .filter(|a| a.operation == Operation::RemoveDeclaration)
        .flat_map(|a| {
            let mut vars = Vec::new();
            if !a.target.is_empty() {
                vars.push(a.target.clone());
            }
            if let Some(Value::Tokens(tokens)) = &a.value {
                vars.extend(tokens.iter().cloned());
            }
            vars
        })
        .collect();
    if !specialized_removed.is_empty() {
        findings.retain_mut(|f| {
            if f.rule_id != "proton.unsupported_flag" {
                return true;
            }
            let Some(act) = f.action.as_mut() else {
                return true;
            };
            if act.operation != Operation::RemoveDeclaration {
                return true;
            }
            let targets: Vec<String> = match &act.value {
                Some(Value::Tokens(tokens)) if !tokens.is_empty() => tokens.clone(),
                _ => vec![act.target.clone()],
            };
            let remaining: Vec<String> = targets
                .into_iter()
                .filter(|t| !specialized_removed.contains(t))
                .collect();
            if remaining.is_empty() {
                return false;
            }
            if remaining.len() == 1 {
                act.target = remaining[0].clone();
                act.value = Some(Value::Tokens(remaining));
            } else {
                act.target = "proton.unsupported_flags".into();
                act.value = Some(Value::Tokens(remaining));
            }
            true
        });
    }

    let mut candidates: Vec<(usize, i32, String, Vec<String>)> = findings
        .iter()
        .enumerate()
        .filter_map(|(idx, finding)| {
            let action = finding.action.as_ref()?;
            if !matches!(
                action.operation,
                Operation::Set | Operation::RemoveDeclaration
            ) {
                return None;
            }
            let buckets = conflict_buckets(finding, action, catalog);
            if buckets.is_empty() {
                return None;
            }
            Some((
                idx,
                rule_priority(&finding.rule_id, catalog),
                finding.rule_id.clone(),
                buckets,
            ))
        })
        .collect();

    // Deterministic descending priority order; tie-break alphabetically by rule_id then index.
    candidates.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.2.cmp(&b.2))
            .then(a.0.cmp(&b.0))
    });

    let mut claimed: BTreeMap<String, (usize, i32, String)> = BTreeMap::new();
    let mut losers: Vec<(usize, String, String)> = Vec::new();

    for (idx, prio, rule_id, buckets) in candidates {
        let Some(action) = findings[idx].action.as_ref() else {
            continue;
        };
        let mut winning_conflict: Option<(i32, String)> = None;
        for bucket in &buckets {
            let Some(&(winner_idx, winner_prio, ref winner_id)) = claimed.get(bucket) else {
                continue;
            };
            if winner_idx == idx {
                continue;
            }
            let same = findings[winner_idx]
                .action
                .as_ref()
                .is_some_and(|wa| is_same_mutation(wa, action));
            if !same {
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
        } else {
            for bucket in buckets {
                claimed
                    .entry(bucket)
                    .or_insert_with(|| (idx, prio, rule_id.clone()));
            }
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
    use gsa_core::model::EvidenceStrength;

    fn make_finding(rule_id: &str, action: Action) -> Finding {
        Finding {
            rule_id: rule_id.into(),
            rule_version: 1,
            title: rule_id.into(),
            status: Status::Recommended,
            review: None,
            evidence_strength: EvidenceStrength::A,
            rationale: rule_id.into(),
            basis: Vec::new(),
            limitations: Vec::new(),
            missing: Vec::new(),
            sources: Vec::new(),
            related_cases: Vec::new(),
            action: Some(action),
            proposed_action: None,
        }
    }

    #[test]
    fn resolve_conflicts_reconciles_set_vs_remove_on_same_target_with_conflict_group() {
        let catalog = Catalog::builtin_cached().expect("builtin catalog");
        let mut findings = vec![
            make_finding(
                "proton.ntsync",
                Action {
                    operation: Operation::Set,
                    target: "PROTON_USE_NTSYNC".into(),
                    value: Some(Value::Integer(1)),
                    instruction: "Set PROTON_USE_NTSYNC=1".into(),
                    conditions: Vec::new(),
                    rollback: None,
                },
            ),
            make_finding(
                "synthetic.remove_ntsync",
                Action {
                    operation: Operation::RemoveDeclaration,
                    target: "PROTON_USE_NTSYNC".into(),
                    value: None,
                    instruction: "Remove PROTON_USE_NTSYNC".into(),
                    conditions: Vec::new(),
                    rollback: None,
                },
            ),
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

    #[test]
    fn downgraded_finding_does_not_transitively_suppress_third_finding_and_expands_tokens() {
        let catalog = Catalog::builtin_cached().expect("builtin catalog");
        // High-priority proton.ntsync (Set PROTON_USE_NTSYNC=1) beats a synthetic multi-key
        // removal covering [PROTON_USE_NTSYNC, DXVK_HUD]. Because the multi-key removal loses,
        // it must NOT suppress an independent lower-priority finding targeting DXVK_HUD.
        let mut findings = vec![
            make_finding(
                "proton.ntsync",
                Action {
                    operation: Operation::Set,
                    target: "PROTON_USE_NTSYNC".into(),
                    value: Some(Value::Integer(1)),
                    instruction: "Set PROTON_USE_NTSYNC=1".into(),
                    conditions: Vec::new(),
                    rollback: None,
                },
            ),
            make_finding(
                "synthetic.a_multi_remove",
                Action {
                    operation: Operation::RemoveDeclaration,
                    target: "proton.synthetic_bundle".into(),
                    value: Some(Value::Tokens(vec![
                        "PROTON_USE_NTSYNC".into(),
                        "DXVK_HUD".into(),
                    ])),
                    instruction: "Remove PROTON_USE_NTSYNC and DXVK_HUD".into(),
                    conditions: Vec::new(),
                    rollback: None,
                },
            ),
            make_finding(
                "synthetic.z_dxvk_hud_set",
                Action {
                    operation: Operation::Set,
                    target: "DXVK_HUD".into(),
                    value: Some(Value::Tokens(vec!["fps".into()])),
                    instruction: "Set DXVK_HUD=fps".into(),
                    conditions: Vec::new(),
                    rollback: None,
                },
            ),
        ];

        resolve_conflicts(&mut findings, catalog);
        assert_eq!(
            findings[0].action.as_ref().unwrap().operation,
            Operation::Set
        );
        assert_eq!(
            findings[1].action.as_ref().unwrap().operation,
            Operation::Keep,
            "multi-key removal overlapping PROTON_USE_NTSYNC must lose to proton.ntsync"
        );
        assert_eq!(
            findings[2].action.as_ref().unwrap().operation,
            Operation::Set,
            "downgraded loser must not transitively suppress DXVK_HUD finding"
        );

        // CPU wrapper conflict group: game-performance vs gamemoderun reconcile cleanly
        let mut wrappers = vec![
            make_finding(
                "cpu.power_wrapper",
                Action {
                    operation: Operation::Set,
                    target: "game-performance".into(),
                    value: Some(Value::Boolean(true)),
                    instruction: "Add game-performance".into(),
                    conditions: Vec::new(),
                    rollback: None,
                },
            ),
            make_finding(
                "synthetic.gamemode_wrapper",
                Action {
                    operation: Operation::Set,
                    target: "gamemoderun".into(),
                    value: Some(Value::Boolean(true)),
                    instruction: "Add gamemoderun".into(),
                    conditions: Vec::new(),
                    rollback: None,
                },
            ),
        ];
        resolve_conflicts(&mut wrappers, catalog);
        assert_eq!(
            wrappers[0].action.as_ref().unwrap().operation,
            Operation::Set
        );
        assert_eq!(
            wrappers[1].action.as_ref().unwrap().operation,
            Operation::Keep
        );
    }
}
