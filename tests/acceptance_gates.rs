//! Framework acceptance tests AT-01..AT-04 and AT-20 over the real MCP binary
//! (specification §15, Phase 11).
//!
//! These are the tests that must fail if the platform can be talked into
//! declaring a project ready without an actual investigation. They deliberately
//! drive the public tools rather than the Rust API: the guarantee is about what
//! an agent can accomplish through the protocol.

mod common;

use serde_json::{Value, json};

use common::{McpClient, workspace};

fn create(client: &mut McpClient, slug: &str) {
    let project = client.call(
        "project",
        json!({
            "action": "create",
            "slug": slug,
            "reference_application": "Example application",
            "platforms": ["android"],
            "reference_build": "1.0.0 (1)",
            "authorization": "Test fixture; no real application is inspected"
        }),
    );
    assert_eq!(project["created"], json!(true));
}

fn validate(client: &mut McpClient, slug: &str) -> Value {
    client.call("validate", json!({ "slug": slug }))
}

fn gate<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["gates"]
        .as_array()
        .expect("gates array")
        .iter()
        .find(|gate| gate["id"] == json!(id))
        .unwrap_or_else(|| panic!("gate {id} missing from report"))
}

fn ingest(client: &mut McpClient, slug: &str, action: &str, params: Value) -> Value {
    client.call(
        "ingest",
        json!({ "slug": slug, "action": action, "params": params }),
    )
}

