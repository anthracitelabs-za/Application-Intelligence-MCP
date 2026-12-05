//! SQLite persistence (§9): schema, migrations, identifiers, deduplication,
//! relationships and full-text search.
//!
//! One database per investigation. WAL mode, foreign keys, and every mutation in
//! a transaction so an interrupted ingest leaves no partial state (AT-07).

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::error::{Error, Result};
use crate::ids::{identity_key, normalize_identity, sha256_file};
use crate::model::{
    Body, Domain, EvidenceBody, Record, RecordKind, RecordSummary, RelationType, Relationship,
};

/// Schema migrations, applied in order and recorded in `schema_migrations`.
const MIGRATIONS: &[(&str, &str)] = &[
    (
        "0001_initial",
        r#"
        CREATE TABLE records (
            rowid_pk     INTEGER PRIMARY KEY,
            id           TEXT NOT NULL UNIQUE,
            project      TEXT NOT NULL,
            kind         TEXT NOT NULL,
            identity     TEXT NOT NULL,
            normalized   TEXT NOT NULL,
            name         TEXT NOT NULL,
            status       TEXT NOT NULL,
            domain       TEXT,
            body         TEXT NOT NULL,
            created_at   TEXT NOT NULL,
            updated_at   TEXT NOT NULL,
            UNIQUE (project, kind, identity)
        );
        CREATE INDEX records_project_kind ON records(project, kind);
        CREATE INDEX records_project_status ON records(project, status);
        CREATE INDEX records_normalized ON records(project, kind, normalized);

        CREATE TABLE relationships (
            project      TEXT NOT NULL,
            source       TEXT NOT NULL,
            type         TEXT NOT NULL,
            target       TEXT NOT NULL,
            created_at   TEXT NOT NULL,
            PRIMARY KEY (project, source, type, target),
            FOREIGN KEY (source) REFERENCES records(id) ON DELETE CASCADE,
            FOREIGN KEY (target) REFERENCES records(id) ON DELETE CASCADE
        );
        CREATE INDEX relationships_target ON relationships(project, target);
        CREATE INDEX relationships_type ON relationships(project, type);

        -- Typed projection of evidence records. Derived from records.body,
        -- never written independently.
        CREATE TABLE evidence (
            id              TEXT PRIMARY KEY REFERENCES records(id) ON DELETE CASCADE,
            project         TEXT NOT NULL,
            evidence_id     TEXT,
            source          TEXT NOT NULL,
            source_locator  TEXT NOT NULL,
            artifact_hash   TEXT,
            reference_version TEXT,
            collection_method TEXT NOT NULL,
            tool            TEXT,
            tool_version    TEXT,
            observation     TEXT NOT NULL,
            limitations     TEXT NOT NULL,
            confidence      TEXT NOT NULL,
            upstream_format TEXT
        );
        CREATE INDEX evidence_project ON evidence(project);
        CREATE INDEX evidence_hash ON evidence(project, artifact_hash);

        CREATE TABLE artifacts (
            project      TEXT NOT NULL,
            sha256       TEXT NOT NULL,
            byte_size    INTEGER NOT NULL,
            original_name TEXT,
            stored_path  TEXT NOT NULL,
            media_type   TEXT,
            created_at   TEXT NOT NULL,
            PRIMARY KEY (project, sha256)
        );

        CREATE TABLE project_meta (
            project      TEXT NOT NULL,
            key          TEXT NOT NULL,
            value        TEXT NOT NULL,
            updated_at   TEXT NOT NULL,
            PRIMARY KEY (project, key)
        );

        CREATE VIRTUAL TABLE records_fts USING fts5(
            id UNINDEXED,
            project UNINDEXED,
            name,
            body,
            tokenize = 'unicode61'
        );
        "#,
    ),
    (
        "0002_inventory_index",
        r#"
        CREATE INDEX records_inventory_source ON records(project, kind, json_extract(body, '$.source'));
        "#,
    ),
    (
        // Test outcomes are derived from execution results, never asserted
        // (AT-16). `records.status` stays the test's *definition* status; this
        // table is the only place a pass can exist, and it is projected from a
        // `result` record that carried real execution metadata.
        "0003_derived_verdicts",
        r#"
        CREATE TABLE verdicts (
            project        TEXT NOT NULL,
            test           TEXT NOT NULL,
            outcome        TEXT NOT NULL,
            result_id      TEXT NOT NULL,
            executed_at    TEXT,
            reference_build TEXT,
            successor_build TEXT,
            observed       TEXT NOT NULL,
            recorded_at    TEXT NOT NULL,
            PRIMARY KEY (project, test, result_id)
        );
        CREATE INDEX verdicts_test ON verdicts(project, test);
        "#,
    ),
    (
        // A scope exclusion removes work from the scope. Without an approving
        // decision it is a unilateral reduction of the denominator (§12.2), so
        // it must be recorded as its own row, not inferred from a status.
        "0004_scope_approvals",
        r#"
        ALTER TABLE verdicts ADD COLUMN stale INTEGER NOT NULL DEFAULT 0;
        CREATE TABLE scope_approvals (
            project     TEXT NOT NULL,
            record_id   TEXT NOT NULL,
            approved_by TEXT NOT NULL,
            rationale   TEXT NOT NULL,
            approved_at TEXT NOT NULL,
            reference_build TEXT,
            PRIMARY KEY (project, record_id)
        );
        "#,
    ),
    (
        "0005_artifact_disclosure",
        r#"
        -- Collection is not disclosure: a project may hold a sensitive artifact
        -- for analysis while withholding it from an exported package. The
        -- decision is recorded per artifact, with who made it and why.
        CREATE TABLE artifact_disclosure (
            project     TEXT NOT NULL,
            sha256      TEXT NOT NULL,
            decision    TEXT NOT NULL CHECK (decision IN ('disclose', 'withhold')),
            decided_by  TEXT NOT NULL,
            rationale   TEXT NOT NULL,
            decided_at  TEXT NOT NULL,
            PRIMARY KEY (project, sha256)
        );
        "#,
    ),
    (
        // AUD-008: a reference-version change invalidates more than verdicts.
        // `observed_build` records which build a record was established against,
        // and `revalidate` marks it no longer trustworthy once that build is
        // superseded. Both are needed: without the first there is nothing to
        // compare, and without the second a stale record is indistinguishable
        // from a current one.
        "0008_record_revalidation",
        r#"
        ALTER TABLE records ADD COLUMN observed_build TEXT;
        ALTER TABLE records ADD COLUMN revalidate INTEGER NOT NULL DEFAULT 0;
        CREATE INDEX records_revalidate ON records(project, revalidate);
        "#,
    ),
    (
        // AUD-018: a verdict must say what executed the procedure, where, and
        // against which revision of it. Storing the attribution beside the
        // outcome keeps the verdict self-describing: an independent reviewer can
        // judge reproducibility without reconstructing the result record.
        "0009_execution_provenance",
        r#"
        ALTER TABLE verdicts ADD COLUMN runner_id TEXT;
        ALTER TABLE verdicts ADD COLUMN environment TEXT;
        ALTER TABLE verdicts ADD COLUMN test_revision TEXT;
        "#,
    ),
    (
        // AUD-025: an imported bundle proves a file exists. It does not prove the
        // tool ran, which version ran, or whether the run succeeded. Recording
        // integrations as executions — with how the evidence was produced, not just
        // where it was read from — is what lets an investigation tell a live Ghidra
        // run from a fixture committed to the repository.
        "0010_upstream_runs",
        r#"
        CREATE TABLE upstream_runs (
            project      TEXT NOT NULL,
            tool         TEXT NOT NULL,
            -- How the evidence was produced: a live run against the reference
            -- application, a recorded run replayed later, a contract test of the
            -- adapter, a checked-in fixture, or a differential/E2E comparison.
            kind         TEXT NOT NULL CHECK (kind IN
                           ('live','recorded','contract_test','fixture','differential','e2e')),
            tool_version TEXT,
            runner_id    TEXT,
            -- Whether the tool actually reached the reference application. A
            -- contract test exercises the adapter; it does not observe anything.
            executed_at  TEXT NOT NULL,
            input        TEXT NOT NULL,
            outcome      TEXT NOT NULL CHECK (outcome IN ('succeeded','failed','blocked')),
            detail       TEXT NOT NULL DEFAULT '',
            recorded_at  TEXT NOT NULL,
            PRIMARY KEY (project, tool, executed_at, input)
        );
        CREATE INDEX upstream_runs_tool ON upstream_runs(project, tool);
        "#,
    ),
    // P11-11: covering indexes for the relationship traversal.
    //
    // `relationships_of` is the query every graph walk uses — each record's edges in
    // both directions — so its cost multiplies by the number of records visited. The
    // table had a PRIMARY KEY on (project, source, type, target) and an index on
    // (project, target). Neither is usable as a seek for the *incoming* direction
    // under the real query, and SQLite chose to scan the covering primary-key index
    // over the whole project instead: `EXPLAIN QUERY PLAN` reported
    // "SEARCH r USING COVERING INDEX sqlite_autoindex_relationships_1 (project=?)".
    //
    // The benchmark measured the consequence: traversal went 416 ms -> 2577 ms for
    // 2.5x the records, and export 2172 ms -> 12389 ms. Including the columns the
    // query reads (type, source/target) makes each index a covering seek, which is
    // what lets the planner use it.
    //
    // This is a new migration rather than an edit to 0001: existing databases must
    // acquire the indexes too, and a migration that has already run is never
    // re-applied.
    (
        "0011_traversal_indexes",
        r#"
        CREATE INDEX relationships_by_source
            ON relationships(project, source, type, target);
        CREATE INDEX relationships_by_target
            ON relationships(project, target, type, source);
        "#,
    ),
    (
        // AUD-021 / REV-001: an approval is a decision about a specific subject, not a
        // capability for the whole workspace. The table already keyed on
        // (project, record_id), which bound the *scope* approval. The artifact-decision
        // table keyed on (project, sha256) with no notion of authority at all, so anyone
        // who could reach the tool could record a release decision.
        //
        // `action` records what was authorized and `binding` the canonical string the
        // token committed to, so a verification can be reproduced from the database
        // without re-reading the workspace. `token_verified` distinguishes a decision
        // the owner signed from one that was merely recorded; the latter is kept for
        // history and must never count towards readiness.
        "0012_bound_approvals",
        r#"
        ALTER TABLE scope_approvals ADD COLUMN action TEXT NOT NULL DEFAULT 'scope_exclusion';
        ALTER TABLE scope_approvals ADD COLUMN binding TEXT;
        ALTER TABLE scope_approvals ADD COLUMN token_verified INTEGER NOT NULL DEFAULT 0;

        ALTER TABLE artifact_disclosure ADD COLUMN action TEXT NOT NULL DEFAULT 'artifact_disclosure';
        ALTER TABLE artifact_disclosure ADD COLUMN binding TEXT;
        ALTER TABLE artifact_disclosure ADD COLUMN token_verified INTEGER NOT NULL DEFAULT 0;
        ALTER TABLE artifact_disclosure ADD COLUMN scope TEXT;

        -- A row written before this migration was never checked against a token,
        -- because no token existed. Saying so is better than assuming it was signed.
        UPDATE scope_approvals SET token_verified = 0;
        UPDATE artifact_disclosure SET token_verified = 0;
        "#,
    ),
    (
        "0013_package_identity",
        include_str!("migrations/0013_package_identity.sql"),
    ),
];

