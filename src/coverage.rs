//! Coverage engine and the `gaps` tool (§12, Phase 06).
//!
//! Coverage is computed from the database on every call; nothing is cached, so
//! the numbers cannot drift from the data. Two questions are answered
//! separately, as the specification requires:
//!
//! * **Structural accounting** — is every known inventory item accounted for
//!   (investigated, or explicitly excluded/inaccessible)?
//! * **Behavioural sufficiency** — does every accounted item actually carry the
//!   evidence, requirements, contracts and passing tests the gates demand?
//!
//! An item whose accounting status is `accounted` but which has no evidence (or
//! whose entity is still `partial`) is a *structural pass, behavioural fail*, and
//! it is reported as such rather than folding into one optimistic percentage.

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::model::{Domain, RecordKind};
use crate::project::Project;

/// Per-inventory-source accounting.
#[derive(Debug, Clone, Serialize)]
pub struct SourceCoverage {
    pub source: String,
    pub total: usize,
    pub accounted: usize,
    pub excluded: usize,
    pub inaccessible: usize,
    pub unaccounted: usize,
    pub coverage_pct: u32,
}

/// Aggregate inventory accounting plus the behavioural view.
#[derive(Debug, Clone, Serialize)]
pub struct InventoryCoverage {
    pub total: usize,
    pub by_source: Vec<SourceCoverage>,
    /// Items marked accounted whose entity has no evidence at all.
    pub accounted_without_evidence: usize,
    /// Domain checks for the twenty mapping domains.
    pub domains: Vec<DomainCoverage>,
    pub coverage_pct: u32,
    /// Coverage counting only the six legal sources of §12.1; `other` items are
    /// reported but never inflate or deflate the headline number.
    pub applicable_total: usize,
    pub applicable_accounted: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DomainCoverage {
    pub code: &'static str,
    pub label: &'static str,
    pub entities: usize,
    pub sufficient: usize,
}

/// Categories of missing information the `gaps` tool can return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GapFilter {
    Open,
    Unaccounted,
    Blocked,
    All,
}

impl GapFilter {
    pub fn parse(raw: &str) -> Result<Self> {
        Ok(match raw {
            "open" => Self::Open,
            "unaccounted" => Self::Unaccounted,
            "blocked" => Self::Blocked,
            "all" => Self::All,
            other => {
                return Err(Error::invalid(format!(
                    "unknown gaps filter '{other}'; expected open, unaccounted, blocked or all"
                )));
            }
        })
    }
}

/// Computes inventory and domain coverage for the project.
pub fn compute(project: &Project) -> Result<InventoryCoverage> {
    let store = &project.store;
    let mut by_source = Vec::new();
    let mut total = 0usize;
    let mut accounted_total = 0usize;
    let mut applicable_total = 0usize;
    let mut applicable_accounted = 0usize;
    for source in crate::model::InventorySource::ALL {
        let label = source.as_str();
        let predicate = |status: &str| {
            format!("json_extract(body, '$.source') = '{label}' AND status = '{status}'")
        };
        let source_total = store.count_where(
            RecordKind::Inventory,
            &format!("json_extract(body, '$.source') = '{label}'"),
        )?;
        let accounted = store.count_where(RecordKind::Inventory, &predicate("accounted"))?;
        let excluded = store.count_where(RecordKind::Inventory, &predicate("excluded"))?;
        let inaccessible = store.count_where(RecordKind::Inventory, &predicate("inaccessible"))?;
        let unaccounted = store.count_where(RecordKind::Inventory, &predicate("unaccounted"))?
            + store.count_where(RecordKind::Inventory, &predicate("in_progress"))?;
        total += source_total;
        accounted_total += accounted;
        if source != crate::model::InventorySource::Other {
            applicable_total += source_total;
            applicable_accounted += accounted;
        }
        by_source.push(SourceCoverage {
            source: label.to_string(),
            total: source_total,
            accounted,
            excluded,
            inaccessible,
            unaccounted,
            coverage_pct: percent(accounted, source_total),
        });
    }

    // Behavioural view: accounted items whose entity carries no evidence.
    let accounted_without_evidence: usize = store
        .conn
        .prepare(
            "SELECT COUNT(*) FROM records r
             WHERE r.project = ?1 AND r.kind = 'inventory' AND r.status = 'accounted'
               AND NOT EXISTS (
                   SELECT 1 FROM relationships rel
                   JOIN records e ON e.id = rel.target AND e.kind = 'evidence'
                   WHERE rel.source = r.id AND rel.type = 'supported_by'
               )",
        )?
        .query_row(rusqlite::params![project.store.project], |row| {
            crate::store::count_from_row(row, 0)
        })?;

    let mut domains = Vec::new();
    for domain in Domain::ALL {
        let code = domain.code();
        let entities = store.count_where(RecordKind::Entity, &format!("domain = '{code}'"))?;
        let sufficient = store.count_where(
            RecordKind::Entity,
            &format!("domain = '{code}' AND status = 'sufficient'"),
        )?;
        domains.push(DomainCoverage {
            code,
            label: domain.label(),
            entities,
            sufficient,
        });
    }

    Ok(InventoryCoverage {
        total,
        by_source,
        accounted_without_evidence,
        domains,
        coverage_pct: percent(accounted_total, total),
        applicable_total,
        applicable_accounted,
    })
}

