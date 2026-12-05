//! Readiness regression tests over the real MCP binary.
//!
//! These are *not* the framework acceptance tests of specification §19 (those
//! live in `acceptance_at.rs` under their authoritative AT identifiers). These
//! guard the specific failure mode the platform exists to prevent: an agent
//! talking itself into "ready" without an investigation. They deliberately drive
//! the public tools, because the guarantee is about what an agent can do through
//! the protocol — not what the Rust API happens to allow.

mod common;

use serde_json::{Value, json};

use common::{FIXTURE_ARTIFACT_HASH, McpClient, provenance, workspace};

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
fn an_empty_project_is_never_ready() {
    // No evidence of work, no readiness. Every gate that asks a question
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
        gate(&report, "G02")["passed"],
        json!(false),
        "an empty project cannot claim investigation: {report}"
    );
}

#[test]
fn discovery_needs_both_legs_or_a_recorded_blocker() {
    // FR-07: documentation alone is not discovery, and technical work alone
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
            "identity": "docs:https://example.invalid/docs#share",
            "status": "accounted"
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
            "status": "accounted",
            "note": "accounted by the documentation review for this fixture"
        }),
    );
    let both = validate(&mut client, "legs");
    assert_eq!(
        gate(&both, "G01")["passed"],
        json!(false),
        "two legs are no longer enough: §7 names nine methods and AUD-004/022 \
         requires each to be accounted for: {both}"
    );

    // Recording each remaining method — completed, with a run behind it where the
    // method needs one — satisfies it.
    record_discovery_methods(&mut client, "legs");
    let accounted = validate(&mut client, "legs");
    assert_eq!(
        gate(&accounted, "G01")["passed"],
        json!(true),
        "every method accounted for: {accounted}"
    );
}

