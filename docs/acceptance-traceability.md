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
| AT-19 | Independent agent consumes package | `a_draft_package_announces_that_it_is_a_draft` (partial); `evaluator.py` scores a submitted package | **prepared — blocked on authorisation** | The apparatus now exists: `benchmark/level1/evaluator.py` scores a Build Package against a withheld ground truth of ten contracts, separates contracts reachable from `--help` from those requiring investigation, and is itself tested for discrimination (`tests` in `scripts/ci/test_level1_benchmark.py` prove a correct package scores 10/10 and an empty one 0/10). What is missing is a run: an agent under `instructions/01-investigation.md`, in a workspace without the source or ground truth, and a maintainer's authorisation to conduct it. No agent may certify its own package, so this cannot be closed from inside this repository. |
| AT-20 | Reconstruct benchmark application | `differential.py` compares a successor binary with the reference | **prepared — blocked on authorisation** | The reference application exists (`benchmark/level1/`, `ledgerctl` 1.0.0, hashed in `artifact-hashes.txt`) and `differential.py` compares a successor binary against it across twelve scripts, separating contract, messaging and incidental differences. Self-comparison is equivalent and a deliberately patched successor diverges on the intended contract, so the harness discriminates. What is missing is a successor built by an agent under `instructions/03-successor.md`, which requires an AT-19 run first and the same authorisation. Fixture-based protocol tests are still not parity evidence. |

AT-19 and AT-20 are deliberately unverified, and their state has been corrected
from **blocked** to **prepared — blocked on authorisation**. That is a real change
but not a pass: the benchmark application, the ground truth, the evaluator, the
differential harness and the four instruction sets now exist and are tested, so
the missing prerequisite is no longer "no benchmark" but "no authorised run". The
distinction matters in both directions. Calling them blocked would understate the
work; calling them passed would be the exact failure mode the audit identified — a
green tick for a phase whose supporting code merely exists.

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
| FR-05 | Reuse REA, Companion, Unwind | `src/integrations/` | `tests/upstream_contract.rs`, `scripts/upstream/verify-unwind.sh` | partly verified | REA is differentially verified: its `ev_` digest is recomputed and checked against vectors from the pinned upstream. Unwind now has **live integration**: CI run 47058119894 ran the pinned scanner and its output matched the committed manifest on all 3 files, and the script fails closed when prerequisites are absent. That is scanner-level parity, not investigation — the scan target is a three-file fixture tree and no Build Package has been produced from a live scan. Companion is checked for the *shape* of its skill file and has never been run, so nothing about its behaviour is verified. |
| FR-06 | Mandatory Ghidra integration | `src/integrations/rea.rs` | `tests/upstream_contract.rs` | tested (source contract) | The test asserts that REA's provider list still contains Ghidra, which catches an upstream change breaking the assumption without silently passing. It does not run Ghidra, so this is a contract check on REA's declared providers, not differential verification of analysed output. |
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
| 00 — Upstream assessment | Pin REA, Companion, Unwind; Ghidra | partly verified | `tests/upstream_contract.rs` runs against the pinned upstreams and catches contract drift. Only REA reaches differential verification; Unwind was reimplemented and checked against source, and Companion has been inspected but never run. |
| 01 — Rust MCP foundation | Seven tools over MCP | tested | `tests/mcp_protocol.rs`. |
| 02 — Persistence | Schema, identity, migrations | tested | unit tests; restart test. |
| 03 — REA/Ghidra integration | Evidence import, artifact graph | differentially verified | REA's own `ev_` digest is reproduced from vectors produced by `rea-agents` 7.0.0 and bundle identities are authenticated. This is genuine differential verification of evidence identity, and it does not extend to the Ghidra analysis output itself. |
| 04 — Documentation research | Inventory and accounting | tested | G01 regressions. |
| 05 — Runtime mapping | Inventory and coverage | tested | `tests/unwind_parity.rs`. |
| 06 — Unwind integration | Coverage parity and multi-source reconciliation | live integration verified | `tests/unwind_parity.rs` (3 tests) plus `verify-unwind.sh` running the real scanner in CI (run 47058119894). Multi-source reconciliation against a genuine investigation is still not demonstrated. |
| 07 — Master Investigation Skill | Skill packaging | implemented | `skills/` present; not agent-executed here. |
| 08 — Companion integration | Requirements and contracts | implemented | Skill output formats checked; no real Companion run in this environment. |
| 09 — Build Package | Complete export, deterministic | tested | AT-18, `export::tests`. |
| 10 — Reconstruction and parity | Real benchmark investigation and reconstruction | **prepared — blocked on authorisation** | The benchmark application (P10-01) now exists at `benchmark/level1/` with a withheld ground truth, evaluator, differential harness and four instruction sets. What remains is an authorised run, not the apparatus. Fixtures are still not parity. |
| 11 — Production hardening | Security, limits, recovery | partly tested | AT-13/14/15, vendor verification, deny policy. Resource budgets (P11-05) are implemented and tested; the benchmark harness (P11-10) ran and found a real traversal bottleneck, which P11-11 fixed with measured before/after. Release-path execution and the remaining operational verification are outstanding. |

---

## 5. Open items

These are known and unresolved. They are listed rather than quietly omitted.

| Item | Status |
|---|---|
| AT-19, AT-20 | prepared — blocked on an authorised run; reference application, ground truth, evaluator, differential harness and four instruction sets are complete and tested |
| P10-02 … P10-09 | apparatus complete; verification requires an authorised AT-19/AT-20 run |
| P11-05 resource limits | implemented and tested (`src/limits.rs`, `tests/resource_limits.rs`, `docs/resource-limits.md`) |
| P11-10 benchmark, P11-11 optimisation | executed; bottleneck found and fixed with before/after measurements (`docs/benchmark-results.md`) |
| Companion producing implementation-ready requirements end-to-end | not demonstrated against a real application |
| Multi-source reconciliation with genuine Unwind output | parity arithmetic verified; a real investigation is not |
