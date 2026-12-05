//! The `validate` tool: integrity, coverage and reconstruction readiness
//! (§12.3, P09-10, P11-01..08).
//!
//! Every gate is recomputed from the database. There is deliberately no API to
//! "mark ready": an agent cannot declare completion, it can only fix data.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::Result;
use crate::model::{RecordKind, RelationType};
use crate::project::Project;

/// The eight completion gates of §12.3.
pub const GATE_IDS: [&str; 8] = ["G01", "G02", "G03", "G04", "G05", "G06", "G07", "G08"];

/// A capability is "sufficient" only when it is backed by evidence and
/// decomposed into what a successor must reproduce. A count of capabilities is
/// not a measure of investigation depth (AUD-004): a neglected application can
/// yield thousands of names and a small utility can yield two. The gate therefore
/// measures each known capability against the criteria below, not against a
/// headcount.
const CAPABILITY_SUFFICIENCY_SQL: &str = "\
    NOT EXISTS (
        SELECT 1 FROM relationships rel JOIN records ev
          ON ev.id = rel.target AND ev.kind = 'evidence'
        WHERE rel.source = e.id AND rel.type = 'supported_by'
    )";

/// Discovery is only established when each leg has *accounted* items (with an
/// approved reason for anything excluded), not merely rows in a table.
const ACCOUNTED_SQL: &str = "status IN ('accounted','excluded','inaccessible')";

#[derive(Debug, Clone, Serialize)]
pub struct GateResult {
    pub id: &'static str,
    pub title: &'static str,
    pub passed: bool,
    /// Measured numbers behind the verdict, so a failure is actionable.
    pub measured: BTreeMap<String, usize>,
    pub failures: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Integrity {
    pub records: usize,
    pub relationships: usize,
    pub dangling_relationships: usize,
    pub orphan_evidence_projection: usize,
    pub evidence_without_record: usize,
    pub artifacts_checked: usize,
    pub artifacts_missing: Vec<String>,
    pub artifacts_corrupt: Vec<String>,
    pub duplicate_identities: usize,
    pub items: Vec<String>,
}

/// Where the project sits in the reconstruction lifecycle (AUD-013).
///
/// These are distinct states, not degrees of the same one. A Build Package is
/// handed to an independent implementer *before* a successor exists, so
/// "investigated enough to build from" and "the built successor has been proven
/// equivalent" cannot share a flag: the first is a property of the reference
/// investigation, the second of an artifact that does not yet exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LifecycleState {
    /// Gates still fail; the investigation cannot support a package.
    Investigating,
    /// G01–G07 pass and every mandatory requirement has an executable
    /// verification procedure. The package may be exported.
    PackageReady,
    /// A successor exists and its mandatory acceptance tests have actually
    /// passed against it.
    SuccessorVerified,
}

/// Evidence that an implemented successor satisfies the reference behaviour.
///
/// Deliberately separate from investigation readiness: this can only pass when
/// execution results exist, which is impossible for the reference-side gates.
#[derive(Debug, Clone, Serialize)]
pub struct SuccessorVerification {
    pub verified: bool,
    pub mandatory_tests: usize,
    pub mandatory_tests_passed: usize,
    pub failures: Vec<String>,
}

/// Outstanding work created by a reference-version change (AUD-008).
#[derive(Debug, Clone, Serialize)]
pub struct Revalidation {
    pub pending: usize,
    /// Records to re-establish, by kind, so the work is addressable.
    pub by_kind: Vec<Value>,
}

