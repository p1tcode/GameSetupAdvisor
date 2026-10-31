use gamesetupadvisor::{
    inspection, launch,
    model::{AnalysisStatus, GameId, Registration},
    privacy::PrivatePath,
};

#[test]
fn blocked_envelope_schema_and_privacy_are_separate_from_phase_one() {
    let registration = Registration {
        id: GameId::try_from("synthetic".to_owned()).unwrap(),
        profile_id: GameId::try_from("default".to_owned()).unwrap(),
        installation: PrivatePath::new("/".into()).unwrap(),
        profile: launch::parse("", &[]),
    };
    let report = inspection::inspect(&registration, &["PRIVATE.dll".into()]).unwrap();
    assert_eq!(report.status, AnalysisStatus::Blocked);
    assert!(report.files.is_empty());
    let schema: serde_json::Value =
        serde_json::from_str(include_str!("../schemas/inspection-v1.json")).unwrap();
    assert_eq!(serde_json::to_value(inspection::schema()).unwrap(), schema);
    let validator = jsonschema::validator_for(&schema).unwrap();
    let json = serde_json::to_value(&report).unwrap();
    assert!(validator.is_valid(&json));
    assert!(!json.to_string().contains("PRIVATE"));
    assert_eq!(
        inspection::text(&report),
        include_str!("golden/inspection-blocked.txt")
    );
    for (key, value) in [
        ("schema_version", "v2"),
        ("envelope", "other"),
        ("level1_while_running", "allow"),
    ] {
        let mut invalid = json.clone();
        invalid[key] = value.into();
        assert!(!validator.is_valid(&invalid));
        assert!(serde_json::from_value::<inspection::InspectionReport>(invalid).is_err());
    }
    let mut invalid = json;
    invalid["command_line"] = "private".into();
    assert!(!validator.is_valid(&invalid));
    assert!(serde_json::from_value::<inspection::InspectionReport>(invalid).is_err());
}
