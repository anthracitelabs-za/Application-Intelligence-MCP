//! Regression coverage for running multiple benchmark scales in one process.
//!
//! Each scale exports a package at its workspace root. Sharing one workspace used to
//! make the second run conflict with the first scale's project-bound manifest.

use std::process::Command;

#[test]
fn multiple_record_sizes_export_in_isolated_workspaces() {
    let directory = tempfile::tempdir().expect("temporary report directory");
    let report = directory.path().join("results.json");
    let output = Command::new(env!("CARGO_BIN_EXE_benchmark"))
        .args([
            "--records",
            "20",
            "40",
            "--seed",
            "2709438686",
            "--json",
        ])
        .arg(&report)
        .output()
        .expect("benchmark executable starts");
    assert!(
        output.status.success(),
        "benchmark failed: stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let result: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&report).expect("report written"))
            .expect("valid JSON report");
    let records: Vec<_> = result["results"]
        .as_array()
        .expect("results array")
        .iter()
        .map(|row| row["records"].as_u64().expect("record count"))
        .collect();
    assert_eq!(records, [20, 40]);
}
