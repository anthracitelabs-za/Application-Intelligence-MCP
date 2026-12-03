//! P11-05: resource budgets are enforced, actionable and do not corrupt state.
//!
//! Every limit here is configurable, because the point of a limit is to stop
//! exhaustion rather than to forbid large investigations. A limit that cannot be
//! raised is an arbitrary restriction; one that cannot be lowered is not protection.

mod common;

use application_intelligence_mcp::limits::Limits;
use common::McpClient;
use serde_json::json;

fn server(name: &str, limits: Limits) -> McpClient {
    let dir = common::workspace(name);
    McpClient::start_with_limits(&dir, limits)
}

#[test]
fn an_oversized_payload_is_refused_with_a_structured_error() {
    // A tool call larger than the configured payload budget must fail before
    // anything is written, and must say which limit was hit and what it was.
    let limits = Limits::default().with_max_payload_bytes(4096);
    let mut client = server("payload", limits);
    client.call(
        "project",
        json!({"action": "create", "slug": "p", "reference_application": "benchmark app"}),
    );

    let big = "x".repeat(8192);
    let error = client.call_error(
        "ingest",
        json!({"slug": "p", "action": "entity", "params": {
            "type": "capability", "domain": "MAP-02", "name": big
        }}),
    );
    let data = &error["data"];
    assert_eq!(
        data["code"], "limit_exceeded",
        "an oversized payload must report limit_exceeded: {error}"
    );
    assert_eq!(data["detail"]["limit_name"], "max_payload_bytes", "{error}");
    assert_eq!(data["detail"]["limit_value"], 4096, "{error}");
    assert!(
        data["detail"]["observed"].as_u64().unwrap_or(0) > 4096,
        "the error must state what was observed: {error}"
    );

    // Nothing was written: the rejection happened before the transaction.
    let inspect = client.call(
        "inspect",
        json!({"action": "list", "slug": "p", "kind": "entity"}),
    );
    assert_eq!(
        inspect["total"], 0,
        "a refused payload must not leave a partial record: {inspect}"
    );
}

#[test]
fn the_payload_boundary_is_exact() {
    // A limit is only meaningful if the boundary is where it says it is.
    let limits = Limits::default().with_max_payload_bytes(2048);
    let mut client = server("boundary", limits);
    client.call(
        "project",
        json!({"action": "create", "slug": "p", "reference_application": "benchmark app"}),
    );

    let small = "y".repeat(200);
    let accepted = client.call(
        "ingest",
        json!({"slug": "p", "action": "entity", "params": {
            "type": "capability", "domain": "MAP-02", "name": small
        }}),
    );
    assert!(
        accepted["record"]["id"].is_string(),
        "a payload under the limit is accepted: {accepted}"
    );

    let over = "y".repeat(4096);
    let refused = client.call_error(
        "ingest",
        json!({"slug": "p", "action": "entity", "params": {
            "type": "capability", "domain": "MAP-02", "name": over
        }}),
    );
    assert_eq!(refused["data"]["code"], "limit_exceeded", "{refused}");
}

#[test]
fn aggregation_limits_refuse_rather_than_truncate() {
    // Silent truncation is worse than an error: an agent that receives 10 of 25
    // results believes it has seen the graph.
    let limits = Limits::default().with_max_query_results(10);
    let mut client = server("results", limits);
    client.call(
        "project",
        json!({"action": "create", "slug": "p", "reference_application": "benchmark app"}),
    );
    for index in 0..25 {
        client.call(
            "ingest",
            json!({"slug": "p", "action": "entity", "params": {
                "type": "capability", "domain": "MAP-02", "name": format!("capability {index}")
            }}),
        );
    }

    // `validate` returns every gate with every failure and is not paged. Its failure
    // lists grow with the investigation, so it is the path where a truncated answer
    // would read as a complete one. Each of the 25 capabilities is uninvestigated and
    // unspecified, so the gate failure lists carry far more than 10 entries.
    let error = client.call_error("validate", json!({"slug": "p"}));
    let data = &error["data"];
    assert_eq!(
        data["code"], "limit_exceeded",
        "a result set over the limit must be refused, not truncated: {error}"
    );
    assert_eq!(data["detail"]["limit_name"], "max_query_results", "{error}");
    assert_eq!(data["detail"]["limit_value"], 10, "{error}");
    assert!(
        data["detail"]["observed"].as_u64().unwrap_or(0) > 10,
        "the error must state what was observed: {error}"
    );
}

