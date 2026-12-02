# Application Intelligence MCP

A local-first, Rust-based MCP toolkit that lets an existing AI agent investigate an
application end-to-end — documentation, binaries, runtime behaviour — and produce a
validated, portable **Build Package** that an independent coding agent can implement a
successor from.

```
"I want to build a successor to <application>."
        ↓
DISCOVER → INVESTIGATE → RECORD → RECONCILE → AUDIT COVERAGE → RESOLVE GAPS → SPECIFY → VALIDATE → EXPORT
        ↓
validated Build Package  →  independent coding agent  →  successor  →  parity verification
```

The guiding principle is maximum investigation depth with minimum architectural
complexity. The platform does not replace the tools that already do the hard work; it is the
connective engineering layer and the permanent memory.

## What it is

| Component | Role |
|---|---|
| **This repository** (Rust, `rmcp`) | Seven MCP tools, SQLite knowledge store, deterministic coverage, computed completion gates, Build Package export |
| [REA](https://github.com/morluto/rea) | Reverse engineering: Ghidra, JADX, evidence bundles |
| [REA Reconstruction Companion](https://github.com/ShadowSwaps/REA-Reconstruction-Companion) | Requirements, contracts and reconstruction methodology |
| [Unwind](https://github.com/nearform/unwind) | Deterministic inventory and coverage methodology |
| [Mobile MCP](https://github.com/mobile-next/mobile-mcp), [Maestro](https://github.com/mobile-dev-inc/maestro), [Playwright](https://github.com/microsoft/playwright) | Runtime exploration and reproducible verification |
| Exa, Firecrawl, Context7 | Documentation and technical research |
| `skills/application-investigation` | The master investigation skill |

It is **not** another AI runtime, decompiler, web search engine or orchestration platform.

## Quick start

```bash
cargo build --release
./target/release/application-intelligence-mcp --workspace ~/investigations
```

Register both servers with your agent (Claude Code, Codex, or any MCP client):

```json
{
  "mcpServers": {
    "application-intelligence": {
      "command": "/absolute/path/to/application-intelligence-mcp",
      "args": ["--workspace", "/absolute/path/to/investigations"]
    },
    "rea": { "command": "npx", "args": ["-y", "rea-agents@7.0.0", "mcp"] }
  }
}
```

Add `skills/application-investigation/` to your agent's skills directory, then give it an
instruction like *"I want to build a successor to Adobe Acrobat Mobile"*. The skill drives
discovery, investigation, recording, gap resolution, specification and export.

Full detail: [`docs/mcp-reference.md`](docs/mcp-reference.md) for the tool contracts,
[`skills/application-investigation/SKILL.md`](skills/application-investigation/SKILL.md) for
the method, [`docs/spec/Application-Intelligence-MCP-v1.0.md`](docs/spec/Application-Intelligence-MCP-v1.0.md)
for the authoritative specification.

## The seven tools

| Tool | Purpose |
|---|---|
| `project` | create, open, list, inspect, update investigations |
| `ingest` | record entities, claims, evidence, inventory, gaps, requirements, contracts, decisions, tasks, tests, results; import REA bundles and Unwind manifests |
| `search` | full-text and identifier retrieval |
| `inspect` | records, relationships, evidence, listings, catalogue |
| `gaps` | deterministically computed missing information |
| `validate` | integrity, coverage and readiness against gates G01–G08 |
| `export` | a checksummed, portable Build Package |

## The guarantee

* **Re-ingestion is a no-op**: identities are derived from content, so the same discovery
  never becomes two records.
* **Evidence is traceable**: every material claim and mandatory requirement is linked to
  supporting evidence, and evidence keeps its source, locator, hash, tool version,
  collection method, observation and limitations.
* **Coverage is measured, not asserted**: the accounting percentage is computed from the
  inventory; behavioural sufficiency (evidence, requirements, contracts, passing tests) is
  reported separately. There is no API to "mark ready".
* **The package is verifiable**: `checksums.json` covers every file, and
  `validate {package_dir}` re-computes it.

## Status

Implemented and tested: the Rust MCP core (seven tools, SQLite + FTS5, migrations,
content-addressed artifacts), REA and Unwind integrations, the twenty-domain information
model, deterministic coverage and gates, Build Package export with integrity verification,
the master investigation skill, and CI with upstream contract verification.

See [`docs/PROGRESS.md`](docs/PROGRESS.md) for the phase-by-phase ledger, decisions and
known limitations.

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test          # unit, protocol (real binary over stdio) and fixture tests
```

[`docs/development.md`](docs/development.md) covers offline dependency setup, upstream
verification scripts and CI. This is a normal Cargo project; the vendoring instructions only
exist for sandboxes without crates.io access.

## Licence

MIT. Upstream components keep their own licences; see `upstream.lock.json` and
`docs/upstream/assessment.md`.
