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

Every phase claims only what its evidence supports. The four levels are defined
in [acceptance-traceability.md](acceptance-traceability.md): **implemented**,
**tested**, **differentially verified**, **accepted**. `blocked` names work that
cannot proceed in this environment.

| Phase | State | Evidence |
|---|---|---|
| 00 Upstream assessment | differentially verified | `docs/upstream/assessment.md`, `upstream.lock.json`; CI runs the real REA CLI and Unwind parity check |
| 01 Rust MCP foundation | tested | `src/mcp.rs`; `tests/mcp_protocol.rs` drives the real binary |
| 02 Persistent knowledge foundation | tested | `src/model.rs`, `src/store.rs`; 37 → 44 lib tests including migrations, identity, verdicts |
| 03 REA / Ghidra integration | differentially verified | `src/integrations/rea.rs`; the `ev_` digest is recomputed and checked against vectors from `rea-agents` 7.0.0 itself |
| 04 Documentation research integration | tested | G01 regressions in `tests/readiness_gates.rs` |
| 05 Runtime and application mapping | tested | 20-domain model; `tests/readiness_gates.rs` |
| 06 Unwind completeness integration | tested | `tests/unwind_parity.rs`; arithmetic parity against the pinned scanner |
| 07 Master investigation skill | implemented | `skills/application-investigation/`; not executed by an agent here |
| 08 Reconstruction Companion integration | implemented | Model and gates exist; a real Companion run producing requirements has not been demonstrated |
| 09 Build Package generation | tested | `src/export.rs`; AT-13, AT-18, disclosure tests |
| 10 Independent reconstruction and parity | **prepared — blocked on authorisation** | `benchmark/level1/` provides the application, ground truth, evaluator, differential harness and four instruction sets; an authorised run is still required |
| 11 Production hardening | partly tested | Integrity, confinement, pinned dependencies, denies; resource budgets implemented and tested, benchmark executed and one bottleneck fixed; release-path execution outstanding |

## Verification status (2026-12-02)

* Local: `cargo test --offline` → 84 passing (44 lib, 22 `tests/acceptance_at.rs`,
  5 protocol, 5 readiness gates, 3 Unwind parity, 5 upstream contract), plus 14
  Python tests for the vendor verifier and the pinned security-tool installer.
* `cargo fmt --check` and `cargo clippy --all-targets` are clean.
* CI runs the complete suite and every security step fails closed.

## Audit remediation ledger

The independent audit's findings and what actually changed. "Tested" means a test
fails if the behaviour is removed; "differentially verified" means it was checked
against the real upstream implementation.

| Finding | Change | Level |
|---|---|---|
| CI suppressed failures and ran named targets only | `ci.yml` fails closed, runs `--all-targets`, SBOM is mandatory | tested by CI itself |
| Readiness could be reached with an empty project; three-capability floor was arbitrary | The cap floor is gone; G01/G02/G04/G05/G06/G08 test substance; `an_empty_project_is_never_ready` | tested |
| Test status could be set to `passed` by hand | Test status is rejected; verification comes from a validated result record and a derived `verdicts` row | tested (AT-16) |
| Identity depended on mutable display names | Identity is derived from body content; `rename` keeps the identifier | tested (AT-04) |
| Exclusions and inaccessibility were self-approved | `scope_approval` records approver and rationale; unapproved exclusions fail G08 | tested |
| Coverage reported 100% over empty denominators | `percent` returns 0; the six §12.2 metrics are reported separately with denominators | tested |
| Export omitted relationships and task ordering | `knowledge.jsonl` carries relationships and reverse links; tasks are topologically ordered with cycle rejection | tested |
| Package verification trusted manifest paths | Every path is confined and symlink-resolved; mandatory files enforced; unlisted files rejected | tested (AT-13) |
| REA evidence ids were trusted, not recomputed | RFC 8785 canonical JSON plus REA's own semantic projection; mismatch rejects the record | differentially verified |
| Artifacts were exported without a disclosure decision | Per-artifact disclose/withhold decision required; withheld hashes listed | tested |
| Vendored crates were unpinned and unverified | `vendor.lock.json` plus `verify-vendor.py` on every build; ten adversarial tests | tested |
| Security tooling was unpinned and broke the job | Pinned release binaries by pinned SHA-256 | tested |
| Traceability was asserted, not evidenced | `docs/acceptance-traceability.md`; a test enforces every cited test exists | tested |
| AT labels were used for readiness gates that were not the AT | Gates renamed honestly; AT-01..AT-20 implemented 1:1 in `tests/acceptance_at.rs` | tested |

Still open, stated plainly: AT-19 and AT-20, Phase 10, P11 resource limits and
benchmarks, and a real Companion run. None of these can be closed from inside
this repository without an independent agent and the authorised benchmark.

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

* **AT-19, AT-20 and Phase 10 are prepared, not passed.** The benchmark
  application, withheld ground truth, evaluator, differential harness and four
  instruction sets now exist at `benchmark/level1/` and are tested. What remains
  is an authorised run with a real agent. Fixture-based protocol tests are not
  parity evidence, and no agent may certify its own package.
* **P11-05, P11-10 and P11-11 are done.** Resource budgets are implemented,
  configurable and tested; the benchmark harness ran at 2000 and 5000 records and
  found a superlinear incoming-traversal cost caused by a missing covering index;
  the fix is measured at roughly 11× on that path. Ingest and export remain
  superlinear and are documented rather than hidden.
* **Release-path execution is outstanding.** The release workflow was skipped, so
  packaging, SBOM generation, signing prerequisites and upload have been tested as
  workflow definitions but not executed.
* **Companion has not been demonstrated end to end** on a real application; the
  record model and gates exist and are tested, the producing run is not.
* REA requires Node ^22.23.4; this sandbox has 22.22.3, so REA runs in CI rather
  than here. The local digest cross-check used REA's own `canonicalDigest.js`
  directly, which needs no supported runtime.

## Next actions

Done in this session: the audit remediation ledger above, including coverage
arithmetic, export completeness, disclosure decisions, dependency pinning and the
AT-01..AT-20 traceability matrix.

Remaining, in order of what unblocks the most:

1. **Authorise a Level 1 run** (P10-01 / AT-19 / AT-20). The benchmark
   application, ground truth, evaluator and differential harness now exist at
   `benchmark/level1/`. What is missing is authorisation to hand the binary to an
   agent with the source withheld, and a recorded result.
2. **Run the package against an independent agent** (AT-19), with the original
   source withheld, and record what the agent actually built.
3. **Demonstrate a real Companion run** producing requirements and contracts for
   that application (P08).
4. **Execute the release path** without publishing an unauthorised release:
   compile for each target platform, build archives, verify contents and hashes,
   generate the SBOM, confirm signing prerequisites, and exercise the failure
   paths. Workflow-definition tests are not release execution.
5. **Prepare the remaining upstream integrations** (REA/Ghidra, Companion) to the
   same standard as Unwind: harnesses and interface tests even where live access
   is absent.