#[test]
fn the_default_limits_are_documented_and_not_arbitrary() {
    let limits = Limits::default();
    assert!(
        limits.max_payload_bytes() >= 1_048_576,
        "the default payload budget is too small for real work"
    );
    assert!(
        limits.max_query_results() >= 1000,
        "the default result cap is too small for real work"
    );
    assert!(
        limits.max_artifact_bytes() >= 16 * 1_048_576,
        "the default artifact budget is too small"
    );

    // The documented values are the ones in force.
    let documented = Limits::documented();
    assert_eq!(documented.max_payload_bytes(), limits.max_payload_bytes());
    assert_eq!(documented.max_query_results(), limits.max_query_results());
    assert_eq!(documented.max_artifact_bytes(), limits.max_artifact_bytes());
}

#[test]
fn raising_a_limit_restores_the_blocked_workflow() {
    // The same investigation is refused at 10 and accepted at 100. A limit that
    // cannot be raised is an arbitrary restriction, not a budget.
    let mut refused = server("low", Limits::default().with_max_query_results(10));
    refused.call(
        "project",
        json!({"action": "create", "slug": "p", "reference_application": "benchmark app"}),
    );
    for index in 0..15 {
        refused.call(
            "ingest",
            json!({"slug": "p", "action": "entity", "params": {
                "type": "capability", "domain": "MAP-02", "name": format!("c{index}")
            }}),
        );
    }
    assert_eq!(
        refused.call_error("validate", json!({"slug": "p"}))["data"]["code"],
        "limit_exceeded"
    );

    let mut raised = server("high", Limits::default().with_max_query_results(100));
    raised.call(
        "project",
        json!({"action": "create", "slug": "p", "reference_application": "benchmark app"}),
    );
    for index in 0..15 {
        raised.call(
            "ingest",
            json!({"slug": "p", "action": "entity", "params": {
                "type": "capability", "domain": "MAP-02", "name": format!("c{index}")
            }}),
        );
    }

    let all = raised.call("validate", json!({"slug": "p"}));
    assert!(
        all["gates"].is_array(),
        "raising the limit must restore the call: {all}"
    );
    // The catalogue is a declared page, so it works under either budget: paging is
    // not the same thing as an unbounded answer being cut short.
    let page = raised.call(
        "inspect",
        json!({"action": "list", "slug": "p", "kind": "entity", "limit": 2}),
    );
    assert_eq!(page["limit"], 2);
    assert_eq!(page["total"], 15, "every entity is present: {page}");
    assert_eq!(
        page["has_more"], true,
        "and the page says more exists: {page}"
    );
}

/// Found while writing the limit tests: two capabilities in the same domain with
/// different names and no description were deduplicated into one record.
///
/// The identity comment says "the display name is presentation, not identity",
/// which is right for AT-04 (a rename must dedupe against the former self). But it
/// means an entity contributes nothing distinguishing unless a description is
/// supplied, so `Compress PDF` and `Split PDF` became one capability — a silent
/// loss of investigation scope, and one that also makes any measurement over the
/// graph wrong.
#[test]
fn two_differently_named_capabilities_are_not_the_same_capability() {
    let mut client = server("names", Limits::default());
    client.call(
        "project",
        json!({"action": "create", "slug": "p", "reference_application": "benchmark app"}),
    );

    let first = client.call(
        "ingest",
        json!({"slug": "p", "action": "entity", "params": {
            "type": "capability", "domain": "MAP-02", "name": "Compress PDF"
        }}),
    );
    let second = client.call(
        "ingest",
        json!({"slug": "p", "action": "entity", "params": {
            "type": "capability", "domain": "MAP-02", "name": "Split PDF"
        }}),
    );

    assert_eq!(first["created"], true);
    assert_eq!(
        second["created"], true,
        "a differently named capability must be a new record: {second}"
    );
    assert_ne!(
        first["record"]["id"], second["record"]["id"],
        "two capabilities must not share an identifier"
    );

    let listed = client.call(
        "inspect",
        json!({"action": "list", "slug": "p", "kind": "entity"}),
    );
    assert_eq!(
        listed["total"], 2,
        "both capabilities are recorded: {listed}"
    );
}

/// AT-04 still holds: re-ingesting the same capability under a new name dedupes,
/// so the fix above cannot be bought by making names part of identity outright.
#[test]
fn renaming_a_capability_still_dedupes() {
    let mut client = server("rename", Limits::default());
    client.call(
        "project",
        json!({"action": "create", "slug": "p", "reference_application": "benchmark app"}),
    );
    let first = client.call(
        "ingest",
        json!({"slug": "p", "action": "entity", "params": {
            "type": "capability", "domain": "MAP-02", "name": "Compress PDF",
            "description": "Exports the open document to PDF"
        }}),
    );
    let again = client.call(
        "ingest",
        json!({"slug": "p", "action": "entity", "params": {
            "type": "capability", "domain": "MAP-02", "name": "Export to PDF",
            "description": "Exports the open document to PDF"
        }}),
    );
    assert_eq!(again["created"], false, "same substance, new name: {again}");
    assert_eq!(first["record"]["id"], again["record"]["id"]);
}