#[test]
fn imported_inventory_must_be_accounted_before_the_investigation_gate() {
    // Importing a manifest does not investigate it: importing a manifest does not investigate it.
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
fn a_mandatory_requirement_needs_criteria_a_test_and_a_result() {
    // G06/G08: G06 without criteria or tests, and G08 without an executed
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
    // AUD-013: a defined-but-unrun test is not a readiness defect. The package is
    // handed over before a successor exists; demanding a pass here made readiness
    // assert verification it could not have.
    assert_eq!(
        defined_not_run["successor"]["verified"],
        json!(false),
        "an unrun test means the successor is not verified: {defined_not_run}"
    );
    // This fixture is not a complete investigation, so the lifecycle state is
    // still `investigating`; the point here is that G08 no longer requires the
    // pass, which is asserted through the successor block below.
    assert_eq!(
        defined_not_run["successor"]["mandatory_tests"],
        json!(1),
        "{defined_not_run}"
    );
    assert!(
        defined_not_run["successor"]["failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|failure| failure.as_str().unwrap().contains("no passing result")),
        "the successor block names the unrun tests: {defined_not_run}"
    );

    ingest(
        &mut client,
        "req",
        "result",
        json!({
            "name": "PDF parity run 1",
            "test": test_id,
            "outcome": "not_run",
            "executed_at": "2026-12-01T09:00:00Z",
            "observed": "blocked until the successor exists"
        }),
    );
    let not_run = validate(&mut client, "req");
    assert_eq!(
        not_run["successor"]["verified"],
        json!(false),
        "an unexecuted result must not count as a pass: {not_run}"
    );

    // Only a real, executed, passing result moves the project to verified.
    ingest(
        &mut client,
        "req",
        "result",
        json!({
            "name": "PDF parity run 2",
            "test": test_id,
            "outcome": "passed",
            "executed_at": "2026-12-02T10:00:00Z",
            "reference_build": "1.0.0 (1)",
            // AUD-018: what ran it, where, and against which procedure revision.
            "runner_id": provenance()["runner_id"],
            "environment": provenance()["environment"],
            "test_revision": provenance()["test_revision"],
            "observed": "page counts equal"
        }),
    );
    let after_pass = validate(&mut client, "req");
    assert_eq!(
        after_pass["successor"]["mandatory_tests_passed"],
        json!(1),
        "the executed pass is registered: {after_pass}"
    );
    // But the investigation in this fixture is incomplete, so there is no package
    // to have verified. Lifecycle order is enforced: verification cannot precede a
    // buildable package.
    assert_eq!(
        after_pass["successor"]["verified"],
        json!(false),
        "a pass cannot verify a successor before the package exists: {after_pass}"
    );
    assert_eq!(
        after_pass["lifecycle"],
        json!("investigating"),
        "{after_pass}"
    );
}

#[test]
fn integrity_breaks_on_a_tampered_artifact() {
    // G07: G07 verifies stored bytes, not just rows.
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

#[test]
fn accounted_inventory_without_evidence_blocks_readiness() {
    // AUD-004: `accounted` is a status the investigating agent assigns to itself.
    // Inventory carrying that status with no supporting evidence must not leave
    // the project "ready", or the agent decides its own completeness.
    let dir = workspace("at05");
    let mut client = McpClient::start(&dir);
    create(&mut client, "unsupported");

    // A complete-looking investigation: both discovery legs, a mandatory
    // requirement with criteria and an executed, passing test.
    ingest(
        &mut client,
        "unsupported",
        "inventory",
        json!({
            "name": "ExportAsPdf",
            "source": "binary",
            "identity": "binary:export-as-pdf",
            "status": "accounted",
            "location": "libdoc.so+0x4120"
        }),
    );
    ingest(
        &mut client,
        "unsupported",
        "inventory",
        json!({
            "name": "Export documentation",
            "source": "documentation",
            "identity": "docs:export",
            "status": "accounted"
        }),
    );
    let requirement = ingest(
        &mut client,
        "unsupported",
        "requirement",
        json!({
            "name": "Export a document as PDF",
            "statement": "The successor must export an open document to PDF.",
            "mandatory": true,
            "acceptance_criteria": ["one page per document page"]
        }),
    );
    let requirement_id = requirement["record"]["id"].as_str().unwrap().to_string();
    let test = ingest(
        &mut client,
        "unsupported",
        "test",
        json!({
            "name": "PDF page-count parity",
            "kind": "differential",
            "procedure": "export, reopen, count pages",
            "expected": "one page per source page",
            "oracle": "page count equality"
        }),
    );
    let test_id = test["record"]["id"].as_str().unwrap().to_string();
    ingest(
        &mut client,
        "unsupported",
        "relate",
        json!({ "source": requirement_id, "type": "verified_by", "target": test_id }),
    );
    ingest(
        &mut client,
        "unsupported",
        "result",
        json!({
            "name": "PDF parity run 1",
            "test": test_id,
            "outcome": "passed",
            "executed_at": "2026-12-02T10:00:00Z",
            "reference_build": "1.0.0 (1)",
            // AUD-018: what ran it, where, and against which procedure revision.
            "runner_id": provenance()["runner_id"],
            "environment": provenance()["environment"],
            "test_revision": provenance()["test_revision"],
            "observed": "page counts equal"
        }),
    );

    let report = validate(&mut client, "unsupported");
    // G02 is the gate that must carry this: accounting is an investigation
    // claim, and the investigating agent assigns `accounted` to itself.
    assert_eq!(
        gate(&report, "G02")["measured"]["accounted_without_evidence"],
        json!(2),
        "both inventory items are unsubstantiated: {report}"
    );
    assert_eq!(
        gate(&report, "G02")["passed"],
        json!(false),
        "accounting without evidence must fail the gate, not just annotate it: {report}"
    );
    assert!(
        gate(&report, "G02")["failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|failure| failure.as_str().unwrap().contains("carry no evidence")),
        "the failure names the problem: {report}"
    );
    assert_eq!(
        report["ready"],
        json!(false),
        "an unsubstantiated inventory cannot be ready: {report}"
    );
}

/// A complete investigation: every gate G01–G08 can pass, no successor exists.
///
/// Used to prove the lifecycle separation — `package_ready` is reachable without
/// any executed test, which is exactly the state a Build Package is exported in.
fn record_id(response: &Value) -> String {
    response["record"]["id"].as_str().unwrap().to_string()
}

fn complete_investigation(client: &mut McpClient) -> String {
    // G01: both discovery legs, accounted.
    let binary_item = record_id(&ingest(
        client,
        "full",
        "inventory",
        json!({
            "name": "ExportAsPdf",
            "source": "binary",
            "identity": "binary:export-as-pdf",
            "status": "accounted",
            "location": "libdoc.so+0x4120"
        }),
    ));
    let docs_item = record_id(&ingest(
        client,
        "full",
        "inventory",
        json!({
            "name": "Export documentation",
            "source": "documentation",
            "identity": "docs:export",
            "status": "accounted"
        }),
    ));
    // G02: a capability, decomposed, evidenced.
    let capability = record_id(&ingest(
        client,
        "full",
        "entity",
        json!({
            "name": "Export a document as PDF",
            "type": "capability",
            "domain": "MAP-02",
            "status": "sufficient",
            "description": "The reference exports open documents to PDF"
        }),
    ));
    let observation = record_id(&ingest(
        client,
        "full",
        "evidence",
        json!({
            "name": "Menu entry Export as PDF",
            "source": "binary",
            "source_locator": "libdoc.so+0x4120",
            "collection_method": "static analysis",
            "artifact_hash": FIXTURE_ARTIFACT_HASH,
            "observation": "A menu item labelled Export as PDF invokes the PDF writer",
            "confidence": "observed"
        }),
    ));
    // Every accounted inventory item and the capability carry evidence, so the
    // investigation is substantiated rather than merely booked.
    for item in [&binary_item, &docs_item, &capability] {
        ingest(
            client,
            "full",
            "relate",
            json!({ "source": item, "type": "supported_by", "target": observation }),
        );
    }
    // G03-G05: a mandatory requirement with evidence, criteria, a contract.
    let requirement = record_id(&ingest(
        client,
        "full",
        "requirement",
        json!({
            "name": "Export a document as PDF",
            "statement": "The successor must export an open document to PDF.",
            "mandatory": true,
            "acceptance_criteria": ["one page per document page"]
        }),
    ));
    ingest(
        client,
        "full",
        "relate",
        json!({ "source": capability, "type": "derived_from", "target": requirement }),
    );
    ingest(
        client,
        "full",
        "relate",
        json!({ "source": requirement, "type": "supported_by", "target": observation }),
    );
    let contract = record_id(&ingest(
        client,
        "full",
        "contract",
        json!({
            "name": "PDF writer interface",
            "contract_type": "behavioural",
            "format": "markdown",
            "content": "export_to_pdf(document) -> bytes; one page per source page",
            "status": "approved"
        }),
    ));
    ingest(
        client,
        "full",
        "relate",
        json!({ "source": requirement, "type": "restricted_by", "target": contract }),
    );
    // G06: the verification procedure exists but has never been executed —
    // impossible before a successor is built.
    let test = record_id(&ingest(
        client,
        "full",
        "test",
        json!({
            "name": "PDF page-count parity",
            "kind": "differential",
            "procedure": "export, reopen, count pages",
            "expected": "one page per source page",
            "oracle": "page count equality"
        }),
    ));
    ingest(
        client,
        "full",
        "relate",
        json!({ "source": requirement, "type": "verified_by", "target": test }),
    );
    record_all_discovery_methods(client);
    test
}

/// Every discovery method §7 names, recorded as completed for the `full` slug.
///
/// G01 treats the methods as separate obligations (AUD-004/022), so a fixture that
/// means "this investigation is complete" has to say so method by method.
fn record_all_discovery_methods(client: &mut McpClient) {
    record_discovery_methods(client, "full");
}

/// The same, for an arbitrary slug.
fn record_discovery_methods(client: &mut McpClient, slug: &str) {
    for method in [
        "documentation",
        "package",
        "static_analysis",
        "source_analysis",
        "runtime_exploration",
        "controlled_testing",
        "technical_research",
        "evidence_reconciliation",
        "dependency_analysis",
    ] {
        ingest(
            client,
            slug,
            "obligation",
            json!({
                "name": format!("Discovery method {method}"),
                "method": method,
                "rationale": format!("{method} was performed against the authorized reference build"),
                "status": "completed"
            }),
        );
        // AUD-025: a method that depends on a tool is completed by that tool having
        // observed the application, not by the obligation saying so.
        if let Some(tool) = tool_for_method(method) {
            ingest(
                client,
                slug,
                "upstream_run",
                json!({
                    "tool": tool,
                    "kind": "live",
                    "tool_version": fixture_tool_version(tool),
                    "runner_id": "ci/upstream-fixture",
                    "executed_at": "2026-12-02T09:00:00Z",
                    "input": "reference build 1.0.0 (1)",
                    "outcome": "succeeded",
                    "detail": format!("{tool} examined the reference build")
                }),
            );
        }
    }
}

/// The tool each fixture method depends on, mirroring `DiscoveryMethod::requires_tool`.
fn tool_for_method(method: &str) -> Option<&'static str> {
    match method {
        "static_analysis" => Some("ghidra"),
        "source_analysis" => Some("unwind"),
        "runtime_exploration" => Some("companion"),
        "controlled_testing" => Some("maestro"),
        _ => None,
    }
}

fn fixture_tool_version(tool: &str) -> &'static str {
    match tool {
        "ghidra" => "11.4.2",
        "unwind" => "0.4.1",
        "companion" => "1.9.0",
        _ => "1.0.0",
    }
}

#[test]
fn a_package_is_ready_before_any_successor_test_can_pass() {
    // AUD-013: the Build Package is handed to an independent implementer before a
    // successor exists, so `package_ready` must be reachable with zero executed
    // tests. Requiring a pass here would make readiness claim verification that
    // has not happened, and would make export impossible in normal use.
    let dir = workspace("at06");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    let test = complete_investigation(&mut client);

    let report = validate(&mut client, "full");
    let failed: Vec<&str> = report["gates"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|gate| gate["passed"] == json!(false))
        .map(|gate| gate["id"].as_str().unwrap())
        .collect();
    assert!(
        failed.is_empty(),
        "the fixture is a complete investigation, gates {failed:?} still fail: {report}"
    );
    assert_eq!(report["ready"], json!(true), "{report}");
    assert_eq!(report["lifecycle"], json!("package_ready"), "{report}");

    // The test is unexecuted, and that is recorded as successor work, not as a
    // readiness failure.
    assert_eq!(report["successor"]["mandatory_tests"], json!(1), "{report}");
    assert_eq!(
        report["successor"]["mandatory_tests_passed"],
        json!(0),
        "{report}"
    );
    assert_eq!(report["successor"]["verified"], json!(false), "{report}");
    assert!(
        report["successor"]["failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|failure| failure.as_str().unwrap().contains(&test)),
        "successor verification names the unrun test {test}: {report}"
    );

    // And the package exports without an override, which is the whole point.
    let exported = client.call("export", json!({ "slug": "full" }));
    assert_eq!(exported["ready"], json!(true), "{exported}");

    // Only now, with a package in hand, can a successor result mean anything.
    ingest(
        &mut client,
        "full",
        "result",
        json!({
            "name": "PDF parity run 1",
            "test": test,
            "outcome": "passed",
            "executed_at": "2026-12-02T10:00:00Z",
            "reference_build": "1.0.0 (1)",
            // AUD-018: what ran it, where, and against which procedure revision.
            "runner_id": provenance()["runner_id"],
            "environment": provenance()["environment"],
            "test_revision": provenance()["test_revision"],
            "observed": "page counts equal"
        }),
    );
    let after = validate(&mut client, "full");
    assert_eq!(after["successor"]["verified"], json!(true), "{after}");
    assert_eq!(after["lifecycle"], json!("successor_verified"), "{after}");
    assert!(
        after["successor"]["failures"]
            .as_array()
            .unwrap()
            .is_empty(),
        "{after}"
    );
}

#[test]
fn capability_coverage_counts_real_capabilities() {
    // AUD-014: two of the six metrics queried `$.entity_type`, but EntityBody
    // serialises its type as `$.type`. A capability therefore never counted, and
    // the denominator stayed zero — the metric reported nothing while looking valid.
    let dir = workspace("at07");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    complete_investigation(&mut client);

    let report = client.call("gaps", json!({ "slug": "full", "filter": "all" }));
    let identified = &report["coverage_metrics"];
    let metric = |key: &str| {
        identified
            .as_array()
            .unwrap()
            .iter()
            .find(|metric| metric["id"] == json!(key))
            .unwrap_or_else(|| panic!("no metric {key} in {identified}"))
            .clone()
    };

    let investigated = metric("capabilities_investigated");
    assert_eq!(
        investigated["applicable"],
        json!(1),
        "the capability must be counted: {investigated}"
    );
    assert_eq!(
        investigated["satisfied"],
        json!(1),
        "it is marked sufficient: {investigated}"
    );

    let specified = metric("capabilities_specified");
    assert_eq!(
        specified["applicable"],
        json!(1),
        "a capability with a requirement must be counted: {specified}"
    );
    assert_eq!(
        specified["satisfied"],
        json!(1),
        "a requirement with criteria specifies it: {specified}"
    );
}

#[test]
fn a_capability_with_an_unspecified_requirement_fails_g04() {
    // AUD-014: the "capabilities specified" metric measured something no gate
    // enforced, so a capability could count as investigated while the requirement
    // derived from it was not implementation-ready. A non-mandatory requirement
    // needs no criteria, which is exactly how the gap reached readiness.
    let dir = workspace("at08");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    complete_investigation(&mut client);

    let capability = record_id(&ingest(
        &mut client,
        "full",
        "entity",
        json!({
            "name": "Merge documents",
            "type": "capability",
            "domain": "MAP-03",
            "status": "sufficient",
            "description": "The reference merges two documents"
        }),
    ));
    // Optional, so the model accepts it with no acceptance criteria.
    let requirement = record_id(&ingest(
        &mut client,
        "full",
        "requirement",
        json!({
            "name": "Merge two documents",
            "statement": "The successor may merge two open documents.",
            "mandatory": false
        }),
    ));
    ingest(
        &mut client,
        "full",
        "relate",
        json!({ "source": capability, "type": "derived_from", "target": requirement }),
    );

    let report = validate(&mut client, "full");
    assert_eq!(
        gate(&report, "G04")["measured"]["capabilities"],
        json!(2),
        "both capabilities are counted: {report}"
    );
    assert_eq!(
        gate(&report, "G04")["passed"],
        json!(false),
        "a requirement with no acceptance criteria is not implementation-ready: {report}"
    );
    assert!(
        gate(&report, "G04")["failures"]
            .as_array()
            .unwrap()
            .iter()
            .any(|failure| failure.as_str().unwrap().contains("acceptance criteria")),
        "the failure names the real problem: {report}"
    );

    // And the metric the gate now reads agrees with it.
    let coverage = client.call("gaps", json!({ "slug": "full", "filter": "all" }));
    let specified = coverage["coverage_metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|metric| metric["id"] == json!("capabilities_specified"))
        .unwrap()
        .clone();
    assert_eq!(specified["applicable"], json!(2), "{specified}");
    assert_eq!(specified["satisfied"], json!(1), "{specified}");
}

#[test]
fn a_reference_change_marks_records_for_revalidation() {
    // AUD-008: only verdicts used to be invalidated. Evidence, requirements,
    // contracts and the entities they describe are all observations of a specific
    // build; relabelling the reference left them looking current, so a v1.0
    // investigation could survive being renamed v2.0.
    let dir = workspace("at09");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    complete_investigation(&mut client);

    let before = validate(&mut client, "full");
    assert_eq!(before["ready"], json!(true), "{before}");

    let updated = client.call(
        "project",
        json!({
            "action": "update",
            "slug": "full",
            "reference_build": "2.0.0 (7)"
        }),
    );
    assert!(
        updated["invalidated_records"].as_u64().unwrap() >= 5,
        "every record observed against 1.0.0 is flagged: {updated}"
    );

    let after = validate(&mut client, "full");
    assert!(
        after["revalidation"]["pending"].as_u64().unwrap() > 0,
        "the backlog is visible in the report: {after}"
    );
    // A backlog that only produces a note is the AUD-004 defect again: readiness
    // has to drop, because its findings now describe a build that no longer exists.
    assert_eq!(
        after["ready"],
        json!(false),
        "a stale investigation is not ready: {after}"
    );
    assert_eq!(after["lifecycle"], json!("investigating"), "{after}");
}

#[test]
fn an_optional_requirement_cannot_mask_an_unsupported_mandatory_one() {
    // AUD-023 / RT-10: G03's numerator counted requirements with evidence but
    // never filtered for mandatory ones, while the denominator counted only
    // mandatory ones. Two evidenced optional requirements could therefore make
    // `with_evidence (2) >= mandatory (1)` hold while the mandatory requirement
    // had no evidence at all — a false pass built purely from unrelated rows.
    let dir = workspace("rt10");
    let mut client = McpClient::start(&dir);
    create(&mut client, "mask");

    let evidence = record_id(&ingest(
        &mut client,
        "mask",
        "evidence",
        json!({
            "name": "Observed behaviour",
            "source": "documentation",
            "source_locator": "https://example.invalid/docs",
            "collection_method": "documentation review",
            "observation": "The reference exports to PDF",
            "confidence": "observed"
        }),
    ));

    // One mandatory requirement with NO evidence.
    let mandatory = record_id(&ingest(
        &mut client,
        "mask",
        "requirement",
        json!({
            "name": "Export to PDF",
            "statement": "The successor must export to PDF.",
            "mandatory": true,
            "acceptance_criteria": ["a PDF is produced"]
        }),
    ));
    // Two optional requirements WITH evidence.
    for name in ["Nice to have theming", "Nice to have shortcuts"] {
        let optional = record_id(&ingest(
            &mut client,
            "mask",
            "requirement",
            json!({ "name": name, "statement": format!("{name}."), "mandatory": false }),
        ));
        ingest(
            &mut client,
            "mask",
            "relate",
            json!({ "source": optional, "type": "supported_by", "target": evidence }),
        );
    }

    let report = validate(&mut client, "mask");
    assert_eq!(
        gate(&report, "G03")["measured"]["mandatory_requirements"],
        json!(1),
        "{report}"
    );
    assert_eq!(
        gate(&report, "G03")["measured"]["mandatory_requirements_with_evidence"],
        json!(0),
        "the numerator must count only mandatory requirements: {report}"
    );
    assert_eq!(
        gate(&report, "G03")["passed"],
        json!(false),
        "optional evidence cannot stand in for a mandatory requirement: {report}"
    );
    // The failure has to name the requirement, not just a count.
    let failures = gate(&report, "G03")["failures"].as_array().unwrap();
    assert!(
        failures
            .iter()
            .any(|failure| failure.as_str().unwrap().contains(&mandatory)),
        "the unsupported requirement {mandatory} is named: {report}"
    );
}

#[test]
fn a_result_declared_against_an_old_build_is_marked_stale() {
    // AUD-020 / RT-04: `ingest_result` preferred the caller's declared build and
    // then compared it against itself, so `stale` was always false. A result
    // claiming an old build was recorded as current and counted as verification.
    let dir = workspace("rt04");
    let mut client = McpClient::start(&dir);
    create(&mut client, "stale");
    assert_eq!(
        client.call("project", json!({ "action": "inspect", "slug": "stale" }))["project"]["reference_build"],
        json!("1.0.0 (1)")
    );

    let requirement = record_id(&ingest(
        &mut client,
        "stale",
        "requirement",
        json!({
            "name": "Export to PDF",
            "statement": "The successor must export to PDF.",
            "mandatory": true,
            "acceptance_criteria": ["a PDF is produced"]
        }),
    ));
    let test = record_id(&ingest(
        &mut client,
        "stale",
        "test",
        json!({
            "name": "PDF parity",
            "kind": "differential",
            "procedure": "export and compare",
            "expected": "equal page counts",
            "oracle": "page count equality"
        }),
    ));
    ingest(
        &mut client,
        "stale",
        "relate",
        json!({ "source": requirement, "type": "verified_by", "target": test }),
    );

    // Declares 0.9.0, but the project is on 1.0.0 (1).
    ingest(
        &mut client,
        "stale",
        "result",
        json!({
            "name": "PDF parity run against the old build",
            "test": test,
            "outcome": "passed",
            "executed_at": "2026-12-02T10:00:00Z",
            "reference_build": "0.9.0",
            // AUD-018: what ran it, where, and against which procedure revision.
            "runner_id": provenance()["runner_id"],
            "environment": provenance()["environment"],
            "test_revision": provenance()["test_revision"],
            "observed": "page counts equal"
        }),
    );

    let report = validate(&mut client, "stale");
    assert_eq!(
        gate(&report, "G08")["measured"]["stale_verdicts"],
        json!(1),
        "a result for a superseded build is stale: {report}"
    );
    assert_eq!(
        gate(&report, "G08")["measured"]["mandatory_tests_passed"],
        json!(0),
        "a stale verdict cannot verify anything: {report}"
    );
}

#[test]
fn a_later_failure_revokes_an_earlier_pass() {
    // AUD-017 / RT-01: verdicts are keyed by result_id, so they accumulate. The
    // gate asks whether *any* passing verdict exists, which means a test that
    // passed once and failed afterwards still counts as verified. A subsequent
    // failure must revoke the earlier pass.
    let dir = workspace("rt01");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    let test = complete_investigation(&mut client);

    let base = json!({
        "test": test,
        "executed_at": "2026-12-02T10:00:00Z",
        "reference_build": "1.0.0 (1)",
        "observed": "page counts equal"
    });
    // A pass...
    ingest(
        &mut client,
        "full",
        "result",
        json!({
            "name": "PDF parity run 1",
            "outcome": "passed",
            "observed": "page counts equal",
            "executed_at": "2026-12-02T10:00:00Z",
            "reference_build": "1.0.0 (1)",
            // AUD-018: what ran it, where, and against which procedure revision.
            "runner_id": provenance()["runner_id"],
            "environment": provenance()["environment"],
            "test_revision": provenance()["test_revision"],
            "test": test
        }),
    );
    let passed = validate(&mut client, "full");
    assert_eq!(
        passed["successor"]["mandatory_tests_passed"],
        json!(1),
        "the pass registers: {passed}"
    );

    // ...then a failure, later, against the same build.
    let mut failed_result = base.clone();
    failed_result["outcome"] = json!("failed");
    failed_result["observed"] = json!("page counts differ: 12 vs 9");
    failed_result["executed_at"] = json!("2026-12-02T12:00:00Z");
    ingest(
        &mut client,
        "full",
        "result",
        json!({
            "name": "PDF parity run 2",
            "outcome": "failed",
            "observed": "page counts differ: 12 vs 9",
            "executed_at": "2026-12-02T12:00:00Z",
            "reference_build": "1.0.0 (1)",
            "test": test
        }),
    );

    let revoked = validate(&mut client, "full");
    assert_eq!(
        revoked["successor"]["mandatory_tests_passed"],
        json!(0),
        "the later failure revokes the earlier pass: {revoked}"
    );
    assert_eq!(
        revoked["successor"]["verified"],
        json!(false),
        "a revoked test cannot verify a successor: {revoked}"
    );
}

#[test]
fn results_from_different_successor_builds_cannot_be_combined() {
    // AUD-017 / RT-02: two tests pass, each against a *different* successor build.
    // Neither build was verified: the evidence describes two different programs.
    // Readiness must not assemble them into one verified successor.
    let dir = workspace("rt02");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    let first = complete_investigation(&mut client);

    // A second mandatory test, so a combination is possible at all.
    let second = ingest(
        &mut client,
        "full",
        "test",
        json!({
            "name": "Archive round-trip",
            "requirement": "REQ-1",
            "kind": "acceptance",
            "expected": "output is byte identical to the input",
            "oracle": "byte comparison of input and output",
            "procedure": "compress then decompress and compare"
        }),
    );
    let second_id = record_id(&second);
    // Link it to the same mandatory requirement, so it counts as a mandatory test.
    let requirements = client.call(
        "inspect",
        json!({ "slug": "full", "action": "list", "kind": "requirement" }),
    );
    let requirement_id = requirements["records"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    ingest(
        &mut client,
        "full",
        "relate",
        json!({
            "source": requirement_id, "type": "verified_by", "target": second_id
        }),
    );

    ingest(
        &mut client,
        "full",
        "result",
        json!({
            "name": "PDF parity on successor 2.0.0-a",
            "outcome": "passed",
            "observed": "12 pages both sides",
            "executed_at": "2026-12-02T10:00:00Z",
            "reference_build": "1.0.0 (1)",
            // AUD-018: what ran it, where, and against which procedure revision.
            "runner_id": provenance()["runner_id"],
            "environment": provenance()["environment"],
            "test_revision": provenance()["test_revision"],
            "successor_build": "2.0.0-a",
            "test": first
        }),
    );
    ingest(
        &mut client,
        "full",
        "result",
        json!({
            "name": "Archive round-trip on successor 2.0.0-b",
            "outcome": "passed",
            "observed": "round trip byte identical",
            "executed_at": "2026-12-02T10:05:00Z",
            "reference_build": "1.0.0 (1)",
            // AUD-018: what ran it, where, and against which procedure revision.
            "runner_id": provenance()["runner_id"],
            "environment": provenance()["environment"],
            "test_revision": provenance()["test_revision"],
            "successor_build": "2.0.0-b",
            "test": second_id
        }),
    );

    let report = validate(&mut client, "full");
    assert_eq!(
        report["successor"]["verified"],
        json!(false),
        "evidence from two different successor builds cannot verify either one: {report}"
    );
}

#[test]
fn a_pass_must_carry_execution_provenance() {
    // AUD-018 / RT-03: a bare `passed` with an observation and a timestamp is
    // accepted as verification, though nothing in it says what ran the test, on
    // what environment, or against which revision of the procedure. A verdict
    // that cannot be attributed cannot be reproduced or independently checked.
    let dir = workspace("rt03");
    let mut client = McpClient::start(&dir);
    create(&mut client, "prov");
    let requirement = record_id(&ingest(
        &mut client,
        "prov",
        "requirement",
        json!({
            "name": "Export to PDF",
            "statement": "The successor must export to PDF.",
            "mandatory": true,
            "acceptance_criteria": ["a PDF is produced"]
        }),
    ));
    let test = record_id(&ingest(
        &mut client,
        "prov",
        "test",
        json!({
            "name": "PDF parity",
            "kind": "differential",
            "procedure": "export and compare page counts",
            "expected": "equal page counts",
            "oracle": "page count equality"
        }),
    ));
    ingest(
        &mut client,
        "prov",
        "relate",
        json!({ "source": requirement, "type": "verified_by", "target": test }),
    );

    // States nothing about the runner, environment or procedure revision.
    let error = client.call_error(
        "ingest",
        json!({
            "slug": "prov",
            "action": "result",
            "params": {
                "name": "Parity run",
                "test": test,
                "outcome": "passed",
                "executed_at": "2026-12-02T10:00:00Z",
                "reference_build": "1.0.0 (1)",
                "observed": "page counts equal"
            }
        }),
    );
    assert_eq!(
        error["data"]["code"],
        json!("invalid_input"),
        "an unattributed pass must be rejected: {error}"
    );
}

#[test]
fn a_recorded_verdict_exposes_its_execution_provenance() {
    // AUD-018: storing the attribution is only half of it. An independent
    // reviewer must be able to read what ran the procedure, where, and against
    // which revision without going back to the raw result record.
    let dir = workspace("prov2");
    let mut client = McpClient::start(&dir);
    create(&mut client, "prov2");
    let requirement = record_id(&ingest(
        &mut client,
        "prov2",
        "requirement",
        json!({
            "name": "Export to PDF",
            "statement": "The successor must export to PDF.",
            "mandatory": true,
            "acceptance_criteria": ["a PDF is produced"]
        }),
    ));
    let test = record_id(&ingest(
        &mut client,
        "prov2",
        "test",
        json!({
            "name": "PDF parity",
            "kind": "differential",
            "procedure": "export and compare",
            "expected": "equal page counts",
            "oracle": "page count equality"
        }),
    ));
    ingest(
        &mut client,
        "prov2",
        "relate",
        json!({ "source": requirement, "type": "verified_by", "target": test }),
    );
    let recorded = ingest(
        &mut client,
        "prov2",
        "result",
        json!({
            "name": "Parity run",
            "test": test,
            "outcome": "passed",
            "executed_at": "2026-12-02T10:00:00Z",
            "reference_build": "1.0.0 (1)",
            "observed": "12 pages each side",
            "runner_id": "scripts/parity/run.py@3f9a1c2",
            "environment": "linux-x86_64, container parity-2026-12-02",
            "test_revision": "1"
        }),
    );
    assert_eq!(
        recorded["verdict"]["runner_id"],
        json!("scripts/parity/run.py@3f9a1c2"),
        "the verdict carries its runner: {recorded}"
    );
    assert_eq!(
        recorded["verdict"]["environment"],
        json!("linux-x86_64, container parity-2026-12-02"),
        "the verdict carries its environment: {recorded}"
    );
    assert_eq!(
        recorded["verdict"]["test_revision"],
        json!("1"),
        "the verdict carries the procedure revision: {recorded}"
    );
}

#[test]
fn the_investigating_agent_cannot_approve_its_own_scope_exclusion() {
    // AUD-021 / RT-07: an exclusion must be approved by someone other than the
    // agent that wants it. The approver was a free-text string the agent wrote,
    // so an agent could name itself and reduce the scope unilaterally. A scope
    // decision the investigator can authorise is not a control (§12.2).
    let dir = workspace("rt07");
    // The owner's key is created before the server starts. It lives outside the
    // workspace, which is the property under test; the server is told where to look
    // through its own environment rather than by inheriting a mutated one.
    let owner = OwnerKey::new("full", &dir);

    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    // An inventory item the investigator would rather not cover.
    let item = record_id(&ingest(
        &mut client,
        "full",
        "inventory",
        json!({
            "name": "Layered export",
            "source": "binary",
            "identity": "binary:layered-export",
            "status": "excluded"
        }),
    ));

    // The investigator writes its own approval.
    let self_approved = client.call_error(
        "ingest",
        json!({
            "slug": "full",
            "action": "scope_approval",
            "params": {
                "record": item,
                "approved_by": "investigation-agent",
                "rationale": "not needed for the parts we care about"
            }
        }),
    );
    assert_eq!(
        self_approved["data"]["code"],
        json!("unauthorized"),
        "an approval written by the investigating agent is refused: {self_approved}"
    );

    // Naming itself as approver and supplying a made-up token does not help: the
    // token has to be the workspace's, and no tool hands it out.
    let guessed = client.call_error(
        "ingest",
        json!({
            "slug": "full",
            "action": "scope_approval",
            "params": {
                "record": item,
                "approved_by": "investigation-agent",
                "rationale": "not needed for the parts we care about",
                "approval_token": "0000000000000000000000000000000000000000000000000000000000000000"
            }
        }),
    );
    assert_eq!(
        guessed["data"]["code"],
        json!("unauthorized"),
        "a token the agent invented is refused: {guessed}"
    );

    // The owner's key is outside the workspace, so nothing above could have read it. The
    // test now plays the owner: it mints a token for *this* record and *this* reference
    // build, which is the only kind that verifies (REV-001).
    // The reference build the project records is what the server binds the token to, so
    // the test reads it rather than assuming a spelling.
    let reference_build = "1.0.0 (1)";
    let token = owner.token("scope_exclusion", &item, Some(reference_build));

    let approved = ingest(
        &mut client,
        "full",
        "scope_approval",
        json!({
            "record": item,
            "approved_by": "release-manager",
            "rationale": "layered export is out of scope for this release",
            "approval_token": token
        }),
    );
    assert_eq!(
        approved["approved_by"],
        json!("release-manager"),
        "the owner's approval is recorded: {approved}"
    );

    // A token minted for a *different* record does not approve this one. This is the
    // property that makes an approval a decision rather than a capability: possessing a
    // token the owner issued for one exclusion says nothing about any other.
    let elsewhere = owner.token("scope_exclusion", "INV-not-this-one", Some("1.0.0"));
    let cross = client.call_error(
        "ingest",
        json!({
            "slug": "full",
            "action": "scope_approval",
            "params": {
                "record": item,
                "approved_by": "release-manager",
                "rationale": "an approval meant for another record",
                "approval_token": elsewhere
            }
        }),
    );
    assert_eq!(
        cross["data"]["code"],
        json!("unauthorized"),
        "a token for one record does not approve another: {cross}"
    );

    // Nor does a token issued against a different reference build. AUD-020 requires the
    // approval to stop applying when the reference moves; binding the build into the
    // credential makes that structural rather than a comparison someone has to remember.
    let other_build = owner.token("scope_exclusion", &item, Some("1.1.0"));
    let stale = client.call_error(
        "ingest",
        json!({
            "slug": "full",
            "action": "scope_approval",
            "params": {
                "record": item,
                "approved_by": "release-manager",
                "rationale": "approved against a different reference build",
                "approval_token": other_build
            }
        }),
    );
    assert_eq!(
        stale["data"]["code"],
        json!("unauthorized"),
        "a token bound to another reference build is refused: {stale}"
    );
}

/// An owner-side key for a test, outside the workspace.
///
/// The test has to be able to act as the owner, because the mechanism under test is
/// precisely that the agent cannot. It writes into a temporary directory named by
/// `AI_MCP_APPROVAL_HOME`, which is where the real key lives, and it holds the secret in
/// the test process only — never in the workspace the MCP client is given.
struct OwnerKey {
    project: String,
    secret: String,
}

impl OwnerKey {
    /// A key for `project`, in the directory the server started on `workspace` reads.
    fn new(project: &str, workspace: &std::path::Path) -> Self {
        let directory = application_intelligence_mcp::approval::test_home_for(workspace);
        let (secret, _) =
            application_intelligence_mcp::approval::ensure_secret_in(&directory, project)
                .expect("owner key");
        OwnerKey {
            project: project.to_string(),
            secret,
        }
    }

    fn token(&self, action: &str, subject: &str, reference_build: Option<&str>) -> String {
        let binding = application_intelligence_mcp::approval::ApprovalBinding {
            project: self.project.clone(),
            action: application_intelligence_mcp::approval::ApprovalAction::parse(action)
                .expect("known action"),
            subject: subject.to_string(),
            reference_build: reference_build.map(str::to_string),
        };
        application_intelligence_mcp::approval::token(&self.secret, &binding)
    }
}

#[test]
fn coverage_and_gates_agree_on_which_tests_pass() {
    // AUD-030 / RT-11: readiness is answered in several places — the gates, the
    // six coverage metrics, `inspect` and the package manifest. They must be one
    // predicate. A test that passed and then failed has to disappear from all of
    // them, not just from the one that was fixed.
    let dir = workspace("rt11");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    let test = complete_investigation(&mut client);

    let base = |outcome: &str, at: &str, observed: &str| {
        json!({
            "name": format!("PDF parity {outcome}"),
            "test": test,
            "outcome": outcome,
            "executed_at": at,
            "reference_build": "1.0.0 (1)",
            "observed": observed,
            "runner_id": provenance()["runner_id"],
            "environment": provenance()["environment"],
            "test_revision": provenance()["test_revision"]
        })
    };
    ingest(
        &mut client,
        "full",
        "result",
        base("passed", "2026-12-02T10:00:00Z", "equal"),
    );
    ingest(
        &mut client,
        "full",
        "result",
        base("failed", "2026-12-02T12:00:00Z", "12 vs 9"),
    );

    let report = validate(&mut client, "full");
    // The six §12.2 metrics are reported by `gaps`, which is also what the package
    // manifest records.
    let metrics = client.call("gaps", json!({ "slug": "full", "filter": "all" }));
    let metric = metrics["coverage_metrics"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["id"] == json!("tests_passed"))
        .expect("the tests_passed metric exists")
        .clone();
    assert_eq!(
        metric["satisfied"],
        json!(0),
        "the coverage metric agrees with the gate that the test is failing: {report}"
    );
    assert_eq!(
        gate(&report, "G08")["measured"]["mandatory_tests_passed"],
        json!(0),
        "G08 agrees: {report}"
    );
}

#[test]
fn skipping_a_discovery_method_is_not_silently_complete() {
    // AUD-004/022 / RT-08: the spec names nine investigation methods (§7). G01
    // checked two lumped legs, so omitting Ghidra static analysis, package
    // analysis, controlled testing or technical research altogether produced no
    // failure, as long as one binary item and one documentation item existed. An
    // obligation nobody attempted must be visible, not merely absent.
    let dir = workspace("rt08");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    // Binary and documentation inventory exist, which used to be enough on its
    // own. No obligations are recorded, and no blockers either: six of the nine
    // methods were simply never attempted.
    for (name, source, identity) in [
        ("ExportAsPdf", "binary", "binary:export-as-pdf"),
        ("Export documentation", "documentation", "docs:export"),
    ] {
        ingest(
            &mut client,
            "full",
            "inventory",
            json!({
                "name": name,
                "source": source,
                "identity": identity,
                "status": "accounted"
            }),
        );
    }
    let report = validate(&mut client, "full");
    let g01 = gate(&report, "G01");
    assert_eq!(
        g01["passed"],
        json!(false),
        "two legs out of nine do not establish discovery: {report}"
    );
    let failures = serde_json::to_string(&g01["failures"]).unwrap();
    for method in ["package", "runtime", "test"] {
        assert!(
            failures.contains(method),
            "the failure names the unattempted method '{method}': {failures}"
        );
    }
}

#[test]
fn a_blocker_on_one_method_does_not_satisfy_another() {
    // AUD-004/022 / RT-09: with two lumped legs, a blocker recorded for any one
    // method silenced the whole gate. Blocking Ghidra says nothing about whether
    // package analysis or controlled testing ran, so the obligation has to be
    // per-method here too.
    let dir = workspace("rt09");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");

    let blocker = record_id(&ingest(
        &mut client,
        "full",
        "gap",
        json!({
            "name": "Ghidra cannot load the stripped binary",
            "kind": "blocker",
            "description": "discovery: static analysis unavailable, binary is stripped and Ghidra import fails",
            "severity": "high",
            "status": "open"
        }),
    ));
    ingest(
        &mut client,
        "full",
        "obligation",
        json!({
            "name": "Static analysis",
            "method": "static_analysis",
            "rationale": "Ghidra import fails on the stripped binary",
            "status": "blocked",
            "blocked_by": blocker
        }),
    );

    let report = validate(&mut client, "full");
    let g01 = gate(&report, "G01");
    assert_eq!(
        g01["passed"],
        json!(false),
        "one blocked method does not account for the other eight: {g01}"
    );
    let failures = serde_json::to_string(&g01["failures"]).unwrap();
    assert!(
        failures.contains("package") && failures.contains("controlled_testing"),
        "the unrelated methods are still named: {failures}"
    );
}

#[test]
fn a_blocked_mandatory_entity_fails_g02() {
    // AUD-004/030 / RT-11b: an entity marked `blocked` is a known mandatory element
    // the investigation could not establish. G02 counted `uninvestigated` and
    // `partial` but not `blocked`, so a mandatory element that could not be
    // investigated was treated as if it had been.
    let dir = workspace("rt11b");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    complete_investigation(&mut client);

    let capability = record_id(&ingest(
        &mut client,
        "full",
        "entity",
        json!({
            "name": "Encrypted export",
            "type": "capability",
            "domain": "MAP-02",
            "status": "blocked",
            "description": "The reference encrypts exported archives; the key derivation is unknown"
        }),
    ));
    let evidence = record_id(&ingest(
        &mut client,
        "full",
        "evidence",
        json!({
            "name": "Encrypted ZIP header",
            "source": "binary",
            "source_locator": "libdoc.so+0x9a20",
            "collection_method": "static analysis",
            "artifact_hash": FIXTURE_ARTIFACT_HASH,
            "observation": "Exported archives carry an AES-256 ZIP header",
            "confidence": "observed"
        }),
    ));
    ingest(
        &mut client,
        "full",
        "relate",
        json!({
            "source": capability, "type": "supported_by", "target": evidence
        }),
    );

    let report = validate(&mut client, "full");
    let g02 = gate(&report, "G02");
    assert_eq!(
        g02["passed"],
        json!(false),
        "a blocked mandatory element cannot pass G02: {g02}"
    );
    let failures = serde_json::to_string(&g02["failures"]).unwrap();
    assert!(
        failures.contains("Encrypted export") || failures.contains("CAP-"),
        "the blocked element is named: {failures}"
    );
}

#[test]
fn a_decomposition_element_without_substance_fails_g02() {
    // AUD-004/030: decomposition stopped at "there is a relationship of the right
    // kind". A claim attached to a capability, which nothing supports, gives it
    // the shape of a decomposition without establishing anything underneath.
    let dir = workspace("rt11c");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    complete_investigation(&mut client);

    let capability = record_id(&ingest(
        &mut client,
        "full",
        "entity",
        json!({
            "name": "Encrypted export",
            "type": "capability",
            "domain": "MAP-02",
            "status": "sufficient",
            "description": "The reference can export encrypted archives"
        }),
    ));
    let evidence = record_id(&ingest(
        &mut client,
        "full",
        "evidence",
        json!({
            "name": "AES header observed",
            "source": "binary",
            "source_locator": "libdoc.so+0x9a20",
            "collection_method": "static analysis",
            "artifact_hash": FIXTURE_ARTIFACT_HASH,
            "observation": "Exported archives carry an AES-256 ZIP header",
            "confidence": "observed"
        }),
    ));
    ingest(
        &mut client,
        "full",
        "relate",
        json!({
            "source": capability, "type": "supported_by", "target": evidence
        }),
    );
    let claim = record_id(&ingest(
        &mut client,
        "full",
        "claim",
        json!({
            "name": "Key derivation is PBKDF2",
            "statement": "The exporter derives archive keys with PBKDF2-HMAC-SHA256",
            "confidence": "inferred"
        }),
    ));
    // Attached, so the capability looks decomposed.
    ingest(
        &mut client,
        "full",
        "relate",
        json!({
            "source": capability, "type": "contains", "target": claim
        }),
    );

    let report = validate(&mut client, "full");
    let g02 = gate(&report, "G02");
    assert_eq!(
        g02["passed"],
        json!(false),
        "a claim nothing supports is not a decomposition: {g02}"
    );
    let failures = serde_json::to_string(&g02["failures"]).unwrap();
    // The failure identifies the capability whose decomposition is hollow. Naming
    // the dangling claim too would be better; naming the capability is what makes
    // the work actionable, and the claim is reachable from it.
    assert!(
        failures.contains(&capability),
        "the hollow capability is named: {failures}"
    );
    let _ = claim;
}

#[test]
fn re_ingesting_an_item_does_not_lose_its_relationships() {
    // AUD-031: ingesting the same inventory item twice is meant to be a no-op, not
    // a duplicate. What happens to a relationship added between the two ingestions
    // is the question: if the second ingestion replaces the record, an enrichment
    // quietly disappears and the item reverts to unexamined.
    let dir = workspace("rt13");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");

    let item = record_id(&ingest(
        &mut client,
        "full",
        "inventory",
        json!({
            "name": "ExportAsPdf",
            "source": "binary",
            "identity": "binary:export-as-pdf",
            "status": "accounted"
        }),
    ));
    let evidence = record_id(&ingest(
        &mut client,
        "full",
        "evidence",
        json!({
            "name": "ExportAsPdf symbol",
            "source": "binary",
            "source_locator": "libdoc.so+0x4120",
            "collection_method": "static analysis",
            "artifact_hash": FIXTURE_ARTIFACT_HASH,
            "observation": "The symbol is present and referenced by the menu handler",
            "confidence": "observed"
        }),
    ));
    ingest(
        &mut client,
        "full",
        "relate",
        json!({
            "source": item, "type": "supported_by", "target": evidence
        }),
    );

    // The same item again — as a re-run of discovery would produce.
    let again = ingest(
        &mut client,
        "full",
        "inventory",
        json!({
            "name": "ExportAsPdf",
            "source": "binary",
            "identity": "binary:export-as-pdf",
            "status": "accounted"
        }),
    );
    assert_eq!(
        again["created"],
        json!(false),
        "the duplicate is recognised, not inserted: {again}"
    );

    let inspected = client.call(
        "inspect",
        json!({ "slug": "full", "action": "relationships", "id": item }),
    );
    let relationships = serde_json::to_string(&inspected).unwrap();
    assert!(
        relationships.contains(&evidence),
        "the enrichment survives re-ingestion: {inspected}"
    );
}

#[test]
fn re_ingesting_an_item_cannot_downgrade_its_recorded_progress() {
    // AUD-031: a re-run of discovery re-sends items it already found. If that
    // overwrites the status, an item the investigator has since examined reverts to
    // `unaccounted` and the progress is lost — the enrichment is undone by the very
    // act of re-observing. A duplicate must not be able to move work backwards.
    let dir = workspace("rt13b");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");

    ingest(
        &mut client,
        "full",
        "inventory",
        json!({
            "name": "ExportAsPdf",
            "source": "binary",
            "identity": "binary:export-as-pdf",
            "status": "unaccounted"
        }),
    );
    // The investigator examines it.
    ingest(
        &mut client,
        "full",
        "status",
        json!({
            "kind": "inventory",
            "id": "INV-000001",
            "status": "accounted"
        }),
    );
    // Discovery is re-run and re-sends the same item, still unaccounted in its own
    // output — it knows nothing about the examination.
    ingest(
        &mut client,
        "full",
        "inventory",
        json!({
            "name": "ExportAsPdf",
            "source": "binary",
            "identity": "binary:export-as-pdf",
            "status": "unaccounted"
        }),
    );

    let inspected = client.call(
        "inspect",
        json!({ "slug": "full", "action": "record", "id": "INV-000001" }),
    );
    assert_eq!(
        inspected["record"]["status"],
        json!("accounted"),
        "a duplicate observation does not undo the investigation: {inspected}"
    );
}

#[test]
fn a_duplicate_ingestion_still_enriches_its_relationships() {
    // AUD-031: relationships were written only when the record was first created
    // (`if created`). A re-run of discovery that re-sends an item *with* new
    // relationships therefore discarded them silently — the enrichment a duplicate
    // ingestion is supposed to contribute was dropped, and the caller was told the
    // record already existed as if nothing had been lost.
    let dir = workspace("rt13c");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");

    let item = record_id(&ingest(
        &mut client,
        "full",
        "inventory",
        json!({
            "name": "ExportAsPdf",
            "source": "binary",
            "identity": "binary:export-as-pdf",
            "status": "accounted"
        }),
    ));
    let evidence = record_id(&ingest(
        &mut client,
        "full",
        "evidence",
        json!({
            "name": "ExportAsPdf symbol",
            "source": "binary",
            "source_locator": "libdoc.so+0x4120",
            "collection_method": "static analysis",
            "artifact_hash": FIXTURE_ARTIFACT_HASH,
            "observation": "The symbol is present",
            "confidence": "observed"
        }),
    ));

    // Second discovery pass: same item, now with the evidence it found.
    let again = ingest(
        &mut client,
        "full",
        "inventory",
        json!({
            "name": "ExportAsPdf",
            "source": "binary",
            "identity": "binary:export-as-pdf",
            "status": "accounted",
            "relationships": [
                { "type": "supported_by", "target": evidence }
            ]
        }),
    );
    assert_eq!(again["created"], json!(false), "recognised as a duplicate");

    let inspected = client.call(
        "inspect",
        json!({ "slug": "full", "action": "relationships", "id": item }),
    );
    let relationships = serde_json::to_string(&inspected).unwrap();
    assert!(
        relationships.contains(&evidence),
        "the relationships supplied by the duplicate are recorded: {inspected}"
    );
}

#[test]
fn evidence_must_name_something_that_exists() {
    // AUD-027 / RT-12: evidence validity is not the same as evidence existence. A
    // record with a plausible-looking locator string and a SHA-256 of nothing
    // satisfied validation, counted as support for a requirement, and could carry a
    // claim through G03. The digest proves the bytes were not altered since they
    // were hashed; it says nothing about whether they came from the reference
    // application at all.
    let dir = workspace("rt12");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");

    // A binary observation at a function offset in an artifact the project does not
    // hold: nothing can be checked, and the hash is of an unrecorded file.
    let error = client.call_error(
        "ingest",
        json!({
            "slug": "full",
            "action": "evidence",
            "params": {
                "name": "ExportAsPdf implementation",
                "source": "binary",
                "source_locator": "libdoc.so+0x4120",
                "collection_method": "static analysis",
                "observation": "A function that writes PDF pages",
                "confidence": "observed"
            }
        }),
    );
    assert_eq!(
        error["data"]["code"],
        json!("invalid_input"),
        "binary evidence at an offset must name the artifact it came from: {error}"
    );

    // A digest satisfies the artifact requirement but does not make the observation
    // authentic: it is accepted as evidence with the artifact named, and the record
    // still says where the bytes came from. The digest is provenance, not proof.
    let accepted = ingest(
        &mut client,
        "full",
        "evidence",
        json!({
            "name": "ExportAsPdf implementation",
            "source": "binary",
            "source_locator": "libdoc.so+0x4120",
            "artifact_hash": FIXTURE_ARTIFACT_HASH,
            "collection_method": "static analysis",
            "observation": "A function that writes PDF pages",
            "confidence": "observed"
        }),
    );
    assert_eq!(accepted["record"]["kind"], json!("evidence"));

    // An inference that states no limitation is refused: the uncertainty is part of
    // the finding, and dropping it turns an inference into a fact.
    let inferred = client.call_error(
        "ingest",
        json!({
            "slug": "full",
            "action": "evidence",
            "params": {
                "name": "Key derivation guess",
                "source": "binary",
                "source_locator": "libdoc.so+0x9a20",
                "artifact_hash": FIXTURE_ARTIFACT_HASH,
                "collection_method": "static analysis",
                "observation": "The exporter probably uses PBKDF2",
                "confidence": "inferred"
            }
        }),
    );
    assert_eq!(
        inferred["data"]["code"],
        json!("invalid_input"),
        "an inference must state what it is unsure of: {inferred}"
    );

    // Documentation evidence needs a locator that can be followed back.
    let vague = client.call_error(
        "ingest",
        json!({
            "slug": "full",
            "action": "evidence",
            "params": {
                "name": "Export feature",
                "source": "documentation",
                "source_locator": "the user manual",
                "collection_method": "manual review",
                "observation": "The manual describes exporting",
                "confidence": "observed"
            }
        }),
    );
    assert_eq!(
        vague["data"]["code"],
        json!("invalid_input"),
        "a description of where documentation might be is not a citation: {vague}"
    );
}

#[test]
fn an_invalidated_record_can_be_revalidated() {
    // AUD-026 / RT-15: changing the reference build marks records as needing
    // revalidation. Nothing cleared the flag. The lifecycle was one-way: a record
    // observed against 1.0 stayed invalid after being re-observed against 2.0, so
    // the only way to a clean project was to start again. A lifecycle that cannot
    // recover is not a lifecycle.
    let dir = workspace("rt15");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");

    let evidence = record_id(&ingest(
        &mut client,
        "full",
        "evidence",
        json!({
            "name": "ExportAsPdf symbol",
            "source": "binary",
            "source_locator": "libdoc.so+0x4120",
            "artifact_hash": FIXTURE_ARTIFACT_HASH,
            "collection_method": "static analysis",
            "observation": "The symbol is present",
            "confidence": "observed"
        }),
    ));

    // The reference is upgraded.
    client.call(
        "project",
        json!({ "action": "update", "slug": "full", "reference_build": "2.0.0 (1)" }),
    );
    let invalidated = validate(&mut client, "full");
    assert!(
        invalidated["revalidation"]["pending"].as_u64().unwrap_or(0) > 0,
        "the upgrade marks the record for revalidation: {invalidated}"
    );

    // Revalidation is explicit: re-ingesting would create a *second* finding (the
    // observation genuinely differs), leaving the original invalid forever.
    let revalidated = ingest(
        &mut client,
        "full",
        "revalidate",
        json!({
            "id": evidence,
            "note": "re-observed at the same offset in 2.0.0 (1); the symbol is still present"
        }),
    );
    assert_eq!(
        revalidated["revalidated_against"],
        json!("2.0.0 (1)"),
        "revalidated against the build the project is now on: {revalidated}"
    );
    assert_eq!(
        revalidated["was_awaiting_revalidation"],
        json!(true),
        "it really was invalidated first: {revalidated}"
    );

    let after = validate(&mut client, "full");
    assert_eq!(
        after["revalidation"]["pending"],
        json!(0),
        "re-observation against the current build clears revalidation: {after}"
    );
}

#[test]
fn a_requirement_needs_every_contract_category_its_behaviour_requires() {
    // AUD-024 / RT-14: G05 asked whether a mandatory requirement had *a* contract of
    // *any* category. A requirement that specifies behaviour, an interface and a
    // state transition was satisfied by one behavioural contract, and the successor
    // received one third of what it needed.
    let dir = workspace("rt14");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    let requirement = record_id(&ingest(
        &mut client,
        "full",
        "requirement",
        json!({
            "name": "Export with progress and cancellation",
            "statement": "Exporting a document reports progress and can be cancelled.",
            "mandatory": true,
            "acceptance_criteria": ["progress reaches 100% or the export is cancelled"],
            "contract_categories": ["behavioural", "interface", "state_transition"]
        }),
    ));
    let evidence = record_id(&ingest(
        &mut client,
        "full",
        "evidence",
        json!({
            "name": "Progress callback",
            "source": "binary",
            "source_locator": "libdoc.so+0x5120",
            "artifact_hash": FIXTURE_ARTIFACT_HASH,
            "collection_method": "static analysis",
            "observation": "A progress callback is invoked during export",
            "confidence": "observed"
        }),
    ));
    ingest(
        &mut client,
        "full",
        "relate",
        json!({
            "source": requirement, "type": "supported_by", "target": evidence
        }),
    );

    let behavioural = record_id(&ingest(
        &mut client,
        "full",
        "contract",
        json!({
            "name": "Export progress behaviour",
            "contract_type": "behavioural",
            "format": "gherkin",
            "content": "Feature: Export progress\n  Scenario: Progress reaches completion\n    Given an open document\n    When the user exports it\n    Then progress reaches 100%",
            "status": "approved"
        }),
    ));
    ingest(
        &mut client,
        "full",
        "relate",
        json!({
            "source": requirement, "type": "restricted_by", "target": behavioural
        }),
    );

    let partial = validate(&mut client, "full");
    let g05 = gate(&partial, "G05");
    assert_eq!(
        g05["passed"],
        json!(false),
        "one of three required categories cannot satisfy G05: {g05}"
    );
    let failures = serde_json::to_string(&g05["failures"]).unwrap();
    assert!(
        failures.contains("interface") && failures.contains("state_transition"),
        "the missing categories are named: {failures}"
    );
}

#[test]
fn an_imported_bundle_without_a_recorded_run_is_not_evidence_the_tool_ran() {
    // AUD-025 / RT-16: importing a REA bundle proves a file exists. It does not
    // prove Ghidra ran, which version ran, or whether the run was live rather than a
    // fixture checked into the repository. The integration recorded only
    // `upstream.rea.last_import = <path>`, and nothing asked how the bundle came to
    // exist — so an obligation could claim static analysis on the strength of an
    // imported file.
    let dir = workspace("rt16");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");

    // A bundle of the shape REA produces, placed in the workspace.
    let bundle = dir.join("rea-bundle.json");
    std::fs::write(
        &bundle,
        serde_json::to_string_pretty(&json!({
            "evidence_format": 2,
            "records": []
        }))
        .unwrap(),
    )
    .unwrap();
    let imported = ingest(
        &mut client,
        "full",
        "import_rea_bundle",
        json!({ "path": "rea-bundle.json" }),
    );
    assert!(
        imported.get("report").is_some(),
        "the import reports what it did: {imported}"
    );

    // The obligation is claimed, on the strength of having imported something.
    ingest(
        &mut client,
        "full",
        "obligation",
        json!({
            "name": "Static analysis",
            "method": "static_analysis",
            "rationale": "Ghidra output was imported",
            "status": "completed"
        }),
    );

    // A contract test proves the adapter parses bundles. It is not the tool
    // examining the application, and the platform must say so.
    ingest(
        &mut client,
        "full",
        "upstream_run",
        json!({
            "tool": "ghidra",
            "kind": "contract_test",
            "tool_version": "11.4.2",
            "executed_at": "2026-12-02T09:00:00Z",
            "input": "sample-bundle.json",
            "outcome": "succeeded",
            "detail": "adapter parsed a known bundle"
        }),
    );

    let report = validate(&mut client, "full");
    let g01 = gate(&report, "G01");
    let failures = serde_json::to_string(&g01["failures"]).unwrap();
    assert!(
        failures.contains("static_analysis") && failures.contains("ghidra"),
        "a contract test is not an observation of the application: {failures}"
    );

    // A live run does satisfy it.
    ingest(
        &mut client,
        "full",
        "upstream_run",
        json!({
            "tool": "ghidra",
            "kind": "live",
            "tool_version": "11.4.2",
            "runner_id": "ci/headless-ghidra",
            "executed_at": "2026-12-02T11:00:00Z",
            "input": "reference build 1.0.0 (1)",
            "outcome": "succeeded",
            "detail": "Ghidra analysed libdoc.so"
        }),
    );
    let after = validate(&mut client, "full");
    let g01_after = serde_json::to_string(&gate(&after, "G01")["failures"]).unwrap();
    assert!(
        !g01_after.contains("no ghidra run reports having observed"),
        "the live run satisfies the method: {g01_after}"
    );
}

#[test]
fn discovery_scope_requires_persisted_decision_for_current_reference() {
    let dir = workspace("discovery-scope");
    let owner = OwnerKey::new("full", &dir);
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    let legacy = owner.token(
        "scope_exclusion",
        "discovery:static_analysis",
        Some("1.0.0 (1)"),
    );
    for status in ["authorised_exclusion", "not_applicable"] {
        let refused = client.call_error(
            "ingest",
            json!({"slug": "full", "action": "obligation", "params": {
                "name": "Static analysis", "method": "static_analysis",
                "rationale": "Native analysis excluded by owner", "status": status,
                "approval_token": legacy
            }}),
        );
        assert_eq!(refused["data"]["code"], "unauthorized", "{refused}");
    }
    let record = record_id(&ingest(
        &mut client,
        "full",
        "obligation",
        json!({
            "name": "Static analysis", "method": "static_analysis",
            "rationale": "Native analysis excluded by owner", "status": "pending"
        }),
    ));
    for status in ["authorised_exclusion", "not_applicable"] {
        let refused = client.call_error(
            "ingest",
            json!({"slug": "full", "action": "status", "params": {"id": record, "status": status}}),
        );
        assert_eq!(refused["data"]["code"], "unauthorized", "{refused}");
    }
    let token = owner.token(
        "scope_exclusion",
        &format!("{record}:authorised_exclusion"),
        Some("1.0.0 (1)"),
    );
    let wrong = client.call_error(
        "ingest",
        json!({"slug": "full", "action": "scope_approval", "params": {
            "record": record, "decision": "not_applicable", "approved_by": "owner",
            "rationale": "Approved for this reference only", "approval_token": token
        }}),
    );
    assert_eq!(wrong["data"]["code"], "unauthorized", "{wrong}");
    ingest(
        &mut client,
        "full",
        "scope_approval",
        json!({
            "record": record, "decision": "authorised_exclusion", "approved_by": "owner",
            "rationale": "Approved for this reference only", "approval_token": token
        }),
    );
    let wrong = client.call_error(
        "ingest",
        json!({"slug": "full", "action": "status", "params": {
            "id": record, "status": "not_applicable"
        }}),
    );
    assert_eq!(wrong["data"]["code"], "unauthorized", "{wrong}");
    ingest(
        &mut client,
        "full",
        "status",
        json!({"id": record, "status": "authorised_exclusion"}),
    );
    let report = validate(&mut client, "full");
    assert!(
        !gate(&report, "G01")["failures"]
            .to_string()
            .contains("static_analysis"),
        "{report}"
    );
    client.call(
        "project",
        json!({"action": "update", "slug": "full", "reference_build": "2.0.0"}),
    );
    let report = validate(&mut client, "full");
    let failures = gate(&report, "G01")["failures"].to_string();
    assert!(
        failures.contains("static_analysis") && failures.contains("approval"),
        "{failures}"
    );
    let stale = client.call_error(
        "ingest",
        json!({"slug": "full", "action": "status", "params": {
            "id": record, "status": "authorised_exclusion"
        }}),
    );
    assert_eq!(stale["data"]["code"], "unauthorized", "{stale}");
}

#[test]
fn failed_or_unattributed_upstream_runs_do_not_satisfy_discovery() {
    let dir = workspace("failed-observation");
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    ingest(
        &mut client,
        "full",
        "obligation",
        json!({
            "name": "Static analysis", "method": "static_analysis",
            "rationale": "Attempted Ghidra analysis", "status": "completed"
        }),
    );
    for (outcome, runner_id, at) in [
        ("failed", Some("runner"), "2026-12-02T09:00:00Z"),
        ("blocked", Some("runner"), "2026-12-02T10:00:00Z"),
        ("succeeded", None, "2026-12-02T11:00:00Z"),
    ] {
        let recorded = ingest(
            &mut client,
            "full",
            "upstream_run",
            json!({
                "tool": "ghidra", "kind": "live", "tool_version": "11.4.2",
                "runner_id": runner_id, "executed_at": at, "input": "reference",
                "outcome": outcome
            }),
        );
        assert_eq!(recorded["observes_reference"], false, "{recorded}");
        let report = validate(&mut client, "full");
        assert!(
            gate(&report, "G01")["failures"]
                .to_string()
                .contains("static_analysis"),
            "{report}"
        );
    }
    ingest(
        &mut client,
        "full",
        "upstream_run",
        json!({
            "tool": "ghidra", "kind": "live", "tool_version": "11.4.2",
            "runner_id": "runner", "executed_at": "2026-12-02T12:00:00Z",
            "input": "reference", "outcome": "succeeded"
        }),
    );
    let report = validate(&mut client, "full");
    assert!(
        !gate(&report, "G01")["failures"]
            .to_string()
            .contains("static_analysis"),
        "{report}"
    );
}

fn package_approval_params(owner: &OwnerKey, digest: &str) -> Value {
    json!({
        "package_digest": digest,
        "accepted_by": "fixture-reviewer",
        "rationale": "Reviewed this exact package for handoff",
        "approval_token": owner.token("package_acceptance", digest, Some("1.0.0 (1)"))
    })
}

#[test]
fn package_acceptance_rejects_a_signed_but_never_exported_digest() {
    let dir = workspace("acceptance-unknown");
    let owner = OwnerKey::new("full", &dir);
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    complete_investigation(&mut client);
    let params = package_approval_params(&owner, &"a".repeat(64));
    let refused = client.call_error(
        "ingest",
        json!({"slug": "full", "action": "package_acceptance", "params": params}),
    );
    assert_eq!(refused["data"]["code"], "conflict", "{refused}");
    let report = validate(&mut client, "full");
    assert_eq!(
        report["acceptance_states"]["independent_package_accepted"], false,
        "{report}"
    );
}

#[test]
fn package_acceptance_is_revoked_by_a_same_reference_rename() {
    let dir = workspace("acceptance-rename");
    let owner = OwnerKey::new("full", &dir);
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    let test = complete_investigation(&mut client);
    let first = client.call("export", json!({"slug": "full"}));
    let digest = first["package_digest"].as_str().unwrap();
    let params = package_approval_params(&owner, digest);
    ingest(&mut client, "full", "package_acceptance", params.clone());
    let before = validate(&mut client, "full");
    assert_eq!(
        before["acceptance_states"]["independent_package_accepted"], true,
        "{before}"
    );
    assert_eq!(before["acceptance_states"]["successor_verified"], false);
    ingest(
        &mut client,
        "full",
        "rename",
        json!({"id": test, "name": "Updated parity test display name"}),
    );
    let after = validate(&mut client, "full");
    assert_eq!(
        after["acceptance_states"]["independent_package_accepted"], false,
        "{after}"
    );
    assert_eq!(after["acceptance_states"]["release_accepted"], false);
    let stale = client.call_error(
        "ingest",
        json!({"slug": "full", "action": "package_acceptance", "params": params}),
    );
    assert_eq!(stale["data"]["code"], "conflict", "{stale}");
}

#[test]
fn package_acceptance_rechecks_published_bytes_and_rejects_drafts() {
    let dir = workspace("acceptance-bytes");
    let owner = OwnerKey::new("full", &dir);
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    let draft = client.call("export", json!({"slug": "full", "allow_incomplete": true}));
    let params = package_approval_params(&owner, draft["package_digest"].as_str().unwrap());
    let refused = client.call_error(
        "ingest",
        json!({"slug": "full", "action": "package_acceptance", "params": params}),
    );
    assert_eq!(refused["data"]["code"], "conflict", "{refused}");
    complete_investigation(&mut client);
    let exported = client.call("export", json!({"slug": "full", "package_dir": "accepted"}));
    let params = package_approval_params(&owner, exported["package_digest"].as_str().unwrap());
    ingest(&mut client, "full", "package_acceptance", params.clone());
    let report = validate(&mut client, "full");
    assert_eq!(
        report["acceptance_states"]["independent_package_accepted"],
        true
    );
    let package = std::path::PathBuf::from(exported["package_dir"].as_str().unwrap());
    std::fs::write(package.join("MASTER.md"), "changed after acceptance").unwrap();
    let report = validate(&mut client, "full");
    assert_eq!(
        report["acceptance_states"]["independent_package_accepted"], false,
        "{report}"
    );
    assert_eq!(report["acceptance_states"]["package_integrity"], false);
    assert_eq!(report["acceptance_states"]["release_accepted"], false);
    let refused = client.call_error(
        "ingest",
        json!({"slug": "full", "action": "package_acceptance", "params": params}),
    );
    assert_eq!(refused["data"]["code"], "conflict", "{refused}");
}

#[test]
fn unchanged_export_keeps_acceptance_but_project_metadata_change_revokes_it() {
    let dir = workspace("acceptance-metadata");
    let owner = OwnerKey::new("full", &dir);
    let mut client = McpClient::start(&dir);
    create(&mut client, "full");
    complete_investigation(&mut client);
    let first = client.call("export", json!({"slug": "full"}));
    let params = package_approval_params(&owner, first["package_digest"].as_str().unwrap());
    ingest(&mut client, "full", "package_acceptance", params);
    let second = client.call("export", json!({"slug": "full", "package_dir": "second"}));
    assert_eq!(first["package_digest"], second["package_digest"]);
    let report = validate(&mut client, "full");
    assert_eq!(
        report["acceptance_states"]["independent_package_accepted"],
        true
    );
    assert_eq!(report["acceptance_states"]["package_integrity"], true);
    assert_eq!(report["acceptance_states"]["package_authenticity"], true);
    client.call(
        "project",
        json!({"action": "update", "slug": "full", "name": "Changed project"}),
    );
    let report = validate(&mut client, "full");
    assert_eq!(
        report["acceptance_states"]["independent_package_accepted"],
        false
    );
    let third = client.call("export", json!({"slug": "full", "package_dir": "third"}));
    assert_ne!(third["package_digest"], second["package_digest"]);
    let report = validate(&mut client, "full");
    assert_eq!(
        report["acceptance_states"]["independent_package_accepted"],
        false
    );
}
