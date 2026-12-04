//! Developer-only regeneration of schema and golden outputs. Review resulting diffs.

#[path = "../tests/support/mod.rs"]
mod support;

fn main() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::create_dir_all(root.join("schemas")).unwrap();
    std::fs::create_dir_all(root.join("tests/golden")).unwrap();
    let schema = serde_json::to_string_pretty(&gamesetupadvisor::reports::schema()).unwrap() + "\n";
    std::fs::write(root.join("schemas/report-v1.json"), schema).unwrap();
    for (name, schema) in [
        ("inspection-v1.json", gamesetupadvisor::inspection::schema()),
        ("automatic-v2.json", gamesetupadvisor::collection::schema()),
        (
            "discovery-v1.json",
            gamesetupadvisor::collection::discovery_schema(),
        ),
        ("snapshot-v1.json", gamesetupadvisor::snapshots::schema()),
        (
            "comparison-v1.json",
            gamesetupadvisor::snapshots::comparison_schema(),
        ),
        (
            "reassessment-v1.json",
            gamesetupadvisor::snapshots::reassessment_schema(),
        ),
    ] {
        let schema = serde_json::to_string_pretty(&schema).unwrap() + "\n";
        std::fs::write(root.join("schemas").join(name), schema).unwrap();
    }
    let report = support::report();
    std::fs::write(
        root.join("tests/golden/manual.json"),
        gamesetupadvisor::reports::json(&report).unwrap(),
    )
    .unwrap();
    std::fs::write(
        root.join("tests/golden/manual.txt"),
        gamesetupadvisor::reports::text(&report),
    )
    .unwrap();
}
