use super::*;
use crate::rules::resolution::resolve;

// Fabricated evaluated proposals exercise aggregation, not production source approval.
fn proposal(
    id: &str,
    action: Recommendation,
    value: SettingValue,
    strength: EvidenceStrength,
) -> (SettingReport, Source) {
    let catalog = hypothetical_catalog();
    let mut report = selected(&combination(), &catalog);
    let mut source = catalog.sources[0].clone();
    source.id = format!("fixture.{id}");
    source.strength = strength;
    report.rule_id = id.into();
    report.sources = vec![source.id.clone()];
    report.review.as_mut().unwrap().source_revisions = [(
        source.id.clone(),
        Revision::try_from(source.revision.clone()).unwrap(),
    )]
    .into();
    report.assessment = Assessment::Suitable;
    report.configured = Fact::manual(Some(value), FactKind::Configured);
    report.recommendation = action;
    report.reasons = vec![Reason::SelectionOnly];
    (report, source)
}

fn resolved(report: &SettingReport) -> &RuleResolution {
    report.resolution.as_ref().unwrap()
}

#[test]
fn stronger_evidence_never_silently_wins_a_conflict_and_order_is_deterministic() {
    let (keep, a) = proposal(
        "keep",
        Recommendation::KeepConfigured,
        SettingValue::Boolean(true),
        EvidenceStrength::A,
    );
    let (disable, b) = proposal(
        "disable",
        Recommendation::ReviewManualDisable,
        SettingValue::Boolean(true),
        EvidenceStrength::B,
    );
    let mut reports = vec![disable.clone(), keep.clone()];
    resolve(&mut reports, &[a.clone(), b.clone()]);
    assert_eq!(
        reports
            .iter()
            .map(|r| r.rule_id.as_str())
            .collect::<Vec<_>>(),
        ["keep", "disable"]
    );
    for (index, report) in reports.iter().enumerate() {
        assert_eq!(report.recommendation, Recommendation::InsufficientBasis);
        assert_eq!(report.assessment, Assessment::Suitable); // Original rule finding retained.
        assert_eq!(report.reasons, [Reason::SelectionOnly]);
        assert_eq!(resolved(report).outcome, ResolutionOutcome::Conflict);
        assert_eq!(resolved(report).evidence_rank, Some(index as u32 + 1));
        assert_eq!(
            resolved(report).related_rules,
            [reports[1 - index].rule_id.clone()]
        );
    }
    assert_eq!(
        resolved(&reports[0]).candidate,
        Recommendation::KeepConfigured
    );
    assert_eq!(
        resolved(&reports[1]).candidate,
        Recommendation::ReviewManualDisable
    );
    let mut reordered = vec![keep.clone(), disable.clone()];
    resolve(&mut reordered, &[b.clone(), a.clone()]);
    assert_eq!(
        serde_json::to_vec(&reports).unwrap(),
        serde_json::to_vec(&reordered).unwrap()
    );
    let mut text = String::new();
    for report in &reports {
        crate::reports::resolution_text(&mut text, report, "");
    }
    assert!(text.contains("Rule candidate (withheld): keep configured"));
    assert!(text.contains("Rule candidate (withheld): review manual disable"));
    assert!(text.contains("keep configured | proposed value: 1"));
    assert!(text.contains("review manual disable | proposed value: 0"));
    assert!(text.contains("Evidence rank does not resolve the disagreement."));

    let (mut uncertain, c) = proposal(
        "uncertain",
        Recommendation::KeepConfigured,
        SettingValue::Unknown,
        EvidenceStrength::C,
    );
    uncertain.availability = Availability::Unknown;
    // Start with unprocessed candidates again; an unresolved third rule must
    // not downgrade the known disagreement into a generic uncertainty result.
    let mut candidates = vec![keep, disable, uncertain];
    resolve(&mut candidates, &[a, b, c]);
    assert!(
        candidates
            .iter()
            .all(|r| resolved(r).outcome == ResolutionOutcome::Conflict
                && r.recommendation == Recommendation::InsufficientBasis)
    );
}

