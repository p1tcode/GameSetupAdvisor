use std::process::Command;

const BINARIES: [&str; 2] = [
    env!("CARGO_BIN_EXE_gamesetupadvisor"),
    env!("CARGO_BIN_EXE_gsadvisor"),
];

#[test]
fn both_entry_points_identify_the_same_project_and_license() {
    let outputs: Vec<_> = BINARIES
        .iter()
        .map(|binary| {
            let output = Command::new(binary).arg("--version").output().unwrap();
            assert!(output.status.success());
            assert!(output.stderr.is_empty());
            let text = String::from_utf8(output.stdout).unwrap();
            assert!(text.starts_with("GameSetupAdvisor "));
            assert!(text.contains("License: MIT"));
            assert!(text.contains("not affiliated with"));
            text
        })
        .collect();
    assert_eq!(outputs[0], outputs[1]);
}

#[test]
fn unimplemented_analysis_is_a_usage_error_not_a_successful_report() {
    for binary in BINARIES {
        let output = Command::new(binary)
            .args(["check", "synthetic-game", "--json"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(!output.stderr.is_empty());
    }
}
