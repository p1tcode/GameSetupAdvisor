use gamesetupadvisor::snapshots;
use serde_json::Value;

#[test]
fn history_schemas_are_versioned_checked_contracts() {
    for (schema, checked) in [
        (
            snapshots::schema(),
            include_str!("../schemas/snapshot-v1.json"),
        ),
        (
            snapshots::comparison_schema(),
            include_str!("../schemas/comparison-v1.json"),
        ),
        (
            snapshots::reassessment_schema(),
            include_str!("../schemas/reassessment-v1.json"),
        ),
    ] {
        let checked: Value = serde_json::from_str(checked).unwrap();
        assert_eq!(serde_json::to_value(schema).unwrap(), checked);
        jsonschema::validator_for(&checked).unwrap();
    }
}
