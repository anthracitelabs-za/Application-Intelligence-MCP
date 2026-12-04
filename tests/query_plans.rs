//! P11-11: indexes are evidence-driven, checked against SQLite's own query plans.
//!
//! A benchmark shows that something is slow; `EXPLAIN QUERY PLAN` shows why. This
//! asserts the plans for the queries whose cost grows with the investigation graph,
//! so a missing index is caught as a failing test rather than as a slow run months
//! later.
//!
//! The check is on the *plan*, not on wall-clock time: timings vary by machine and
//! would make the suite flaky, while the plan either uses an index or it does not.

mod common;

use application_intelligence_mcp::project::{Project, ProjectInfo, Workspace};
use rusqlite::Connection;

/// Extracts the plan text for one statement.
fn plan(connection: &Connection, sql: &str, params: &[&dyn rusqlite::ToSql]) -> Vec<String> {
    let mut statement = connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .expect("statement prepares");
    let rows = statement
        .query_map(params, |row| row.get::<_, String>(3))
        .expect("plan query");
    rows.map(|row| row.expect("plan row")).collect()
}

/// Populates the graph first. A query planner choosing between indexes on an empty
/// table has no statistics to work with and the plan it reports means nothing — the
/// first version of this test "failed" against an empty database.
fn seed(project: &mut Project) {
    use application_intelligence_mcp::model::*;
    let mut ids: Vec<String> = Vec::new();
    for index in 0..200 {
        let entity = EntityBody {
            entity_type: "capability".into(),
            domain: Domain::Capabilities,
            description: Some(format!("seeded capability {index}")),
            attributes: None,
            scope: None,
            aliases: Vec::new(),
        };
        let relationships: Vec<(RelationType, String)> = ids
            .iter()
            .take(3)
            .map(|target| (RelationType::Contains, target.clone()))
            .collect();
        let (record, _) = project
            .store
            .ingest_with(
                Body::Entity(entity),
                &format!("cap {index}"),
                None,
                &relationships,
            )
            .expect("seed");
        ids.push(record.id);
    }
    project.store.conn.execute("ANALYZE", []).expect("analyze");
}

fn store_connection() -> (tempfile::TempDir, Project) {
    let dir = tempfile::tempdir().expect("tempdir");
    let workspace = Workspace::open(dir.path()).expect("workspace");
    let mut project = Project::create(
        &workspace,
        ProjectInfo {
            slug: "bench".into(),
            name: "bench".into(),
            reference_application: "benchmark".into(),
            platforms: vec![],
            reference_build: None,
            created_at: String::new(),
            updated_at: String::new(),
            authorization: None,
        },
    )
    .expect("project");
    seed(&mut project);
    (dir, project)
}

/// Both directions of the relationship traversal must be index seeks.
///
/// There was an index on `(project, target)` and none on `(project, source)`, so
/// loading a record's outgoing edges used the target index for `project = ?` and
/// then scanned every relationship in the project. The benchmark showed traversal
/// going from 416 ms at 2 000 records to 2 577 ms at 5 000 — 6.2x for 2.5x the data.
#[test]
fn relationship_traversal_uses_an_index_in_both_directions() {
    let (_dir, project) = store_connection();
    let connection: &Connection = &project.store.conn;

    let outgoing = plan(
        connection,
        "SELECT r.source, r.type, r.target, t.name, t.kind FROM relationships r \
         JOIN records t ON t.id = r.target WHERE r.project = ?1 AND r.source = ?2",
        &[&"p", &"a"],
    );
    assert!(
        outgoing
            .iter()
            .any(|line| line.contains("source=?") || line.contains("source=?2")),
        "the outgoing lookup must seek on source, not scan the project: {outgoing:?}"
    );

    let incoming = plan(
        connection,
        "SELECT r.target, r.type, r.source, s.name, s.kind FROM relationships r \
         JOIN records s ON s.id = r.source WHERE r.project = ?1 AND r.target = ?2",
        &[&"p", &"b"],
    );
    assert!(
        incoming
            .iter()
            .any(|line| line.contains("target=?") || line.contains("target=?2")),
        "the incoming lookup must seek on target: {incoming:?}"
    );
}

/// Duplicate detection looks a record up by its normalised name and must not scan.
#[test]
fn identity_lookup_uses_an_index() {
    let (_dir, project) = store_connection();
    let connection: &Connection = &project.store.conn;
    let lines = plan(
        connection,
        "SELECT id FROM records WHERE project = ?1 AND kind = ?2 AND normalized = ?3",
        &[&"p", &"entity", &"compress pdf"],
    );
    assert!(
        lines.iter().any(|line| line.contains("normalized=?")),
        "the identity lookup must seek on normalized: {lines:?}"
    );
}

/// The readiness query filters evidence by project and reads its hash.
#[test]
fn evidence_lookup_is_indexed() {
    let (_dir, project) = store_connection();
    let connection: &Connection = &project.store.conn;
    let lines = plan(
        connection,
        "SELECT id FROM evidence WHERE project = ?1 AND artifact_hash = ?2",
        &[&"p", &"0"],
    );
    assert!(
        lines.iter().any(|line| line.contains("artifact_hash=?")),
        "the evidence lookup must seek on artifact_hash: {lines:?}"
    );
}
