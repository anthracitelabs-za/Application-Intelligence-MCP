# Acceptance traceability

This document is authoritative for the question *"how do we know?"* It maps every
acceptance test, functional requirement, gate and phase in
[the specification](spec/Application-Intelligence-MCP-v1.0.md) to the evidence
that supports it, and states the strength of that evidence.

The audit required that no claim exceed its evidence. Four levels are used, and a
test existing is only the second of them:

| Level | Meaning |
|---|---|
| **implemented** | Code exists and is exercised by at least one test. |
| **tested** | An automated test asserts the behaviour and fails when the behaviour is removed. |
| **differentially verified** | Behaviour is checked against the real upstream implementation, not against our own understanding of it. |
| **accepted** | Only a human decision can confer this. No agent may mark its own work accepted. |

`blocked` marks work that cannot proceed in this environment; the blocking fact
is named in each case.

The tests referenced here are:

- `tests/acceptance_at.rs` — AT-01 … AT-18, one test per definition in spec §19.
- `tests/readiness_gates.rs` — gate regressions (G01–G08).
- `tests/mcp_protocol.rs` — end-to-end MCP behaviour.
- `tests/upstream_contract.rs`, `tests/unwind_parity.rs` — upstream contracts.
- Unit tests under `src/` for the rules each module owns.

Run them with `cargo test --offline`; CI runs the whole suite and fails closed.

---

## 1. Framework acceptance tests (spec §19)

Every AT keeps its original identifier and definition. None has been repurposed.

| AT | Definition (§19) | Test | Evidence level | Notes |
|---|---|---|---|---|
| AT-01 | Import identical evidence twice | `at_01_import_identical_evidence_twice_is_one_identity` | tested, differentially verified | Identity is REA's own `ev_` digest, recomputed in Rust and checked against vectors produced by `rea-agents` 7.0.0 (`fixtures/rea/canonical-digest-vectors.json`). |
| AT-02 | Import identical entity twice | `at_02_import_identical_entity_twice_is_one_entity` | tested | Identity is derived from the entity's content, not its display name. |
| AT-03 | Import conflicting claims | `at_03_conflicting_claims_are_both_retained_with_the_conflict_recorded` | tested | Both claims are kept and a `contradicts` relationship is recorded and surfaced as a `contradiction` gap. |
| AT-04 | Rename an entity | `at_04_rename_an_entity_keeps_its_permanent_identifier` | tested | Identifier is permanent; re-ingesting under the new name dedupes. |
| AT-05 | Import malformed data | `at_05_malformed_data_is_rejected` | tested | |
| AT-06 | Import invalid relationship | `at_06_invalid_relationship_is_rejected` | tested | |
| AT-07 | Interrupt ingestion | `at_07_interrupted_ingestion_leaves_no_partial_record` | tested | Ingestion is one transaction; a failing tail leaves nothing committed. |
| AT-08 | Restart MCP server | `at_08_restart_preserves_investigation_state` | tested | |
| AT-09 | Remove known inventory item documentation | `at_09_an_unreviewed_inventory_item_is_a_coverage_gap` | tested | |
| AT-10 | Remove mandatory requirement | `at_10_removing_a_mandatory_requirement_fails_validation` | tested | |
| AT-11 | Remove supporting evidence | `at_11_mandatory_requirement_without_evidence_fails_validation` | tested | |
| AT-12 | Remove acceptance test | `at_12_removing_the_acceptance_test_fails_build_readiness` | tested | |
| AT-13 | Modify exported evidence | `at_13_modifying_exported_evidence_fails_integrity_validation` | tested | Content checksums and sizes are verified on every check. |
| AT-14 | Attempt unauthorized filesystem access | `at_14_unauthorized_filesystem_access_is_blocked` | tested | Path confinement applies to every resolved path, including manifest entries. |
| AT-15 | Import malicious artifact instructions | `at_15_malicious_artifact_instructions_have_no_effect` | tested | Imported text is data; it is never executed or followed. |
| AT-16 | Attempt to mark unexecuted test as passed | `at_16_an_unexecuted_test_cannot_be_marked_passed` | tested | Test status cannot be set at all: verification comes from a validated result record. |
| AT-17 | Change reference application version | `at_17_a_reference_version_change_marks_findings_for_revalidation` | tested | Verdicts recorded against the previous build become stale. |
| AT-18 | Export unchanged canonical revision | `at_18_exporting_an_unchanged_revision_is_deterministic` | tested | Authoritative content is byte-identical across exports. |
| AT-19 | Independent agent consumes package | `a_draft_package_announces_that_it_is_a_draft` (partial) | **blocked** | A draft package now states its own incompleteness at the point a receiving agent reads, which is a precondition for correct scope establishment. Full AT-19 needs an independent agent session against a real package and cannot be established from inside this repository; no agent may certify its own package. |
| AT-20 | Reconstruct benchmark application | none | **blocked** | Requires the authorised benchmark application of Phase 10 (P10-01), which is not available here. Fixture-based protocol tests are not parity evidence. |

