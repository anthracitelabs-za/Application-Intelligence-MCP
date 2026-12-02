# Progress record

Authoritative implementation ledger. Update at the end of every work session.
The specification is `docs/spec/Application-Intelligence-MCP-v1.0.md` (the
authoritative engineering specification, committed verbatim).

## Environment notes (sandbox)

See `docs/upstream/assessment.md#environment-constraints-observed-during-phase-00`.

* Rust 1.100.1 installed at `~/.rustup-local` (`PATH=~/.rustup-local/bin:$PATH`).
* Dependencies are offline: `vendor/` (git-ignored) from branch `vendor-deps`.
  To refresh: run the `vendor-deps` workflow, then
  `git fetch origin vendor-deps && git archive FETCH_HEAD vendor Cargo.lock | tar -x`.
* CI diagnostics: `gh api .../runs/<id>/jobs` annotations (logs host is blocked).
* REA (7.0.0) requires Node ^22.23.4; the sandbox has 22.22.3, so REA runs in CI
  and in any user environment with a supported Node, not in this sandbox.

## Phase status

| Phase | State | Evidence |
|---|---|---|
| 00 Upstream assessment | complete | `docs/upstream/assessment.md`, `upstream.lock.json`; CI verifies REA tool surface and evidence round-trip and Unwind parity |
| 01 Rust MCP foundation | complete | `src/mcp.rs`, 7 tools; `tests/mcp_protocol.rs` (5 tests over the real binary) |
| 02 Persistent knowledge foundation | complete | `src/model.rs`, `src/store.rs`, `src/ids.rs`; migrations, FTS5, dedup, evidence projection |
| 03 REA / Ghidra integration | complete | `src/integrations/rea.rs`; `fixtures/rea/evidence-bundle.json` is a genuine canonical bundle; `tests/upstream_contract.rs` |
| 04 Documentation research integration | complete | `ingest action=record_documentation`; documentation inventory + evidence, agent-side research tools |
| 05 Runtime and application mapping | complete | 20-domain model with G04 sufficiency; runtime inventory sources and tests |
| 06 Unwind completeness integration | complete | `src/integrations/unwind.rs`, `src/coverage.rs`; `tests/unwind_parity.rs` (3 tests) pins candidate and coverage arithmetic |
| 07 Master investigation skill | complete | `skills/application-investigation/` (SKILL.md + investigation, mapping, completeness references) |
| 08 Reconstruction Companion integration | complete | Requirements/contracts/tests/results model and gates G05/G06; upstream contract test pins the skill |
| 09 Build Package generation | complete | `src/export.rs`; deterministic package, checksums, `validate {package_dir}` |
| 10 Independent reconstruction and parity | not started | Requires a real target application and an independent agent; no benchmark target chosen yet |
| 11 Production hardening | in progress | Integrity checks (G07), workspace confinement, subprocess argument validation, SBOM/audit/deny in CI; adversarial review outstanding |

## Decisions taken (with reasons)

1. **Seven tools, one dispatch layer.** `project`, `ingest`, `search`, `inspect`,
   `gaps`, `validate`, `export` (§10.1). Each takes an `action` plus a flat
   parameter object. Rationale: exactly seven tools per the specification, one
   handler per tool, no per-action tool explosion.
2. **One `records` table.** Entities, claims, evidence, inventory, gaps,
   requirements, contracts, decisions, tasks, tests and results are logical record
   families (§8), stored uniformly with `kind`, `identity` (deterministic
   dedup key), `name`, `body` (typed JSON) and `project`-scoped uniqueness.
   Relationships live in `relationships(project, source, type, target)`.
   Rationale: eleven near-identical tables would duplicate every query, index and
   validation rule (Boring Engineering Step 4).
3. **Evidence is stored twice, deliberately.** Upstream evidence records keep
   their verbatim payload in `records.body` *and* their typed projection in
   `evidence`. The body is what makes re-import idempotent and audits possible;
   the projection is what makes queries cheap. The projection is derived, never
   independently written.
4. **Inventory identities are normalized source-scoped strings.** Each inventory
   item carries `(source, identity)` unique per project; `normalized_identity`
   folds case/separators for cross-source duplicate detection. Coverage is a
   query, not a cached number, so it cannot drift from the data.
5. **Gates are computed, never asserted by the agent.** `validate` recomputes the
   eight completion gates (§12.3) from the database on every call. There is no
   "mark ready" operation.
6. **Unwind adaptation**: methodology reuse plus `scan-manifest.json` import, not a
   fork (assessment §"Unwind").
7. **Companion**: upstream skill, invoked by our master skill; Rust supplies and
   validates its structured output records. No fork.
8. **Research providers** (Exa/Firecrawl/Context7) are agent-side MCP tools. The
   Rust core stores their results as evidence with `collection_method` metadata and
   never makes network calls of its own, so local-first and authorization
   boundaries hold.
9. **Workspace confinement** is enforced in one function used by every file
   operation (canonicalize + prefix check, symlink-resolved).

## Verification status (2026-12-02)

* Local: `cargo test --offline` → 55 passing (37 lib, 5 protocol, 5 acceptance
  gates, 3 Unwind parity, 5 upstream contract); `cargo fmt --check` clean;
  `cargo clippy --all-targets -D warnings` clean.
* CI run 46949261947: `vendor`, `quality`, `security` and `upstream` all success.
  The upstream job clones the pinned revisions, runs the contract tests, installs
  `rea-agents` 7.0.0, probes its MCP tool list, round-trips a canonical evidence
  bundle through `rea evidence-import`/`evidence-export`, and re-runs the Unwind
  coverage parity check against the pinned scanner.
* Adversarial audit found a real readines hole: an empty project passed G02, G04
  and G08 because every measurement was a ratio over zero. Fixed by measuring
  substance — G02 needs discovery to have enumerated capabilities, G04 needs a
  capability, G06 needs a mandatory requirement, G08 needs an executed test —
  and covered by `tests/acceptance_gates.rs` (AT-01..AT-05).
* Fixed along the way: the REA tool names we asserted did not exist (REA exposes
  `open_binary`/`inspect_analysis_view`/ADB and reconstruction tools, and exports
  bundles through its CLI); the evidence fixture used a placeholder id that real
  REA rejects, because evidence identity is derived from canonical semantic
  content.

## Open questions / blockers

* None blocking. Node-version mismatch for REA is environmental (see above): the
  sandbox runs Node 22.22.3 and REA requires ^22.23.4, so REA verification happens
  in CI. `verify-rea.sh` was exercised locally against the published package with
  the runtime check bypassed only in a throwaway shim, never in the repository.
* Phase 10 needs a benchmark target and an independent implementing agent. Until
  one is authorized, the package's verification path is exercised by tests.

## Next actions

1. Continue the adversarial review: the vacuous-project hole is closed and
   covered; next look at coverage arithmetic and export (draft packages must
   state their blocking gates) and at scope-exclusion approvals.
2. Benchmark ladder levels 1–6 (specification §14), starting with the smallest
   open-source application and ending with Adobe Acrobat Mobile.
3. AT-01..AT-20 acceptance-test traceability table in `docs/`.
4. Dependency and licence audit of the vendored set; SBOM publication on release.