#[test]
fn equivalent_actions_agree_and_equal_strengths_share_a_rank() {
    let (keep, a) = proposal(
        "keep",
        Recommendation::KeepConfigured,
        SettingValue::Boolean(false),
        EvidenceStrength::A,
    );
    let (disable, b) = proposal(
        "disable",
        Recommendation::ReviewManualDisable,
        SettingValue::Boolean(false),
        EvidenceStrength::A,
    );
    let (mut default, c) = proposal(
        "default",
        Recommendation::KeepDefault,
        SettingValue::Boolean(false),
        EvidenceStrength::C,
    );
    default.documented_default = Some(SettingValue::Boolean(false));
    let mut reports = vec![default, keep, disable];
    resolve(&mut reports, &[a, b, c]);
    assert_eq!(
        reports
            .iter()
            .map(|r| r.rule_id.as_str())
            .collect::<Vec<_>>(),
        ["disable", "keep", "default"]
    );
    assert_eq!(
        reports
            .iter()
            .map(|r| resolved(r).evidence_rank)
            .collect::<Vec<_>>(),
        [Some(1), Some(1), Some(2)]
    );
    for report in &reports {
        assert_eq!(resolved(report).outcome, ResolutionOutcome::Supported);
        assert_eq!(report.recommendation, resolved(report).candidate);
        assert_eq!(resolved(report).related_rules.len(), 2);
    }
}

#[test]
fn unresolved_reviewed_rules_withhold_otherwise_actionable_advice() {
    let (keep, a) = proposal(
        "keep",
        Recommendation::KeepConfigured,
        SettingValue::Boolean(true),
        EvidenceStrength::A,
    );
    let (other, b) = proposal(
        "other",
        Recommendation::KeepConfigured,
        SettingValue::Boolean(true),
        EvidenceStrength::B,
    );
    for variation in 0..8 {
        let mut uncertain = other.clone();
        let mut sources = vec![a.clone(), b.clone()];
        match variation {
            0 => uncertain.configured.value = None,
            1 => uncertain.configured.value = Some(SettingValue::Unknown),
            2 => uncertain.recommendation = Recommendation::KeepDefault,
            3 => uncertain.availability = Availability::Unknown,
            4 => uncertain.assessment = Assessment::Unclear,
            5 => {
                sources.pop();
            }
            6 => sources[1].revision = "b".repeat(40),
            _ => sources.push(b.clone()),
        }
        let mut reports = vec![keep.clone(), uncertain];
        resolve(&mut reports, &sources);
        for report in &reports {
            assert_eq!(
                resolved(report).outcome,
                ResolutionOutcome::Unresolved,
                "variation {variation}"
            );
            assert_eq!(report.recommendation, Recommendation::InsufficientBasis);
        }
    }
}

#[test]
fn drafts_and_known_inapplicable_rules_neither_advise_nor_veto() {
    let (keep, a) = proposal(
        "keep",
        Recommendation::KeepConfigured,
        SettingValue::Boolean(true),
        EvidenceStrength::B,
    );
    let (mut draft, b) = proposal(
        "draft",
        Recommendation::ReviewManualDisable,
        SettingValue::Boolean(true),
        EvidenceStrength::A,
    );
    draft.review_status = ReviewStatus::Draft;
    draft.review = None;
    let (mut irrelevant, c) = proposal(
        "irrelevant",
        Recommendation::ReviewManualDisable,
        SettingValue::Boolean(true),
        EvidenceStrength::A,
    );
    irrelevant.assessment = Assessment::NotRelevant;
    let mut reports = vec![draft, irrelevant, keep];
    resolve(&mut reports, &[a, b, c]);
    assert_eq!(reports[0].rule_id, "keep");
    assert_eq!(reports[0].recommendation, Recommendation::KeepConfigured);
    for report in &reports[1..] {
        assert_eq!(report.recommendation, Recommendation::InsufficientBasis);
        assert_eq!(
            resolved(report).candidate,
            Recommendation::InsufficientBasis
        );
        assert_eq!(resolved(report).outcome, ResolutionOutcome::NotActionable);
        assert_eq!(resolved(report).evidence_rank, None);
    }
}

