# Phase 00 — Upstream engineering assessment

Status: accepted baseline, 2026-12-02.

Every claim below was verified by inspecting a freshly cloned upstream repository at
the pinned revision. No statement here is derived from a repository description.

## Pinned revisions

| Component | Repository | Revision | Licence |
|---|---|---|---|
| REA | `morluto/rea` | `af01fb6abe7c1191e672c51a44771a5877df0e35` | MIT |
| REA Reconstruction Companion | `ShadowSwaps/REA-Reconstruction-Companion` | `9822c4fe5d2c9bd1b9483134378f91caa7ab521e` | see `LICENSE` (companion skill) |
| Unwind | `nearform/unwind` | `32f1c80ff39e80bc0ed68f7bff4c716ba588a3d7` | see `LICENSE` (nearform) |
| RMCP (official Rust MCP SDK) | `modelcontextprotocol/rust-sdk` | `181cb989bd7a146a06bced777a532757fecf12d1` | Apache-2.0 / MIT |
| Boring Engineering skill | `alvindemesadev/boring-engineering` | `34dae8cd569039f544c34f9553ff33a45a6ce70f` | MIT |

The machine-readable form of this table is `upstream.lock.json` in the repository root.

## REA — what is reusable

* Distributed as the npm package `rea-agents` (latest `7.0.0`), entries
  `rea` / `rea-agents`, Node engine `^22.23.4 || ^24.22.1 || >=26.12.1`.
* Provides an MCP server (`rea mcp`) plus a CLI. MCP registration is
  `{"mcpServers":{"rea":{"command":"npx","args":["-y","rea-agents@7.0.0","mcp"]}}}`
  (`mcp.json` at the pinned revision).
* Native analysis providers: Hopper, Ghidra, IDA, Kuna. Android/DEX analysis is a
  first-class provider (`jadx` appears in `rea doctor --provider jadx`).
* Evidence is a strict, versioned contract (`src/domain/evidence.ts`): each record
  has `evidence_id` (`ev_` + sha256), `evidence_format` (current revision 2),
  `subject`, `provider {id,name,version}`, `predicate_type`, `operation`,
  `parameters`, `normalized_result`, `confidence`
  (`observed|derived|inferred`), `authority`, `environment`, `limitations[]`,
  `locations[]`, `evidence_links[]`.
* Bundles (`src/domain/evidenceBundle.ts`) are
  `{evidence_format, artifacts[], providers[], environments[], scenarios[], captures[], unknowns[], records[]}`.
  CLI: `rea evidence-import <bundle>`, `rea evidence-export <in> <canonical-out>`,
  `rea compare <left> <right>`. Records are sorted by `evidence_id`; the format is
  canonical and deterministic.
* **Conclusion:** the Rust core must not re-implement analysis. It imports REA
  evidence bundles (`rea evidence-export` / `rea evidence-import`) and maps evidence
  fields onto the canonical model, preserving identifiers verbatim
  (`ext:<evidence_id>`).

## Reconstruction Companion — what is reusable

* Plain Markdown Agent Skill (`skills/rea-reconstruction-companion/SKILL.md` plus
  ~40 reference documents), no model SDK, no paid API requirement, no background
  service. Its method: capabilities → requirements → contracts → acceptance
  criteria, with observed / inferred / proposed kept separate.
* **Conclusion:** reuse as an *upstream skill* invoked by the master investigation
  skill. Do not copy or fork it. The Rust core supplies the structured
  `requirement` / `contract` / `decision` records the Companion's methodology
  produces, and validates traceability.

## Unwind — what is reusable, and the required adaptation

* Deterministic core (`packages/core`, TypeScript, tree-sitter) produces
  `scan-manifest.json`; `skills/scripts/verify-coverage.mjs` then computes
  coverage as **set arithmetic**: `manifest candidates − documented items`,
  reporting missing items with names and line numbers. Layer coverage report:
  `{layer, covered, total, coveragePct, matchedById, matchedByFuzzy, missing[], extra[]}`.
* The manifest is source-code specific (`files[]` with language, symbols,
  import map, rebuild layer). Compiled and runtime-derived items cannot be
  expressed in it.
* **Adaptation chosen (the smallest workable upstream extension, as the
  specification directs):** reuse Unwind's proven set-comparison methodology,
  not its source-specific schema. The Rust core owns a unified external
  inventory (`inventory_item`) keyed by a deterministic normalized identity, and
  applies the same arithmetic (`unaccounted = inventory − accounted`) per source
  and in aggregate. Unwind remains usable against available source code as one
  inventory source; its `scan-manifest.json` can be imported directly
  (`ingest action=import_unwind_inventory`), and its per-layer coverage JSON can
  be compared against our computation as an integration contract test.
* Reasons for not forking Unwind: (1) the manifest schema is file/symbol shaped
  and carries no notion of evidence, claims or gaps; (2) the coverage script is
  Node/TypeScript and lives inside a Claude Code plugin layout; (3) a fork would
  have to be pinned, patched and re-validated against every upstream release,
  which is strictly worse than reusing the methodology it documents.

## RMCP — verified server API (3.12.0)

* `#[tool_router]`, `#[tool(description = "...")]`, `#[tool_handler]` macros;
  handlers take `Parameters<T>` with `T: Deserialize + JsonSchema`.
* Structured results: `CallToolResult::structured(serde_json::Value)` /
  `structured_error(..)`; protocol errors: `ErrorData::invalid_params(msg, data)`.
* stdio transport: `rmcp::transport::stdio()` + `ServiceExt::serve`.
* `rust-version = 1.88`, edition 2024; the workspace pins `rmcp 3.12.0`.

## Ghidra and JADX

* Neither is redistributed here. Ghidra is a Java application; REA drives it
  through its `ghidra` provider and is the supported integration path (§7.2).
  JADX is REA's Android/DEX provider. The Rust core never invokes a decompiler
  directly: it consumes REA evidence, so Ghidra/JADX versions are captured as
  evidence metadata (`tool.version`) rather than hard-coded.
* `scripts/verify/ghidra-*` fixtures in REA confirm the provider path is
  exercised upstream against real Ghidra installs.

## Integration contract tests

`tests/upstream_contract.rs` and `.github/workflows/ci.yml` assert:

1. REA's evidence-bundle fixtures import without loss of evidence identity.
2. Unwind-style coverage arithmetic agrees with our computation on the same
   inventory (fixture manifest + expectations committed under `fixtures/`).
3. The MCP server answers `initialize` / `tools/list` with the seven tools and
   valid JSON Schema inputs (protocol conformance).
4. (CI, networked) REA MCP initialises and lists tools; `rea evidence-export`
   round-trips a bundle; `--provider ghidra` produces evidence for a compiled
   fixture binary when a JDK and Ghidra are available.

## Environment constraints observed during Phase 00

The development sandbox reaches GitHub (git smart-HTTP, API, Actions) and npm/PyPI,
but not crates.io, static.rust-lang.org, raw/objects/release-asset GitHub hosts, or
Actions artifacts. Consequences, recorded so later sessions do not rediscover them:

* The Rust toolchain is installed from the GitHub-hosted chunked toolchain archive
  (`kelexine/rust-toolchain`, verified against its published SHA-256).
* Crates are vendored by a CI job into the `vendor-deps` branch and materialised
  locally as `vendor/` (git-ignored). `.cargo/config.toml` declares the offline
  vendor source.
* Build/test/CI diagnostics are read through GitHub check-run annotations because
  the log download host is blocked.

These are sandbox limitations, not product requirements: the product itself is a
normal Cargo project that builds anywhere crates.io is reachable, and CI proves it.