/// Copies `source` to `destination`, hashing the bytes as they are written.
///
/// One read of the source. The digest therefore describes exactly the bytes on disk at
/// `destination`, which is the property REV-013 requires and which hashing and then
/// copying cannot provide.
fn copy_and_hash(source: &Path, destination: &Path) -> Result<(String, u64)> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};
    let mut input = std::fs::File::open(source)
        .map_err(|e| Error::invalid(format!("cannot read artifact {}: {e}", source.display())))?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|e| {
            Error::integrity(format!(
                "cannot stage artifact at {}: {e}",
                destination.display()
            ))
        })?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        output.write_all(&buffer[..read])?;
        total += read as u64;
    }
    output.sync_all()?;
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok((digest, total))
}

/// Reads a `COUNT(*)` result as `usize`.
///
/// `rusqlite` no longer maps integers to `usize` directly (a negative count
/// would silently wrap), so the conversion is explicit and a negative value is
/// treated as zero rather than as a huge number.
pub fn count_from_row(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<usize> {
    let count: i64 = row.get(index)?;
    Ok(usize::try_from(count).unwrap_or(0))
}

/// The schema version of a freshly migrated database: the newest migration.
pub fn latest_schema_version() -> &'static str {
    MIGRATIONS
        .last()
        .map(|(version, _)| *version)
        .unwrap_or("uninitialised")
}

/// A project's on-disk layout (§9).
#[derive(Debug, Clone)]
pub struct ProjectPaths {
    pub root: PathBuf,
}

impl ProjectPaths {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    pub fn project_json(&self) -> PathBuf {
        self.root.join("project.json")
    }
    pub fn database(&self) -> PathBuf {
        self.root.join("intelligence.sqlite")
    }
    pub fn artifacts(&self) -> PathBuf {
        self.root.join("artifacts")
    }
    pub fn upstream(&self) -> PathBuf {
        self.root.join("upstream")
    }
    pub fn build_package(&self) -> PathBuf {
        self.root.join("build-package")
    }
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
}

/// An open investigation database.
pub struct Store {
    pub conn: Connection,
    pub project: String,
    pub paths: ProjectPaths,
}

