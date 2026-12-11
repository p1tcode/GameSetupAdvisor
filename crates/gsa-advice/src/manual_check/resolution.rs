//! Same-setting advice resolution, policy v1. Source strength orders presentation;
//! it never selects a winner over conflicting or unresolved reviewed evidence.
use gsa_core::model::*;
use std::collections::{BTreeMap, BTreeSet};

fn strength(report: &SettingReport, sources: &[Source]) -> Option<EvidenceStrength> {
    if report.sources.is_empty() {
        return None;
    }
    report
        .sources
        .iter()
        .map(|id| {
            let mut matches = sources.iter().filter(|source| &source.id == id);
            let source = matches.next()?;
            matches.next().is_none().then_some(source.strength)
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()
}

fn reviewed(report: &SettingReport, sources: &[Source]) -> bool {
    report.review_status == ReviewStatus::SourceVerified
        && report.review.as_ref().is_some_and(|review| {
            !review.reviewer.trim().is_empty()
                && !review.date.is_empty()
                && review.source_revisions.len() == report.sources.len()
                && report.sources.iter().all(|id| {
                    sources.iter().any(|source| {
                        &source.id == id
                            && review
                                .source_revisions
                                .get(id)
                                .is_some_and(|revision| revision.as_str() == source.revision)
                    })
                })
        })
}

fn target(report: &SettingReport) -> Option<SettingValue> {
    if report.availability != Availability::Available
        || !matches!(
            report.assessment,
            Assessment::Suitable | Assessment::PossibleConflict
        )
    {
        return None;
    }
    let value = match report.recommendation {
        Recommendation::KeepConfigured => report.configured.value.clone(),
        Recommendation::KeepDefault => report.documented_default.clone(),
        Recommendation::ReviewManualDisable => Some(SettingValue::Boolean(false)),
        Recommendation::InsufficientBasis => None,
    }?;
    match (&report.valid_values, &value) {
        (ValueDomain::Boolean, SettingValue::Boolean(_)) => Some(value),
        (
            ValueDomain::Integer {
                minimum, maximum, ..
            },
            SettingValue::Integer(n),
        ) if (*minimum..=*maximum).contains(n) => Some(value),
        _ => None,
    }
}

pub(super) fn resolve(settings: &mut [SettingReport], sources: &[Source]) {
    let mut groups: BTreeMap<SettingId, Vec<usize>> = BTreeMap::new();
    let mut targets = Vec::with_capacity(settings.len());
    for (index, setting) in settings.iter_mut().enumerate() {
        let evidence = strength(setting, sources);
        let active = setting.review_status == ReviewStatus::SourceVerified
            && setting.assessment != Assessment::NotRelevant;
        let target = if active && evidence.is_some() && reviewed(setting, sources) {
            target(setting)
        } else {
            None
        };
        let candidate = if active {
            setting.recommendation
        } else {
            Recommendation::InsufficientBasis
        };
        setting.resolution = Some(RuleResolution {
            policy_version: SchemaVersion::V1,
            candidate,
            outcome: if !active {
                ResolutionOutcome::NotActionable
            } else if target.is_some() {
                ResolutionOutcome::Supported
            } else {
                ResolutionOutcome::Unresolved
            },
            evidence_strength: evidence,
            evidence_rank: None,
            related_rules: Vec::new(),
        });
        setting.recommendation = Recommendation::InsufficientBasis;
        targets.push(target);
        if active {
            groups.entry(setting.setting).or_default().push(index);
        }
    }
    for indices in groups.values() {
        let known: Vec<_> = indices
            .iter()
            .filter_map(|i| targets[*i].as_ref())
            .collect();
        let conflict = known.windows(2).any(|pair| pair[0] != pair[1]);
        let unresolved = known.len() != indices.len();
        let outcome = if conflict {
            ResolutionOutcome::Conflict
        } else if unresolved {
            ResolutionOutcome::Unresolved
        } else {
            ResolutionOutcome::Supported
        };
        let strengths: BTreeSet<_> = indices
            .iter()
            .filter(|i| targets[**i].is_some())
            .filter_map(|i| settings[*i].resolution.as_ref()?.evidence_strength)
            .collect();
        let mut ids: Vec<_> = indices
            .iter()
            .map(|i| settings[*i].rule_id.clone())
            .collect();
        ids.sort();
        for i in indices {
            let setting = &mut settings[*i];
            let Some(resolution) = setting.resolution.as_mut() else {
                continue;
            };
            resolution.outcome = outcome;
            resolution.related_rules = ids
                .iter()
                .filter(|id| *id != &setting.rule_id)
                .cloned()
                .collect();
            if targets[*i].is_some() {
                resolution.evidence_rank = strengths
                    .iter()
                    .position(|s| Some(*s) == resolution.evidence_strength)
                    .map(|rank| rank as u32 + 1);
            }
            if outcome == ResolutionOutcome::Supported {
                setting.recommendation = resolution.candidate;
            }
        }
    }
    settings.sort_by(|a, b| {
        let rank = |s: &SettingReport| {
            s.resolution
                .as_ref()
                .and_then(|r| r.evidence_rank)
                .unwrap_or(u32::MAX)
        };
        (a.setting, rank(a), &a.rule_id).cmp(&(b.setting, rank(b), &b.rule_id))
    });
}
