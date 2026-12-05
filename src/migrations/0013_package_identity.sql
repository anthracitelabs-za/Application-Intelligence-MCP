-- A monotonic revision of authoritative investigation state. Receipt writes do not
-- change the revision; every mutation of a canonical table does, in the same transaction.
CREATE TABLE content_generation (
    singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
    generation INTEGER NOT NULL CHECK (generation >= 0),
    changed_at TEXT NOT NULL
);
INSERT INTO content_generation VALUES (1, 0, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'));
CREATE TABLE package_exports (
    project TEXT PRIMARY KEY,
    digest TEXT NOT NULL,
    package_dir TEXT NOT NULL,
    generation INTEGER NOT NULL,
    info_digest TEXT NOT NULL,
    ready INTEGER NOT NULL CHECK (ready IN (0, 1))
);
CREATE TABLE package_acceptances (
    project TEXT NOT NULL,
    digest TEXT NOT NULL,
    generation INTEGER NOT NULL,
    info_digest TEXT NOT NULL,
    accepted_by TEXT NOT NULL,
    rationale TEXT NOT NULL,
    binding TEXT NOT NULL,
    proof_digest TEXT NOT NULL,
    accepted_at TEXT NOT NULL,
    PRIMARY KEY (project, digest, generation, info_digest)
);
-- Legacy acceptance metadata is retained for history but is never read as authority.
CREATE TRIGGER package_generation_records_insert AFTER INSERT ON records
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_records_update AFTER UPDATE ON records
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_records_delete AFTER DELETE ON records
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_relationships_insert AFTER INSERT ON relationships
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_relationships_update AFTER UPDATE ON relationships
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_relationships_delete AFTER DELETE ON relationships
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_evidence_insert AFTER INSERT ON evidence
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_evidence_update AFTER UPDATE ON evidence
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_evidence_delete AFTER DELETE ON evidence
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_artifacts_insert AFTER INSERT ON artifacts
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_artifacts_update AFTER UPDATE ON artifacts
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_artifacts_delete AFTER DELETE ON artifacts
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_verdicts_insert AFTER INSERT ON verdicts
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_verdicts_update AFTER UPDATE ON verdicts
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_verdicts_delete AFTER DELETE ON verdicts
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_scope_approvals_insert AFTER INSERT ON scope_approvals
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_scope_approvals_update AFTER UPDATE ON scope_approvals
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_scope_approvals_delete AFTER DELETE ON scope_approvals
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_artifact_disclosure_insert AFTER INSERT ON artifact_disclosure
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_artifact_disclosure_update AFTER UPDATE ON artifact_disclosure
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_artifact_disclosure_delete AFTER DELETE ON artifact_disclosure
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_upstream_runs_insert AFTER INSERT ON upstream_runs
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_upstream_runs_update AFTER UPDATE ON upstream_runs
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_upstream_runs_delete AFTER DELETE ON upstream_runs
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_project_meta_insert AFTER INSERT ON project_meta
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_project_meta_update AFTER UPDATE ON project_meta
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
CREATE TRIGGER package_generation_project_meta_delete AFTER DELETE ON project_meta
BEGIN
    UPDATE content_generation SET generation = generation + 1,
        changed_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE singleton = 1;
END;