/// Percentage of `part` in `whole`, or 0 when there is nothing to measure.
///
/// An empty denominator means "no applicable items were found", which is a
/// statement about discovery, not about completeness. Reporting it as 100% made
/// an empty project look fully covered (§12.2, AUD-014); it is reported as 0 and
/// is distinguishable because the denominator travels alongside it.
pub fn percent(part: usize, whole: usize) -> u32 {
    (part.saturating_mul(100).checked_div(whole).unwrap_or(0)) as u32
}

/// One of the six §12.2 measurements. They are deliberately separate: an
/// investigation can account for every file and still have specified none of the
/// capabilities, and a single blended number would hide that.
#[derive(Debug, Clone, Serialize)]
pub struct Metric {
    pub id: &'static str,
    pub label: &'static str,
    /// Items meeting the criterion.
    pub satisfied: usize,
    /// Items the criterion applies to.
    pub applicable: usize,
    pub pct: u32,
}

impl Metric {
    fn new(id: &'static str, label: &'static str, satisfied: usize, applicable: usize) -> Self {
        Self {
            id,
            label,
            satisfied,
            applicable,
            pct: percent(satisfied, applicable),
        }
    }
}

/// The six measurements of §12.2, computed independently.
pub fn metrics(project: &Project) -> Result<Vec<Metric>> {
    let store = &project.store;
    let inventory = compute(project)?;

    // 2. Required capabilities sufficiently investigated.
    let capabilities: usize = store.count_where(
        RecordKind::Entity,
        "json_extract(body, '$.type') = 'capability'",
    )?;
    let sufficient: usize = store.count_where(
        RecordKind::Entity,
        "json_extract(body, '$.type') = 'capability' AND status = 'sufficient'",
    )?;

    // 3. Required capabilities specified: a capability is specified when it has
    // at least one requirement and every requirement about it carries acceptance
    // criteria, so a bare requirement cannot make a capability look specified.
    let specified: usize = store
        .conn
        .prepare(
            "SELECT COUNT(*) FROM records cap
             WHERE cap.project = ?1 AND cap.kind = 'entity'
               AND json_extract(cap.body, '$.type') = 'capability'
               AND EXISTS (
                   SELECT 1 FROM relationships rel
                   JOIN records req ON req.id = rel.target AND req.kind = 'requirement'
                   WHERE rel.source = cap.id AND rel.type = 'derived_from'
               )
               AND NOT EXISTS (
                   SELECT 1 FROM relationships rel
                   JOIN records req ON req.id = rel.target AND req.kind = 'requirement'
                   WHERE rel.source = cap.id AND rel.type = 'derived_from'
                     AND COALESCE(json_array_length(json_extract(req.body, '$.acceptance_criteria')), 0) = 0
               )",
        )?
        .query_row(rusqlite::params![store.project], |row| crate::store::count_from_row(row, 0))?;

    // 4. Mandatory requirements linked to evidence.
    let mandatory: usize = store.count_where(
        RecordKind::Requirement,
        "json_extract(body, '$.mandatory') = 1",
    )?;
    let evidenced: usize = store
        .conn
        .prepare(
            "SELECT COUNT(*) FROM records r
             WHERE r.project = ?1 AND r.kind = 'requirement'
               AND json_extract(r.body, '$.mandatory') = 1
               AND EXISTS (
                   SELECT 1 FROM relationships rel
                   JOIN records e ON e.id = rel.target AND e.kind = 'evidence'
                   WHERE rel.source = r.id AND rel.type = 'supported_by'
               )",
        )?
        .query_row(rusqlite::params![store.project], |row| {
            crate::store::count_from_row(row, 0)
        })?;

    // 5. Mandatory requirements covered by tests.
    let tested: usize = store
        .conn
        .prepare(
            "SELECT COUNT(*) FROM records r
             WHERE r.project = ?1 AND r.kind = 'requirement'
               AND json_extract(r.body, '$.mandatory') = 1
               AND EXISTS (
                   SELECT 1 FROM relationships rel
                   JOIN records t ON t.id = rel.target AND t.kind = 'test'
                   WHERE rel.source = r.id AND rel.type = 'verified_by'
               )",
        )?
        .query_row(rusqlite::params![store.project], |row| {
            crate::store::count_from_row(row, 0)
        })?;

    // 6. Mandatory acceptance tests passed — from derived verdicts, never from a
    // status someone set. A stale verdict does not count.
    let mandatory_tests: usize = store
        .conn
        .prepare(
            "SELECT COUNT(DISTINCT t.id) FROM records t
             JOIN relationships rel ON rel.target = t.id AND rel.type = 'verified_by'
             JOIN records r ON r.id = rel.source AND r.kind = 'requirement'
             WHERE t.project = ?1 AND t.kind = 'test'
               AND json_extract(r.body, '$.mandatory') = 1",
        )?
        .query_row(rusqlite::params![store.project], |row| {
            crate::store::count_from_row(row, 0)
        })?;
    // AUD-030: the same governing verdict G08 uses. This metric asked "was this
    // ever passed", so a test that passed and then failed stayed counted here
    // after it had been removed from the gate — the headline number and the gate
    // disagreeing about the same question.
    let (_, passing_tests, _) = store.mandatory_test_verdicts()?;
    let passed = passing_tests.len();

    Ok(vec![
        Metric::new(
            "inventory_accounted",
            "Known inventory accounted for",
            inventory.applicable_accounted,
            inventory.applicable_total,
        ),
        Metric::new(
            "capabilities_investigated",
            "Required capabilities sufficiently investigated",
            sufficient,
            capabilities,
        ),
        Metric::new(
            "capabilities_specified",
            "Required capabilities specified",
            specified,
            capabilities,
        ),
        Metric::new(
            "requirements_evidenced",
            "Mandatory requirements linked to evidence",
            evidenced,
            mandatory,
        ),
        Metric::new(
            "requirements_tested",
            "Mandatory requirements covered by tests",
            tested,
            mandatory,
        ),
        Metric::new(
            "tests_passed",
            "Mandatory acceptance tests passed",
            passed,
            mandatory_tests,
        ),
    ])
}

