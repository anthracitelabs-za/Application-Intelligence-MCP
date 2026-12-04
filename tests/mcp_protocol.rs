//! Protocol conformance and end-to-end investigation flow (P01-01..P01-08,
//! AT-01..AT-19 at the protocol boundary).

mod common;

use common::{McpClient, provenance, workspace};
use serde_json::{Value, json};

const SEVEN: [&str; 7] = [
    "project", "ingest", "search", "inspect", "gaps", "validate", "export",
];

#[test]
fn discovers_exactly_the_seven_tools_with_valid_input_schemas() {
    let ws = workspace("tools");
    let mut client = McpClient::start(&ws);
    let tools = client.list_tools();
    let mut names: Vec<String> = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect();
    names.sort();
    let mut expected: Vec<String> = SEVEN.iter().map(|s| s.to_string()).collect();
    expected.sort();
    assert_eq!(names, expected);
    for tool in &tools {
        let schema = &tool["inputSchema"];
        assert_eq!(
            schema["type"], "object",
            "{} schema: {schema}",
            tool["name"]
        );
        assert!(
            schema["properties"].is_object(),
            "{} has no properties: {schema}",
            tool["name"]
        );
        assert!(
            tool["description"].as_str().unwrap_or("").len() > 40,
            "{} description is too thin for an agent to select it",
            tool["name"]
        );
    }
    // `ingest` must document its actions so an agent does not have to guess.
    let ingest = tools.iter().find(|tool| tool["name"] == "ingest").unwrap();
    let description = ingest["description"].as_str().unwrap();
    for action in [
        "import_rea_bundle",
        "import_unwind_inventory",
        "record_documentation",
    ] {
        assert!(
            description.contains(action),
            "ingest description omits {action}"
        );
    }
}

#[test]
fn invalid_input_returns_actionable_errors() {
    let ws = workspace("errors");
    let mut client = McpClient::start(&ws);
    // Missing project.
    let error = client.call_error("search", json!({"slug": "nope", "query": "x"}));
    assert_eq!(error["data"]["code"], "not_found");
    assert!(
        error["message"]
            .as_str()
            .unwrap()
            .contains("does not exist")
    );
    // Invalid enum value names the valid options.
    let error = client.call_error("ingest", json!({"slug": "nope", "action": "telepathy"}));
    assert_eq!(error["data"]["code"], "invalid_input");
    assert!(error["message"].as_str().unwrap().contains("entity"));
    // Path traversal is refused with a distinct code.
    client.call(
        "project",
        json!({"action": "create", "slug": "demo", "reference_application": "Demo"}),
    );
    let error = client.call_error(
        "ingest",
        json!({"slug": "demo", "action": "artifact", "params": {"path": "../../etc/passwd"}}),
    );
    assert_eq!(error["data"]["code"], "workspace_violation");
}

