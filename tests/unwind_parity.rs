//! Integration contract test for the Unwind adapter (Phase 06, P06-07/08).
//!
//! Unwind computes completeness as set arithmetic: the candidate set from
//! `scan-manifest.json` minus the documented set. This test pins our
//! reimplementation of that arithmetic against a committed fixture manifest, and
//! against expectations derived from Unwind's own `fileCandidates` rules:
//!
//! * symbol-grain candidates for definitions, endpoints, classes and exported
//!   functions;
//! * an always-present file-level candidate;
//! * dedup by candidate id, keeping the first occurrence.

mod common;

use std::collections::HashSet;

use application_intelligence_mcp::integrations::unwind;
use serde_json::Value;

fn fixture() -> Value {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/unwind/scan-manifest.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn candidate_set_matches_the_committed_expectations() {
    let expected: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("fixtures/unwind/expected-candidates.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let candidates = unwind::candidates(&fixture()).unwrap();
    let produced: Vec<Value> = candidates
        .iter()
        .map(|candidate| {
            serde_json::json!({
                "id": candidate.id,
                "kind": candidate.kind,
                "name": candidate.name,
                "file": candidate.file,
            })
        })
        .collect();
    assert_eq!(
        serde_json::Value::Array(produced),
        expected["candidates"],
        "candidate extraction drifted from Unwind's fileCandidates rules"
    );
}

#[test]
fn coverage_arithmetic_matches_the_expected_report() {
    let expected: Value = serde_json::from_str(
        &std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("fixtures/unwind/expected-coverage.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let candidates = unwind::candidates(&fixture()).unwrap();
    let documented: HashSet<String> = expected["documented"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap().to_string())
        .collect();
    let coverage = unwind::set_coverage(&candidates, &documented);
    assert_eq!(coverage.total, expected["total"].as_u64().unwrap() as usize);
    assert_eq!(
        coverage.covered,
        expected["covered"].as_u64().unwrap() as usize,
        "covered set differs: missing {:?}",
        coverage.missing
    );
    assert_eq!(
        coverage.coverage_pct,
        expected["coverage_pct"].as_u64().unwrap() as u32
    );
    assert_eq!(
        coverage.missing.len(),
        expected["missing"].as_array().unwrap().len()
    );
}

#[test]
fn importing_the_manifest_accounts_for_every_candidate_through_the_database() {
    // End-to-end: the fixture manifest becomes inventory, and coverage computed
    // from the database must equal coverage computed from the manifest itself.
    let dir = std::env::temp_dir().join(format!("ai-mcp-unwind-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let workspace = application_intelligence_mcp::project::Workspace::open(&dir).unwrap();
    let mut project = application_intelligence_mcp::project::Project::create(
        &workspace,
        application_intelligence_mcp::project::ProjectInfo {
            slug: "parity".into(),
            name: "Parity".into(),
            reference_application: "Unwind fixture".into(),
            platforms: vec![],
            reference_build: None,
            created_at: String::new(),
            updated_at: String::new(),
            authorization: None,
        },
    )
    .unwrap();
    let manifest_path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/unwind/scan-manifest.json");
    let (manifest_coverage, report) =
        unwind::import_manifest(&mut project.store, &manifest_path).unwrap();
    assert_eq!(
        manifest_coverage.total,
        report.created.get("inventory").copied().unwrap_or(0)
    );

    // With nothing accounted yet, database coverage is zero and every item is
    // reported missing by the gaps engine.
    let coverage = application_intelligence_mcp::coverage::compute(&project).unwrap();
    let source = coverage
        .by_source
        .iter()
        .find(|entry| entry.source == "source")
        .unwrap();
    assert_eq!(source.total, manifest_coverage.total);
    assert_eq!(source.accounted, 0);

    // Re-importing the same manifest changes nothing: identities are stable.
    let (_, second) = unwind::import_manifest(&mut project.store, &manifest_path).unwrap();
    assert_eq!(second.created.values().sum::<usize>(), 0);

    let _ = std::fs::remove_dir_all(&dir);
}