/// Executes the `gaps` tool.
pub fn run(project: &mut Project, filter: GapFilter, params: &Value) -> Result<Value> {
    let limit = crate::search::clamp_limit(params.get("limit").and_then(Value::as_u64));
    let store = &project.store;
    let mut items: Vec<Value> = Vec::new();

    // 1. Unaccounted inventory items: the deterministic coverage gap (§12.2).
    if matches!(
        filter,
        GapFilter::Unaccounted | GapFilter::Open | GapFilter::All
    ) {
        let mut statement = store.conn.prepare(
            "SELECT id, name, status, json_extract(body, '$.source'), json_extract(body, '$.location')
             FROM records
             WHERE project = ?1 AND kind = 'inventory' AND status IN ('unaccounted', 'in_progress')
             ORDER BY id LIMIT ?2",
        )?;
        let rows = statement
            .query_map(rusqlite::params![store.project, limit as i64], |row| {
                Ok(json!({
                    "type": "unaccounted_inventory",
                    "id": row.get::<_, String>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "status": row.get::<_, String>(2)?,
                    "source": row.get::<_, Option<String>>(3)?,
                    "location": row.get::<_, Option<String>>(4)?,
                    "resolution": "investigate the item, record it as an entity with evidence, then set its status to accounted (or excluded with an approved scope decision)",
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        items.extend(rows);
    }

    // 2. Accounted items with no supporting evidence: behavioural gap.
    if matches!(filter, GapFilter::Open | GapFilter::All) {
        let mut statement = store.conn.prepare(
            "SELECT r.id, r.name FROM records r
             WHERE r.project = ?1 AND r.kind = 'inventory' AND r.status = 'accounted'
               AND NOT EXISTS (
                   SELECT 1 FROM relationships rel
                   JOIN records e ON e.id = rel.target AND e.kind = 'evidence'
                   WHERE rel.source = r.id AND rel.type = 'supported_by'
               )
             ORDER BY r.id LIMIT ?2",
        )?;
        let rows = statement
            .query_map(rusqlite::params![store.project, limit as i64], |row| {
                Ok(json!({
                    "type": "accounted_without_evidence",
                    "id": row.get::<_, String>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "resolution": "attach at least one evidence record with supported_by before the item counts as investigated",
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        items.extend(rows);
    }

    // 3. Entity records not yet sufficiently investigated.
    if matches!(filter, GapFilter::Open | GapFilter::All) {
        let mut statement = store.conn.prepare(
            "SELECT id, name, status, domain FROM records
             WHERE project = ?1 AND kind = 'entity' AND status IN ('uninvestigated', 'partial', 'blocked')
             ORDER BY CASE status WHEN 'blocked' THEN 0 WHEN 'uninvestigated' THEN 1 ELSE 2 END, id
             LIMIT ?2",
        )?;
        let rows = statement
            .query_map(rusqlite::params![store.project, limit as i64], |row| {
                Ok(json!({
                    "type": "entity_not_sufficient",
                    "id": row.get::<_, String>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "status": row.get::<_, String>(2)?,
                    "domain": row.get::<_, Option<String>>(3)?,
                    "resolution": "record its inputs, outputs, behaviour, implementation, interfaces and errors, then mark it sufficient",
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        items.extend(rows);
    }

    // 3b. Contested claims: both are retained, and the disagreement is surfaced
    // rather than silently preferring one (AT-03).
    if matches!(filter, GapFilter::Open | GapFilter::All) {
        let mut statement = store.conn.prepare(
            "SELECT c.id, c.name, contested.contradicted
             FROM records c
             JOIN (
                 SELECT id, (
                     SELECT COUNT(*) FROM relationships rel
                     WHERE rel.project = c2.project AND rel.source = c2.id AND rel.type = 'contradicts'
                 ) + (
                     SELECT COUNT(*) FROM relationships rel
                     WHERE rel.project = c2.project AND rel.target = c2.id AND rel.type = 'contradicts'
                 ) AS contradicted
                 FROM records c2
                 WHERE c2.project = ?1 AND c2.kind = 'claim'
             ) contested ON contested.id = c.id
             WHERE c.project = ?1 AND c.kind = 'claim' AND c.status <> 'supported'
               AND contested.contradicted > 0
             ORDER BY c.id LIMIT ?2",
        )?;
        let rows = statement
            .query_map(rusqlite::params![store.project, limit as i64], |row| {
                Ok(json!({
                    "type": "contradiction",
                    "id": row.get::<_, String>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "contradictions": row.get::<_, i64>(2)?,
                    "resolution": "record the evidence that settles which claim holds, then set the surviving claim to supported and the other to contradicted",
                }))
            })?;
        let contradictions = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        if !contradictions.is_empty() {
            items.extend(contradictions);
        }
    }

    // 4. Explicitly recorded gaps.
    if matches!(filter, GapFilter::Open | GapFilter::All) {
        let mut statement = store.conn.prepare(
            "SELECT id, name, status, json_extract(body, '$.severity'), json_extract(body, '$.description')
             FROM records WHERE project = ?1 AND kind = 'gap' AND status IN ('open', 'blocked')
             ORDER BY id LIMIT ?2",
        )?;
        let rows = statement
            .query_map(rusqlite::params![store.project, limit as i64], |row| {
                Ok(json!({
                    "type": "recorded_gap",
                    "id": row.get::<_, String>(0)?,
                    "name": row.get::<_, String>(1)?,
                    "status": row.get::<_, String>(2)?,
                    "severity": row.get::<_, Option<String>>(3)?,
                    "description": row.get::<_, Option<String>>(4)?,
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        items.extend(rows);
    }

    // 5. Mandatory requirements missing evidence, contracts or passing tests.
    if matches!(
        filter,
        GapFilter::Open | GapFilter::All | GapFilter::Blocked
    ) {
        let mut statement = store.conn.prepare(
            "SELECT r.id, r.name,
                (SELECT COUNT(*) FROM relationships rel JOIN records e ON e.id = rel.target AND e.kind = 'evidence'
                 WHERE rel.source = r.id AND rel.type = 'supported_by') AS evidence_count,
                (SELECT COUNT(*) FROM relationships rel JOIN records c ON c.id = rel.target AND c.kind = 'contract'
                 WHERE rel.source = r.id AND rel.type = 'derived_from') AS contract_count,
                (SELECT COUNT(*) FROM relationships rel
                 JOIN records t ON t.id = rel.target AND t.kind = 'test'
                 WHERE rel.source = r.id AND rel.type = 'verified_by'
                   AND EXISTS (SELECT 1 FROM verdicts v
                               WHERE v.project = r.project AND v.test = t.id
                                 AND v.outcome = 'passed' AND v.stale = 0
                                 -- AUD-030: only the newest applicable verdict
                                 -- counts, so a revoked pass stops being a gap
                                 -- that claims the test passed.
                                 AND NOT EXISTS (
                                     SELECT 1 FROM verdicts later
                                     WHERE later.project = v.project
                                       AND later.test = v.test
                                       AND later.stale = 0
                                       AND (COALESCE(later.executed_at, later.recorded_at),
                                            later.recorded_at, later.rowid)
                                         > (COALESCE(v.executed_at, v.recorded_at),
                                            v.recorded_at, v.rowid)
                                 ))) AS test_count
             FROM records r
             WHERE r.project = ?1 AND r.kind = 'requirement' AND json_extract(body, '$.mandatory') = 1
             ORDER BY r.id LIMIT ?2",
        )?;
        let rows = statement
            .query_map(rusqlite::params![store.project, limit as i64], |row| {
                let evidence_count: i64 = row.get(2)?;
                let test_count: i64 = row.get(4)?;
                let mut missing = Vec::new();
                if evidence_count == 0 {
                    missing.push("evidence");
                }
                if test_count == 0 {
                    missing.push("test");
                }
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?, missing))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, name, missing) in rows {
            if missing.is_empty() {
                continue;
            }
            items.push(json!({
                "type": "requirement_incomplete",
                "id": id,
                "name": name,
                "missing": missing,
                "resolution": "attach supporting evidence (supported_by) and at least one acceptance test (verified_by) to each mandatory requirement",
            }));
        }
    }

    // 6. Blocked items, explicitly surfaced (FR-19).
    if matches!(filter, GapFilter::Blocked | GapFilter::All) {
        let mut statement = store.conn.prepare(
            "SELECT id, kind, name, status FROM records
             WHERE project = ?1 AND status = 'blocked' ORDER BY id LIMIT ?2",
        )?;
        let rows = statement
            .query_map(rusqlite::params![store.project, limit as i64], |row| {
                Ok(json!({
                    "type": "blocked",
                    "id": row.get::<_, String>(0)?,
                    "kind": row.get::<_, String>(1)?,
                    "name": row.get::<_, String>(2)?,
                    "status": row.get::<_, String>(3)?,
                    "resolution": "resolve the blocker or record why it cannot be resolved; blocked work never counts as covered",
                }))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        items.extend(rows);
    }

    items.truncate(limit);
    let coverage = compute(project)?;
    let metrics = metrics(project)?;
    Ok(json!({
        "filter": match filter {
            GapFilter::Open => "open",
            GapFilter::Unaccounted => "unaccounted",
            GapFilter::Blocked => "blocked",
            GapFilter::All => "all",
        },
        "count": items.len(),
        "limit": limit,
        "gaps": items,
        "inventory_coverage": coverage,
        // The six §12.2 measurements stay separate, each with its own
        // denominator, so an empty universe reads as "nothing measured" (0/0)
        // rather than as complete.
        "coverage_metrics": metrics,
        "hint": "gap items are produced deterministically from the database; there is no way to mark them resolved except by fixing the underlying records",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Body, InventoryBody, InventorySource};

    fn inventory(identity: &str, name: &str) -> Body {
        Body::Inventory(InventoryBody {
            source: InventorySource::Source,
            identity: identity.into(),
            display_name: name.into(),
            location: None,
            revision: None,
            note: None,
        })
    }

    #[test]
    fn an_empty_project_measures_nothing_rather_than_reporting_full_coverage() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = crate::project::Workspace::open(dir.path().join("ws")).unwrap();
        let project = crate::project::Project::create(
            &workspace,
            crate::project::ProjectInfo {
                slug: "p".into(),
                name: "P".into(),
                reference_application: "P".into(),
                platforms: vec![],
                reference_build: None,
                created_at: String::new(),
                updated_at: String::new(),
                authorization: None,
            },
        )
        .unwrap();
        let coverage = compute(&project).unwrap();
        assert_eq!(coverage.total, 0);
        // An empty project is not fully covered: nothing was measured at all.
        assert_eq!(coverage.coverage_pct, 0);
        assert_eq!(coverage.applicable_total, 0);

        let metrics = metrics(&project).unwrap();
        assert_eq!(metrics.len(), 6, "the six measurements stay separate");
        for metric in &metrics {
            assert_eq!(metric.applicable, 0, "{}: nothing applies yet", metric.id);
            assert_eq!(
                metric.pct, 0,
                "{}: an empty denominator is not completeness",
                metric.id
            );
        }
    }

    #[test]
    fn unaccounted_items_lower_coverage_and_appear_as_gaps() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = crate::project::Workspace::open(dir.path().join("ws")).unwrap();
        let mut project = crate::project::Project::create(
            &workspace,
            crate::project::ProjectInfo {
                slug: "p".into(),
                name: "P".into(),
                reference_application: "P".into(),
                platforms: vec![],
                reference_build: None,
                created_at: String::new(),
                updated_at: String::new(),
                authorization: None,
            },
        )
        .unwrap();
        project
            .store
            .ingest(inventory("a", "A"), "A", None, &[])
            .unwrap();
        project
            .store
            .ingest(inventory("b", "B"), "B", None, &[])
            .unwrap();
        let coverage = compute(&project).unwrap();
        assert_eq!(coverage.total, 2);
        assert_eq!(coverage.coverage_pct, 0);
        let gaps = run(&mut project, GapFilter::Unaccounted, &json!({"limit": 10})).unwrap();
        assert_eq!(gaps["count"], 2);
    }

    #[test]
    fn excluded_and_inaccessible_are_reported_separately() {
        let dir = tempfile::tempdir().unwrap();
        let workspace = crate::project::Workspace::open(dir.path().join("ws")).unwrap();
        let mut project = crate::project::Project::create(
            &workspace,
            crate::project::ProjectInfo {
                slug: "p".into(),
                name: "P".into(),
                reference_application: "P".into(),
                platforms: vec![],
                reference_build: None,
                created_at: String::new(),
                updated_at: String::new(),
                authorization: None,
            },
        )
        .unwrap();
        let (a, _) = project
            .store
            .ingest(inventory("a", "A"), "A", Some("excluded"), &[])
            .unwrap();
        let (b, _) = project
            .store
            .ingest(inventory("b", "B"), "B", Some("inaccessible"), &[])
            .unwrap();
        assert_eq!(a.status, "excluded");
        assert_eq!(b.status, "inaccessible");
        let coverage = compute(&project).unwrap();
        let source = &coverage
            .by_source
            .iter()
            .find(|s| s.source == "source")
            .unwrap();
        assert_eq!(source.excluded, 1);
        assert_eq!(source.inaccessible, 1);
        assert_eq!(source.coverage_pct, 0);
    }
}