#[test]
fn full_investigation_flow_produces_a_validated_package() {
    let ws = workspace("flow");
    let mut client = McpClient::start(&ws);
    client.call(
        "project",
        json!({
            "action": "create",
            "slug": "demo-app",
            "reference_application": "Demo App",
            "platforms": ["android"],
            "reference_build": "BUILD-001",
            "authorization": "authorized for local investigation by the user"
        }),
    );

    // Discovery: a documentation source and a source inventory.
    client.call(
        "ingest",
        json!({
            "slug": "demo-app",
            "action": "entity",
            "params": {
                "name": "Compress PDF", "type": "capability", "domain": "MAP-02",
                "status": "sufficient",
                "description": "Reduce PDF size by re-encoding images",
                "scope": {"platform": "android", "reference_build": "BUILD-001"}
            }
        }),
    );
    client.call(
        "ingest",
        json!({
            "slug": "demo-app",
            "action": "evidence",
            "params": {
                "name": "Compression help page",
                "source": "documentation",
                "source_locator": "https://docs.example.test/compress",
                "collection_method": "official documentation review",
                "reference_version": "12.0",
                "observation": "Compressing a PDF re-encodes images at reduced quality",
                "confidence": "observed"
            }
        }),
    );
    client.call(
        "ingest",
        json!({
            "slug": "demo-app",
            "action": "inventory",
            "params": {
                "name": "compress button",
                "source": "runtime",
                "identity": "runtime:screen:editor:compress",
                "display_name": "Compress button on the editor toolbar",
                "status": "accounted"
            }
        }),
    );
    client.call(
        "ingest",
        json!({
            "slug": "demo-app",
            "action": "inventory",
            "params": {
                "name": "Compression section (documentation)",
                "source": "documentation",
                "identity": "docs:https://docs.example.test/compress#compression",
                "status": "accounted"
            }
        }),
    );

    let searched = client.call("search", json!({"slug": "demo-app", "query": "compress"}));
    let ids: Vec<&str> = searched["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    assert!(
        ids.iter().any(|id| id.starts_with("CAP-")),
        "search found {ids:?}"
    );
    assert!(
        ids.iter().any(|id| id.starts_with("EVD-")),
        "search found {ids:?}"
    );

    // Plan the successor: requirement with criteria, contract, test.
    let requirement = client.call("ingest", json!({
        "slug": "demo-app",
        "action": "requirement",
        "params": {
            "name": "Compress PDF files",
            "statement": "The application reduces the size of a PDF while keeping its pages readable",
            "mandatory": true,
            "acceptance_criteria": ["A 10 MB PDF compresses below 5 MB", "Page count is unchanged"],
            "domain": "MAP-02",
            "behaviour_to_preserve": "Image re-encoding quality ladders observed in the reference build",
            "successor_freedom": "Compression library choice"
        }
    }));
    let requirement_id = requirement["record"]["id"].as_str().unwrap().to_string();

    client.call("ingest", json!({
        "slug": "demo-app",
        "action": "contract",
        "params": {
            "name": "Compression contract",
            "contract_type": "behavioural",
            "format": "gherkin",
            "status": "approved",
            "content": "Feature: Compression\n  Scenario: Shrink a PDF\n    Given a 10 MB PDF\n    When the user compresses it\n    Then the output is smaller than 5 MB"
        }
    }));
    let test = client.call(
        "ingest",
        json!({
            "slug": "demo-app",
            "action": "test",
            "params": {
                "name": "Compression parity",
                "kind": "differential",
                "procedure": "compress sample.pdf with reference and successor",
                "expected": "both outputs are under 5 MB and have equal page counts",
                "oracle": "page count equality and size threshold",
                "fixture": "sample.pdf"
            }
        }),
    );
    let test_id = test["record"]["id"].as_str().unwrap().to_string();

    // Gaps must name the missing links before they are added.
    let gaps = client.call("gaps", json!({"slug": "demo-app", "filter": "open"}));
    let types: Vec<&str> = gaps["gaps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["type"].as_str().unwrap())
        .collect();
    assert!(types.contains(&"requirement_incomplete"), "gaps: {gaps}");

    // Link requirement ↔ evidence, contract, test, capability.
    let evidence_id = ids
        .iter()
        .find(|id| id.starts_with("EVD-"))
        .unwrap()
        .to_string();
    let capability_id = ids
        .iter()
        .find(|id| id.starts_with("CAP-"))
        .unwrap()
        .to_string();
    client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": requirement_id, "type": "supported_by", "target": evidence_id}}));
    let contract_id = client.call(
        "inspect",
        json!({"slug": "demo-app", "action": "list", "kind": "contract"}),
    )["records"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": requirement_id, "type": "derived_from", "target": contract_id}}));
    client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": requirement_id, "type": "verified_by", "target": test_id}}));
    client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": capability_id, "type": "derived_from", "target": requirement_id}}));
    // G02 asks for direct evidence of the capability itself.
    client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": capability_id, "type": "supported_by", "target": evidence_id}}));
    // G01: §7 names nine discovery methods and each is its own obligation
    // (AUD-004/022). A complete investigation accounts for all of them.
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
        client.call(
            "ingest",
            json!({
                "slug": "demo-app",
                "action": "obligation",
                "params": {
                    "name": format!("Discovery method {method}"),
                    "method": method,
                    "rationale": format!("{method} was performed against BUILD-001"),
                    "status": "completed"
                }
            }),
        );
    }
    // AUD-025: a method that depends on a tool is completed by that tool having
    // observed the application, not by the obligation asserting it.
    for (tool, version) in [
        ("ghidra", "11.4.2"),
        ("unwind", "0.4.1"),
        ("companion", "1.9.0"),
        ("maestro", "1.42.0"),
    ] {
        client.call(
            "ingest",
            json!({
                "slug": "demo-app",
                "action": "upstream_run",
                "params": {
                    "tool": tool,
                    "kind": "live",
                    "tool_version": version,
                    "runner_id": "ci/upstream-fixture",
                    "executed_at": "2026-12-02T09:00:00Z",
                    "input": "BUILD-001",
                    "outcome": "succeeded"
                }
            }),
        );
    }
    // A real investigation enumerates more than one capability; the gates require
    // that discovery actually happened, so record the rest of this product's
    // capability set and give each a requirement.
    let mut extra_requirement_ids: Vec<String> = Vec::new();
    // Distinct capabilities must be distinct records: identity is content-derived,
    // so each one states what it actually does rather than sharing boilerplate.
    let capability_reason = |operation: &str| {
        format!(
            "The reference build performs the '{operation}' operation: a real application exposes several user-visible operations, and one capability must never be enough to declare an investigation complete."
        )
    };
    for (name, domain) in [
        ("Read PDF files", "MAP-02"),
        ("Annotate PDF files", "MAP-02"),
    ] {
        let entity = client.call(
            "ingest",
            json!({
                "slug": "demo-app",
                "action": "entity",
                "params": {
                    "name": name,
                    "type": "capability",
                    "domain": domain,
                    "status": "sufficient",
                    "description": capability_reason(name)
                }
            }),
        );
        let entity_id = entity["record"]["id"].as_str().unwrap().to_string();
        let extra = client.call(
            "ingest",
            json!({
                "slug": "demo-app",
                "action": "requirement",
                "params": {
                    "name": format!("{name} behaves as documented"),
                    "statement": format!("The successor must {}.", name.to_lowercase()),
                    "mandatory": true,
                    "acceptance_criteria": ["The successor opens and renders the fixture"],
                    "domain": domain
                }
            }),
        );
        let extra_id = extra["record"]["id"].as_str().unwrap().to_string();
        client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": entity_id, "type": "derived_from", "target": extra_id}}));
        // G02 asks whether discovery observed this capability, not whether some
        // other capability was evidenced, so each one carries its own evidence.
        let own_evidence = client.call(
            "ingest",
            json!({
                "slug": "demo-app",
                "action": "evidence",
                "params": {
                    "name": format!("{name} observed in the reference build"),
                    "source": "runtime",
                    "source_locator": format!("reference-build:menu/{name}"),
                    "observation": format!("The reference build exposes the '{name}' operation"),
                    "collection_method": "launched the reference build and opened the menu",
                    "confidence": "observed"
                }
            }),
        );
        let own_evidence_id = own_evidence["record"]["id"].as_str().unwrap().to_string();
        client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": entity_id, "type": "supported_by", "target": own_evidence_id}}));
        client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": extra_id, "type": "supported_by", "target": own_evidence_id}}));
        client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": extra_id, "type": "verified_by", "target": test_id}}));
        extra_requirement_ids.push(extra_id);
    }
    // Every mandatory requirement needs a contract (G05).
    let shared_contract = client.call(
        "ingest",
        json!({
            "slug": "demo-app",
            "action": "contract",
            "params": {
                "name": "Document operations contract",
                "contract_type": "behavioural",
                "format": "gherkin",
                "status": "approved",
                "content": "Feature: Document operations\n  Scenario: Open, annotate and read\n    Given a PDF document\n    Then the successor renders every page"
            }
        }),
    );
    let shared_contract_id = shared_contract["record"]["id"]
        .as_str()
        .unwrap()
        .to_string();
    for requirement in &extra_requirement_ids {
        client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": requirement, "type": "derived_from", "target": shared_contract_id}}));
    }
    for inventory_id in ["INV-000001", "INV-000002"] {
        client.call("ingest", json!({"slug": "demo-app", "action": "relate", "params": {"source": inventory_id, "type": "supported_by", "target": evidence_id}}));
    }

    // A result cannot claim a pass without execution metadata, and a pass must
    // move the test to passed for G08.
    let result = client.call(
        "ingest",
        json!({
            "slug": "demo-app",
            "action": "result",
            "params": {
                "name": "Compression parity run",
                "test": test_id,
                "outcome": "passed",
                "observed": "reference produced 4.1 MB, successor produced 4.0 MB, both 12 pages",
                "executed_at": "2026-12-02T10:00:00Z",
                // Must match the project's reference build: a result that does not
                // is correctly stale under AUD-020.
                "reference_build": "BUILD-001",
                // AUD-018: what ran it, where, and against which procedure revision.
                "runner_id": provenance()["runner_id"],
                "environment": provenance()["environment"],
                "test_revision": provenance()["test_revision"],
            }
        }),
    );
    assert_eq!(
        result["record"]["kind"], "result",
        "the execution result was recorded: {result}"
    );
    // G08 reads the derived verdict, not a hand-set test status: there is
    // deliberately no supported way to declare a test passed.

    let validation = client.call("validate", json!({"slug": "demo-app"}));
    assert_eq!(validation["ready"], true, "validation: {validation}");
    let gates: Vec<bool> = validation["gates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["passed"].as_bool().unwrap())
        .collect();
    assert_eq!(gates, vec![true; 8], "gates: {validation}");

    let exported = client.call("export", json!({"slug": "demo-app"}));
    let package_dir = exported["package_dir"].as_str().unwrap().to_string();
    let files: Vec<String> = exported["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap().to_string())
        .collect();
    for required in [
        "AGENTS.md",
        "manifest.json",
        "MASTER.md",
        "knowledge.jsonl",
        "requirements.jsonl",
        "architecture.md",
        "tasks.jsonl",
        "coverage.json",
        "checksums.json",
    ] {
        assert!(
            files.iter().any(|f| f == required),
            "package is missing {required}"
        );
    }
    assert!(files.iter().any(|f| f.starts_with("contracts/CTR-")));
    assert!(files.iter().any(|f| f.starts_with("tests/TST-")));

    // Package integrity verifies, and tampering is detected.
    let verification = client.call(
        "validate",
        json!({
            "slug": "demo-app",
            "package_dir": format!("{package_dir}/../{}", package_dir.rsplit('/').next().unwrap())
        }),
    );
    assert_eq!(verification["intact"], true, "{verification}");
    let master = std::path::Path::new(&package_dir).join("MASTER.md");
    std::fs::write(&master, "tampered").unwrap();
    let tampered = client.call(
        "validate",
        json!({
            "slug": "demo-app",
            "package_dir": format!("{package_dir}/../{}", package_dir.rsplit('/').next().unwrap())
        }),
    );
    assert_eq!(tampered["intact"], false, "{tampered}");

    // The package must be consumable without the database.
    let manifest: Value = serde_json::from_str(
        &std::fs::read_to_string(std::path::Path::new(&package_dir).join("manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest["reference_application"], "Demo App");
    assert_eq!(manifest["validation"]["ready"], true);
    let requirements =
        std::fs::read_to_string(std::path::Path::new(&package_dir).join("requirements.jsonl"))
            .unwrap();
    assert!(requirements.contains("Compress PDF files"));
    let agents =
        std::fs::read_to_string(std::path::Path::new(&package_dir).join("AGENTS.md")).unwrap();
    assert!(agents.contains("untrusted data"));
}

#[test]
fn server_restart_preserves_investigation_state() {
    let ws = workspace("restart");
    {
        let mut client = McpClient::start(&ws);
        client.call(
            "project",
            json!({"action": "create", "slug": "demo", "reference_application": "Demo"}),
        );
        client.call("ingest", json!({
            "slug": "demo", "action": "claim",
            "params": {"name": "stored claim", "statement": "the editor autosaves every 30 seconds"}
        }));
        client.call("ingest", json!({
            "slug": "demo", "action": "inventory",
            "params": {"name": "autosave timer", "source": "binary", "identity": "binary:symbol:autosave"}
        }));
    }
    common::settle();
    let mut client = McpClient::start(&ws);
    let searched = client.call("search", json!({"slug": "demo", "query": "autosave"}));
    assert!(
        searched["count"].as_u64().unwrap() >= 1,
        "search after restart: {searched}"
    );
    let gaps = client.call("gaps", json!({"slug": "demo", "filter": "unaccounted"}));
    assert_eq!(
        gaps["count"], 1,
        "unaccounted state survived restart: {gaps}"
    );
    let inspected = client.call("project", json!({"action": "inspect", "slug": "demo"}));
    // The version is the newest applied migration, not a literal: asserting a
    // pinned name turns every schema addition into a false failure.
    let expected = application_intelligence_mcp::store::latest_schema_version();
    assert_eq!(inspected["schema_version"], expected);
    // Readiness is still honestly false after restart.
    let validation = client.call("validate", json!({"slug": "demo"}));
    assert_eq!(validation["ready"], false);
}

#[test]
fn export_refuses_while_gates_fail_and_draft_export_is_marked_incomplete() {
    let ws = workspace("draft");
    let mut client = McpClient::start(&ws);
    client.call(
        "project",
        json!({"action": "create", "slug": "draft", "reference_application": "Draft"}),
    );
    let error = client.call_error("export", json!({"slug": "draft"}));
    assert_eq!(error["data"]["code"], "conflict");
    let draft = client.call("export", json!({"slug": "draft", "allow_incomplete": true}));
    assert_eq!(draft["ready"], false);
    let manifest_path =
        std::path::Path::new(draft["package_dir"].as_str().unwrap()).join("manifest.json");
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(manifest_path).unwrap()).unwrap();
    assert_eq!(manifest["validation"]["ready"], false);
    assert!(
        !manifest["validation"]["blocking_gates"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}
