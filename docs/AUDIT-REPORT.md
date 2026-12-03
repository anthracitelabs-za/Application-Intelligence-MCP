# Audit reconciliation — state against the independent audit

This document records, for each finding in the independent engineering audit, what
the repository now contains and what is still outstanding. It is deliberately
pessimistic: an item is only "closed" where a test fails if the fix is removed, and
where the test runs in CI.

Branch: `arena/f00d2995-application-intelligence-mcp`. Baseline commit for the
diff: `4cebd85`.

## Summary

| State | Count | Findings |
|---|---:|---|
| Closed with a test | 12 | AUD-001, 002, 003, 005, 006, 007, 009, 010, 011, 012, 013, 015 |
| Partially closed | 3 | AUD-004, AUD-008, AUD-016 |
| Open | 1 | AUD-014 |

The previously claimed "all findings remediated" is not accurate. AUD-013 and
AUD-014 remain open, and AUD-004 leaves one live readiness loophole.

## Closed

| ID | Correction | Test evidence |
|---|---|---|
| AUD-001 | Security steps fail closed: no `|| true`, `cargo audit --deny warnings`, pinned tool archives, SBOM asserted non-empty and upload required | CI security job; `scripts/ci/test_install_security_tools.py` |
| AUD-002 | `set_status` rejects any test status change; passes come only from a `verdicts` row derived from a validated result record; G08 reads `verdicts`, not `records.status` | `at_16_an_unexecuted_test_cannot_be_marked_passed` |
| AUD-003 | `verify_package` confines every manifest path, resolves symlinks before containment, requires the mandatory member set, rejects unlisted files and empty manifests | `at_13_modifying_exported_evidence_fails_integrity_validation` |
| AUD-005 | `excluded`/`inaccessible` require a recorded approval; `unapproved_exclusions` is measured in G08 | `an_artifact_is_not_exported_without_a_disclosure_decision`; G08 measured values |
| AUD-006 | Quality job runs `cargo test --all-targets` and retains a report | CI quality job |
| AUD-007 | REA evidence identity recomputed with RFC 8785 canonical JSON and REA's semantic projection; mismatch rejects | `src/integrations/rea.rs` unit tests |
| AUD-009 | `ingest_with` writes the record and its relationships in one transaction | `at_07_interrupted_ingestion_leaves_no_partial_record` |
| AUD-010 | Identity derived from body content, not the name; `rename` preserves the identifier | `at_04_rename_an_entity_keeps_its_permanent_identifier` |
| AUD-011 | `knowledge.jsonl` carries outgoing and incoming relationships | `at_18_exporting_an_unchanged_revision_is_deterministic` |
| AUD-012 | Per-artifact disclosure decision required; withheld hashes recorded | `an_explicitly_withheld_artifact_stays_out_of_the_package` |
| AUD-015 | `topological_tasks` orders by dependency and rejects cycles | `src/export.rs` unit tests |

## Partially closed

### AUD-004 — readiness gate corrections

Fixed: the three-capability floor is gone; the empty-project case fails; gates
report measured values; AT labels were renamed to match §19.

**Corrected on re-reading the source.** I first wrote that
`accounted_without_evidence` only annotated the result. That was wrong: G02 fails
on it (`"accounting is structural, not behavioural"`), and `ready` was therefore
already false. Verified by removing the gate condition and watching
`accounted_inventory_without_evidence_blocks_readiness` pass G02 while G08 stayed
green — the blocking behaviour is G02's and it is real. The genuine residue of
AUD-004 is reduced to the two gaps below.

Also outstanding: G01 still accepts any one technical inventory source rather than
requiring all applicable discovery methods, and G02 still accepts
agent-assigned sufficiency statuses. Newly covered by
`accounted_inventory_without_evidence_blocks_readiness`, which pins the G02
blocking behaviour so it cannot regress into a note.

### AUD-008 — reference change invalidation

Reference-build changes call `invalidate_verdicts` and record the count, and
`stale_verdict_count` is measured in G08. What is **not** done: evidence,
requirements, contracts and inventory are not marked for revalidation — only test
verdicts are. `at_17_a_reference_version_change_marks_findings_for_revalidation`
covers verdicts, not the wider graph.

### AUD-016 — vendor reproducibility

`vendor.lock.json` binds each archive and its content digests, `verify-vendor.py`
fails on mismatch, and the CI fetches then verifies. What is **not** done: the
archive is still published to a mutable `vendor-deps` branch rather than an
immutable revision per lockfile digest, which is the audit's actual requirement.

## Open

### AUD-013 — Build Package readiness vs successor verification — now closed

Previously there was no separate successor lifecycle: G08 required mandatory
acceptance tests to have passed, which made a package impossible to export in
normal use, since the successor does not exist at export time.

`ValidationReport` now carries an explicit `lifecycle` (`investigating`,
`package_ready`, `successor_verified`) and a separate `successor` block. G08
requires each mandatory requirement to have an executable verification procedure;
whether it has *passed* moved to successor verification, which is reachable only
after the package is buildable. A test that has not run is reported as successor
work, not as a readiness failure.

`a_package_is_ready_before_any_successor_test_can_pass` pins both directions: an
unexecuted test still yields `package_ready` and a successful export, and a real
executed pass then yields `successor_verified`. Restoring the old G08 condition
makes that test fail on G08, so the separation is carried by a test rather than by
prose.

### AUD-014 — six coverage metrics

`coverage::metrics` returns six labelled metrics, but the audit's substantive
points are not all addressed: domain coverage is informational rather than
enforcing, and cross-source duplicate reconciliation is not demonstrated by the
aggregate calculation. The empty-denominator case was fixed. "Six metrics exist"
is not the same as "six metrics are correct and enforcing".

## Verification status

- `cargo test --offline`: 86 tests across 8 suites, all passing.
- The AT-01..AT-20 suite is `tests/acceptance_at.rs`, with identifiers matching
  §19 rather than the earlier mismatched ones.
- AT-19 and AT-20 remain blocked: they require an independent agent and an
  authorised benchmark, neither of which this repository can supply.

## Phases

Phases 00–09 are *implemented*. Per the audit, they are not *accepted*: the live
Ghidra binary investigation, the Companion-driven specification run, runtime
mapping and the Level 1 benchmark are all outstanding, and are not closable from
inside this repository alone.
