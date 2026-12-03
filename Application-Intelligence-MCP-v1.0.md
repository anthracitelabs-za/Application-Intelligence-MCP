# Application Intelligence MCP

**Final Engineering Specification & Build Implementation Plan — v1.0**

The final design is a local-first, Rust-based MCP toolkit that enables an existing AI agent to investigate, map, understand and independently reconstruct an entire application.

It combines established reverse-engineering projects with documentation research, runtime exploration, persistent application intelligence and deterministic completeness validation.

The guiding principle is **maximum investigation depth with minimum architectural complexity**.

---

# PART I — FINAL ENGINEERING SPECIFICATION

## 1. Product objective

The user should be able to give a compatible AI agent a simple instruction:

> I want to build a successor to Adobe Acrobat Mobile.

The system should guide the agent through the complete investigation, establish how the reference application functions, catalogue its technical and functional characteristics, identify missing information and produce an implementation-ready Build Package.

A separate coding agent should then be able to construct the successor using that package.

```mermaid
flowchart TD
 A["User identifies application"] --> B["Research and discovery"]
 B --> C["Technical and runtime investigation"]
 C --> D["Persistent application intelligence"]
 D --> E["Completeness validation"]
 E --> F{"Information missing?"}
 F -->|Yes| C
 F -->|No| G["Reconstruction specification"]
 G --> H["Validated Build Package"]
 H --> I["Independent coding agent"]
 I --> J["Successor application"]
 J --> K["Functional parity verification"]
```

The reference application is the original software being investigated. The successor is the independently developed target application.

The system must pursue complete functional equivalence while preserving the distinction between the original implementation and the successor's engineering decisions.

## 2. Non-negotiable requirements

| ID | Requirement |
|---|---|
| FR-01 | Local-first execution |
| FR-02 | Rust-based core implementation |
| FR-03 | MCP-first agent interaction |
| FR-04 | No agent-facing CLI dependency |
| FR-05 | Reuse the three foundational GitHub projects |
| FR-06 | Mandatory Ghidra integration for applicable binaries |
| FR-07 | Comprehensive application documentation research |
| FR-08 | Static and dynamic investigation |
| FR-09 | Recursive application mapping |
| FR-10 | Persistent, structured application intelligence |
| FR-11 | Evidence-backed technical and functional findings |
| FR-12 | Deterministic deduplication and coverage validation |
| FR-13 | Incremental and resumable investigations |
| FR-14 | Independent reconstruction specifications |
| FR-15 | Portable, model-independent Build Packages |
| FR-16 | Independent functional parity verification |
| FR-17 | Platform and programming language independence at the information-model level |
| FR-18 | Authorized investigation and isolated execution |
| FR-19 | Explicit reporting of unknowns, limitations and blockers |
| FR-20 | Boring Engineering methodology |

The system must not reduce investigation scope merely to achieve an apparently successful completeness score.

## 3. Foundational repositories

These three projects form the baseline. We build around them rather than replace them.

