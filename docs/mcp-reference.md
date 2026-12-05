# MCP tool reference

Seven tools, MCP over `stdio`. Each takes one object and returns `structuredContent` plus a
pretty-printed text copy of the same JSON. Failures are protocol errors with a stable
`data.code`:

| `data.code` | Meaning |
|---|---|
| `invalid_input` | A parameter is missing or malformed; `message` names the field and the allowed values |
| `not_found` | The project, record or file does not exist |
| `conflict` | The operation would overwrite or duplicate something that already exists |
| `workspace_violation` | The path leaves the workspace, or is otherwise refused |
| `integrity` | Stored data or an artifact failed verification |
| `unauthorized` | Authorization boundary was not established |
| `internal` | A bug; the message includes the failing operation |

Start the server with `application-intelligence-mcp --workspace <dir>` (or
`AI_MCP_WORKSPACE`). All data lives in `<dir>/projects/<slug>/`.

## `project`

| action | required | result |
|---|---|---|
| `create` | `slug`, `reference_application` (or `name`), optional `platforms`, `reference_build`, `authorization` | the new project record |
| `open` | `slug` | project record and record count |
| `list` | — | all projects in the workspace |
| `inspect` | `slug` | counts per record kind, gate readiness, upstream imports, schema version |
| `update` | `slug` + fields to change | updated project record |

`authorization` should record, in the user's terms, what they allowed investigating. It is
kept with the project and exported in the package manifest.

Project metadata, reference transitions and custom metadata fields commit together
in SQLite. The `project.json` description is a recoverable projection: reopening
an existing database repairs a missing or stale projection. Legacy projects
adopt their SQLite reference build rather than silently trusting stale JSON.
A missing database is not recreated from JSON alone. An actual reference build
change marks existing non-result findings and current verdicts for revalidation,
including previously unbound findings. A failed projection publication after
commit reports the committed outcome; reopen to repair the projection.

## `ingest`

`action` plus `params`. Idempotent: re-ingesting an identical item returns
`{"created": false, "record": …}`.

| action | `params` |
|---|---|
| `entity` | `name`, `type`, `domain`, optional `description`, `attributes`, `scope`, `aliases`, `status`, `relationships[{type,target}]` |
| `claim` | `name`, `statement`, optional `domain`, `subject_refs`, `falsified_by`, `contradicts` |
| `evidence` | `name`, `source`, `source_locator`, `collection_method`, `observation`, `confidence`; optional `artifact_hash`, `reference_version`, `tool`, `tool_version`, `limitations` |
| `inventory` | `name`, `source`, `identity`; optional `location`, `revision`, `note`, `display_name` |
| `gap` | `name`, `kind`, `description`, `severity`; optional `domain`, `resolution_path` |
| `requirement` | `name`, `statement`, `mandatory`; `acceptance_criteria` required when mandatory; optional `domain`, `behaviour_to_preserve`, `successor_freedom` |
| `contract` | `name`, `contract_type`, `format`, `content` (JSON formats are validated) |
| `decision` | `name`, `title`, `decision`; optional `alternatives`, `rationale`, `consequences` |
| `task` | `name`, `title`; optional `description`, `done_when` |
| `test` | `name`, `kind`, `procedure`, `expected`, `oracle`; optional `fixture`, `tolerance` |
| `result` | `name`, `test`, `outcome`, `observed`; `executed_at` required when `outcome` is `passed` |
| `relate` | `source`, `type`, `target` |
| `status` | `id`, `status` |
| `obligation` | `name`, `method`, `rationale`, optional `status` |
| `scope_approval` | `record`, `approved_by`, `rationale`, `approval_token`; for a discovery obligation, `decision` is required |
| `package_acceptance` | `package_digest`, `accepted_by`, `rationale`, `approval_token` for the latest ready export |
| `artifact` | `path` (workspace-relative), optional `name` |
| `import_rea_bundle` | `path` to an REA format-2 evidence bundle or single record |
| `import_unwind_inventory` | `path` to an Unwind `scan-manifest.json` |
| `import_symbols` | `symbols[]` (REA symbol objects) |
| `import_artifact_inventory` | `nodes[]` (REA artifact graph nodes) |
| `record_documentation` | `title`, `source_url`, `collection_method`, `summary`; optional `capabilities[]`, `artifact_path`, `reference_version`, `tool`, `tool_version`, `limitations`, `raw` |

