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
| 00 Upstream assessment | complete | `docs/upstream/assessment.md`, `upstream.lock.json` |
| 01 Rust MCP foundation | in progress | |
| 02 Persistent knowledge foundation | pending | |
| 03 REA / Ghidra integration | pending | |
| 04 Documentation research integration | pending | |
| 05 Runtime and application mapping | pending | |
| 06 Unwind completeness integration | pending | |
| 07 Master investigation skill | pending | |
| 08 Reconstruction Companion integration | pending | |
| 09 Build Package generation | pending | |
| 10 Independent reconstruction and parity | pending | |
| 11 Production hardening | pending | |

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

## Open questions / blockers

* None blocking. Node-version mismatch for REA is environmental (see above).