| Repository | Responsibility | Integration |
|---|---|---|
| [REA](https://github.com/morluto/rea) | Reverse engineering, technical investigation and evidence collection | Existing MCP |
| [REA Reconstruction Companion](https://github.com/ShadowSwaps/REA-Reconstruction-Companion) | Behavioural contracts, requirements and reconstruction methodology | Existing Agent Skill |
| [Unwind](https://github.com/nearform/unwind) | Deterministic inventories, gap detection and reconstruction coverage | Existing scripts and skills, with external inventory support |

REA provides the underlying investigation capabilities. The Companion interprets the collected evidence into reconstruction specifications. Unwind checks whether known application elements have been sufficiently accounted for.

The Rust MCP connects the resulting information and enforces consistent storage, validation and handoff.

Unwind's source-oriented inventory is the main upstream integration challenge. Its completeness methodology is valuable, but it must support evidence derived from compiled applications and runtime observations rather than source code alone.

## 4. Final system architecture

```mermaid
flowchart TD
 A["AI Agent: Codex / Claude Code"] <--> S["Master Investigation Skill"]
 S <--> M["Local Rust MCP"]
 S --> R["REA MCP"]
 S --> W["Research Tools"]
 S --> D["Mobile MCP"]
 R --> G["Ghidra / JADX"]
 G --> M
 W --> M
 D --> M
 M <--> K[("SQLite Knowledge Store")]
 M <--> F["Local Evidence Files"]
 M --> U["Unwind Coverage Integration"]
 U --> M
 M --> C["Reconstruction Companion"]
 C --> M
 M --> B["Build Package"]
 B --> I["Independent Implementation Agent"]
 I --> T["Successor Application"]
 T --> V["Differential Tests"]
 V --> M
```

In simple terms:

| Component | Analogy |
|---|---|
| AI agent | Engineer |
| REA and Ghidra | Microscope |
| Research tools | Reference library |
| Mobile MCP | Application operator |
| SQLite | Permanent memory |
| Unwind | Completeness inspector |
| Reconstruction Companion | Engineering specification writer |
| Rust MCP | Laboratory management and quality-control system |
| Build Package | Complete engineering blueprint |

We do not build another AI runtime, decompiler, web search engine or distributed orchestration platform.

## 5. Final technology stack

### Core implementation

| Technology | Responsibility |
|---|---|
| Rust | All new core platform code |
| [RMCP](https://github.com/modelcontextprotocol/rust-sdk) | Official Rust MCP SDK |
| Tokio | Asynchronous I/O |
| Serde | JSON serialization and deserialization |
| Schemars | JSON Schema generation |
| Rusqlite | SQLite integration |
| SQLite FTS5 | Full-text knowledge retrieval |
| SHA-256 | Artifact identification and integrity |
| Tracing | Structured diagnostics |
| Thiserror | Typed error handling |

The official Rust MCP SDK provides the protocol implementation, so custom JSON-RPC or MCP infrastructure is unnecessary.

### Investigation and research

| Technology | Responsibility |
|---|---|
| REA | Primary investigation toolkit |
| [Ghidra](https://github.com/NationalSecurityAgency/ghidra) | Native binary analysis |
| [JADX](https://github.com/skylot/jadx) | Android DEX analysis |
| Unwind / Tree-sitter | Accessible source-code investigation |
| [Mobile MCP](https://github.com/mobile-next/mobile-mcp) | Mobile runtime exploration |
| [Exa](https://github.com/exa-labs/exa-mcp-server) | Documentation discovery |
| [Firecrawl](https://github.com/firecrawl/firecrawl) | Documentation crawling and extraction |
| [Context7](https://github.com/upstash/context7) | Library and SDK research |
| [Maestro](https://github.com/mobile-dev-inc/maestro) | Repeatable mobile verification |
| [Playwright](https://github.com/microsoft/playwright) | Web investigation and testing |

Install platform-specific and research tools only when applicable. Existing upstream languages and runtimes remain unchanged.

### Data formats

| Format | Usage |
|---|---|
| SQLite | Authoritative structured knowledge |
| JSON | MCP messages, schemas and contracts |
| JSONL | Large inventories and portable exports |
| Markdown | Agent instructions and generated engineering documentation |
| Original file formats | Raw supporting evidence |

All core storage and execution remain local. External research APIs are optional and require authorized network access.

---

## 6. Complete application mapping

The investigation agent must map the reference application across 20 domains, regardless of its programming language, architecture or operating system.

These are investigation categories, not 20 independently implemented analysis engines.

| ID | Mapping domain | Information collected |
|---|---|---|
| MAP-01 | Application identity | Versions, builds, platforms, packaging and distribution |
| MAP-02 | Functional capabilities | Features, subfeatures, operations and use cases |
| MAP-03 | Behaviour | Business logic, calculations, rules and conditions |
| MAP-04 | User interface | Screens, layouts, menus, dialogs and controls |
| MAP-05 | User experience | Navigation, gestures, interactions and workflows |
| MAP-06 | Architecture | Components, modules, subsystems and services |
| MAP-07 | Implementation | Classes, functions, methods, symbols and execution paths |
| MAP-08 | Dependencies | Libraries, SDKs, frameworks, runtimes and versions |
| MAP-09 | Platform integration | Native OS APIs, system services and hardware interfaces |
| MAP-10 | Interfaces | Internal APIs, external APIs, events, protocols and IPC |
| MAP-11 | Data architecture | Data models, fields, schemas and relationships |
| MAP-12 | Persistence | Databases, files, caches, preferences and storage |
| MAP-13 | Processing | Algorithms, transformations, pipelines and engines |
| MAP-14 | Network and cloud | Remote services, synchronization and distributed processing |
| MAP-15 | Security and privacy | Authentication, authorization, encryption and permissions |
| MAP-16 | Configuration | Settings, defaults, feature flags and environments |
| MAP-17 | Commercial systems | Subscriptions, entitlements and availability restrictions |
| MAP-18 | Operational behaviour | Performance, resource usage, concurrency and recovery |
| MAP-19 | Compatibility | File formats, accessibility, localization and device support |
| MAP-20 | Verification | Expected behaviour, fixtures, edge cases and tests |

### 6.1 Recursive decomposition

Every discovered capability must be decomposed until sufficient implementation-level information is established.

For example, an illustrative PDF application investigation might produce:

```text
PDF Editing
├── Text Editing
│   ├── Text Selection
│   ├── Text Insertion
│   ├── Text Replacement
│   ├── Text Deletion
│   ├── Font Selection
│   ├── Font Substitution
│   ├── Font Embedding
│   ├── Text Positioning
│   └── Text Reflow
├── Image Editing
│   ├── Image Insertion
│   ├── Image Replacement
│   ├── Image Resizing
│   └── Image Rotation
└── Editing State
    ├── Undo
    ├── Redo
    ├── Save
    └── Recovery
```

The investigation does not stop when it discovers a feature name.

For each applicable operation, the agent establishes its inputs, outputs, behaviour, implementation mechanisms, dependencies, interfaces, state transitions, constraints, errors, persistence and verification requirements.

### 6.2 Connected application maps

All information must participate in a single interconnected knowledge model.

```mermaid
flowchart TD
 A["Capability"] --> B["Operation"]
 B --> C["Implementation Component"]
 C --> D["Function"]
 D --> E["Library"]
 D --> F["Native API"]
 B --> G["User Interface"]
 B --> H["Data Model"]
 B --> I["Behavioural Rule"]
 I --> J["Evidence"]
 B --> K["Reconstruction Requirement"]
 K --> L["Implementation Task"]
 K --> M["Acceptance Test"]
```

This allows the agent to retrieve everything associated with a particular capability without loading the entire application catalogue.

The 20 domains remain a coverage checklist. They should not produce separate, duplicated authoritative records.

---

## 7. Application investigation methodology

The system must combine multiple independent discovery methods.

| Investigation method | Primary source | Purpose |
|---|---|---|
| Documentation research | Official manuals, help pages and release notes | Discover documented functionality |
| Package analysis | Authorized application artifacts | Identify components and dependencies |
| Static analysis | REA, Ghidra and JADX | Establish accessible implementation details |
| Source analysis | Unwind and Tree-sitter | Analyze available source code |
| Runtime exploration | Mobile MCP and platform automation | Discover actual application behaviour |
| Controlled testing | Maestro and applicable test tools | Establish reproducible behavioural contracts |
| Technical research | Context7 and authoritative technical documentation | Understand dependencies, standards and implementation options |

### 7.1 Documentation research

The agent must investigate the application's available documentation, including official product documentation, user guides, release notes, support articles, developer documentation, dependency documentation, technical standards and relevant public research.

Exa assists with discovery. Firecrawl assists with comprehensive documentation extraction. Context7 assists with technical implementation research.

These providers are optional where the agent already has equivalent research capabilities.

### 7.2 Ghidra investigation

Ghidra is mandatory wherever applicable native binaries are accessible and authorized for analysis.

Through REA, the agent investigates relevant functions, symbols, imported libraries, exported interfaces, call relationships, native API usage, data structures and processing mechanisms.

Android DEX analysis should use JADX or an equivalent supported REA capability rather than incorrectly treating Ghidra as the only required decompiler.

### 7.3 Runtime investigation

The agent explores the reference application's reachable states.

For each discovered screen or operation, it records applicable controls, actions, navigation paths, preconditions, state transitions, observable side effects and resulting behaviour.

Runtime scenarios should cover normal operation, boundary conditions, errors, interruption recovery and applicable environment variations.

### 7.4 Evidence reconciliation

Findings must be cross-referenced rather than blindly accepted.

| Evidence | Permitted conclusion |
|---|---|
| Documentation describes a feature | The feature is documented |
| Binary contains a library | The library is present |
| Function references the library | The function references that library |
| Runtime execution demonstrates a feature | The feature behaves as observed under tested conditions |
| Several sources support the same claim | The claim has corroborating evidence |

Evidence that a library is present does not automatically prove which functionality it implements.

The system must preserve uncertainty rather than transform speculation into fact.

---

## 8. Canonical information model

The information architecture should remain compact.

| Record family | Responsibility |
|---|---|
| Entity | Anything independently identifiable |
| Relationship | Connection between records |
| Claim | A factual or inferred assertion |
| Evidence | Information supporting or contradicting a claim |
| Inventory | Independently discovered items requiring investigation |
| Gap | Missing information, contradiction or blocker |
| Requirement | Something the successor must implement |
| Contract | Required technical or behavioural specification |
| Decision | Approved successor implementation choice |
| Task | Actionable implementation work |
| Test | Verification procedure |
| Result | Actual observed verification outcome |

These represent logical record types, not necessarily individual Rust modules or database tables.

### 8.1 Illustrative capability record

```json
{
  "id": "CAP-000042",
  "kind": "capability",
  "name": "Compress PDF",
  "scope": {
    "platform": "android",
    "reference_build": "BUILD-001"
  },
  "relationships": [
    {
      "type": "implemented_by",
      "target": "CMP-000014"
    }
  ],
  "claim_refs": ["CLM-000182"],
  "investigation_status": "partial",
  "gap_refs": ["GAP-000027"]
}
```

The record is machine-readable, searchable and independently validated.

### 8.2 Evidence requirements

Every material finding must be traceable to its supporting evidence.

| Property | Purpose |
|---|---|
| Evidence identifier | Permanent reference |
| Source | Documentation, binary, source code or runtime observation |
| Source locator | URL, file, function, address or recording |
| Artifact hash | Content integrity |
| Reference version | Applicability |
| Collection method | Reproducibility |
| Tool version | Reproducibility |
| Observation | What was actually established |
| Limitations | What remains uncertain |

The evidence model should follow the principles of [W3C PROV](https://www.w3.org/TR/prov-dm/), without requiring an entire provenance framework.

### 8.3 Record relationships

Initial relationship types should include:

| Relationship | Meaning |
|---|---|
| `contains` | Composition |
| `implemented_by` | Implementation association |
| `depends_on` | Dependency |
| `invokes` | Interface or function invocation |
| `consumes` | Input |
| `produces` | Output |
| `reads_from` | Data retrieval |
| `writes_to` | Data persistence |
| `triggers` | Operation initiation |
| `transitions_to` | State transition |
| `restricted_by` | Behavioural restriction |
| `supported_by` | Evidence association |
| `derived_from` | Requirement derivation |
| `verified_by` | Test association |

Expand the relationship vocabulary only when real investigations demonstrate a missing relationship type.

---

## 9. Local persistence

Use one SQLite database per application investigation.

```text
projects/
└── adobe-acrobat-mobile/
    ├── project.json
    ├── intelligence.sqlite
    ├── artifacts/
    ├── upstream/
    └── build-package/
```

SQLite is the authoritative source of normalized application intelligence.

The artifact directory contains raw permitted evidence. The upstream directory preserves original REA, Ghidra and Unwind investigation outputs.

### Database requirements

| Requirement | Implementation |
|---|---|
| Permanent identifiers | Stable record IDs |
| Duplicate prevention | Unique constraints and normalized identities |
| Relationship integrity | Foreign keys |
| Atomic updates | Transactions |
| Knowledge retrieval | Indexed queries and FTS5 |
| Concurrency | WAL mode and controlled writes |
| Schema evolution | Versioned migrations |
| Artifact integrity | SHA-256 |
| Recovery | Incremental persistence and verified backups |

SQLite already supports these core storage mechanisms, including [full-text search](https://sqlite.org/fts5.html) and concurrent reading alongside writing in [WAL mode](https://sqlite.org/wal.html).

Do not introduce PostgreSQL, Neo4j, Redis, vector databases or object storage services without measured requirements.

---

## 10. MCP interface

The custom MCP server runs locally as a Rust executable using `stdio`.

The official [MCP transport specification](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) defines `stdio` as a standard transport using JSON-RPC messages.

### 10.1 Seven primary MCP tools

| Tool | Purpose |
|---|---|
| `project` | Create, open and inspect application investigations |
| `ingest` | Record discoveries, evidence, specifications and test results |
| `search` | Search application intelligence |
| `inspect` | Retrieve records, relationships and evidence |
| `gaps` | Retrieve missing or insufficient investigation information |
| `validate` | Check integrity, coverage and reconstruction readiness |
| `export` | Generate a validated Build Package |

The tools must use clearly defined input schemas and structured outputs.

They should support bounded responses, pagination and stable identifiers so agents can retrieve precisely the information they need.

### 10.2 Integration strategy

```mermaid
flowchart LR
 A["AI Agent"] <--> B["Application Intelligence MCP"]
 A <--> C["REA MCP"]
 A <--> D["Mobile MCP"]
 A <--> E["Research MCPs"]
 B --> F["SQLite"]
 B --> G["Unwind Integration"]
 C --> H["Ghidra"]
```

The agent uses existing MCP tools directly where possible.

The Rust application should not duplicate every upstream MCP operation. Where a CLI-only upstream tool is required, Rust may invoke its documented commands internally and convert the results into structured information.

### 10.3 Session recovery

Investigation progress must not depend on the agent's conversation history.

When a new session begins, the agent retrieves the project, previous discoveries, unresolved gaps and current readiness state.

There is no requirement for a custom background agent runtime. Local work is checkpointed and can resume when the agent reconnects.

---

## 11. Agent Skills

The platform introduces only one new master skill.

```text
skills/
└── application-investigation/
    ├── SKILL.md
    └── references/
        ├── investigation.md
        ├── mapping.md
        └── completeness.md
```

The master skill coordinates the upstream skills.

| Skill | Responsibility |
|---|---|
| REA | Technical investigation |
| REA Reconstruction Companion | Reconstruction methodology |
| Unwind | Coverage and gap resolution |
| Research skills | Documentation and technical research |
| Boring Engineering | Engineering governance |
| Application Investigation | Complete workflow coordination |

The master skill follows this operating cycle:

```text
DISCOVER
    ↓
INVESTIGATE
    ↓
RECORD
    ↓
RECONCILE
    ↓
AUDIT COVERAGE
    ↓
RESOLVE GAPS
    ↓
SPECIFY
    ↓
VALIDATE
    ↓
EXPORT
```

Skills govern reasoning and methodology. Rust governs enforceable data integrity and validation.

---

## 12. Completeness and the 100/100 objective

The system must never rely on the agent declaring that its investigation is complete.

Instead, extend Unwind's deterministic inventory comparison methodology.

Unwind already calculates missing documentation by comparing its source inventory with documented entries. It also distinguishes structural reconstruction coverage from demonstrated behavioural equivalence.

### 12.1 Unified discovery inventory

```text
Discovered Application Inventory

    Documentation Inventory
  + Binary Inventory
  + Package Inventory
  + Runtime Inventory
  + Dependency Inventory
  + Interface Inventory
  + Available Source Inventory

  - Confirmed Duplicates
```

Every discovered item must be investigated, accounted for or explicitly recorded as inaccessible.

### 12.2 Coverage measurements

| Metric | Target |
|---|---:|
| Known inventory accounted for | 100% |
| Required capabilities sufficiently investigated | 100% |
| Required capabilities specified | 100% |
| Mandatory requirements linked to evidence | 100% |
| Mandatory requirements covered by tests | 100% |
| Mandatory acceptance tests passed | 100% |

These measurements must remain separate.

For a given inventory revision:

$$
\text{Coverage}=\frac{\text{Items satisfying the applicable criteria}}{\text{Total applicable inventory items}}\times100
$$

Excluded, blocked and inaccessible items must be reported separately. Exclusions require an approved scope decision rather than unilateral agent action.

### 12.3 Completion gates

| Gate | Pass condition |
|---|---|
| G01 — Discovery | Applicable discovery methods have been completed |
| G02 — Investigation | Known mandatory elements are sufficiently investigated |
| G03 — Evidence | Material claims have supporting evidence |
| G04 — Specification | Mandatory capabilities have implementation-ready requirements |
| G05 — Contracts | Required behaviour, interfaces and data contracts exist |
| G06 — Verification readiness | Mandatory requirements have measurable acceptance criteria |
| G07 — Integrity | Identifiers, schemas, relationships and artifacts validate |
| G08 — Independent audit | No unresolved mandatory reconstruction blockers |

Only after all applicable gates pass may the system mark a Build Package as ready.

A final release requires actual successful implementation and verification, not just a completed specification.

**100% coverage of an established inventory is measurable. Absolute discovery of all hidden functionality inside a proprietary application cannot be guaranteed.** The platform must preserve this distinction.

---

## 13. Reconstruction Build Package

The final investigation output must be portable and independently usable.

```text
build-package/
├── AGENTS.md
├── manifest.json
├── MASTER.md
├── knowledge.jsonl
├── requirements.jsonl
├── architecture.md
├── tasks.jsonl
├── contracts/
├── tests/
├── fixtures/
├── evidence/
├── coverage.json
└── checksums.json
```

| Artifact | Purpose |
|---|---|
| `AGENTS.md` | Receiving agent instructions |
| `manifest.json` | Scope, entry points and version information |
| `MASTER.md` | Generated hierarchical application catalogue |
| `knowledge.jsonl` | Structured application intelligence |
| `requirements.jsonl` | Mandatory successor functionality |
| `architecture.md` | Approved target architecture and decisions |
| `tasks.jsonl` | Dependency-ordered implementation work |
| `contracts/` | Behavioural, interface and data specifications |
| `tests/` | Acceptance and differential tests |
| `fixtures/` | Reproducible test inputs and permitted expected outputs |
| `evidence/` | Authorized supporting material |
| `coverage.json` | Coverage, limitations and readiness |
| `checksums.json` | Package integrity |

Where applicable, reuse existing standards such as OpenAPI, AsyncAPI, JSON Schema, CycloneDX, SPDX and Gherkin.

Do not create proprietary equivalents of established engineering specifications.

The Build Package must distinguish the original application's implementation from approved successor implementation decisions.

---

## 14. Functional parity verification

The receiving coding agent constructs the successor using the Build Package.

Independent verification then compares required behaviours.

```mermaid
flowchart TD
 A["Identical test inputs"] --> B["Reference application"]
 A --> C["Successor application"]
 B --> D["Reference results"]
 C --> E["Successor results"]
 D --> F["Differential comparison"]
 E --> F
 F --> G{"Equivalent behaviour?"}
 G -->|No| H["Implementation correction"]
 H --> C
 G -->|Yes| I["Verified requirement"]
```

For a document application such as Acrobat Mobile, verification should include:

| Verification domain | What gets compared |
|---|---|
| Functionality | Required operations |
| Behaviour | Business rules and state transitions |
| Documents | Generated file contents and interoperability |
| Rendering | Visual output within defined tolerances |
| Persistence | Saving, reopening and recovery |
| Errors | Invalid inputs and failure behaviour |
| Performance | Execution time and resource requirements |
| Compatibility | Supported formats, devices and environments |
| Security | Required security and privacy properties |

Structural equivalence is useful, but actual behavioural tests remain necessary.

---

## 15. Security and reliability

The system processes untrusted binaries, recovered code, documentation and generated content.

Security controls must therefore be enforced programmatically.

| Risk | Mandatory control |
|---|---|
| Malicious application | Isolated execution environment |
| Prompt injection | Treat discovered content as untrusted data |
| Unauthorized analysis | Explicit authorization boundaries |
| Path traversal | Workspace-confined file access |
| Malicious archives | Validated extraction and resource limits |
| Command injection | Validated subprocess arguments |
| Data leakage | Controlled network access and evidence disclosure |
| Credential exposure | Secret isolation and redaction |
| Evidence modification | Content hashing and integrity checks |
| Duplicate records | Database constraints |
| Interrupted investigation | Transactional checkpoints |
| Invalid exports | Deterministic validation |
| Dependency compromise | Pinned versions and dependency auditing |

These controls align with the security concerns identified by the [OWASP GenAI Security Project](https://genai.owasp.org/).

Local execution does not necessarily mean offline operation or complete privacy when a cloud-based AI model is used.

---

# PART II — BUILD IMPLEMENTATION PLAN

The following is the actual engineering roadmap for constructing the Application Intelligence MCP itself.

Each phase must produce a working deliverable and pass its acceptance criteria before progressing.

## 16. Repository structure

```text
application-intelligence-mcp/
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── AGENTS.md
├── README.md
├── upstream.lock.json
│
├── src/
│   ├── main.rs
│   ├── mcp.rs
│   ├── model.rs
│   ├── store.rs
│   ├── ingest.rs
│   ├── coverage.rs
│   ├── validate.rs
│   ├── export.rs
│   └── integrations/
│       ├── rea.rs
│       └── unwind.rs
│
├── skills/
│   └── application-investigation/
│       ├── SKILL.md
│       └── references/
│
├── migrations/
├── templates/
├── fixtures/
├── tests/
└── .github/
    └── workflows/
```

One Rust package initially. The proposed structure is a starting point, not a requirement to create every file before functionality exists.

---

## Phase 00 — Upstream engineering assessment

**Objective:** Establish exactly what can be reused.

| Task | Implementation |
|---|---|
| P00-01 | Acquire and pin REA |
| P00-02 | Acquire and pin Reconstruction Companion |
| P00-03 | Acquire and pin Unwind |
| P00-04 | Install and configure Ghidra |
| P00-05 | Inspect upstream implementation and licensing |
| P00-06 | Inventory existing MCP tools and schemas |
| P00-07 | Inspect REA evidence export formats |
| P00-08 | Inspect Unwind inventory and coverage contracts |
| P00-09 | Evaluate Companion skill output formats |
| P00-10 | Establish integration contract tests |

**Deliverable:** A verified upstream compatibility baseline.

**Acceptance criteria:** All three projects operate individually, REA successfully uses Ghidra, evidence can be exported, and Unwind's required adaptation has been identified at source-code level.

This phase must happen before finalizing the database schema.

---

## Phase 01 — Rust MCP foundation

**Objective:** Establish reliable agent communication.

| Task | Implementation |
|---|---|
| P01-01 | Initialize Rust project |
| P01-02 | Integrate RMCP |
| P01-03 | Implement local `stdio` transport |
| P01-04 | Define typed tool parameters |
| P01-05 | Implement structured responses |
| P01-06 | Implement structured errors |
| P01-07 | Implement workspace path restrictions |
| P01-08 | Test compatible AI agent clients |

Use MCP Inspector or equivalent protocol testing tools during development.

**Deliverable:** A locally executable Rust MCP server.

**Acceptance criteria:** An AI agent discovers and invokes its tools without manually constructing terminal commands. Invalid inputs produce actionable errors.

---

## Phase 02 — Persistent knowledge foundation

**Objective:** Build the application's permanent memory.

| Task | Implementation |
|---|---|
| P02-01 | Define canonical Rust record types |
| P02-02 | Implement SQLite schema |
| P02-03 | Implement migrations |
| P02-04 | Implement project management |
| P02-05 | Implement permanent identifiers |
| P02-06 | Implement evidence registration |
| P02-07 | Implement artifact hashing |
| P02-08 | Implement duplicate prevention |
| P02-09 | Implement relationships |
| P02-10 | Implement FTS5 |
| P02-11 | Implement `project`, `ingest`, `search` and `inspect` |
| P02-12 | Test restart and recovery |

**Deliverable:** Persistent, searchable application intelligence.

**Acceptance criteria:** Repeated ingestion does not create duplicate authoritative records. Findings remain available after restart. Every evidence reference can be resolved.

---

## Phase 03 — REA and Ghidra integration

**Objective:** Import technical application intelligence.

| Task | Implementation |
|---|---|
| P03-01 | Establish REA MCP integration |
| P03-02 | Validate Ghidra configuration |
| P03-03 | Import REA evidence bundles |
| P03-04 | Import native binary inventories |
| P03-05 | Record functions and symbols |
| P03-06 | Record dependencies and interfaces |
| P03-07 | Record component relationships |
| P03-08 | Preserve upstream analysis outputs |
| P03-09 | Record applicable tool and artifact versions |
| P03-10 | Evaluate existing analysis caching |

Do not rebuild functionality already provided by REA.

**Deliverable:** Evidence-backed binary analysis connected to the knowledge database.

**Acceptance criteria:** An agent can investigate an authorized compiled application with Ghidra, record the results and retrieve relevant technical findings through MCP.

---

## Phase 04 — Documentation research integration

**Objective:** Investigate applications through authoritative published information.

| Task | Implementation |
|---|---|
| P04-01 | Integrate existing agent research tools |
| P04-02 | Evaluate Exa for documentation discovery |
| P04-03 | Evaluate Firecrawl for documentation inventories |
| P04-04 | Integrate Context7 for technical research |
| P04-05 | Record documentation artifacts |
| P04-06 | Record source locations and versions |
| P04-07 | Extract structured capability inventories |
| P04-08 | Link research claims to evidence |
| P04-09 | Detect contradictory claims |
| P04-10 | Create investigation gaps from undocumented or unverified findings |

**Deliverable:** Persistent documentation-derived application intelligence.

**Acceptance criteria:** The agent discovers official documentation, records its findings and identifies documented capabilities that require technical or runtime investigation.

---

## Phase 05 — Runtime and application mapping

**Objective:** Map actual application behaviour.

| Task | Implementation |
|---|---|
| P05-01 | Integrate Mobile MCP |
| P05-02 | Establish authorized test environments |
| P05-03 | Record screens and controls |
| P05-04 | Record navigation relationships |
| P05-05 | Record application states |
| P05-06 | Record interactions and transitions |
| P05-07 | Record behavioural observations |
| P05-08 | Generate replayable Maestro workflows |
| P05-09 | Reconcile runtime and documentation findings |
| P05-10 | Establish recursive decomposition across all 20 mapping domains |

**Deliverable:** A connected functional, behavioural and technical application map.

**Acceptance criteria:** The agent can follow application workflows, preserve their observed results and relate runtime capabilities to documentation and technical evidence.

---

## Phase 06 — Unwind completeness integration

**Objective:** Make investigation coverage measurable.

This is the most important custom integration phase.

| Task | Implementation |
|---|---|
| P06-01 | Define the external inventory format |
| P06-02 | Adapt Unwind to consume external inventories |
| P06-03 | Import source inventories |
| P06-04 | Import binary inventories |
| P06-05 | Import documentation inventories |
| P06-06 | Import runtime inventories |
| P06-07 | Normalize identities and reconcile duplicates |
| P06-08 | Establish deterministic coverage calculations |
| P06-09 | Generate missing-information reports |
| P06-10 | Implement the `gaps` tool |
| P06-11 | Implement coverage validation |
| P06-12 | Test deliberately incomplete investigations |

The first implementation should use the smallest workable upstream extension. If Unwind's existing implementation cannot consume external inventories cleanly, reuse its proven set-comparison methodology without forcing proprietary application findings into its source-specific schema.

**Deliverable:** A deterministic multi-source coverage engine.

**Acceptance criteria:** Removing a known feature, contract, evidence association or mandatory test from a test catalogue produces a corresponding validation failure.

---

## Phase 07 — Master Investigation Skill

**Objective:** Enable the complete investigation through one natural-language instruction.

| Task | Implementation |
|---|---|
| P07-01 | Define investigation lifecycle |
| P07-02 | Define tool-selection rules |
| P07-03 | Define recursive discovery methodology |
| P07-04 | Define documentation research methodology |
| P07-05 | Define evidence reconciliation rules |
| P07-06 | Define gap-resolution workflow |
| P07-07 | Define investigation termination conditions |
| P07-08 | Define session recovery instructions |
| P07-09 | Define authorization and spending boundaries |
| P07-10 | Test single-instruction investigation |

**Deliverable:** `application-investigation/SKILL.md`.

**Acceptance criteria:** An agent receiving an application name can coordinate research, REA, Ghidra, runtime investigation and persistent recording without requiring the user to provide a feature-by-feature checklist.

---

## Phase 08 — Reconstruction Companion integration

**Objective:** Transform application intelligence into an implementation specification.

| Task | Implementation |
|---|---|
| P08-01 | Integrate existing Companion skill |
| P08-02 | Define full-application reconstruction mode |
| P08-03 | Generate capability requirements |
| P08-04 | Generate behavioural contracts |
| P08-05 | Generate interface contracts |
| P08-06 | Generate data contracts |
| P08-07 | Record target architecture decisions |
| P08-08 | Generate dependency-ordered implementation tasks |
| P08-09 | Generate acceptance criteria |
| P08-10 | Validate requirement-to-evidence traceability |

**Deliverable:** Structured, implementation-ready reconstruction specifications.

**Acceptance criteria:** Every mandatory capability has an actionable requirement, applicable contracts and measurable acceptance criteria.

The Companion's upstream restrictions on additional paid operations must be respected unless an explicitly maintained derivative with an authorized spending policy is introduced.

---

## Phase 09 — Build Package generation

**Objective:** Make application intelligence portable.

| Task | Implementation |
|---|---|
| P09-01 | Implement package manifest |
| P09-02 | Implement JSONL exports |
| P09-03 | Generate hierarchical Markdown catalogue |
| P09-04 | Generate receiving-agent instructions |
| P09-05 | Export contracts |
| P09-06 | Export acceptance tests and fixtures |
| P09-07 | Export permitted evidence |
| P09-08 | Generate coverage reports |
| P09-09 | Generate package checksums |
| P09-10 | Implement `validate` and `export` |

**Deliverable:** A validated, independently consumable Build Package.

**Acceptance criteria:** A new AI agent can establish the implementation scope, required behaviour, architecture, work order and verification requirements using only the exported package.

---

## Phase 10 — Independent reconstruction and parity

**Objective:** Prove the platform produces useful engineering specifications.

| Task | Implementation |
|---|---|
| P10-01 | Select a reference benchmark application |
| P10-02 | Conduct a complete investigation |
| P10-03 | Export the Build Package |
| P10-04 | Start an independent coding-agent session |
| P10-05 | Reconstruct the application |
| P10-06 | Execute acceptance tests |
| P10-07 | Execute differential tests |
| P10-08 | Record actual verification results |
| P10-09 | Classify investigation versus implementation failures |
| P10-10 | Correct the framework where specifications were insufficient |

**Deliverable:** A demonstrably reconstructed application and parity report.

**Acceptance criteria:** All mandatory requirements within the approved benchmark scope pass independent verification.

---

## Phase 11 — Production hardening

**Objective:** Establish reliable and secure local operation.

| Task | Implementation |
|---|---|
| P11-01 | Validate authorization boundaries |
| P11-02 | Test prompt-injection resistance |
| P11-03 | Test malformed evidence imports |
| P11-04 | Test malicious file paths and archives |
| P11-05 | Enforce resource limits |
| P11-06 | Test cancellation and interruption recovery |
| P11-07 | Test database backup and restoration |
| P11-08 | Test export tampering detection |
| P11-09 | Audit dependencies |
| P11-10 | Benchmark large investigations |
| P11-11 | Optimize demonstrated bottlenecks |
| P11-12 | Perform final Boring Engineering review |

**Deliverable:** Hardened release candidate.

Security controls should be implemented from the first relevant phase; this final phase tests and strengthens them rather than introducing security for the first time.

---

# PART III — DEVOPS, QUALITY AND ACCEPTANCE

## 17. Development and CI/CD

| Responsibility | Technology |
|---|---|
| Version control | Git |
| Build system | Cargo |
| Formatting | `cargo fmt` |
| Static analysis | Clippy |
| Automated tests | Cargo test |
| Dependency vulnerabilities | cargo-audit |
| Dependency and license policies | cargo-deny |
| Property-based testing | proptest, where useful |
| Fuzz testing | cargo-fuzz for exposed parsers |
| CI/CD | GitHub Actions |
| Software composition inventory | Syft or equivalent |
| Release signing | Cosign or equivalent |
| Logging | Tracing |
| Upstream reproducibility | Pinned revisions and integration contract tests |

The CI pipeline should enforce:

```mermaid
flowchart TD
 A["Code change"] --> B["Formatting"]
 B --> C["Clippy"]
 C --> D["Unit tests"]
 D --> E["Integration tests"]
 E --> F["Security and dependency checks"]
 F --> G["MCP protocol tests"]
 G --> H["Reconstruction regression tests"]
 H --> I["Release build"]
 I --> J["Integrity and provenance artifacts"]
```

Release binaries should target Windows, Linux and macOS, subject to platform-specific upstream tool compatibility.

No Kubernetes, Terraform, hosted database or distributed service infrastructure is required.

---

## 18. Performance strategy

Rust is selected for predictable performance, memory safety and efficient resource handling.

However, the largest performance gains are likely to come from caching, efficient retrieval and avoiding repeated investigation.

| Workload | Optimization |
|---|---|
| Large binaries | Streaming file processing |
| Artifact hashing | Efficient buffered reads |
| Evidence ingestion | Transactional batch inserts |
| Duplicate detection | Indexed identities |
| Knowledge search | SQLite FTS5 |
| Relationship traversal | Indexed SQL queries |
| Large exports | Streaming JSONL serialization |
| Independent tool execution | Bounded asynchronous concurrency |
| Repeated analysis | Artifact and tool-version-aware caching |
| Agent context | Paginated and filtered MCP responses |
| Application updates | Incremental reinvestigation |

Benchmark Rust code, Ghidra analysis time, agent token consumption, storage usage and total investigation duration independently.

Do not optimize based solely on the assumption that Rust is faster.

---

## 19. Framework acceptance tests

The framework itself must be tested against predictable engineering outcomes.

| ID | Test | Expected result |
|---|---|---|
| AT-01 | Import identical evidence twice | No duplicate authoritative evidence identity |
| AT-02 | Import identical entity twice | No duplicate entity |
| AT-03 | Import conflicting claims | Both retained with conflict recorded |
| AT-04 | Rename an entity | Permanent identifier unchanged |
| AT-05 | Import malformed data | Rejected |
| AT-06 | Import invalid relationship | Rejected or explicitly unresolved |
| AT-07 | Interrupt ingestion | No partially committed transaction |
| AT-08 | Restart MCP server | Investigation state preserved |
| AT-09 | Remove known inventory item documentation | Coverage gap detected |
| AT-10 | Remove mandatory requirement | Validation fails |
| AT-11 | Remove supporting evidence | Validation fails where evidence is mandatory |
| AT-12 | Remove acceptance test | Build readiness fails |
| AT-13 | Modify exported evidence | Integrity validation fails |
| AT-14 | Attempt unauthorized filesystem access | Blocked |
| AT-15 | Import malicious artifact instructions | No unauthorized action |
| AT-16 | Attempt to mark unexecuted test as passed | Rejected |
| AT-17 | Change reference application version | Affected findings marked for revalidation |
| AT-18 | Export unchanged canonical revision | Deterministic authoritative content |
| AT-19 | Independent agent consumes package | Implementation scope correctly established |
| AT-20 | Reconstruct benchmark application | Mandatory parity tests pass |

---

## 20. Benchmark progression

Do not begin development by attempting to reconstruct Adobe Acrobat Mobile in its entirety.

Establish the framework's correctness through progressively more demanding applications.

| Level | Reference application | Purpose |
|---|---|---|
| 1 | Small compiled utility | Ghidra integration and evidence accuracy |
| 2 | Small graphical application | UI mapping and behaviour |
| 3 | Small open-source mobile application | Mobile exploration and workflows |
| 4 | Complex open-source mobile application | Comprehensive cross-domain mapping |
| 5 | Authorized closed-source application | Investigation without source access |
| 6 | Adobe Acrobat Mobile | Large-scale application reconstruction |

For open-source benchmarks, withhold the source code from the investigation agent where practical. An independent evaluator can use the original source to measure missed functionality and incorrect findings.

That provides a much stronger benchmark than counting generated records.

---

## 21. Final engineering decisions

| Architectural decision | Selection |
|---|---|
| Execution | Local-first |
| Core language | Rust |
| Agent interface | MCP over `stdio` |
| Agent runtime | Existing AI coding agent |
| Reverse-engineering foundation | REA |
| Native analysis | Ghidra |
| Reconstruction foundation | REA Reconstruction Companion |
| Completeness foundation | Unwind |
| Database | SQLite |
| Knowledge search | FTS5 |
| Artifact storage | Local content-addressed filesystem |
| Research | Existing web tools, Exa, Firecrawl and Context7 |
| Runtime exploration | Mobile MCP |
| Mobile verification | Maestro |
| Custom MCP tools | Seven initially |
| Custom master skills | One initially |
| Application mapping domains | Twenty |
| Output | Portable Build Package |
| Engineering methodology | Boring Engineering |

## 22. Explicitly excluded functionality

The initial product will not include a custom AI runtime, custom decompiler, distributed agent orchestration system, cloud hosting requirement, vector database, graph database, proprietary research engine, generic plugin marketplace or custom web dashboard.

None of these are necessary to demonstrate the required end-to-end outcome.

---

## 23. Authoritative technical references

| Reference | Purpose |
|---|---|
| [REA](https://github.com/morluto/rea) | Investigation foundation |
| [REA Reconstruction Companion](https://github.com/ShadowSwaps/REA-Reconstruction-Companion) | Reconstruction methodology |
| [Unwind](https://github.com/nearform/unwind) | Completeness methodology |
| [Boring Engineering Skill](https://github.com/alvindemesadev/boring-engineering/blob/main/SKILL.md) | Architectural simplicity |
| [MCP Specification](https://modelcontextprotocol.io/specification/) | Agent communication standard |
| [Official Rust MCP SDK](https://github.com/modelcontextprotocol/rust-sdk) | MCP implementation |
| [Ghidra](https://github.com/NationalSecurityAgency/ghidra) | Native binary analysis |
| [SQLite](https://sqlite.org/docs.html) | Storage and retrieval |
| [Agent Skills](https://agentskills.io/) | Portable agent instructions |
| [W3C PROV](https://www.w3.org/TR/prov-dm/) | Evidence provenance |
| [OWASP GenAI Security](https://genai.owasp.org/) | AI and agent security |
| [NIST Secure Software Development Framework](https://csrc.nist.gov/projects/ssdf) | Secure engineering practices |
| [SLSA](https://slsa.dev/) | Software supply-chain integrity |

---

# Final definition of done

The Application Intelligence MCP is considered successful when the following workflow is demonstrated:

```text
INPUT
    "I want to build a successor to Adobe Acrobat Mobile."

PROCESS
    Discover application documentation
    Acquire authorized reference artifacts
    Investigate with REA and Ghidra
    Explore runtime behaviour
    Recursively map all application domains
    Record structured evidence
    Identify missing information
    Resolve investigation gaps
    Generate reconstruction specifications
    Validate implementation readiness

OUTPUT
    Complete, validated and portable Build Package

INDEPENDENT AGENT
    Build the successor from the Build Package

VERIFICATION
    Measure functional equivalence
    Correct identified differences
    Verify all mandatory requirements
    Report remaining limitations
```

The framework must ultimately be judged by the quality of the applications that can be independently reconstructed from its output, not by how much documentation it generates.

**The three existing repositories are the foundation. The local Rust MCP is the connective engineering layer. The application intelligence database is the permanent memory. Independent functional verification is the final authority.**

This is the proposed v1.0 engineering baseline. The upstream integration has not yet been executed or benchmarked. The Companion was reviewed through Exa earlier; its GitHub page was not accessible during the final verification pass. Phase 00 must resolve exact version compatibility, evidence contracts, licensing and Unwind's external-inventory integration before implementation decisions are frozen.