Status vocabularies are closed:

| kind | allowed statuses (default first) |
|---|---|
| entity | `uninvestigated`, `partial`, `sufficient`, `blocked` |
| claim | `unreconciled`, `supported`, `contradicted`, `uncertain` |
| inventory | `unaccounted`, `in_progress`, `accounted`, `excluded`, `inaccessible` |
| gap | `open`, `resolved`, `accepted`, `blocked` |
| requirement | `draft`, `specified`, `verified` |
| contract | `draft`, `approved` |
| decision | `proposed`, `approved`, `rejected` |
| task | `todo`, `in_progress`, `done`, `blocked` |
| test | `defined`, `passed`, `failed`, `not_run` |
| result | `passed`, `failed`, `blocked`, `not_run` |

Discovery exclusions and not-applicable decisions must start as a recorded obligation.
The owner issues a scope-exclusion token for subject `record-id:authorised_exclusion`
or `record-id:not_applicable` and the current reference build. Submit `scope_approval`
with the matching `decision`, then use `status`. Direct terminal-state ingestion is
refused. G01 verifies the persisted decision and current reference independently of the
status label. Existing inventory approval subjects are unchanged. These controls still
use the legacy symmetric authority; independent signing and trusted execution receipts
remain outstanding.

Relationship types: `contains`, `implemented_by`, `depends_on`, `invokes`, `consumes`,
`produces`, `reads_from`, `writes_to`, `triggers`, `transitions_to`, `restricted_by`,
`supported_by`, `derived_from`, `verified_by`, `precedes`, `executes`, `concerns`.

## `search`

`slug`, `query`, optional `kind`, `limit` (1–100, default 20). Matches identifiers exactly
and everything else through FTS5 with `[bracketed]` snippets. FTS operators in the query are
neutralised.

## `inspect`

| action | required | result |
|---|---|---|
| `record` | `id` | full typed body plus outgoing and incoming relationships |
| `relationships` | `id` | relationships only |
| `evidence` | `id` | the evidence projection and what it supports |
| `list` | optional `kind`, `status`, `domain`, `offset`, `limit` | paginated summaries |
| `catalogue` | optional `domain`, `limit` | entities with `contains` children |

## `gaps`

`slug`, optional `filter` (`open`, `unaccounted`, `blocked`, `all`) and `limit`. Returns the
deterministic gap list plus current inventory coverage. See
`skills/application-investigation/references/completeness.md`.

## `validate`

`slug`, optional `scope`. Returns the eight gates with their measured numbers, the integrity
report, and `ready`. Optional `package_dir` verifies an exported package's checksums
instead of the database.

Package acceptance is separate from readiness and successor verification. A successful
export records its digest, canonical generation and project-metadata digest locally.
The owner/reviewer must approve the exact digest for the current reference build;
unknown, draft, stale and changed packages are refused. Validation re-verifies the
published bytes and current approval proof. Any canonical database mutation or project
metadata update invalidates prior acceptance. Identical re-exports retain the same digest;
acceptance records are not embedded in the package they approve. Existing legacy acceptance
metadata is not treated as authority. The legacy symmetric approval mechanism is not yet
independent signing; OS-level concurrent filesystem writers remain outside this control.

## `export`

`slug`, optional `package_dir`, `allow_incomplete`. Writes the Build Package and returns the
file list, sizes and readiness. Refuses with `conflict` when gates fail unless
`allow_incomplete` is set.

## Build Package contents

`AGENTS.md`, `manifest.json`, `MASTER.md`, `knowledge.jsonl`, `requirements.jsonl`,
`architecture.md`, `tasks.jsonl`, `contracts/`, `tests/`, `fixtures/index.jsonl`,
`evidence/<sha256>`, `coverage.json`, `checksums.json`.

`checksums.json` covers every other file; `validate {package_dir}` re-computes them.
