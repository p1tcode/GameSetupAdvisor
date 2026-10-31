use gamesetupadvisor::collection;
use serde_json::Value;

#[test]
fn automatic_and_discovery_schemas_are_reviewed_contracts() {
    for (generated, checked) in [
        (
            collection::schema(),
            include_str!("../schemas/automatic-v1.json"),
        ),
        (
            collection::discovery_schema(),
            include_str!("../schemas/discovery-v1.json"),
        ),
    ] {
        let checked: Value = serde_json::from_str(checked).unwrap();
        assert_eq!(serde_json::to_value(generated).unwrap(), checked);
        jsonschema::validator_for(&checked).unwrap();
    }
}