/// REV-010: explicit separation of the seven distinct acceptance lifecycle states.
///
/// Structural readiness (`package_ready`) must never be mistaken for independent
/// audit (`independent_package_accepted`), and successor verification
/// (`successor_verified`) must never block legitimate pre-implementation package
/// readiness.
#[derive(Debug, Clone, Serialize)]
pub struct AcceptanceStates {
    /// 1. Investigation completeness (G01 and G02 passed).
    pub investigation_complete: bool,
    /// 2. Structural and evidentiary package readiness (G01–G07 passed).
    pub package_ready: bool,
    /// 3. Package integrity (verified at export/verify via `checksums.json` `intact`).
    pub package_integrity: Option<bool>,
    /// 4. Package authenticity (verified against external `package_digest` `authentic`).
    pub package_authenticity: Option<bool>,
    /// 5. Independent package acceptance (requires external independent acceptance record).
    pub independent_package_accepted: bool,
    /// 6. Successor functional verification (all mandatory tests executed & passed).
    pub successor_verified: bool,
    /// 7. Final release acceptance (ready + independently accepted + successor verified).
    pub release_accepted: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ValidationReport {
    pub gates: Vec<GateResult>,
    pub integrity: Integrity,
    /// True only at `PackageReady` or later: there is enough investigated,
    /// evidenced, specified material to hand to an independent implementer.
    pub ready: bool,
    pub blocking_gates: Vec<&'static str>,
    pub coverage_pct: u32,
    pub notes: Vec<String>,
    pub lifecycle: LifecycleState,
    pub successor: SuccessorVerification,
    pub revalidation: Revalidation,
    pub acceptance_states: AcceptanceStates,
}

/// Computes the full report.
pub fn validate(project: &Project) -> Result<ValidationReport> {
    let store = &project.store;
    let mut notes = Vec::new();

    // ---------------- integrity ----------------
    let records: usize = store.conn.query_row(
        "SELECT COUNT(*) FROM records WHERE project = ?1",
        rusqlite::params![store.project],
        |row| crate::store::count_from_row(row, 0),
    )?;
    let relationships: usize = store.conn.query_row(
        "SELECT COUNT(*) FROM relationships WHERE project = ?1",
        rusqlite::params![store.project],
        |row| crate::store::count_from_row(row, 0),
    )?;
    let dangling_relationships: usize = store.conn.query_row(
        "SELECT COUNT(*) FROM relationships rel
         WHERE rel.project = ?1
           AND (NOT EXISTS (SELECT 1 FROM records s WHERE s.id = rel.source)
             OR NOT EXISTS (SELECT 1 FROM records t WHERE t.id = rel.target))",
        rusqlite::params![store.project],
        |row| crate::store::count_from_row(row, 0),
    )?;
    let orphan_evidence_projection: usize = store.conn.query_row(
        "SELECT COUNT(*) FROM evidence e WHERE e.project = ?1 AND NOT EXISTS (SELECT 1 FROM records r WHERE r.id = e.id)",
        rusqlite::params![store.project],
        |row| crate::store::count_from_row(row, 0),
    )?;
    let evidence_without_record: usize = store.conn.query_row(
        "SELECT COUNT(*) FROM records r WHERE r.project = ?1 AND r.kind = 'evidence' AND NOT EXISTS (SELECT 1 FROM evidence e WHERE e.id = r.id)",
        rusqlite::params![store.project],
        |row| crate::store::count_from_row(row, 0),
    )?;
    let duplicate_identities: usize = store.conn.query_row(
        "SELECT COUNT(*) FROM (SELECT identity FROM records WHERE project = ?1 GROUP BY identity HAVING COUNT(*) > 1)",
        rusqlite::params![store.project],
        |row| crate::store::count_from_row(row, 0),
    )?;

    // Artifact integrity: every artifact row must match bytes on disk (AT-13).
    let mut artifacts_checked = 0usize;
    let mut artifacts_missing = Vec::new();
    let mut artifacts_corrupt = Vec::new();
    for artifact in store.artifacts()? {
        artifacts_checked += 1;
        if !artifact.stored_path.is_file() {
            artifacts_missing.push(artifact.sha256.clone());
            continue;
        }
        let (hash, _) = crate::ids::sha256_file(&artifact.stored_path)?;
        if hash != artifact.sha256 {
            artifacts_corrupt.push(artifact.sha256.clone());
        }
    }

    let mut items = Vec::new();
    if dangling_relationships > 0 {
        items.push(format!(
            "{dangling_relationships} relationships reference missing records"
        ));
    }
    if orphan_evidence_projection > 0 {
        items.push(format!(
            "{orphan_evidence_projection} evidence projections have no record"
        ));
    }
    if evidence_without_record > 0 {
        items.push(format!(
            "{evidence_without_record} evidence records have no typed projection"
        ));
    }
    if duplicate_identities > 0 {
        items.push(format!(
            "{duplicate_identities} duplicate identities inside one project"
        ));
    }
    if !artifacts_missing.is_empty() {
        items.push(format!(
            "{} artifacts are missing from the store",
            artifacts_missing.len()
        ));
    }
    if !artifacts_corrupt.is_empty() {
        items.push(format!(
            "{} artifacts no longer match their recorded hash",
            artifacts_corrupt.len()
        ));
    }

    let integrity = Integrity {
        records,
        relationships,
        dangling_relationships,
        orphan_evidence_projection,
        evidence_without_record,
        artifacts_checked,
        artifacts_missing,
        artifacts_corrupt,
        duplicate_identities,
        items,
    };

    // ---------------- gates ----------------
    let coverage = crate::coverage::compute(project)?;
    let mut gates = Vec::new();

    // G01 — Discovery (§7, FR-07/FR-08, AUD-004/022).
    //
    // The nine methods in §7 are separate obligations. Checking two lumped legs
    // meant an investigation could omit Ghidra static analysis, package analysis,
    // controlled testing or technical research entirely and still pass, because one
    // binary item and one documentation item were enough. Each method is now asked
    // about on its own, and each answers with a state that carries its own reason.
    let mut source_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for source in crate::model::InventorySource::ALL {
        let count = store.count_where(
            RecordKind::Inventory,
            &format!("json_extract(body, '$.source') = '{}'", source.as_str()),
        )?;
        source_counts.insert(source.as_str(), count);
    }
    let discovery_blockers = store.count_where(
        RecordKind::Gap,
        "status IN ('open','accepted') AND json_extract(body, '$.kind') IN ('blocker','missing_information') \
         AND (json_extract(body, '$.domain') IN ('MAP-02','MAP-07','MAP-10') OR json_extract(body, '$.description') LIKE 'discovery%')",
    )?;

    let obligations = store.discovery_obligations()?;
    let mut g01_measured = BTreeMap::new();
    for (source, count) in &source_counts {
        g01_measured.insert((*source).to_string(), *count);
    }
    g01_measured.insert("discovery_blockers".into(), discovery_blockers);
    g01_measured.insert(
        "methods_required".into(),
        crate::model::DiscoveryMethod::ALL.len(),
    );
    g01_measured.insert(
        "methods_completed".into(),
        obligations
            .values()
            .filter(|o| o.state == "completed")
            .count(),
    );
    g01_measured.insert(
        "methods_not_applicable".into(),
        obligations
            .values()
            .filter(|o| matches!(o.state.as_str(), "not_applicable" | "authorised_exclusion"))
            .count(),
    );
    let mut g01_failures = Vec::new();
    for method in crate::model::DiscoveryMethod::ALL {
        let recorded = obligations.get(method.as_str());
        match recorded.map(|o| (o.state.as_str(), &o.rationale)) {
            None => g01_failures.push(format!(
                "discovery method '{}' ({}) was never recorded; attempting it and recording why it does not apply are both acceptable, silence is not",
                method.as_str(),
                method.spec_reference()
            )),
            Some((state, rationale)) => match state {
                "completed" => {
                    // AUD-025: a method that needs a tool to observe the reference
                    // application is not completed by an adapter test or a fixture.
                    // Discovering the import action, or parsing a bundle someone
                    // else produced, says nothing about this application.
                    if let Some(tool) = crate::model::DiscoveryMethod::requires_tool(method) {
                        let observing = store.observing_runs(tool)?;
                        if observing.is_empty() {
                            let recorded = store
                                .upstream_runs()?
                                .into_iter()
                                .filter(|run| run.tool == tool)
                                .count();
                            g01_failures.push(format!(
                                "discovery method '{}' is marked completed, but no {tool} run reports having observed the reference application{}; a fixture, a contract test or an import is not the tool examining the application",
                                method.as_str(),
                                if recorded == 0 {
                                    " (no run recorded at all)".to_string()
                                } else {
                                    format!(" ({recorded} recorded as fixture, contract test or imported output)")
                                }
                            ));
                        } else if !observing
                            .iter()
                            .any(|r| r.tool_version.as_deref().is_some_and(|v| !v.trim().is_empty()))
                        {
                            g01_failures.push(format!(
                                "discovery method '{}' has {tool} observing runs but none record a non-empty tool_version (REV-004)",
                                method.as_str()
                            ));
                        }
                    }
                }
                "not_applicable" | "authorised_exclusion" => {
                    if let Some(obligation) = recorded
                        && !store.has_scope_approval(&obligation.id, Some(state))?
                    {
                        g01_failures.push(format!(
                            "discovery method '{}' is marked {state} without a current persisted approval",
                            method.as_str()
                        ));
                    }
                    if rationale.trim().is_empty() {
                        g01_failures.push(format!(
                            "discovery method '{}' is marked {state} without a reason",
                            method.as_str()
                        ));
                    }
                }
                "blocked" => g01_failures.push(format!(
                    "discovery method '{}' is blocked and the blocker is unresolved",
                    method.as_str()
                )),
                other => g01_failures.push(format!(
                    "discovery method '{}' is still {other}; it must be completed, blocked by a recorded blocker, or explained as not applicable",
                    method.as_str()
                )),
            },
        }
    }
    // A blocker recorded for one method must not satisfy another. The obligations
    // above are per-method by construction, so the only cross-method leniency to
    // reject is an obligation whose state is completed while its own method never
    // produced anything and no rationale explains the inversion.
    if discovery_blockers > 0 {
        g01_failures.push(format!(
            "{discovery_blockers} open discovery blocker(s) remain unresolved (REV-004)"
        ));
    }
    let g01_passed = g01_failures.is_empty();

    // G02 — Investigation: all known inventory items accounted for and every
    // required entity sufficiently investigated.
    let unaccounted: usize = store
        .conn
        .prepare(
            "SELECT COUNT(*) FROM records WHERE project = ?1 AND kind = 'inventory' AND status IN ('unaccounted','in_progress')",
        )?
        .query_row(rusqlite::params![store.project], |row| crate::store::count_from_row(row, 0))?;
    // AUD-004/030: `blocked` is not a kind of sufficient. A known element the
    // investigation could not establish is exactly what G02 exists to catch, and
    // omitting it from this count let a mandatory element that was never
    // investigated pass as if it had been.
    let entities_not_sufficient = store.count_where(
        RecordKind::Entity,
        "status IN ('uninvestigated','partial','blocked')",
    )?;
    // Name them: a count says work remains, the identifiers say which work.
    let insufficient_entities: Vec<String> = {
        let mut statement = store.conn.prepare(
            "SELECT id FROM records
             WHERE project = ?1 AND kind = 'entity'
               AND status IN ('uninvestigated','partial','blocked')
             ORDER BY id LIMIT 10",
        )?;
        statement
            .query_map(rusqlite::params![store.project], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?
    };
    let capabilities_known = store.count_where(
        RecordKind::Entity,
        "json_extract(body, '$.type') = 'capability'",
    )?;
    // A capability carries the successor's scope, so it must be evidenced and
    // decomposed. Naming a capability is not investigating it.
    let capabilities_unevidenced: usize = store
        .conn
        .prepare(&format!(
            "SELECT COUNT(*) FROM records e
             WHERE e.project = ?1 AND e.kind = 'entity'
               AND json_extract(e.body, '$.type') = 'capability'
               AND {CAPABILITY_SUFFICIENCY_SQL}",
        ))?
        .query_row(rusqlite::params![store.project], |row| {
            crate::store::count_from_row(row, 0)
        })?;
    let capabilities_undecomposed: usize = store
        .conn
        .prepare(
            "SELECT COUNT(*) FROM records e
             WHERE e.project = ?1 AND e.kind = 'entity'
               AND json_extract(e.body, '$.type') = 'capability'
               AND NOT EXISTS (
                   SELECT 1 FROM relationships rel JOIN records c
                     ON c.id = rel.target AND c.kind IN ('claim','requirement')
                   WHERE rel.source = e.id
                     -- AUD-004/030: an element counted as decomposition only when it
                     -- carries its own support. A claim nothing supports, or a
                     -- requirement no evidence backs, gives the capability the shape
                     -- of a decomposition without establishing anything beneath it.
                     AND (
                         c.kind = 'requirement'
                         OR EXISTS (
                             SELECT 1 FROM relationships ev
                             JOIN records evidence ON evidence.id = ev.target
                                  AND evidence.kind = 'evidence'
                             WHERE ev.source = c.id AND ev.type = 'supported_by'
                         )
                     )
               )",
        )?
        .query_row(rusqlite::params![store.project], |row| {
            crate::store::count_from_row(row, 0)
        })?;
    // Inventory that is nominally accounted but carries no evidence is the
    // failure mode §12.2 calls out: structural accounting without substance.
    let mut g02_measured = BTreeMap::new();
    g02_measured.insert("unaccounted_inventory".into(), unaccounted);
    g02_measured.insert("entities_not_sufficient".into(), entities_not_sufficient);
    g02_measured.insert("capabilities_known".into(), capabilities_known);
    g02_measured.insert("capabilities_unevidenced".into(), capabilities_unevidenced);
    g02_measured.insert(
        "capabilities_undecomposed".into(),
        capabilities_undecomposed,
    );
    g02_measured.insert(
        "accounted_without_evidence".into(),
        coverage.accounted_without_evidence,
    );
    let mut g02_failures = Vec::new();
    if capabilities_known == 0 {
        g02_failures.push(
            "no capability has been discovered; discovery has not established what the application does"
                .into(),
        );
    }
    if unaccounted > 0 {
        g02_failures.push(format!(
            "{unaccounted} inventory items are not accounted for"
        ));
    }
    if entities_not_sufficient > 0 {
        g02_failures.push(format!(
            "{} entities are not sufficiently investigated ({})",
            entities_not_sufficient,
            insufficient_entities.join(", ")
        ));
    }
    if capabilities_unevidenced > 0 {
        g02_failures.push(format!(
            "{capabilities_unevidenced} capabilities have no supporting evidence"
        ));
    }
    // Name them, with what is missing, so the work is unambiguous.
    let undecomposed_ids: Vec<String> = {
        let mut statement = store.conn.prepare(
            "SELECT e.id FROM records e
             WHERE e.project = ?1 AND e.kind = 'entity'
               AND json_extract(e.body, '$.type') = 'capability'
               AND NOT EXISTS (
                   SELECT 1 FROM relationships rel JOIN records c
                     ON c.id = rel.target AND c.kind IN ('claim','requirement')
                   WHERE rel.source = e.id
                     AND (
                         c.kind = 'requirement'
                         OR EXISTS (
                             SELECT 1 FROM relationships ev
                             JOIN records evidence ON evidence.id = ev.target
                                  AND evidence.kind = 'evidence'
                             WHERE ev.source = c.id AND ev.type = 'supported_by'
                         )
                     )
               )
             ORDER BY e.id LIMIT 10",
        )?;
        statement
            .query_map(rusqlite::params![store.project], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?
    };
    if capabilities_undecomposed > 0 {
        g02_failures.push(format!(
            "{} capabilities are named but not decomposed into supported claims or evidenced requirements ({})",
            capabilities_undecomposed,
            undecomposed_ids.join(", ")
        ));
    }
    if coverage.accounted_without_evidence > 0 {
        g02_failures.push(format!(
            "{} accounted inventory items carry no evidence: accounting is structural, not behavioural",
            coverage.accounted_without_evidence
        ));
    }
    let g02_passed = g02_failures.is_empty();

    // G03 — Evidence: every material claim and every mandatory requirement has
    // supporting evidence.
    let claims_total = store.count_where(RecordKind::Claim, "1=1")?;
    let claims_supported: usize = store
        .conn
        .prepare(
            "SELECT COUNT(DISTINCT c.id) FROM records c
             JOIN relationships rel ON rel.source = c.id AND rel.type = 'supported_by'
             JOIN records e ON e.id = rel.target AND e.kind = 'evidence'
             WHERE c.project = ?1 AND c.kind = 'claim'",
        )?
        .query_row(rusqlite::params![store.project], |row| {
            crate::store::count_from_row(row, 0)
        })?;
    let mandatory_reqs = store.count_where(
        RecordKind::Requirement,
        "json_extract(body, '$.mandatory') = 1",
    )?;
    let mandatory_reqs_with_evidence: usize = store
        .conn
        .prepare(
            // AUD-023: this counted every evidenced requirement while the
            // denominator counted only mandatory ones, so two evidenced optional
            // requirements could satisfy the gate with the mandatory requirement
            // wholly unsupported.
            "SELECT COUNT(DISTINCT r.id) FROM records r
             JOIN relationships rel ON rel.source = r.id AND rel.type = 'supported_by'
             JOIN records e ON e.id = rel.target AND e.kind = 'evidence'
             WHERE r.project = ?1 AND r.kind = 'requirement'
               AND json_extract(r.body, '$.mandatory') = 1",
        )?
        .query_row(rusqlite::params![store.project], |row| {
            crate::store::count_from_row(row, 0)
        })?;
    let mut g03_measured = BTreeMap::new();
    g03_measured.insert("claims".into(), claims_total);
    g03_measured.insert("claims_supported".into(), claims_supported);
    g03_measured.insert("mandatory_requirements".into(), mandatory_reqs);
    g03_measured.insert(
        "mandatory_requirements_with_evidence".into(),
        mandatory_reqs_with_evidence,
    );
    let g03_passed = (claims_total == 0 || claims_supported == claims_total)
        && (mandatory_reqs == 0 || mandatory_reqs_with_evidence == mandatory_reqs);
    let mut g03_failures = Vec::new();
    if claims_supported < claims_total {
        g03_failures.push(format!(
            "{} claims have no supporting evidence",
            claims_total - claims_supported
        ));
    }
    // AUD-023: name the requirements. A count tells an agent that something is
    // wrong but not what to collect evidence for, and a list of identifiers is
    // directly actionable.
    if mandatory_reqs_with_evidence < mandatory_reqs {
        let unsupported: Vec<String> = store.mandatory_requirements_without_evidence()?;
        g03_failures.push(format!(
            "{} mandatory requirements have no supporting evidence: {}",
            mandatory_reqs - mandatory_reqs_with_evidence,
            unsupported.join(", ")
        ));
    }
    if mandatory_reqs_with_evidence < mandatory_reqs {
        g03_failures.push(format!(
            "{} mandatory requirements have no supporting evidence",
            mandatory_reqs - mandatory_reqs_with_evidence
        ));
    }

    // G04 — Specification: mandatory capabilities have implementation-ready
    // requirements. Every mandatory entity (capability) has a requirement.
    let capabilities = store.count_where(
        RecordKind::Entity,
        "json_extract(body, '$.type') IN ('capability','workflow','interface','data_model')",
    )?;
    let capabilities_with_requirements: usize = store
        .conn
        .prepare(
            "SELECT COUNT(DISTINCT e.id) FROM records e
             WHERE e.project = ?1 AND e.kind = 'entity'
               AND json_extract(e.body, '$.type') IN ('capability','workflow','interface','data_model')
               AND EXISTS (
                   SELECT 1 FROM relationships rel JOIN records r ON r.id = rel.target AND r.kind = 'requirement'
                   WHERE rel.source = e.id AND rel.type IN ('derived_from','contains')
                     AND json_extract(r.body, '$.mandatory') = 1
                     AND NOT EXISTS (
                         SELECT 1 FROM records r2
                         WHERE r2.project = e.project AND r2.id = r.id
                           AND (json_extract(r2.body, '$.statement') IS NULL
                                OR trim(json_extract(r2.body, '$.statement')) = '')
                     )
               )",
        )?
        .query_row(rusqlite::params![store.project], |row| crate::store::count_from_row(row, 0))?;
    let mut g04_measured = BTreeMap::new();
    g04_measured.insert("capabilities".into(), capabilities);
    g04_measured.insert(
        "capabilities_with_requirements".into(),
        capabilities_with_requirements,
    );
    let mut g04_failures = Vec::new();
    if capabilities == 0 {
        g04_failures.push(
            "no capability, workflow, interface or data model is recorded, so there is nothing to specify"
                .into(),
        );
    } else if capabilities_with_requirements < capabilities {
        // Name what is missing: a count alone does not tell the agent where to work.
        let mut statement = store.conn.prepare(
            "SELECT e.name FROM records e
             WHERE e.project = ?1 AND e.kind = 'entity'
               AND json_extract(e.body, '$.type') IN ('capability','workflow','interface','data_model')
               AND NOT EXISTS (
                   SELECT 1 FROM relationships rel JOIN records r ON r.id = rel.target AND r.kind = 'requirement'
                   WHERE rel.source = e.id AND rel.type IN ('derived_from','contains')
               )
             ORDER BY e.id LIMIT 10",
        )?;
        let names: Vec<String> = statement
            .query_map(rusqlite::params![store.project], |row| row.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        g04_failures.push(format!(
            "{} of {capabilities} capabilities have no mandatory, implementation-ready requirement; first missing: {}",
            capabilities - capabilities_with_requirements,
            names.join(", ")
        ));
    }
    // §12.2 metric, enforced rather than merely reported: a capability counts as
    // specified only when *every* requirement about it carries acceptance
    // criteria. G04 used its own query for this, so the headline number and the
    // gate could answer the same question differently.
    let specified = crate::coverage::metrics(project)?
        .into_iter()
        .find(|metric| metric.id == "capabilities_specified");
    if let Some(metric) = &specified
        && metric.applicable > 0
        && metric.satisfied < metric.applicable
    {
        g04_failures.push(format!(
            "{} of {} capabilities are specified: at least one requirement about them has no \
             acceptance criteria, so it is not implementation-ready",
            metric.satisfied, metric.applicable
        ));
    }

    let g04_passed = capabilities > 0
        && capabilities == capabilities_with_requirements
        && g04_failures.is_empty();

    // G05 — Contracts: mandatory requirements have contracts of the required
    // kinds where behaviour/interfaces/data are involved.
    let contracts_total = store.count_where(RecordKind::Contract, "1=1")?;
    let requirements_with_contracts: usize = store
        .conn
        .prepare(
            "SELECT COUNT(DISTINCT r.id) FROM records r
             JOIN relationships rel ON rel.source = r.id
             JOIN records c ON c.id = rel.target AND c.kind = 'contract'
             WHERE r.project = ?1 AND r.kind = 'requirement' AND json_extract(r.body, '$.mandatory') = 1
               AND c.status = 'approved'
               AND trim(json_extract(c.body, '$.content')) <> ''",
        )?
        .query_row(rusqlite::params![store.project], |row| crate::store::count_from_row(row, 0))?;
    let mut g05_measured = BTreeMap::new();
    g05_measured.insert("contracts".into(), contracts_total);
    g05_measured.insert("mandatory_requirements".into(), mandatory_reqs);
    g05_measured.insert(
        "mandatory_requirements_with_contracts".into(),
        requirements_with_contracts,
    );
    // AUD-024: a requirement that names its contract categories needs one of each.
    // Asking only "has a contract" let a requirement specifying behaviour, an
    // interface and a state transition through on a single behavioural document.
    let mut g05_failures = Vec::new();
    let mut declarations: Vec<(String, Vec<String>, Vec<String>)> = Vec::new();
    {
        let mut statement = store.conn.prepare(
            "SELECT r.id,
                    json_extract(r.body, '$.contract_categories'),
                    (SELECT group_concat(DISTINCT json_extract(c.body, '$.contract_type'))
                     FROM relationships rel
                     JOIN records c ON c.id = rel.target AND c.kind = 'contract'
                     WHERE rel.source = r.id AND rel.type IN ('restricted_by','derived_from')
                       AND c.status = 'approved')
             FROM records r
             WHERE r.project = ?1 AND r.kind = 'requirement'
               AND json_extract(r.body, '$.mandatory') = 1
               AND json_array_length(
                     COALESCE(json_extract(r.body, '$.contract_categories'), json('[]'))
                   ) > 0
             ORDER BY r.id",
        )?;
        let rows = statement.query_map(rusqlite::params![store.project], |row| {
            let id: String = row.get(0)?;
            let declared_json: Option<String> = row.get(1)?;
            let have: Option<String> = row.get(2)?;
            Ok((id, declared_json, have))
        })?;
        for row in rows {
            let (id, declared_json, have) = row?;
            let declared: Vec<String> = declared_json
                .and_then(|text| serde_json::from_str::<Vec<String>>(&text).ok())
                .unwrap_or_default();
            let have: Vec<String> = have
                .unwrap_or_default()
                .split(',')
                .filter(|part| !part.trim().is_empty())
                .map(|part| part.trim().to_string())
                .collect();
            declarations.push((id, declared, have));
        }
    }
    for (id, declared, have) in &declarations {
        let missing: Vec<&str> = declared
            .iter()
            .filter(|category| !have.iter().any(|present| present == *category))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            g05_failures.push(format!(
                "requirement {id} requires {} contract categories but has no approved contract for {}",
                declared.len(),
                missing.join(", ")
            ));
        }
    }
    if requirements_with_contracts < mandatory_reqs {
        g05_failures.push(format!(
            "{} mandatory requirements have no approved contract (a draft or empty contract does not satisfy G05)",
            mandatory_reqs - requirements_with_contracts
        ));
    }
    let g05_passed = mandatory_reqs > 0
        && requirements_with_contracts == mandatory_reqs
        && g05_failures.is_empty();

    // G06 — Verification readiness: every mandatory requirement has measurable
    // acceptance criteria and at least one test.
    let requirements_with_criteria: usize = store.conn.query_row(
        "SELECT COUNT(*) FROM records WHERE project = ?1 AND kind = 'requirement'
           AND json_extract(body, '$.mandatory') = 1
           AND json_array_length(json_extract(body, '$.acceptance_criteria')) > 0
           AND NOT EXISTS (
               SELECT 1 FROM json_each(json_extract(body, '$.acceptance_criteria')) c
               WHERE trim(CAST(c.value AS TEXT)) = ''
           )",
        rusqlite::params![store.project],
        |row| crate::store::count_from_row(row, 0),
    )?;
    let requirements_with_tests: usize = store
        .conn
        .prepare(
            "SELECT COUNT(DISTINCT r.id) FROM records r
             JOIN relationships rel ON rel.source = r.id AND rel.type = 'verified_by'
             JOIN records t ON t.id = rel.target AND t.kind = 'test'
             WHERE r.project = ?1 AND r.kind = 'requirement' AND json_extract(r.body, '$.mandatory') = 1",
        )?
        .query_row(rusqlite::params![store.project], |row| crate::store::count_from_row(row, 0))?;
    let mut g06_measured = BTreeMap::new();
    g06_measured.insert("mandatory_requirements".into(), mandatory_reqs);
    g06_measured.insert(
        "with_acceptance_criteria".into(),
        requirements_with_criteria,
    );
    g06_measured.insert("with_tests".into(), requirements_with_tests);
    let g06_passed = mandatory_reqs > 0
        && requirements_with_criteria == mandatory_reqs
        && requirements_with_tests == mandatory_reqs;
    let mut g06_failures = Vec::new();
    if mandatory_reqs == 0 {
        g06_failures.push(
            "no mandatory requirement exists: a successor cannot be verified against an empty specification"
                .into(),
        );
    }
    if requirements_with_criteria < mandatory_reqs {
        g06_failures.push(format!(
            "{} mandatory requirements have no measurable acceptance criteria",
            mandatory_reqs - requirements_with_criteria
        ));
    }
    if requirements_with_tests < mandatory_reqs {
        g06_failures.push(format!(
            "{} mandatory requirements have no test",
            mandatory_reqs - requirements_with_tests
        ));
    }

    // G07 — Integrity: identifiers, schemas, relationships, artifacts, and that
    // the records still describe the application under investigation (AUD-008).
    //
    // A record observed against a superseded build is an integrity defect, not a
    // housekeeping note: the investigation would otherwise carry findings about an
    // application version nobody is looking at any more, with nothing to say so.
    let stale_records = store.revalidation_backlog()?;
    let stale_total: usize = stale_records.iter().map(|(_, count)| count).sum();
    let g07_passed = integrity.items.is_empty() && stale_total == 0;
    let mut g07_measured = BTreeMap::new();
    g07_measured.insert("integrity_issues".into(), integrity.items.len());
    g07_measured.insert("awaiting_revalidation".into(), stale_total);
    let mut g07_failures = Vec::new();
    if stale_total > 0 {
        let detail: Vec<String> = stale_records
            .iter()
            .map(|(kind, count)| format!("{count} {kind}"))
            .collect();
        g07_failures.push(format!(
            "{stale_total} records were observed against a superseded reference build and must \
             be revalidated ({})",
            detail.join(", ")
        ));
    }
    for item in &integrity.items {
        g07_failures.push(item.clone());
    }
    g07_measured.insert("artifacts_checked".into(), artifacts_checked);

    // G08 — Independent audit: no unresolved mandatory blockers, and every
    // mandatory acceptance test actually passed (never merely defined).
    let open_blockers = store.count_where(
        RecordKind::Gap,
        "status IN ('open','blocked') AND json_extract(body, '$.severity') = 'high'",
    )?;
    // A pass exists only as a derived verdict from a validated execution result
    // (AT-16). Reading `records.status` here is what allowed an agent to assert
    // its own success. A stale verdict (taken against a superseded reference
    // build) does not count.
    // Asked through the governing verdict rather than "was this ever passed": a
    // test that passed and later failed is not passing, and the gate that decides
    // successor verification must not outvote that (AUD-017).
    let (mandatory_test_ids, mandatory_tests_passed, revoked) = store.mandatory_test_verdicts()?;
    let mandatory_tests = mandatory_test_ids.len();
    let reference_build = store.meta("reference_build")?.unwrap_or_default();
    let unapproved = store.unapproved_exclusions(&reference_build)?;
    let stale_verdicts = store.stale_verdict_count()?;
    let mut g08_measured = BTreeMap::new();
    g08_measured.insert("unapproved_exclusions".into(), unapproved.len());
    g08_measured.insert("stale_verdicts".into(), stale_verdicts);
    g08_measured.insert("open_high_severity_blockers".into(), open_blockers);
    g08_measured.insert("mandatory_tests".into(), mandatory_tests);
    g08_measured.insert(
        "mandatory_tests_passed".into(),
        mandatory_tests_passed.len(),
    );
    g08_measured.insert("mandatory_requirements".into(), mandatory_reqs);
    let behavioural_gap = coverage.accounted_without_evidence;
    let mut g08_failures = Vec::new();
    if mandatory_tests == 0 || mandatory_reqs == 0 {
        g08_failures.push(
            "no mandatory requirement is verified by an executed test; independent audit needs real results, not an empty set"
                .into(),
        );
    }
    if !unapproved.is_empty() {
        g08_failures.push(format!(
            "{} inventory items are excluded without an approved scope decision ({}); a scope reduction must be approved, not asserted",
            unapproved.len(),
            unapproved.join(", ")
        ));
    }
    if stale_verdicts > 0 {
        g08_failures.push(format!(
            "{stale_verdicts} verdicts were taken against a superseded reference build and must be re-executed"
        ));
    }
    // A revoked pass is the failure the agent will otherwise not see: the number
    // went down and nothing says why. Name the tests (AUD-017).
    if !revoked.is_empty() {
        g08_failures.push(format!(
            "{} mandatory acceptance tests fail on their current governing result after an earlier pass was revoked ({}); a later failure overrides an earlier pass",
            revoked.len(),
            revoked.join(", ")
        ));
    }
    if open_blockers > 0 {
        g08_failures.push(format!(
            "{open_blockers} high-severity gaps are still open or blocked"
        ));
    }
    // AUD-013: a mandatory test that has not run yet is not a readiness defect.
    // The package is handed over before a successor exists, so demanding passed
    // results here made readiness claim verification it could not have. What
    // readiness must establish is that each mandatory requirement carries an
    // executable procedure; whether it passes is successor verification's job.
    let unverified_ids = store.mandatory_tests_without_verdict()?;
    if !unverified_ids.is_empty() {
        notes.push(format!(
            "{} mandatory acceptance tests have no result yet ({}): successor verification, \
             not package readiness, decides whether they pass",
            unverified_ids.len(),
            unverified_ids.join(", ")
        ));
    }
    // Evidence drawn from different successor builds verifies none of them: the
    // passes describe separate programs, and combining them would claim a build
    // nobody tested (AUD-017).
    let successor_builds = store.governing_successor_builds()?;
    let mixed_builds = successor_builds.len() > 1;
    if mixed_builds {
        g08_failures.push(format!(
            "mandatory test results came from {} different successor builds ({}); a verified successor must be one build, not an assembly of several",
            successor_builds.len(),
            successor_builds.join(", ")
        ));
    }
    let g08_passed = g08_failures.is_empty();

    if behavioural_gap > 0 {
        notes.push(format!(
            "{behavioural_gap} accounted inventory items carry no evidence: structural accounting passes, behavioural sufficiency does not (§12.2)"
        ));
    }
    if records == 0 {
        notes.push("project contains no records yet".into());
    }

    gates.push(GateResult {
        id: "G01",
        title: "Discovery",
        passed: g01_passed,
        measured: g01_measured,
        failures: g01_failures,
    });
    gates.push(GateResult {
        id: "G02",
        title: "Investigation",
        passed: g02_passed,
        measured: g02_measured,
        failures: g02_failures,
    });
    gates.push(GateResult {
        id: "G03",
        title: "Evidence",
        passed: g03_passed,
        measured: g03_measured,
        failures: g03_failures,
    });
    gates.push(GateResult {
        id: "G04",
        title: "Specification",
        passed: g04_passed,
        measured: g04_measured,
        failures: g04_failures,
    });
    gates.push(GateResult {
        id: "G05",
        title: "Contracts",
        passed: g05_passed,
        measured: g05_measured,
        failures: g05_failures,
    });
    gates.push(GateResult {
        id: "G06",
        title: "Verification readiness",
        passed: g06_passed,
        measured: g06_measured,
        failures: g06_failures,
    });
    gates.push(GateResult {
        id: "G07",
        title: "Integrity",
        passed: g07_passed,
        measured: g07_measured,
        failures: g07_failures,
    });
    gates.push(GateResult {
        id: "G08",
        title: "Independent audit",
        passed: g08_passed,
        measured: g08_measured,
        failures: g08_failures,
    });

    let blocking_gates: Vec<&'static str> = gates
        .iter()
        .filter(|gate| !gate.passed)
        .map(|gate| gate.id)
        .collect();
    let backlog = store.revalidation_backlog()?;
    let revalidation = Revalidation {
        pending: backlog.iter().map(|(_, count)| count).sum(),
        by_kind: backlog
            .iter()
            .map(|(kind, count)| json!({ "kind": kind, "records": count }))
            .collect(),
    };
    if revalidation.pending > 0 {
        notes.push(format!(
            "{} records were established against a superseded reference build and must be \
             revalidated before their findings can be relied on",
            revalidation.pending
        ));
    }
    let package_ready = blocking_gates.is_empty();
    let successor = SuccessorVerification {
        verified: package_ready && unverified_ids.is_empty() && !mixed_builds,
        mandatory_tests,
        mandatory_tests_passed: mandatory_tests_passed.len(),
        failures: successor_failures(package_ready, &unverified_ids),
    };
    let lifecycle = if successor.verified {
        LifecycleState::SuccessorVerified
    } else if package_ready {
        LifecycleState::PackageReady
    } else {
        LifecycleState::Investigating
    };
    let gate_passed = |id: &str| gates.iter().any(|g| g.id == id && g.passed);
    let investigation_complete = gate_passed("G01") && gate_passed("G02");
    let structural_ready = ["G01", "G02", "G03", "G04", "G05", "G06", "G07"]
        .iter()
        .all(|id| gate_passed(id));
    // REV-010: independent package acceptance requires a structured, attributable
    // acceptance record bound to the current reference_build — never a bare boolean.
    let current_ref = store.meta("reference_build")?;
    let independent_package_accepted = store
        .meta("package_acceptance.verified")?
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .is_some_and(|rec| {
            let has_authority = rec
                .get("accepted_by")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            let has_digest = rec
                .get("package_digest")
                .and_then(Value::as_str)
                .is_some_and(|s| s.len() == 64);
            let ref_matches =
                rec.get("reference_build").and_then(Value::as_str) == current_ref.as_deref();
            has_authority && has_digest && ref_matches
        });
    let acceptance_states = AcceptanceStates {
        investigation_complete,
        package_ready: structural_ready,
        package_integrity: None,
        package_authenticity: None,
        independent_package_accepted,
        successor_verified: successor.verified,
        release_accepted: package_ready && independent_package_accepted && successor.verified,
    };
    Ok(ValidationReport {
        ready: package_ready,
        blocking_gates,
        gates,
        integrity,
        coverage_pct: coverage.coverage_pct,
        notes,
        lifecycle,
        successor,
        revalidation,
        acceptance_states,
    })
}

/// Why successor verification has not passed.
///
/// The two failure modes are distinguished because they need different work: an
/// investigation that cannot produce a package is a reference-side problem, while
/// tests that exist but have not run are a successor-side problem.
fn successor_failures(package_ready: bool, unverified: &[String]) -> Vec<String> {
    let mut failures = Vec::new();
    if !package_ready {
        failures.push(
            "the investigation is not ready to produce a Build Package, so there is no \
             successor to verify"
                .into(),
        );
    }
    if !unverified.is_empty() {
        failures.push(format!(
            "{} mandatory acceptance tests have no passing result: {}",
            unverified.len(),
            unverified.join(", ")
        ));
    }
    failures
}

/// Executes the `validate` tool.
pub fn run(project: &Project, params: &Value) -> Result<Value> {
    let report = validate(project)?;
    let scope = params.get("scope").and_then(Value::as_str).unwrap_or("all");
    let mut response = serde_json::to_value(&report)?;
    if let Some(object) = response.as_object_mut() {
        object.insert("scope".into(), json!(scope));
        object.insert(
            "what_this_means".into(),
            json!(
                "G01-G08 are recomputed from the database on every call. `ready` is true when every gate passes, which makes the project `package_ready`: the material is sufficient for an independent implementer to build from. Whether the built successor actually satisfies the requirements is the separate `successor` block, which turns `verified` only after the mandatory tests have executed and passed against the successor."
            ),
        );
        object.insert("evidence_required".into(), json!(true));
    }
    Ok(response)
}

/// Relationship vocabulary that the gates rely on, exposed for the skill docs.
pub fn gate_relationships() -> Vec<&'static str> {
    [
        RelationType::SupportedBy,
        RelationType::VerifiedBy,
        RelationType::DerivedFrom,
    ]
    .map(RelationType::as_str)
    .to_vec()
}