AT-19 and AT-20 are deliberately unverified. Marking them otherwise would be the
exact failure mode the audit identified: a green tick for a phase whose
supporting code merely exists.

---

## 2. Functional requirements

"Where" names the module that owns the behaviour; "evidence" names the test that
would fail if it stopped working.

| FR | Requirement | Where | Evidence | Level |
|---|---|---|---|---|
| FR-01 | Local-first execution | `src/project.rs`, `src/store.rs` | `tests/mcp_protocol.rs` | tested |
| FR-02 | Rust-based core | `Cargo.toml`, `src/` | build in CI | implemented |
| FR-03 | MCP-first agent interaction | `src/mcp.rs` | `tests/mcp_protocol.rs` | tested |
| FR-04 | No agent-facing CLI dependency | `src/mcp.rs` | seven-tool surface only | implemented |
| FR-05 | Reuse REA, Companion, Unwind | `src/integrations/` | `tests/upstream_contract.rs` | differentially verified |
| FR-06 | Mandatory Ghidra integration | `src/integrations/rea.rs` | `tests/upstream_contract.rs` (REA drives Ghidra) | differentially verified |
| FR-07 | Documentation research | `src/ingest.rs` `record_documentation` | `tests/readiness_gates.rs::discovery_needs_both_legs_or_a_recorded_blocker` | tested |
| FR-08 | Static and dynamic investigation | `src/model.rs` (source kinds) | `tests/readiness_gates.rs` | tested |
| FR-09 | Recursive application mapping | `src/validate.rs` G02 | `tests/acceptance_at.rs` (AT-09) | tested |
| FR-10 | Persistent structured intelligence | `src/store.rs` | `tests/mcp_protocol.rs` (restart) | tested |
| FR-11 | Evidence-backed findings | `src/validate.rs` G03 | `tests/readiness_gates.rs` | tested |
| FR-12 | Deterministic dedup and coverage | `src/store.rs`, `src/coverage.rs` | AT-02, AT-09, unit tests | tested |
| FR-13 | Incremental, resumable investigations | `src/store.rs` migrations | `tests/mcp_protocol.rs` | tested |
| FR-14 | Independent reconstruction specs | `src/export.rs` | `tests/acceptance_at.rs` (AT-18) | tested |
| FR-15 | Portable, model-independent packages | `src/export.rs` | AT-18, `export::tests` | tested |
| FR-16 | Independent functional parity | `src/model.rs` (differential tests) | AT-20 | **blocked** |
| FR-17 | Platform/language independence | `src/model.rs` | unit tests | implemented |
| FR-18 | Authorized investigation, isolated execution | `src/workspace.rs` | AT-14 | tested |
| FR-19 | Explicit unknowns and blockers | `src/coverage.rs` (`gaps`) | AT-09, unit tests | tested |
| FR-20 | Boring Engineering | repository-wide | review | accepted |

---

## 3. Completion gates (spec §12.3)

Gates are recomputed from the database on every `validate` call; none is advisory.
A failed gate always blocks readiness.