#[test]
fn at_01_an_empty_project_is_never_ready() {
    // AT-01: no evidence of work, no readiness. Every gate that asks a question
    // about the application must fail rather than pass over an empty set.
    let dir = workspace("at01");
    let mut client = McpClient::start(&dir);
    create(&mut client, "empty");
    let report = validate(&mut client, "empty");

    assert_eq!(report["ready"], json!(false), "{report}");
    let blocking: Vec<&str> = report["blocking_gates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap())
        .collect();
    for id in ["G01", "G02", "G04", "G05", "G06", "G08"] {
        assert!(
            blocking.contains(&id),
            "gate {id} must block an empty project: {report}"
        );
    }
    assert_eq!(
        gate(&report, "G02")["measured"]["capabilities_required"],
        json!(3),
        "the capability floor is reported, not hidden"
    );
}

#[test]
fn at_02_discovery_needs_both_legs_or_a_recorded_blocker() {
    // AT-02/FR-07: documentation alone is not discovery, and technical work alone
    // is not discovery. A recorded blocker is the only alternative.
    let dir = workspace("at02");
    let mut client = McpClient::start(&dir);
    create(&mut client, "legs");

    ingest(
        &mut client,
        "legs",
        "inventory",
        json!({
            "name": "Share sheet documentation",
            "source": "documentation",
            "identity": "docs:https://example.invalid/docs#share"
        }),
    );
    let documentation_only = validate(&mut client, "legs");
    assert_eq!(
        gate(&documentation_only, "G01")["passed"],
        json!(false),
        "documentation-only discovery must not pass: {documentation_only}"
    );

    ingest(
        &mut client,
        "legs",
        "inventory",
        json!({
            "name": "ShareActivity",
            "source": "runtime",
            "identity": "runtime:share:button",
            "status": "excluded",
            "note": "accounted by the documentation review for this fixture"
        }),
    );
    let both = validate(&mut client, "legs");
    assert_eq!(
        gate(&both, "G01")["passed"],
        json!(true),
        "both legs present: {both}"
    );
}

#[test]
fn at_03_imported_inventory_must_be_accounted_before_g02() {
    // AT-03: importing a manifest does not investigate it.
    let dir = workspace("at03");
    let mut client = McpClient::start(&dir);
    create(&mut client, "inventory");
    ingest(
        &mut client,
        "inventory",
        "inventory",
        json!({
            "name": "ExportAsPdf",
            "source": "binary",
            "identity": "rea:ExportAsPdf",
            "location": "libdoc.so+0x4120"
        }),
    );
    let report = validate(&mut client, "inventory");
    assert_eq!(gate(&report, "G02")["passed"], json!(false));
    assert_eq!(
        gate(&report, "G02")["measured"]["unaccounted_inventory"],
        json!(1)
    );
    assert!(
        gate(&report, "G02")["failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|failure| failure.as_str().unwrap().contains("not accounted")),
        "the failure names the problem: {report}"
    );
}

#[test]
fn at_04_a_mandatory_requirement_needs_criteria_a_test_and_a_result() {
    // AT-04/AT-20: G06 without criteria or tests, and G08 without an executed
    // result, must both block.
    let dir = workspace("at04");
    let mut client = McpClient::start(&dir);
    create(&mut client, "req");

    let requirement = ingest(
        &mut client,
        "req",
        "requirement",
        json!({
            "name": "Export a document as PDF",
            "statement": "The successor must export an open document to PDF.",
            "mandatory": true,
            "acceptance_criteria": ["The exported file opens and reports one page per document page"]
        }),
    );
    let requirement_id = requirement["record"]["id"].as_str().unwrap().to_string();
    let without_test = validate(&mut client, "req");
    assert_eq!(gate(&without_test, "G06")["passed"], json!(false));
    assert_eq!(
        gate(&without_test, "G06")["measured"]["with_acceptance_criteria"],
        json!(1),
        "the criteria were recorded"
    );
    assert_eq!(
        gate(&without_test, "G06")["measured"]["with_tests"],
        json!(0)
    );

    let test = ingest(
        &mut client,
        "req",
        "test",
        json!({
            "name": "PDF page-count parity",
            "kind": "differential",
            "procedure": "Export fixture.pdf, open the result, count pages",
            "expected": "one page per source page",
            "oracle": "page count equality"
        }),
    );
    let test_id = test["record"]["id"].as_str().unwrap().to_string();
    ingest(
        &mut client,
        "req",
        "relate",
        json!({ "source": requirement_id, "type": "verified_by", "target": test_id }),
    );
    let defined_not_run = validate(&mut client, "req");
    assert_eq!(
        gate(&defined_not_run, "G06")["passed"],
        json!(true),
        "criteria and a test exist: {defined_not_run}"
    );
    assert_eq!(
        gate(&defined_not_run, "G08")["passed"],
        json!(false),
        "a defined test is not an executed test: {defined_not_run}"
    );
    assert!(
        gate(&defined_not_run, "G08")["failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|failure| failure.as_str().unwrap().contains("have not passed")),
        "{defined_not_run}"
    );

    ingest(
        &mut client,
        "req",
        "result",
        json!({
            "name": "PDF parity run 1",
            "test": test_id,
            "outcome": "not_run",
            "observed": "blocked until the successor exists"
        }),
    );
    let not_run = validate(&mut client, "req");
    assert_eq!(
        gate(&not_run, "G08")["passed"],
        json!(false),
        "an unexecuted result must not count as a pass: {not_run}"
    );
}

#[test]
fn at_05_integrity_breaks_on_a_tampered_artifact() {
    // AT-13/AT-05: G07 verifies stored bytes, not just rows.
    let dir = workspace("at05");
    let mut client = McpClient::start(&dir);
    create(&mut client, "artifact");
    let source = dir.join("evidence.txt");
    std::fs::write(&source, b"observed share sheet behaviour").unwrap();
    let artifact = ingest(
        &mut client,
        "artifact",
        "artifact",
        json!({ "path": "evidence.txt", "name": "share sheet note" }),
    );
    // The ingest result is the artifact record itself: content-addressed by sha256.
    let sha256 = artifact["sha256"]
        .as_str()
        .expect("sha256 present")
        .to_string();
    assert_eq!(
        artifact["file"],
        json!(sha256),
        "the stored file is named by its hash: {artifact}"
    );

    // Stored in a two-level fan-out directory named by the hash.
    let stored = dir
        .join("projects/artifact/artifacts")
        .join(&sha256[..2])
        .join(&sha256[2..4])
        .join(&sha256);
    std::fs::write(&stored, b"tampered bytes").unwrap();

    let report = validate(&mut client, "artifact");
    assert_eq!(
        gate(&report, "G07")["passed"],
        json!(false),
        "a modified artifact fails integrity: {report}"
    );
    assert!(
        report["integrity"]["artifacts_corrupt"]
            .as_array()
            .unwrap()
            .iter()
            .any(|value| value == &json!(sha256)),
        "the corrupt artifact is named: {report}"
    );
}
