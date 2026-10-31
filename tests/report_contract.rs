mod support;

use gamesetupadvisor::{model::Report, reports};
use serde_json::Value;

#[test]
fn report_matches_checked_in_schema_and_golden_outputs() {
    let report = support::report();
    let json = reports::json(&report).unwrap();
    assert_eq!(json, include_str!("golden/manual.json"));
    assert_eq!(reports::text(&report), include_str!("golden/manual.txt"));
    let schema: Value = serde_json::from_str(include_str!("../schemas/report-v1.json")).unwrap();
    assert_eq!(
        serde_json::to_value(reports::schema()).unwrap(),
        schema,
        "regenerate and review schema changes explicitly"
    );
    let validator = jsonschema::validator_for(&schema).unwrap();
    let instance: Value = serde_json::from_str(&json).unwrap();
    assert!(validator.is_valid(&instance));
    let decoded: Report = serde_json::from_str(&json).unwrap();
    assert_eq!(reports::json(&decoded).unwrap(), json);
    assert!(report.facts.features.observed_low_latency.value.is_none());
}

#[test]
fn schema_rejects_breaking_versions_missing_fields_and_unredacted_paths() {
    let schema: Value = serde_json::from_str(include_str!("../schemas/report-v1.json")).unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let original = serde_json::to_value(support::report()).unwrap();
    for (field, value) in [
        ("schema_version", "v2"),
        ("tool", "other-tool"),
        ("installation", "/home/private/game"),
        ("status", "invented"),
    ] {
        let mut altered = original.clone();
        altered[field] = value.into();
        assert!(!validator.is_valid(&altered), "{field}");
        assert!(
            serde_json::from_value::<Report>(altered).is_err(),
            "{field}"
        );
    }
    let mut altered = original.clone();
    altered.as_object_mut().unwrap().remove("coverage");
    assert!(!validator.is_valid(&altered));
    let mut altered = original;
    altered["raw_command"] = "private-token".into();
    assert!(!validator.is_valid(&altered));
    assert!(serde_json::from_value::<Report>(altered).is_err());
}

#[test]
fn input_order_does_not_change_assessment_or_json_bytes() {
    use gamesetupadvisor::{launch, model::*, privacy::PrivatePath, rules};
    let mut environment = vec![
        "VKD3D_LOW_LATENCY_OFFSET=100".to_owned(),
        "PROTON_USE_WINED3D=0".to_owned(),
    ];
    let left = launch::parse("%command%", &environment);
    environment.reverse();
    let right = launch::parse("%command%", &environment);
    let registration = |profile| Registration {
        id: GameId::try_from("stable".to_owned()).unwrap(),
        profile_id: GameId::try_from("default".to_owned()).unwrap(),
        installation: PrivatePath::new("/synthetic/game".into()).unwrap(),
        profile,
    };
    assert_eq!(
        reports::json(&rules::assess(&registration(left)).unwrap()).unwrap(),
        reports::json(&rules::assess(&registration(right)).unwrap()).unwrap()
    );
}