#[test]
fn integer_values_and_setting_boundaries_define_conflicts() {
    let (first, a) = proposal(
        "offset-a",
        Recommendation::KeepConfigured,
        SettingValue::Integer(100),
        EvidenceStrength::A,
    );
    let (second, b) = proposal(
        "offset-b",
        Recommendation::KeepConfigured,
        SettingValue::Integer(200),
        EvidenceStrength::A,
    );
    let (separate, c) = proposal(
        "selector",
        Recommendation::KeepConfigured,
        SettingValue::Boolean(true),
        EvidenceStrength::A,
    );
    for value in [200, 501] {
        let mut reports = vec![first.clone(), second.clone(), separate.clone()];
        reports[1].configured.value = Some(SettingValue::Integer(value));
        for report in &mut reports[..2] {
            report.setting = SettingId::Vkd3dLowLatencyOffset;
            report.valid_values = ValueDomain::Integer {
                minimum: 0,
                maximum: 500,
                unit: "microseconds".into(),
            };
        }
        resolve(&mut reports, &[a.clone(), b.clone(), c.clone()]);
        assert_eq!(reports[0].recommendation, Recommendation::KeepConfigured);
        for report in &reports[1..] {
            assert_eq!(report.recommendation, Recommendation::InsufficientBasis);
            assert_eq!(
                resolved(report).outcome,
                if value == 200 {
                    ResolutionOutcome::Conflict
                } else {
                    ResolutionOutcome::Unresolved
                }
            );
        }
    }
}

#[test]
fn evidence_strength_is_limited_by_the_weakest_required_source() {
    let (mut mixed, a) = proposal(
        "mixed",
        Recommendation::KeepConfigured,
        SettingValue::Boolean(true),
        EvidenceStrength::A,
    );
    let (other, b) = proposal(
        "other",
        Recommendation::KeepConfigured,
        SettingValue::Boolean(true),
        EvidenceStrength::B,
    );
    let mut weak = a.clone();
    weak.id = "fixture.weak".into();
    weak.strength = EvidenceStrength::D;
    mixed.sources.push(weak.id.clone());
    mixed.review.as_mut().unwrap().source_revisions.insert(
        weak.id.clone(),
        Revision::try_from(weak.revision.clone()).unwrap(),
    );
    let mut reports = vec![mixed, other];
    resolve(&mut reports, &[a, b, weak]);
    assert_eq!(reports[0].rule_id, "other");
    assert_eq!(
        resolved(&reports[1]).evidence_strength,
        Some(EvidenceStrength::D)
    );
    assert_eq!(resolved(&reports[1]).evidence_rank, Some(2));
}

#[test]
fn multiple_rules_share_a_setting_without_losing_identity_or_review_gates() {
    let mut catalog = hypothetical_catalog();
    let mut extra = catalog.rules[1].clone();
    extra.id = "synthetic.additional-review".into();
    extra
        .review
        .as_mut()
        .unwrap()
        .frame_generation_variants
        .clear();
    catalog.rules.push(extra);
    catalog.validate().unwrap();
    let settings = assess_settings(&combination(), &catalog);
    let same: Vec<_> = settings
        .iter()
        .filter(|r| r.setting == SettingId::ProtonVkd3dLowLatency)
        .collect();
    assert_eq!(same.len(), 2);
    assert!(
        same.iter()
            .all(|r| r.recommendation == Recommendation::InsufficientBasis
                && resolved(r).outcome == ResolutionOutcome::Unresolved)
    );
    let registration = Registration {
        id: GameId::try_from("synthetic".to_owned()).unwrap(),
        profile_id: GameId::try_from("default".to_owned()).unwrap(),
        installation: crate::privacy::PrivatePath::new("/synthetic/game".into()).unwrap(),
        profile: combination(),
    };
    assert_eq!(
        evaluate(&registration, &catalog).status,
        AnalysisStatus::Partial
    );
    catalog.rules.reverse();
    catalog.sources.reverse();
    assert_eq!(settings, assess_settings(&combination(), &catalog));
    let mut duplicate = catalog.clone();
    duplicate.rules.push(duplicate.rules[0].clone());
    assert!(duplicate.validate().is_err());
    let mut missing = catalog.clone();
    missing.rules[0].sources.retain(|source| source != "S003");
    missing.rules[0]
        .review
        .as_mut()
        .unwrap()
        .source_revisions
        .remove("S003");
    assert_eq!(
        missing.validate(),
        Err("catalog rule omits evaluator sources")
    );
    let mut oversized = catalog.clone();
    while oversized.rules.len() <= 64 {
        let mut rule = catalog.rules[0].clone();
        rule.id = format!("synthetic.{}", oversized.rules.len());
        oversized.rules.push(rule);
    }
    assert!(oversized.validate().is_err());
}