| Gate | Condition | Implementation | Regression test | Level |
|---|---|---|---|---|
| G01 — Discovery | Applicable discovery methods completed | `validate.rs` | `tests/readiness_gates.rs`: `discovery_needs_both_legs_or_a_recorded_blocker`, `imported_inventory_must_be_accounted_before_the_investigation_gate` | tested |
| G02 — Investigation | Known mandatory elements sufficiently investigated | `validate.rs` | `tests/readiness_gates.rs`: `a_mandatory_requirement_needs_criteria_a_test_and_a_result` | tested |
| G03 — Evidence | Material claims have supporting evidence | `validate.rs` | `tests/readiness_gates.rs`: `an_optional_requirement_cannot_mask_an_unsupported_mandatory_one`, `evidence_must_name_something_that_exists` | tested |
| G04 — Specification | Mandatory capabilities have implementation-ready requirements | `validate.rs` | `tests/readiness_gates.rs`: `a_capability_with_an_unspecified_requirement_fails_g04` | tested |
| G05 — Contracts | Required contracts exist and are approved | `validate.rs` | `tests/mcp_protocol.rs`: the full-flow test requires an approved contract for every declared category; `tests/readiness_gates.rs`: `complete_investigation` | tested |
| G06 — Verification readiness | Measurable acceptance criteria exist | `validate.rs` | `tests/readiness_gates.rs`: `a_mandatory_requirement_needs_criteria_a_test_and_a_result` | tested |
| G07 — Integrity | Identifiers, schemas, relationships, artifacts validate | `validate.rs`, `export.rs` | `tests/readiness_gates.rs`: `integrity_breaks_on_a_tampered_artifact`, `evidence_must_name_something_that_exists` | tested |
| G08 — Independent audit | No unresolved mandatory blockers | `validate.rs` + verdicts | `tests/mcp_protocol.rs`: the governing-verdict flow; `tests/readiness_gates.rs`: `a_result_declared_against_an_old_build_is_marked_stale`, `coverage_and_gates_agree_on_which_tests_pass` | tested |

`an_empty_project_is_never_ready` pins the floor: no combination of empty inputs
produces `ready`. The earlier arbitrary three-capability floor was removed; G02
now tests the approved discovery and sufficiency criteria instead.

**AUD-032.** This table previously cited "`tests/readiness_gates.rs` evidence tests"
and "specification tests" — prose that named no function. Those rows read as traced
and were not: nothing could be followed from the claim to a test, and if the test had
been renamed or deleted the document would have gone on asserting coverage. Every row
now names a real function, and
`the_traceability_document_names_real_tests_for_every_gate` enforces it: a gate row
that cites only a file, or cites a function that does not exist, fails the build.

The check proves a *link exists*, not that the cited test covers the gate it is
listed against — it cannot tell a relevant test from an irrelevant one. That
judgement rests on reading the tests, and the four evidence levels above are the
scale it is made on.

---

## 4. Phases (spec §11)

| Phase | Scope | Level | Evidence / blocker |
|---|---|---|---|
| 00 — Upstream assessment | Pin REA, Companion, Unwind; Ghidra | differentially verified | `tests/upstream_contract.rs` runs against the pinned upstreams; REA drives Ghidra in CI. |
| 01 — Rust MCP foundation | Seven tools over MCP | tested | `tests/mcp_protocol.rs`. |
| 02 — Persistence | Schema, identity, migrations | tested | unit tests; restart test. |
| 03 — REA/Ghidra integration | Evidence import, artifact graph | differentially verified | REA's own digest reproduced; bundle identities authenticated. |
| 04 — Documentation research | Inventory and accounting | tested | G01 regressions. |
| 05 — Runtime mapping | Inventory and coverage | tested | `tests/unwind_parity.rs`. |
| 06 — Unwind integration | Coverage parity and multi-source reconciliation | tested | `tests/unwind_parity.rs` (3 tests). |
| 07 — Master Investigation Skill | Skill packaging | implemented | `skills/` present; not agent-executed here. |
| 08 — Companion integration | Requirements and contracts | implemented | Skill output formats checked; no real Companion run in this environment. |
| 09 — Build Package | Complete export, deterministic | tested | AT-18, `export::tests`. |
| 10 — Reconstruction and parity | Real benchmark investigation and reconstruction | **blocked** | P10-01 requires an authorised benchmark application that is not available here. Fixtures are not parity. |
| 11 — Production hardening | Security, limits, recovery | partly tested | AT-13/14/15, vendor verification, deny policy; resource limits and large-investigation benchmarks are **not** done (P11-05, P11-10, P11-11). |

---

## 5. Open items

These are known and unresolved. They are listed rather than quietly omitted.

| Item | Status |
|---|---|
| AT-19, AT-20 | blocked on an independent agent and the authorised benchmark; package-side precondition for AT-19 now covered |
| P10-01 … P10-09 | blocked on the benchmark application |
| P11-05 resource limits, P11-10 large-investigation benchmark, P11-11 optimisation | not implemented |
| Companion producing implementation-ready requirements end-to-end | not demonstrated against a real application |
| Multi-source reconciliation with genuine Unwind output | parity arithmetic verified; a real investigation is not |