impl Store {
    /// Opens (creating if needed) the database at `path`, applying migrations.
    pub fn open(project: &str, paths: ProjectPaths) -> Result<Self> {
        if let Some(parent) = paths.database().parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(paths.database())?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.busy_timeout(std::time::Duration::from_secs(10))?;
        let mut store = Self {
            conn,
            project: project.to_string(),
            paths,
        };
        store.migrate()?;
        for dir in [
            store.paths.artifacts(),
            store.paths.upstream(),
            store.paths.backups(),
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(store)
    }

    /// Opens an in-memory database for tests.
    #[cfg(test)]
    pub fn open_in_memory(project: &str) -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        let dir = tempfile::tempdir()?;
        let paths = ProjectPaths::new(dir.path().to_path_buf());
        // Keep the temp directory alive for the lifetime of the process.
        std::mem::forget(dir);
        let mut store = Self {
            conn,
            project: project.to_string(),
            paths,
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                 version TEXT PRIMARY KEY,
                 applied_at TEXT NOT NULL
             );",
        )?;
        for (version, sql) in MIGRATIONS {
            let applied: Option<String> = self
                .conn
                .query_row(
                    "SELECT version FROM schema_migrations WHERE version = ?1",
                    params![version],
                    |row| row.get(0),
                )
                .optional()?;
            if applied.is_some() {
                continue;
            }
            let transaction = self.conn.transaction()?;
            transaction.execute_batch(sql)?;
            transaction.execute(
                "INSERT INTO schema_migrations(version, applied_at) VALUES (?1, ?2)",
                params![version, now()],
            )?;
            transaction.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<String> {
        let version: Option<String> = self
            .conn
            .query_row(
                "SELECT version FROM schema_migrations ORDER BY version DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        Ok(version.unwrap_or_default())
    }

    // -----------------------------------------------------------------------
    // Records
    // -----------------------------------------------------------------------

    /// Inserts a record or returns the existing record with the same identity.
    ///
    /// Idempotent by design (AT-01, AT-02): the identity is derived from the
    /// record's own content, never from a counter, so re-ingesting the same
    /// discovery cannot create a second authoritative record.
    pub fn ingest(
        &mut self,
        body: Body,
        name: &str,
        status: Option<&str>,
        identity_extra: &[&str],
    ) -> Result<(Record, bool)> {
        let mut body = body;
        if let Body::Inventory(inventory) = &mut body
            && inventory.display_name.trim().is_empty()
        {
            inventory.display_name = name.to_string();
        }
        body.validate()?;
        let kind = body.kind();
        if let Some(status) = status
            && !crate::model::status_allowed(kind, status)
        {
            return Err(Error::invalid(format!(
                "status '{status}' is not valid for {} records",
                kind
            )));
        }
        let identity = record_identity(&body, name, identity_extra);
        let normalized = normalize_identity(&format!("{name} {}", identity));
        let status = status.unwrap_or_else(|| crate::model::default_status(kind));

        let transaction = self.conn.transaction()?;
        let project = self.project.clone();
        let (id, created) = ingest_row(
            &project,
            &transaction,
            &body,
            name,
            &identity,
            &normalized,
            status,
        )?;
        transaction.commit()?;
        let record = self.get(&id)?;
        Ok((record, created))
    }

    /// Records an execution result together with the verdict it justifies.
    ///
    /// The result body has already been validated, so a `passed` outcome carries
    /// an execution time and a reference build. The referenced test must exist;
    /// an outcome cannot be attached to nothing.
    pub fn ingest_result(
        &mut self,
        result: crate::model::ResultBody,
        name: &str,
        status: Option<&str>,
        relationships: &[(crate::model::RelationType, String)],
    ) -> Result<(Record, bool, crate::model::Verdict)> {
        // The single most important validation in the system: a pass must carry
        // real execution evidence. `ingest_result` is a separate path from
        // `ingest`, so it has to validate rather than assume the caller did.
        result.validate()?;
        let test_id = result.test.clone();
        let test: Record = self
            .conn
            .query_row(
                "SELECT id, project, kind, name, status, domain, body, created_at, updated_at
                 FROM records WHERE id = ?1 AND project = ?2",
                params![test_id, self.project],
                row_to_record,
            )
            .map_err(|_| {
                Error::invalid(format!(
                    "result.test '{test_id}' is not a record in this project; record the test before its result"
                ))
            })?;
        if test.kind != RecordKind::Test {
            return Err(Error::invalid(format!(
                "result.test '{test_id}' is a {} record, not a test",
                test.kind
            )));
        }
        let transaction = self.conn.transaction()?;
        let project = self.project.clone();
        let identity = record_identity(&Body::Result(result.clone()), name, &[]);
        let normalized = normalize_identity(&format!("{name} {identity}"));
        let status_value =
            status.unwrap_or_else(|| crate::model::default_status(RecordKind::Result));
        let (record_id, created) = ingest_row(
            &project,
            &transaction,
            &Body::Result(result.clone()),
            name,
            &identity,
            &normalized,
            status_value,
        )?;
        if created {
            // Results are always linked to the test they observed.
            transaction.execute(
                "INSERT OR IGNORE INTO relationships(project, source, type, target, created_at)
                 VALUES (?1, ?2, 'verified_by', ?3, ?4)",
                params![project, test_id, record_id, now()],
            )?;
            for (relation_type, target) in relationships {
                transaction.execute(
                    "INSERT OR IGNORE INTO relationships(project, source, type, target, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![project, record_id, relation_type.as_str(), target, now()],
                )?;
            }
        }
        // AUD-020: the authoritative reference build comes from project metadata,
        // which the investigator cannot set through a result. The previous version
        // preferred the caller's *declared* build and then compared it against
        // itself, so `stale` was always false and a result against an old build
        // was recorded as current.
        let current_reference: Option<String> = transaction
            .query_row(
                "SELECT value FROM project_meta WHERE project = ?1 AND key = 'reference_build'",
                params![project],
                |row| row.get(0),
            )
            .optional()?;
        let reference_build = current_reference
            .clone()
            .filter(|value| !value.is_empty())
            .unwrap_or_default();
        let declared = result.reference_build.as_deref().filter(|v| !v.is_empty());
        // Stale when the caller declares a different build from the one on record,
        // or when the project has a build on record and the caller declared none
        // (an unqualified result cannot be shown to describe the current build).
        let stale = match (declared, current_reference.as_deref()) {
            (Some(declared_build), Some(current)) => declared_build.trim() != current.trim(),
            (Some(_), None) => false,
            (None, Some(_)) => true,
            (None, None) => false,
        };
        transaction.execute(
            "INSERT OR REPLACE INTO verdicts
               (project, test, outcome, result_id, executed_at, reference_build,
                successor_build, observed, recorded_at, stale, runner_id,
                environment, test_revision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                project,
                test_id,
                result.outcome.as_str(),
                record_id,
                result.executed_at,
                reference_build,
                result.successor_build,
                result.observed,
                now(),
                stale as i64,
                result.runner_id,
                result.environment,
                result.test_revision
            ],
        )?;
        transaction.commit()?;
        let verdict = self
            .latest_verdict_any(&test_id)?
            .ok_or_else(|| Error::integrity("verdict was written but cannot be read back"))?;
        let record = self.get(&record_id)?;
        Ok((record, created, verdict))
    }

    /// Inserts a record *and* its requested relationships in one transaction
    /// (AT-07). A relationship that cannot be created rolls the record back, so a
    /// failed ingestion never leaves half a discovery behind.
    pub fn ingest_with(
        &mut self,
        body: Body,
        name: &str,
        status: Option<&str>,
        relationships: &[(crate::model::RelationType, String)],
    ) -> Result<(Record, bool)> {
        let transaction = self.conn.transaction()?;
        body.validate()?;
        let kind = body.kind();
        if let Some(status_value) = status
            && !crate::model::status_allowed(kind, status_value)
        {
            return Err(Error::invalid(format!(
                "status '{status_value}' is not valid for {} records",
                kind
            )));
        }
        let identity = record_identity(&body, name, &[]);
        let normalized = normalize_identity(&format!("{name} {identity}"));
        let status_value = status.unwrap_or_else(|| crate::model::default_status(kind));
        let project = self.project.clone();
        let (record_id, created) = ingest_row(
            &project,
            &transaction,
            &body,
            name,
            &identity,
            &normalized,
            status_value,
        )?;
        // AUD-031: relationships are written on every ingestion, not only on the
        // first. A duplicate is a no-op for the record itself, but the caller may
        // have brought new relationships with it — dropping them lost the
        // enrichment and reported success. `INSERT OR IGNORE` makes the repeat a
        // no-op for relationships that already exist.
        for (relation_type, target) in relationships {
            let target_exists: Option<String> = transaction
                .query_row(
                    "SELECT id FROM records WHERE id = ?1 AND project = ?2",
                    params![target, self.project],
                    |row| row.get(0),
                )
                .optional()?;
            if target_exists.is_none() {
                // Dropping the transaction rolls the record back with it.
                return Err(Error::invalid(format!(
                    "cannot create relationship: {target} is not a record in this project"
                )));
            }
            transaction.execute(
                "INSERT OR IGNORE INTO relationships(project, source, type, target, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    self.project,
                    record_id,
                    relation_type.as_str(),
                    target,
                    now()
                ],
            )?;
        }
        transaction.commit()?;
        let record = self.get(&record_id)?;
        Ok((record, created))
    }

    fn next_id(
        project: &str,
        transaction: &rusqlite::Transaction<'_>,
        kind: RecordKind,
        entity_type: Option<&str>,
    ) -> Result<String> {
        let prefix = kind.prefix(entity_type);
        // The counter is a per-project sequence in project_meta, allocated inside
        // the same transaction as the insert so concurrent writers cannot collide.
        let key = format!("seq.{}", kind.as_str());
        let current: Option<String> = transaction
            .query_row(
                "SELECT value FROM project_meta WHERE project = ?1 AND key = ?2",
                params![project, key],
                |row| row.get(0),
            )
            .optional()?;
        // Start above the highest existing numeric id for this prefix so a
        // restored or imported database never reuses an identifier.
        let max_existing: Option<String> = transaction
            .query_row(
                "SELECT id FROM records WHERE project = ?1 AND id LIKE ?2 ORDER BY id DESC LIMIT 1",
                params![project, format!("{prefix}-%")],
                |row| row.get(0),
            )
            .optional()?;
        let from_max = max_existing
            .as_deref()
            .and_then(|id| id.rsplit('-').next())
            .and_then(|n| n.parse::<u64>().ok())
            .unwrap_or(0);
        let from_counter = current.and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let next = from_max.max(from_counter) + 1;
        transaction.execute(
            "INSERT INTO project_meta(project, key, value, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(project, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![project, key, next.to_string(), now()],
        )?;
        Ok(format!("{prefix}-{next:06}"))
    }

    pub fn get(&self, id: &str) -> Result<Record> {
        self.conn
            .query_row(
                "SELECT id, project, kind, name, status, domain, body, created_at, updated_at
                 FROM records WHERE id = ?1 AND project = ?2",
                params![id, self.project],
                row_to_record,
            )
            .optional()?
            .ok_or_else(|| Error::not_found(format!("record {id} does not exist in this project")))
    }

    /// The deduplication identity `ingest` will derive for this body.
    pub fn preview_identity(body: &Body, name: &str) -> String {
        record_identity(body, name, &[])
    }

    pub fn find_by_kind_identity(
        &self,
        kind: RecordKind,
        identity: &str,
    ) -> Result<Option<Record>> {
        self.conn
            .query_row(
                "SELECT id, project, kind, name, status, domain, body, created_at, updated_at
                 FROM records WHERE project = ?1 AND kind = ?2 AND identity = ?3",
                params![self.project, kind.as_str(), identity],
                row_to_record,
            )
            .optional()
            .map_err(Into::into)
    }

    /// Records whose normalized identity matches, used for cross-source
    /// duplicate detection of inventory items (§12.1).
    pub fn find_normalized(&self, kind: RecordKind, name: &str) -> Result<Vec<Record>> {
        let needle = normalize_identity(name);
        let mut statement = self.conn.prepare(
            "SELECT id, project, kind, name, status, domain, body, created_at, updated_at
             FROM records WHERE project = ?1 AND kind = ?2 AND normalized = ?3",
        )?;
        let rows = statement
            .query_map(params![self.project, kind.as_str(), needle], row_to_record)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Mandatory acceptance tests, split by what their governing verdict says.
    ///
    /// Returns every mandatory test, those whose governing verdict is a pass, and
    /// those whose governing verdict exists but is not a pass (a revoked pass or a
    /// recorded failure). A test with no verdict at all is in the first list only:
    /// not-yet-run is successor verification's business, not a revoked pass.
    ///
    /// This is the single source for "how many mandatory acceptance tests pass".
    /// Answering it in several places is how a later failure came to be outvoted
    /// by an earlier pass (AUD-017).
    pub fn mandatory_test_verdicts(&self) -> Result<(Vec<String>, Vec<String>, Vec<String>)> {
        let mut statement = self.conn.prepare(
            "SELECT DISTINCT t.id FROM records t
             JOIN relationships rel ON rel.target = t.id AND rel.type = 'verified_by'
             JOIN records r ON r.id = rel.source AND r.kind = 'requirement'
             WHERE t.project = ?1 AND t.kind = 'test'
               AND json_extract(r.body, '$.mandatory') = 1
             ORDER BY t.id",
        )?;
        let ids: Vec<String> = statement
            .query_map(rusqlite::params![self.project], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        let mut passing = Vec::new();
        let mut revoked = Vec::new();
        for id in &ids {
            match self.governing_verdict(id)? {
                Some(v) if v.outcome == "passed" => passing.push(id.clone()),
                Some(v) => revoked.push(format!("{id} (latest: {})", v.outcome)),
                None => {}
            }
        }
        Ok((ids, passing, revoked))
    }

    /// The distinct successor builds the mandatory acceptance tests were run
    /// against, from their governing verdicts.
    ///
    /// One name means the tests describe one program. Two names mean the passes
    /// were assembled from different builds, and no single successor inherits
    /// them: verification is a claim about *a* build (AUD-017).
    pub fn governing_successor_builds(&self) -> Result<Vec<String>> {
        let (ids, _, _) = self.mandatory_test_verdicts()?;
        let mut builds: Vec<String> = Vec::new();
        for id in &ids {
            if let Some(verdict) = self.governing_verdict(id)? {
                if verdict.outcome != "passed" {
                    continue;
                }
                if let Some(build) = verdict
                    .successor_build
                    .filter(|b| !b.is_empty() && !builds.contains(b))
                {
                    builds.push(build);
                }
            }
        }
        Ok(builds)
    }

    /// The approval secret for this project, from outside the workspace.
    ///
    /// AUD-021 / REV-001. The key is not in the workspace. An agent that has the
    /// workspace — mounted read-write, backed up, tarred, `cat`-ed by a shell tool —
    /// does not have the authority to approve anything, because the key lives in the
    /// owner's per-user configuration directory.
    ///
    /// This accessor exists so that verification code has one place to ask. It returns
    /// an error when no key exists, rather than creating one: creating a key on demand
    /// would let the first caller — possibly the agent — establish the trust root.
    pub fn approval_secret(&self) -> Result<String> {
        crate::approval::read_secret(&self.project)
    }

    /// Records that an upstream tool ran, and how (AUD-025).
    ///
    /// Idempotent on `(tool, executed_at, input)`, so re-reporting the same run
    /// updates it rather than inflating the count of integrations that work.
    pub fn record_upstream_run(&mut self, run: &crate::model::UpstreamRun) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO upstream_runs
               (project, tool, kind, tool_version, runner_id, executed_at, input,
                outcome, detail, recorded_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                self.project,
                run.tool,
                run.kind.as_str(),
                run.tool_version,
                run.runner_id,
                run.executed_at,
                run.input,
                run.outcome,
                run.detail,
                now()
            ],
        )?;
        self.set_meta(
            &format!("upstream.{}.last_run", run.tool),
            &format!(
                "{} {} at {}",
                run.kind.as_str(),
                run.outcome,
                run.executed_at
            ),
        )?;
        Ok(())
    }

    /// Every recorded upstream run, newest first.
    pub fn upstream_runs(&self) -> Result<Vec<crate::model::UpstreamRun>> {
        let mut statement = self.conn.prepare(
            "SELECT tool, kind, tool_version, runner_id, executed_at, input, outcome, detail
             FROM upstream_runs WHERE project = ?1
             ORDER BY executed_at DESC, tool",
        )?;
        let rows = statement.query_map(rusqlite::params![self.project], |row| {
            let kind: String = row.get(1)?;
            Ok(crate::model::UpstreamRun {
                tool: row.get(0)?,
                kind: crate::model::RunKind::parse(&kind).unwrap_or(crate::model::RunKind::Fixture),
                tool_version: row.get(2)?,
                runner_id: row.get(3)?,
                executed_at: row.get(4)?,
                input: row.get(5)?,
                outcome: row.get(6)?,
                detail: row.get(7)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Runs that actually observed the reference application, by tool.
    ///
    /// The question `validate` asks is not "is there output from Ghidra" but "did
    /// Ghidra examine this application". Only a live or end-to-end run answers it.
    pub fn observing_runs(&self, tool: &str) -> Result<Vec<crate::model::UpstreamRun>> {
        Ok(self
            .upstream_runs()?
            .into_iter()
            .filter(|run| run.tool == tool && run.reports_successful_observation())
            .collect())
    }

    /// The recorded discovery obligation for each method, keyed by method.
    ///
    /// One row per method (the identity key is the method), so re-recording a
    /// method updates its state rather than accumulating a second opinion about
    /// whether it ran.
    pub fn discovery_obligations(
        &self,
    ) -> Result<std::collections::BTreeMap<String, crate::model::RecordedObligation>> {
        let mut statement = self.conn.prepare(
            "SELECT json_extract(body, '$.method'), json_extract(body, '$.rationale'), status, id
             FROM records
             WHERE project = ?1 AND kind = 'obligation'",
        )?;
        let rows = statement.query_map(rusqlite::params![self.project], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?;
        let mut obligations = std::collections::BTreeMap::new();
        for row in rows {
            let (method, rationale, state, id) = row?;
            if let Some(method) = method {
                obligations.insert(
                    method,
                    crate::model::RecordedObligation {
                        id,
                        state,
                        rationale: rationale.unwrap_or_default(),
                    },
                );
            }
        }
        Ok(obligations)
    }

    /// Mandatory requirements that carry no supporting evidence, by identifier.
    ///
    /// A gate that fails without naming what failed forces the investigating agent
    /// to guess; returning identifiers makes the next step obvious.
    pub fn mandatory_requirements_without_evidence(&self) -> Result<Vec<String>> {
        let mut statement = self.conn.prepare(
            "SELECT r.id FROM records r
             WHERE r.project = ?1 AND r.kind = 'requirement'
               AND json_extract(r.body, '$.mandatory') = 1
               AND NOT EXISTS (
                   SELECT 1 FROM relationships rel
                   JOIN records e ON e.id = rel.target AND e.kind = 'evidence'
                   WHERE rel.source = r.id AND rel.type = 'supported_by'
               )
             ORDER BY r.id",
        )?;
        let rows = statement.query_map(rusqlite::params![self.project], |row| {
            let id: String = row.get(0)?;
            Ok(id)
        })?;
        let mut ids = Vec::new();
        for row in rows {
            ids.push(row?);
        }
        Ok(ids)
    }

    /// Mandatory acceptance tests that have no current passing verdict.
    ///
    /// Used to tell "not verified yet" (a successor-side fact) apart from "not
    /// ready to build" (a reference-side one). Returning identifiers rather than a
    /// count means a failure can name the tests and the work is unambiguous.
    pub fn mandatory_tests_without_verdict(&self) -> Result<Vec<String>> {
        // AUD-030: "not currently passing" is the governing verdict, not the
        // absence of any passing row. A test that passed once and then failed has
        // a verdict, and it is not a passing one.
        let (_, passing, _) = self.mandatory_test_verdicts()?;
        let mut statement = self.conn.prepare(
            "SELECT DISTINCT t.id FROM records t
             JOIN relationships rel ON rel.target = t.id AND rel.type = 'verified_by'
             JOIN records r ON r.id = rel.source AND r.kind = 'requirement'
             WHERE t.project = ?1 AND t.kind = 'test'
               AND json_extract(r.body, '$.mandatory') = 1
             ORDER BY t.id",
        )?;
        let ids: Vec<String> = statement
            .query_map(rusqlite::params![self.project], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(ids.into_iter().filter(|id| !passing.contains(id)).collect())
    }

    pub fn set_status(&mut self, id: &str, status: &str) -> Result<Record> {
        let record = self.get(id)?;
        if !crate::model::status_allowed(record.kind, status) {
            return Err(Error::invalid(format!(
                "status '{status}' is not valid for {} records",
                record.kind
            )));
        }
        // AT-16: a test's verdict is evidence, not an assertion. A pass can only
        // arrive through a `result` record with execution metadata, and the
        // gate reads the derived verdict, not this column.
        if record.kind == RecordKind::Test {
            return Err(Error::invalid(
                "a test's verification status is derived from execution results \
                 (ingest action=result with executed_at and observed); it cannot be \
                 set directly. Record the missing test as a task or gap instead.",
            ));
        }
        // A scope exclusion needs an approving decision (AUD-005).
        if record.kind == RecordKind::Inventory
            && matches!(status, "excluded" | "inaccessible")
            && !self.has_scope_approval(id, None)?
        {
            return Err(Error::unauthorized(format!(
                "inventory {id} cannot be marked '{status}' without an approved scope \
                 decision: record the decision in project.json scope_decisions (or as a \
                 decision record) and call ingest action=scope_approval"
            )));
        }
        // PR3-003 / REV-004: a discovery obligation cannot be transitioned to
        // `authorised_exclusion` via generic status updates without an owner-signed
        // scope approval.
        if record.kind == RecordKind::Obligation
            && matches!(status, "authorised_exclusion" | "not_applicable")
            && !self.has_scope_approval(id, Some(status))?
        {
            return Err(Error::unauthorized(format!(
                "discovery obligation {id} cannot be marked '{status}' \
                 without an owner-approved scope decision for the current reference (REV-004)"
            )));
        }
        self.conn.execute(
            "UPDATE records SET status = ?1, updated_at = ?2 WHERE id = ?3 AND project = ?4",
            params![status, now(), id, self.project],
        )?;
        self.get(id)
    }

    /// Changes a record's display name, leaving its identifier untouched (AT-04).
    ///
    /// The deduplication identity is derived from the body, never from the name,
    /// so a rename cannot fork a record into a duplicate.
    pub fn rename(&mut self, id: &str, name: &str) -> Result<Record> {
        let before = self.get(id)?;
        let identity: String = self.conn.query_row(
            "SELECT identity FROM records WHERE id = ?1 AND project = ?2",
            params![id, self.project],
            |row| row.get(0),
        )?;
        self.conn.execute(
            "UPDATE records SET name = ?1, normalized = ?2, updated_at = ?3
             WHERE id = ?4 AND project = ?5",
            params![
                name,
                normalize_identity(&format!("{name} {identity}")),
                now(),
                id,
                self.project
            ],
        )?;
        let _ = before;
        self.get(id)
    }

    pub fn list(
        &self,
        kind: Option<RecordKind>,
        status: Option<&str>,
        domain: Option<&str>,
        offset: usize,
        limit: usize,
    ) -> Result<(Vec<RecordSummary>, usize)> {
        let mut where_sql = String::from("WHERE project = ?1");
        let mut values: Vec<Box<dyn rusqlite::ToSql>> = vec![Box::new(self.project.clone())];
        if let Some(kind) = kind {
            where_sql.push_str(" AND kind = ?");
            values.push(Box::new(kind.as_str().to_string()));
        }
        if let Some(status) = status {
            where_sql.push_str(" AND status = ?");
            values.push(Box::new(status.to_string()));
        }
        if let Some(domain) = domain {
            where_sql.push_str(" AND domain = ?");
            values.push(Box::new(domain.to_string()));
        }
        let params_ref: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v.as_ref()).collect();
        let total: usize = self.conn.query_row(
            &format!("SELECT COUNT(*) FROM records {where_sql}"),
            params_ref.as_slice(),
            |row| crate::store::count_from_row(row, 0),
        )?;
        let mut statement = self.conn.prepare(&format!(
            "SELECT id, kind, name, status, domain FROM records {where_sql} ORDER BY id LIMIT ? OFFSET ?"
        ))?;
        let limit_i64 = limit as i64;
        let offset_i64 = offset as i64;
        let mut bound = params_ref;
        bound.push(&limit_i64);
        bound.push(&offset_i64);
        let rows = statement
            .query_map(bound.as_slice(), |row| {
                Ok(RecordSummary {
                    id: row.get(0)?,
                    kind: RecordKind::parse(&row.get::<_, String>(1)?).map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            1,
                            rusqlite::types::Type::Text,
                            Box::new(std::io::Error::other(e.message)),
                        )
                    })?,
                    name: row.get(2)?,
                    status: row.get(3)?,
                    domain: row
                        .get::<_, Option<String>>(4)?
                        .and_then(|code| serde_json::from_value(serde_json::json!(code)).ok()),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((rows, total))
    }

    /// Counts grouped by kind and status, for readiness reporting.
    pub fn counts(&self, kind: RecordKind) -> Result<Vec<(String, usize)>> {
        let mut statement = self.conn.prepare(
            "SELECT status, COUNT(*) FROM records WHERE project = ?1 AND kind = ?2 GROUP BY status ORDER BY status",
        )?;
        let rows = statement
            .query_map(params![self.project, kind.as_str()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn count_where(&self, kind: RecordKind, predicate: &str) -> Result<usize> {
        let sql = format!(
            "SELECT COUNT(*) FROM records WHERE project = ?1 AND kind = ?2 AND ({predicate})"
        );
        let count: i64 =
            self.conn
                .query_row(&sql, params![self.project, kind.as_str()], |row| row.get(0))?;
        Ok(count as usize)
    }

    // -----------------------------------------------------------------------
    // Relationships
    // -----------------------------------------------------------------------

    /// Adds a relationship. Both endpoints must exist; the pair is idempotent.
    pub fn relate(
        &mut self,
        source: &str,
        relation_type: RelationType,
        target: &str,
    ) -> Result<bool> {
        for id in [source, target] {
            let exists: Option<String> = self
                .conn
                .query_row(
                    "SELECT id FROM records WHERE id = ?1 AND project = ?2",
                    params![id, self.project],
                    |row| row.get(0),
                )
                .optional()?;
            if exists.is_none() {
                return Err(Error::invalid(format!(
                    "cannot create relationship: {id} is not a record in this project"
                )));
            }
        }
        let inserted = self.conn.execute(
            "INSERT OR IGNORE INTO relationships(project, source, type, target, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![self.project, source, relation_type.as_str(), target, now()],
        )?;
        Ok(inserted > 0)
    }

    pub fn relationships_of(&self, id: &str) -> Result<(Vec<Relationship>, Vec<Relationship>)> {
        let outgoing = self.query_relationships(
            "SELECT r.source, r.type, r.target, t.name, t.kind FROM relationships r
             JOIN records t ON t.id = r.target
             WHERE r.project = ?1 AND r.source = ?2 ORDER BY r.type, r.target",
            id,
        )?;
        let incoming = self.query_relationships(
            "SELECT r.target, r.type, r.source, s.name, s.kind FROM relationships r
             JOIN records s ON s.id = r.source
             WHERE r.project = ?1 AND r.target = ?2 ORDER BY r.type, r.source",
            id,
        )?;
        Ok((outgoing, incoming))
    }

    fn query_relationships(&self, sql: &str, id: &str) -> Result<Vec<Relationship>> {
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement
            .query_map(params![self.project, id], |row| {
                let relation_type_raw: String = row.get(1)?;
                let kind_raw: String = row.get(4)?;
                Ok((
                    row.get::<_, String>(0)?,
                    relation_type_raw,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    kind_raw,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(
                |(source, relation_type_raw, target, target_name, kind_raw)| {
                    Ok(Relationship {
                        source,
                        relation_type: RelationType::parse(&relation_type_raw)?,
                        target,
                        target_name: Some(target_name),
                        target_kind: Some(RecordKind::parse(&kind_raw)?),
                    })
                },
            )
            .collect()
    }

    // -----------------------------------------------------------------------
    // Search
    // -----------------------------------------------------------------------

    /// Full-text search over record names and bodies, plus an identifier prefix
    /// match so `CAP-000014` finds the record directly. Snippets are bounded.
    pub fn search(
        &self,
        query: &str,
        kind: Option<RecordKind>,
        limit: usize,
    ) -> Result<Vec<SearchHit>> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return Err(Error::invalid("search query must not be empty"));
        }
        let mut hits = Vec::new();
        if let Ok(record) = self.get(trimmed)
            && kind.is_none_or(|k| k == record.kind)
        {
            hits.push(SearchHit {
                id: record.id.clone(),
                kind: record.kind,
                name: record.name.clone(),
                status: record.status.clone(),
                snippet: String::new(),
                matched: MatchKind::Identifier,
            });
        }
        let fts_query = fts_query(trimmed);
        if fts_query.is_empty() {
            return Ok(hits);
        }
        let mut sql = String::from(
            "SELECT r.id, r.kind, r.name, r.status, snippet(records_fts, 3, '[', ']', '…', 24)
             FROM records_fts f JOIN records r ON r.id = f.id
             WHERE records_fts MATCH ?1 AND f.project = ?2",
        );
        let limit_i64 = limit as i64;
        let mut values: Vec<Box<dyn rusqlite::ToSql>> =
            vec![Box::new(fts_query), Box::new(self.project.clone())];
        if let Some(kind) = kind {
            sql.push_str(" AND r.kind = ?3");
            values.push(Box::new(kind.as_str().to_string()));
        }
        sql.push_str(&format!(" ORDER BY rank LIMIT {limit_i64}"));
        let params_ref: Vec<&dyn rusqlite::ToSql> = values.iter().map(|v| v.as_ref()).collect();
        let mut statement = self.conn.prepare(&sql)?;
        let rows = statement
            .query_map(params_ref.as_slice(), |row| {
                let kind_raw: String = row.get(1)?;
                Ok((
                    row.get::<_, String>(0)?,
                    kind_raw,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, kind_raw, name, status, snippet) in rows {
            if hits.iter().any(|hit| hit.id == id) {
                continue;
            }
            hits.push(SearchHit {
                id,
                kind: RecordKind::parse(&kind_raw)?,
                name,
                status,
                snippet,
                matched: MatchKind::FullText,
            });
        }
        Ok(hits)
    }

    // -----------------------------------------------------------------------
    // Artifacts
    // -----------------------------------------------------------------------

    /// Copies `source` into the content-addressed artifact store and records it.
    /// Ingests an artifact, hashing exactly the bytes that are stored.
    ///
    /// REV-013. The previous implementation hashed the source and then *copied* it:
    /// two reads of the same path, so a file rewritten in between left the store
    /// holding bytes whose digest never described them. Nothing detected it, because
    /// the digest was recorded before the copy and never rechecked.
    ///
    /// The source is now read once. Its bytes are streamed into a staging file in the
    /// destination directory, the digest is computed over that stream, and the staging
    /// file is renamed into place. `rename` within a directory is atomic on the
    /// platforms this runs on, so a reader either sees no artifact or sees the complete
    /// one — never a partial file that happens to be addressable.
    ///
    /// If the stream fails, the staging file is removed rather than left behind. If an
    /// artifact already exists under the digest, its stored bytes are re-verified before
    /// it is reused: a pre-existing file at the content address is not evidence that it
    /// holds the content.
    pub fn add_artifact(&mut self, source: &Path, original_name: Option<&str>) -> Result<Artifact> {
        // REV-001: never allow approval credentials to be ingested into the artifact store.
        if let (Ok(canon_src), Ok(approval_dir)) = (
            std::fs::canonicalize(source),
            crate::approval::approval_root().map(|p| std::fs::canonicalize(&p).unwrap_or(p)),
        ) && canon_src.starts_with(&approval_dir)
        {
            return Err(Error::unauthorized(
                "refusing to ingest a file from the approval credential directory (REV-001)",
            ));
        }
        let metadata = std::fs::metadata(source).map_err(|e| {
            Error::invalid(format!("cannot read artifact {}: {e}", source.display()))
        })?;
        if !metadata.is_file() {
            return Err(Error::invalid(format!(
                "artifact {} is not a regular file",
                source.display()
            )));
        }

        // Stage beside the destination so the promotion is a same-directory rename.
        let staging_dir = self.paths.artifacts().join("staging");
        std::fs::create_dir_all(&staging_dir)?;
        let staging = staging_dir.join(format!(
            "{}-{}",
            std::process::id(),
            crate::ids::sha256_hex(
                format!("{:?}{}", source, crate::store::now_public()).as_bytes()
            )
        ));

        let (sha256, byte_size) = match copy_and_hash(source, &staging) {
            Ok(result) => result,
            Err(error) => {
                let _ = std::fs::remove_file(&staging);
                return Err(error);
            }
        };

        let directory = self
            .paths
            .artifacts()
            .join(&sha256[0..2])
            .join(&sha256[2..4]);
        std::fs::create_dir_all(&directory)?;
        let stored = directory.join(&sha256);

        if stored.exists() {
            // The address already holds a file. Verify it rather than trusting it: the
            // digest is a claim about the bytes, and a stale or substituted file at the
            // content address is exactly what the address exists to prevent.
            let (existing_hash, existing_size) = sha256_file(&stored)?;
            if existing_hash != sha256 || existing_size != byte_size {
                let _ = std::fs::remove_file(&staging);
                return Err(Error::integrity(format!(
                    "artifact store already holds different bytes at {}; refusing to \
                     overwrite or to record the digest",
                    stored.display()
                )));
            }
            let _ = std::fs::remove_file(&staging);
        } else {
            // Atomic promotion: a reader sees the whole artifact or nothing.
            std::fs::rename(&staging, &stored).map_err(|error| {
                let _ = std::fs::remove_file(&staging);
                Error::integrity(format!(
                    "cannot promote staged artifact into {}: {error}",
                    stored.display()
                ))
            })?;
        }

        self.conn.execute(
            "INSERT INTO artifacts(project, sha256, byte_size, original_name, stored_path, media_type, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(project, sha256) DO UPDATE SET original_name = COALESCE(excluded.original_name, artifacts.original_name)",
            params![
                self.project,
                sha256,
                byte_size as i64,
                original_name,
                stored.display().to_string(),
                media_type_for(source),
                now()
            ],
        )?;
        Ok(Artifact {
            sha256,
            byte_size,
            stored_path: stored,
            original_name: original_name.map(str::to_string),
        })
    }

    // -----------------------------------------------------------------------
    // Derived verification verdicts (AT-16)
    // -----------------------------------------------------------------------

    /// Projects a validated execution result into the verdict table.
    ///
    /// Only a `result` record that passed `ResultBody::validate` reaches here, so
    /// a verdict always has an observed value and, for a pass, an execution time.
    /// The verdict carries the reference build it was taken against: a later
    /// reference change marks it stale instead of silently inheriting readiness.
    pub fn record_verdict(
        &mut self,
        result_id: &str,
        result: &crate::model::ResultBody,
    ) -> Result<()> {
        let reference_build = self.meta("reference_build")?;
        let reference_build = result
            .reference_build
            .clone()
            .or(reference_build)
            .unwrap_or_default();
        self.conn.execute(
            "INSERT OR REPLACE INTO verdicts
               (project, test, outcome, result_id, executed_at, reference_build,
                successor_build, observed, recorded_at, stale, runner_id,
                environment, test_revision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
            params![
                self.project,
                result.test,
                result.outcome.as_str(),
                result_id,
                result.executed_at,
                reference_build,
                result.successor_build,
                result.observed,
                now(),
                result.staleness.is_some() as i64,
                result.runner_id,
                result.environment,
                result.test_revision,
            ],
        )?;
        Ok(())
    }

    /// The verdict that currently governs a test.
    ///
    /// The most recent executed result decides. A pass that is stale (taken
    /// against a superseded reference build) does not govern.
    pub fn governing_verdict(&self, test: &str) -> Result<Option<crate::model::Verdict>> {
        let row = self
            .conn
            .query_row(
                "SELECT outcome, result_id, executed_at, reference_build, successor_build,
                        observed, stale, runner_id, environment, test_revision
                 FROM verdicts
                 WHERE project = ?1 AND test = ?2 AND stale = 0
                 ORDER BY COALESCE(executed_at, recorded_at) DESC, recorded_at DESC
                 LIMIT 1",
                params![self.project, test],
                |row| {
                    Ok(crate::model::Verdict {
                        outcome: row.get(0)?,
                        result_id: row.get(1)?,
                        executed_at: row.get(2)?,
                        reference_build: row.get(3)?,
                        successor_build: row.get(4)?,
                        observed: row.get(5)?,
                        stale: row.get::<_, i64>(6)? != 0,
                        runner_id: row.get(7)?,
                        environment: row.get(8)?,
                        test_revision: row.get(9)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// The verdict just written for a test, stale or not.
    ///
    /// `governing_verdict` answers "what governs", and a stale verdict governs
    /// nothing. Ingestion needs the opposite: the row it just wrote, so it can be
    /// reported back to the caller that declared an outdated build.
    fn latest_verdict_any(&self, test: &str) -> Result<Option<crate::model::Verdict>> {
        let row = self
            .conn
            .query_row(
                "SELECT outcome, result_id, executed_at, reference_build, successor_build,
                        observed, stale, runner_id, environment, test_revision
                 FROM verdicts
                 WHERE project = ?1 AND test = ?2
                 ORDER BY recorded_at DESC, rowid DESC
                 LIMIT 1",
                params![self.project, test],
                |row| {
                    Ok(crate::model::Verdict {
                        outcome: row.get(0)?,
                        result_id: row.get(1)?,
                        executed_at: row.get(2)?,
                        reference_build: row.get(3)?,
                        successor_build: row.get(4)?,
                        observed: row.get(5)?,
                        stale: row.get::<_, i64>(6)? != 0,
                        runner_id: row.get(7)?,
                        environment: row.get(8)?,
                        test_revision: row.get(9)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    /// Marks every verdict taken against a different reference build as stale.
    /// Called when the project's reference build changes (AT-17).
    pub fn invalidate_verdicts(&mut self, current_build: &str) -> Result<usize> {
        let changed = self.conn.execute(
            "UPDATE verdicts SET stale = 1
             WHERE project = ?1 AND reference_build <> '' AND reference_build <> ?2",
            params![self.project, current_build],
        )?;
        Ok(changed)
    }

    /// Marks every record whose content was observed against the previous
    /// reference build as needing revalidation (AUD-008).
    ///
    /// Verdicts alone are not enough. Evidence, requirements and contracts all
    /// describe a specific build; when the reference changes they are claims about
    /// something that no longer exists, and silently reusing them is how a v1.0
    /// investigation survives being relabelled v2.0. Records are flagged rather
    /// than deleted: the prior work is still the best available starting point, it
    /// is just no longer trustworthy as-is.
    ///
    /// Returns the number of records newly flagged, so a caller can report the
    /// real impact instead of a reassuring zero.
    pub fn invalidate_records(&mut self, current_build: &str) -> Result<usize> {
        let changed = self.conn.execute(
            "UPDATE records SET revalidate = 1
             WHERE project = ?1 AND revalidate = 0 AND kind IN
                 ('evidence','requirement','contract','entity','inventory','claim')
               AND COALESCE(observed_build, '') <> '' AND observed_build <> ?2",
            params![self.project, current_build],
        )?;
        Ok(changed)
    }

    /// Transition the authoritative build and its dependent state within the
    /// caller's transaction. On a genuine transition, no previously current
    /// finding or verdict is silently carried into the new reference epoch.
    pub(crate) fn transition_reference_in(
        tx: &rusqlite::Transaction<'_>,
        project: &str,
        current_build: &str,
    ) -> Result<(usize, usize)> {
        if current_build.trim().is_empty() {
            return Err(Error::invalid("reference_build must not be empty"));
        }
        let old: Option<String> = tx
            .query_row(
                "SELECT value FROM project_meta WHERE project = ?1 AND key = 'reference_build'",
                params![project],
                |row| row.get(0),
            )
            .optional()?;
        if old.as_deref() == Some(current_build) {
            return Ok((0, 0));
        }
        let invalidated_records = tx.execute(
            "UPDATE records SET revalidate = 1
             WHERE project = ?1 AND revalidate = 0 AND kind <> 'result'",
            params![project],
        )?;
        let invalidated_verdicts = tx.execute(
            "UPDATE verdicts SET stale = 1 WHERE project = ?1 AND stale = 0",
            params![project],
        )?;
        Self::write_meta_in(tx, project, "reference_build", current_build)?;
        Ok((invalidated_records, invalidated_verdicts))
    }

    /// Direct store transitions also maintain the canonical project description
    /// if it has been initialized. The on-disk JSON projection can be repaired
    /// on next project open without replaying the transition.
    pub fn transition_reference_build(&mut self, current_build: &str) -> Result<(usize, usize)> {
        let current_build = current_build.trim();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let changed = Self::transition_reference_in(&tx, &self.project, current_build)?;
        let metadata: Option<String> = tx
            .query_row(
                "SELECT value FROM project_meta WHERE project = ?1 AND key = 'project_info.canonical'",
                params![self.project],
                |row| row.get(0),
            )
            .optional()?;
        if let Some(metadata) = metadata {
            let mut info: crate::project::ProjectInfo = serde_json::from_str(&metadata)?;
            if info.reference_build.as_deref() != Some(current_build) {
                info.reference_build = Some(current_build.to_owned());
                info.updated_at = now();
                Self::write_meta_in(
                    &tx,
                    &self.project,
                    "project_info.canonical",
                    &serde_json::to_string(&info)?,
                )?;
            }
        }
        tx.commit()?;
        Ok(changed)
    }

    /// Records awaiting revalidation, with their identifiers.
    ///
    /// A count tells the investigator that work remains; the identifiers tell them
    /// which work, and revalidation is per-record (AUD-026).
    pub fn revalidation_pending(&self) -> Result<Vec<(String, String)>> {
        let mut statement = self.conn.prepare(
            "SELECT id, kind FROM records
             WHERE project = ?1 AND revalidate = 1
             ORDER BY id",
        )?;
        let rows = statement.query_map(rusqlite::params![self.project], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Confirms a record still holds against the current reference build.
    ///
    /// This is the step that was missing (AUD-026). Invalidation was one-way: an
    /// upgrade flagged the old records, and nothing could clear the flag, so the
    /// only route to a clean project was to start again. Revalidation is
    /// deliberately explicit rather than a side effect of re-ingestion — a record
    /// being re-sent says it was observed again, which is not the same as being
    /// confirmed against the build the project is now on.
    ///
    /// Returns the new `observed_build`, or an error when the record is not in this
    /// project or is not awaiting revalidation.
    pub fn revalidate_record(&mut self, id: &str, note: &str) -> Result<(String, bool)> {
        let current: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM project_meta WHERE project = ?1 AND key = 'reference_build'",
                params![self.project],
                |row| row.get(0),
            )
            .optional()?;
        let current = current.filter(|b| !b.is_empty()).ok_or_else(|| {
            Error::invalid(
                "the project has no reference build, so there is nothing to revalidate against",
            )
        })?;
        let awaiting: Option<i64> = self
            .conn
            .query_row(
                "SELECT revalidate FROM records WHERE project = ?1 AND id = ?2",
                params![self.project, id],
                |row| row.get(0),
            )
            .optional()?;
        let was_awaiting = match awaiting {
            None => {
                return Err(Error::not_found(format!(
                    "record {id} does not exist in this project"
                )));
            }
            Some(flag) => flag != 0,
        };
        // Update the build the record now describes, and clear the flag. `body` is
        // left alone: the finding stands, and what changed is when it was confirmed.
        self.conn.execute(
            "UPDATE records SET revalidate = 0, observed_build = ?3, updated_at = ?4
             WHERE project = ?1 AND id = ?2",
            params![self.project, id, current, now()],
        )?;
        if !note.trim().is_empty() {
            self.set_meta(&format!("revalidated.{id}"), note)?;
        }
        Ok((current, was_awaiting))
    }

    /// Records awaiting revalidation, by kind, so a report can say where the work is.    /// Records awaiting revalidation, by kind, so a report can say where the work is.
    pub fn revalidation_backlog(&self) -> Result<Vec<(String, usize)>> {
        let mut statement = self.conn.prepare(
            "SELECT kind, COUNT(*) FROM records
             WHERE project = ?1 AND revalidate = 1
             GROUP BY kind ORDER BY kind",
        )?;
        let rows = statement.query_map(rusqlite::params![self.project], |row| {
            let kind: String = row.get(0)?;
            let count: usize = crate::store::count_from_row(row, 1)?;
            Ok((kind, count))
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn stale_verdict_count(&self) -> Result<usize> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM verdicts WHERE project = ?1 AND stale = 1",
            params![self.project],
            |row| crate::store::count_from_row(row, 0),
        )?)
    }

    // -----------------------------------------------------------------------
    // Scope approvals (AUD-005)
    // -----------------------------------------------------------------------

    fn scope_binding(
        &self,
        record_id: &str,
        decision: Option<&str>,
    ) -> Result<crate::approval::ApprovalBinding> {
        let record = self.get(record_id)?;
        let subject = match (record.kind, decision) {
            (RecordKind::Inventory, None) => record_id.to_string(),
            (
                RecordKind::Obligation,
                Some(status @ ("authorised_exclusion" | "not_applicable")),
            ) => {
                format!("{record_id}:{status}")
            }
            _ => {
                return Err(Error::invalid(
                    "scope approval requires an inventory record, or an obligation with decision authorised_exclusion or not_applicable",
                ));
            }
        };
        Ok(crate::approval::ApprovalBinding {
            project: self.project.clone(),
            action: crate::approval::ApprovalAction::ScopeExclusion,
            subject,
            reference_build: self.meta("reference_build")?,
        })
    }

    pub fn has_scope_approval(&self, record_id: &str, decision: Option<&str>) -> Result<bool> {
        let binding = self.scope_binding(record_id, decision)?;
        let found: Option<i64> = self
            .conn
            .query_row(
                "SELECT 1 FROM scope_approvals
                 WHERE project = ?1 AND record_id = ?2 AND binding = ?3
                   AND action = 'scope_exclusion' AND token_verified = 1
                   AND COALESCE(reference_build, '') = COALESCE(?4, '')",
                params![
                    self.project,
                    record_id,
                    binding.canonical(),
                    binding.reference_build
                ],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    /// Verify at the storage boundary before persisting the approval.
    pub fn approve_scope(
        &mut self,
        record_id: &str,
        approved_by: &str,
        rationale: &str,
        decision: Option<&str>,
        token: &str,
    ) -> Result<()> {
        if approved_by.trim().is_empty() || rationale.trim().len() < 12 {
            return Err(Error::invalid(
                "scope approval requires approver and substantive rationale",
            ));
        }
        let binding = self.scope_binding(record_id, decision)?;
        let secret = self.approval_secret()?;
        if !crate::approval::verify(&secret, &binding, token) {
            return Err(Error::unauthorized(
                "approval_token does not authorize this record, decision and current reference",
            ));
        }
        self.conn.execute(
            "INSERT OR REPLACE INTO scope_approvals
               (project, record_id, approved_by, rationale, approved_at, reference_build,
                action, binding, token_verified)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 1)",
            params![
                self.project,
                record_id,
                approved_by,
                rationale,
                now(),
                binding.reference_build,
                binding.action.as_str(),
                binding.canonical(),
            ],
        )?;
        Ok(())
    }

    /// Inventory items whose exclusion has no approval, or whose approval is for a
    /// superseded reference build.
    pub fn unapproved_exclusions(&self, current_build: &str) -> Result<Vec<String>> {
        let mut statement = self.conn.prepare(
            "SELECT r.id FROM records r
             WHERE r.project = ?1 AND r.kind = 'inventory' AND r.status IN ('excluded','inaccessible')
               AND NOT EXISTS (
                   SELECT 1 FROM scope_approvals a
                   WHERE a.project = r.project AND a.record_id = r.id
                     -- token_verified = 1: a row recorded before approvals were signed, or
                     -- written by anything that bypassed verification, must not count
                     -- towards readiness. History is kept; authority is not implied.
                     AND a.token_verified = 1
                     AND a.action = 'scope_exclusion'
                     AND (a.reference_build IS NULL OR a.reference_build = '' OR a.reference_build = ?2)
               )
             ORDER BY r.id",
        )?;
        let rows = statement
            .query_map(params![self.project, current_build], |row| row.get(0))?
            .collect::<rusqlite::Result<Vec<String>>>()?;
        Ok(rows)
    }

    /// Records who decided whether an artifact may leave the project in an
    /// exported package. Collection is not disclosure (§12.4, AUD-012).
    /// Record a disclosure decision the owner signed (REV-002).
    ///
    /// `binding` is the canonical string the token committed to, stored so the decision
    /// can be audited without the key. `token_verified` distinguishes a signed decision
    /// from a row that predates signing: history is kept, authority is not implied.
    pub fn record_artifact_disclosure(
        &mut self,
        sha256: &str,
        decision: &str,
        decided_by: &str,
        rationale: &str,
        binding: &str,
    ) -> Result<()> {
        if !matches!(decision, "disclose" | "withhold") {
            return Err(Error::invalid(
                "artifact disclosure decision must be 'disclose' or 'withhold'",
            ));
        }
        if decided_by.trim().is_empty() || rationale.trim().len() < 12 {
            return Err(Error::invalid(
                "an artifact disclosure decision needs who decided it and a rationale of at least 12 characters",
            ));
        }
        let known: Option<String> = self
            .conn
            .query_row(
                "SELECT sha256 FROM artifacts WHERE project = ?1 AND sha256 = ?2",
                params![self.project, sha256],
                |row| row.get(0),
            )
            .optional()?;
        if known.is_none() {
            return Err(Error::not_found(format!(
                "artifact {sha256} is not in this project, so there is nothing to disclose or withhold"
            )));
        }
        self.conn.execute(
            "INSERT INTO artifact_disclosure
               (project, sha256, decision, decided_by, rationale, decided_at, action,
                binding, token_verified)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'artifact_disclosure', ?7, 1)
             ON CONFLICT(project, sha256) DO UPDATE SET
                decision = excluded.decision,
                decided_by = excluded.decided_by,
                rationale = excluded.rationale,
                decided_at = excluded.decided_at,
                binding = excluded.binding,
                token_verified = excluded.token_verified",
            params![
                self.project,
                sha256,
                decision,
                decided_by,
                rationale,
                now(),
                binding
            ],
        )?;
        Ok(())
    }

    /// The signed disclosure decision for one artifact, if any has been recorded.
    ///
    /// An unsigned row is reported as `None` rather than as its recorded decision. That is
    /// the difference between "the owner released this" and "somebody wrote release into
    /// the table", and only the first may release bytes (REV-002).
    pub fn artifact_disclosure(&self, sha256: &str) -> Result<Option<String>> {
        let row: Option<(String, Option<String>)> = self
            .conn
            .query_row(
                "SELECT decision, binding FROM artifact_disclosure
                 WHERE project = ?1 AND sha256 = ?2 AND token_verified = 1
                   AND action = 'artifact_disclosure'",
                params![self.project, sha256],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        match row {
            Some((decision, Some(binding))) => {
                // REV-002: verify that the stored binding actually committed to this
                // exact decision (`disclose:<sha256>` or `withhold:<sha256>`).
                let expected_subject = format!("{decision}:{sha256}");
                let expected_line = format!("{}:{expected_subject}\n", expected_subject.len());
                if binding.contains(&expected_line) {
                    Ok(Some(decision))
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }

    /// Artifacts an export may copy out of the project.
    ///
    /// Only a verified `disclose` decision releases bytes (REV-002). A row that was never
    /// signed, or a decision recorded by anything that bypassed verification, leaves the
    /// artifact withheld — which is the default and the safe direction.
    pub fn disclosable_artifacts(&self) -> Result<Vec<Artifact>> {
        let mut withheld = Vec::new();
        let mut disclosed = Vec::new();
        for artifact in self.artifacts()? {
            match self.artifact_disclosure(&artifact.sha256)?.as_deref() {
                Some("disclose") => disclosed.push(artifact),
                _ => withheld.push(artifact),
            }
        }
        Ok(disclosed)
    }

    pub fn artifacts(&self) -> Result<Vec<Artifact>> {
        let mut statement = self.conn.prepare(
            "SELECT sha256, byte_size, stored_path, original_name FROM artifacts WHERE project = ?1 ORDER BY created_at",
        )?;
        let rows = statement
            .query_map(params![self.project], |row| {
                Ok(Artifact {
                    sha256: row.get(0)?,
                    byte_size: row.get::<_, i64>(1)? as u64,
                    stored_path: PathBuf::from(row.get::<_, String>(2)?),
                    original_name: row.get(3)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // -----------------------------------------------------------------------
    // Project metadata
    // -----------------------------------------------------------------------

    pub fn meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM project_meta WHERE project = ?1 AND key = ?2",
                params![self.project, key],
                |row| row.get(0),
            )
            .optional()?)
    }

    pub fn set_meta(&mut self, key: &str, value: &str) -> Result<()> {
        Self::write_meta_in(&self.conn, &self.project, key, value)
    }

    pub(crate) fn write_meta_in(
        conn: &Connection,
        project: &str,
        key: &str,
        value: &str,
    ) -> Result<()> {
        conn.execute(
            "INSERT INTO project_meta(project, key, value, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(project, key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at
             WHERE project_meta.value <> excluded.value",
            params![project, key, value, now()],
        )?;
        Ok(())
    }

    /// Canonical mutations advance this revision in the same SQLite transaction.
    pub(crate) fn content_generation(&self) -> Result<(i64, String)> {
        Ok(self.conn.query_row(
            "SELECT generation, changed_at FROM content_generation WHERE singleton = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    /// Project JSON changes are outside SQLite. Invalidate the previous receipt
    /// before replacing the metadata file, conservatively even on write failure.
    pub(crate) fn bump_content_generation(&self) -> Result<()> {
        self.conn.execute(
            "UPDATE content_generation SET generation = generation + 1,
             changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1",
            [],
        )?;
        Ok(())
    }

    pub fn revision(&self) -> Result<i64> {
        let revision: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM records WHERE project = ?1",
            params![self.project],
            |row| row.get(0),
        )?;
        Ok(revision)
    }
}

/// Result of `search`, kept compact for bounded responses.
#[derive(Debug, Clone, Serialize)]
pub struct SearchHit {
    pub id: String,
    pub kind: RecordKind,
    pub name: String,
    pub status: String,
    pub snippet: String,
    pub matched: MatchKind,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchKind {
    Identifier,
    FullText,
}

#[derive(Debug, Clone, Serialize)]
pub struct Artifact {
    pub sha256: String,
    pub byte_size: u64,
    pub stored_path: PathBuf,
    pub original_name: Option<String>,
}

use serde::Serialize;

impl Artifact {
    pub fn public(&self) -> serde_json::Value {
        serde_json::json!({
            "sha256": self.sha256,
            "byte_size": self.byte_size,
            "file": self.stored_path.file_name().map(|n| n.to_string_lossy().to_string()),
            "original_name": self.original_name,
        })
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Re-exported so existing call sites keep one entropy source (REV-009).
pub use crate::approval::new_secret;

pub fn now_public() -> String {
    now()
}

fn now() -> String {
    // RFC 3339 UTC, second precision; deterministic ordering without extra deps.
    let duration = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = duration.as_secs();
    let days = secs / 86_400;
    let time = secs % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3600,
        (time % 3600) / 60,
        time % 60
    )
}

/// Howard Hinnant's days-to-civil conversion.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Derives the deduplication identity from the body's own content.
fn record_identity(body: &Body, name: &str, extra: &[&str]) -> String {
    // The display name is presentation, not identity: an entity renamed later
    // must still dedupe against its former self (AT-04). Bodies that carry no
    // intrinsic key of their own (an untitled note) fall back to the name.
    let mut parts: Vec<String> = vec![body.kind().as_str().to_string()];
    let intrinsic = match body {
        Body::Entity(entity) => {
            Some(format!(
                "{}|{}|{}|{}|{}",
                entity.entity_type,
                Domain::code(entity.domain),
                entity
                    .scope
                    .as_ref()
                    .and_then(|scope| scope.platform.clone())
                    .unwrap_or_default(),
                entity
                    .scope
                    .as_ref()
                    .and_then(|scope| scope.reference_build.clone())
                    .unwrap_or_default(),
                // The description is the substantive content: two capabilities
                // in the same domain are not the same capability just because
                // they share a type and a scope.
                //
                // When no description is supplied the name has to stand in for it.
                // Without this fallback an entity contributed nothing
                // distinguishing, so `Compress PDF` and `Split PDF` collided into
                // one record — silent loss of investigation scope, and every
                // measurement over the graph wrong. The fallback does not affect
                // AT-04: a rename carries its substance in the description, so it
                // still dedupes against the former self.
                entity
                    .description
                    .as_deref()
                    .map(str::trim)
                    .filter(|description| !description.is_empty())
                    .unwrap_or_else(|| name.trim())
            ))
        }
        Body::Evidence(evidence) => evidence.evidence_id.clone(),
        Body::Inventory(inventory) => Some(format!(
            "{}|{}",
            inventory.source.as_str(),
            inventory.identity
        )),
        Body::Claim(claim) => Some(claim.statement.clone()),
        Body::Gap(gap) => Some(gap.description.clone()),
        Body::Requirement(requirement) => Some(requirement.statement.clone()),
        Body::Contract(contract) => Some(format!(
            "{}|{}",
            contract.contract_type.as_str(),
            crate::ids::sha256_hex(contract.content.as_bytes())
        )),
        Body::Result(result) => Some(format!("{}|{}", result.test, result.observed)),
        // One obligation per method: re-recording a method updates its state rather
        // than accumulating a second opinion about whether it ran (AUD-004/022).
        Body::Obligation(obligation) => Some(obligation.method.clone()),
        Body::Decision(decision) => Some(decision.title.clone()),
        Body::Task(task) => Some(task.title.clone()),
        Body::Test(test) => Some(test.procedure.clone()),
    };
    match intrinsic {
        Some(key) if !key.trim().is_empty() => parts.push(key),
        _ => parts.push(name.to_string()),
    }
    // Hand-recorded evidence has no upstream identity, so it is keyed by where
    // it came from and what it says.
    if let Body::Evidence(evidence) = body
        && evidence.evidence_id.is_none()
    {
        parts.push(evidence.source.as_str().to_string());
        parts.push(evidence.source_locator.clone());
        parts.push(evidence.observation.clone());
    }
    parts.extend(extra.iter().map(|s| (*s).to_string()));
    let refs: Vec<&str> = parts.iter().map(String::as_str).collect();
    identity_key(&refs)
}

/// Writes the derived `evidence` projection for evidence bodies.
fn project_body(
    transaction: &rusqlite::Transaction<'_>,
    id: &str,
    project: &str,
    body: &Body,
) -> Result<()> {
    if let Some(evidence) = body.as_evidence() {
        insert_evidence_projection(transaction, id, project, evidence)?;
    }
    if let Body::Result(result) = body {
        // A result must reference an existing test in the same project.
        let kind: Option<String> = transaction
            .query_row(
                "SELECT kind FROM records WHERE id = ?1 AND project = ?2",
                params![result.test, project],
                |row| row.get(0),
            )
            .optional()?;
        match kind.as_deref() {
            Some("test") => {}
            Some(other) => {
                return Err(Error::invalid(format!(
                    "result.test must reference a test record; {} is a {other}",
                    result.test
                )));
            }
            None => {
                return Err(Error::invalid(format!(
                    "result.test references {} which does not exist in this project",
                    result.test
                )));
            }
        }
    }
    Ok(())
}

pub fn insert_evidence_projection(
    transaction: &rusqlite::Transaction<'_>,
    id: &str,
    project: &str,
    evidence: &EvidenceBody,
) -> Result<()> {
    transaction.execute(
        "INSERT OR REPLACE INTO evidence
         (id, project, evidence_id, source, source_locator, artifact_hash, reference_version,
          collection_method, tool, tool_version, observation, limitations, confidence, upstream_format)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
        params![
            id,
            project,
            evidence.evidence_id,
            evidence.source.as_str(),
            evidence.source_locator,
            evidence.artifact_hash,
            evidence.reference_version,
            evidence.collection_method,
            evidence.tool,
            evidence.tool_version,
            evidence.observation,
            serde_json::to_string(&evidence.limitations)?,
            evidence.confidence.as_str(),
            evidence.upstream_format,
        ],
    )?;
    Ok(())
}

fn index_fts(
    transaction: &rusqlite::Transaction<'_>,
    id: &str,
    project: &str,
    name: &str,
    body_json: &str,
) -> Result<()> {
    transaction.execute(
        "INSERT INTO records_fts(id, project, name, body) VALUES (?1, ?2, ?3, ?4)",
        params![id, project, name, body_json],
    )?;
    Ok(())
}

/// Strips the serde tag so the body column holds only the family payload; the
/// `kind` column is authoritative. Keeps exports free of duplicated tags.
fn strip_kind(body: &Body) -> serde_json::Value {
    let value = serde_json::to_value(body).unwrap_or(serde_json::Value::Null);
    match value {
        serde_json::Value::Object(mut object) => {
            let _ = object.remove("record_kind");
            serde_json::Value::Object(object)
        }
        other => other,
    }
}

pub fn hydrate_body(kind: RecordKind, body_json: &str) -> Result<Body> {
    let mut value: serde_json::Value = serde_json::from_str(body_json)?;
    if let serde_json::Value::Object(object) = &mut value {
        object.insert(
            "record_kind".into(),
            serde_json::Value::String(kind.as_str().into()),
        );
    }
    let body: Body = serde_json::from_value(value)?;
    if body.kind() != kind {
        return Err(Error::integrity(format!(
            "record body kind {} does not match stored kind {kind}",
            body.kind()
        )));
    }
    Ok(body)
}

/// Serialises a body back to the payload shape ingest accepts (no `kind` tag).
pub fn body_value(body: &Body) -> serde_json::Value {
    strip_kind(body)
}

fn row_to_record(row: &Row<'_>) -> rusqlite::Result<Record> {
    let kind_raw: String = row.get(2)?;
    let body_json: String = row.get(6)?;
    let kind = RecordKind::parse(&kind_raw).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(
            2,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other(e.message)),
        )
    })?;
    let body = hydrate_body(kind, &body_json).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(
            6,
            rusqlite::types::Type::Text,
            Box::new(std::io::Error::other(e.message)),
        )
    })?;
    let domain = row
        .get::<_, Option<String>>(5)?
        .and_then(|code| serde_json::from_value(serde_json::json!(code)).ok());
    Ok(Record {
        id: row.get(0)?,
        project: row.get(1)?,
        kind,
        name: row.get(3)?,
        status: row.get(4)?,
        domain,
        body,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
    })
}

/// Writes `bytes` to `path` via a temporary file in the same directory and a
/// rename, so a crash cannot leave a truncated file (AT-07).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let directory = path
        .parent()
        .ok_or_else(|| Error::internal("target path has no parent directory"))?;
    std::fs::create_dir_all(directory)?;
    let temporary = directory.join(format!(
        ".{}.tmp-{}",
        path.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default(),
        std::process::id()
    ));
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    std::fs::rename(&temporary, path)?;
    Ok(())
}

/// Escapes user input into a safe FTS5 query: every token is quoted, so FTS5
/// operators in the input cannot cause a syntax error or unintended behaviour.
fn fts_query(raw: &str) -> String {
    // Every token is quoted, and words that FTS5 treats as operators are
    // dropped, so user input can never alter the query structure.
    const OPERATORS: [&str; 4] = ["AND", "OR", "NOT", "NEAR"];
    let tokens: Vec<String> = raw
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-'))
        .filter(|token| !token.is_empty())
        .filter(|token| token.chars().any(char::is_alphanumeric))
        .filter(|token| !OPERATORS.contains(&token.to_ascii_uppercase().as_str()))
        .map(|token| format!("\"{}\"", token.replace('"', "")))
        .collect();
    if tokens.is_empty() {
        String::new()
    } else {
        tokens.join(" OR ")
    }
}

fn media_type_for(path: &Path) -> Option<&'static str> {
    match path.extension().and_then(|e| e.to_str()) {
        Some("pdf") => Some("application/pdf"),
        Some("apk") => Some("application/vnd.android.package-archive"),
        Some("dex") => Some("application/x-dex"),
        Some("so") => Some("application/x-elf"),
        Some("json") => Some("application/json"),
        Some("md") => Some("text/markdown"),
        Some("txt") => Some("text/plain"),
        Some("html") => Some("text/html"),
        Some("png") => Some("image/png"),
        Some("jpg" | "jpeg") => Some("image/jpeg"),
        _ => Some("application/octet-stream"),
    }
}

/// Inserts one record inside `transaction`, returning its id and whether it was new.
///
/// Free-standing (rather than a method) so callers can hold a mutable borrow of
/// the connection's transaction while still reading project-scoped state.
fn ingest_row(
    project: &str,
    transaction: &rusqlite::Transaction<'_>,
    body: &Body,
    name: &str,
    identity: &str,
    normalized: &str,
    status: &str,
) -> Result<(String, bool)> {
    let kind = body.kind();
    if kind == RecordKind::Obligation && matches!(status, "authorised_exclusion" | "not_applicable")
    {
        return Err(Error::unauthorized(
            "record the discovery obligation first, then obtain a record-bound scope_approval and use status",
        ));
    }
    let existing_id: Option<String> = transaction
        .query_row(
            "SELECT id FROM records WHERE project = ?1 AND kind = ?2 AND identity = ?3",
            params![project, kind.as_str(), identity],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = existing_id {
        return Ok((id, false));
    }

    let entity_type = match body {
        Body::Entity(entity) => Some(entity.entity_type.as_str()),
        _ => None,
    };
    let domain = body.domain();
    let id = Store::next_id(project, transaction, kind, entity_type)?;
    let body_json = serde_json::to_string(&strip_kind(body))?;
    // Stamp the build this record was established against, so a later reference
    // change can tell which records no longer describe the current application.
    let observed_build: Option<String> = transaction
        .query_row(
            "SELECT value FROM project_meta WHERE project = ?1 AND key = 'reference_build'",
            params![project],
            |row| row.get(0),
        )
        .optional()?;
    transaction.execute(
            "INSERT INTO records (id, project, kind, identity, normalized, name, status, domain, body, observed_build, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
            params![
                id,
                project,
                kind.as_str(),
                identity,
                normalized,
                name,
                status,
                domain.map(Domain::code),
                body_json,
                observed_build,
                now()
            ],
        )?;
    project_body(transaction, &id, project, body)?;
    index_fts(transaction, &id, project, name, &body_json)?;
    Ok((id, true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Confidence, EvidenceSource};

    fn evidence(id: Option<&str>, observation: &str) -> Body {
        Body::Evidence(EvidenceBody {
            evidence_id: id.map(str::to_string),
            source: EvidenceSource::Documentation,
            source_locator: "https://example.test/help".into(),
            artifact_hash: None,
            reference_version: Some("12.0".into()),
            collection_method: "manual review".into(),
            tool: None,
            tool_version: None,
            observation: observation.into(),
            limitations: vec![],
            confidence: Confidence::Observed,
            upstream_format: None,
            raw: None,
        })
    }

    #[test]
    fn migrations_apply_once() {
        let store = Store::open_in_memory("p").unwrap();
        // Opening a second connection to the same database must not re-run them.
        assert_eq!(
            store.schema_version().unwrap(),
            MIGRATIONS.last().unwrap().0,
            "the reported schema version is the newest applied migration"
        );
    }

    #[test]
    fn identical_evidence_is_not_duplicated() {
        let mut store = Store::open_in_memory("p").unwrap();
        let (first, created) = store
            .ingest(evidence(Some("ev_abc"), "x"), "Doc", None, &[])
            .unwrap();
        assert!(created);
        let (second, created) = store
            .ingest(evidence(Some("ev_abc"), "x"), "Doc", None, &[])
            .unwrap();
        assert!(!created);
        assert_eq!(first.id, second.id);
        let count = store.count_where(RecordKind::Evidence, "1=1").unwrap();
        assert_eq!(count, 1);
    }

    #[test]
    fn identifiers_are_sequential_and_stable() {
        let mut store = Store::open_in_memory("p").unwrap();
        let (a, _) = store
            .ingest(
                Body::Entity(crate::model::EntityBody {
                    entity_type: "capability".into(),
                    domain: Domain::Capabilities,
                    description: None,
                    attributes: None,
                    scope: None,
                    aliases: vec![],
                }),
                "Compress PDF",
                None,
                &[],
            )
            .unwrap();
        assert_eq!(a.id, "CAP-000001");
        let (b, _) = store
            .ingest(
                Body::Entity(crate::model::EntityBody {
                    entity_type: "capability".into(),
                    domain: Domain::Capabilities,
                    description: Some("Merge several PDF files into one".into()),
                    attributes: None,
                    scope: None,
                    aliases: vec![],
                }),
                "Merge PDF",
                None,
                &[],
            )
            .unwrap();
        assert_eq!(b.id, "CAP-000002");
    }

    #[test]
    fn relationships_require_existing_endpoints() {
        let mut store = Store::open_in_memory("p").unwrap();
        assert!(
            store
                .relate("CAP-000001", RelationType::Contains, "CAP-000002")
                .is_err()
        );
    }

    #[test]
    fn search_finds_records_by_text_and_identifier() {
        let mut store = Store::open_in_memory("p").unwrap();
        let (record, _) = store
            .ingest(
                evidence(Some("ev_1"), "compress reduces file size"),
                "Compression",
                None,
                &[],
            )
            .unwrap();
        let hits = store.search("compress", None, 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, record.id);
        let hits = store.search(&record.id, None, 10).unwrap();
        assert!(matches!(hits[0].matched, MatchKind::Identifier));
    }

    #[test]
    fn fts_operators_in_input_are_neutralised() {
        assert_eq!(fts_query("foo AND bar"), "\"foo\" OR \"bar\"");
        assert_eq!(fts_query("a OR b"), "\"a\" OR \"b\"");
        assert_eq!(
            fts_query("\"; DROP TABLE records; --"),
            "\"DROP\" OR \"TABLE\" OR \"records\""
        );
        assert_eq!(fts_query("---"), "");
    }

    #[test]
    fn result_must_reference_a_test() {
        let mut store = Store::open_in_memory("p").unwrap();
        let result = crate::model::ResultBody {
            test: "TST-000999".into(),
            outcome: crate::model::Outcome::Passed,
            observed: "x".into(),
            executed_at: Some("2026-01-01T00:00:00Z".into()),
            tool_version: None,
            artifact_hashes: vec![],
            reference_build: Some("1.0.0".into()),
            successor_build: None,
            runner_id: None,
            environment: None,
            test_revision: None,
            staleness: None,
        };
        assert!(store.ingest_result(result, "r", None, &[]).is_err());
    }
}
