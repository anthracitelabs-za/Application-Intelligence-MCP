# Completeness, coverage and readiness

Completion is measured, never declared. This document explains exactly what is counted,
what is not, and how to interpret each failure.

## Two separate questions

**Structural accounting**: is every known inventory item accounted for? An item is
`accounted` when you have investigated it and recorded what you found; `excluded` when an
approved scope decision removes it; `inaccessible` when it cannot be reached (record why).
Coverage = accounted / (total − excluded − inaccessible), reported per source and in
aggregate.

**Behavioural sufficiency**: does every accounted item actually carry evidence,
requirements, contracts and passing tests? An item marked `accounted` with no supporting
evidence makes the accounting number look complete while proving nothing. `gaps` reports
these as `accounted_without_evidence`, and the report states the distinction explicitly.

The specification's warning applies: 100% coverage of an *established* inventory is
measurable; discovering every hidden feature of a proprietary application is not. Never
inflate the inventory to look thorough, and never shrink it to look complete.

## Inventory sources (§12.1)

| Source | Where it comes from | Identity convention |
|---|---|---|
| `documentation` | research tooling, manuals, release notes | `docs:<url>#<section>` |
| `binary` | REA artifact graph, symbol tables, native libraries | `rea:<...>` or `binary:<...>` |
| `package` | package/manifest contents, bundle layout | `package:<path>` |
| `runtime` | screen and control capture, workflows | `runtime:<screen>:<control>` |
| `dependency` | dependency inventory (libraries, SDKs, runtimes) | `dep:<ecosystem>:<name>@<version>` |
| `interface` | OpenAPI/GraphQL/IPC declarations found or extracted | `interface:<locator>` |
| `source` | Unwind scan manifest | `unwind:<kind>:<path>:<name>` |

Identities are source-scoped and must be stable across re-runs; re-ingesting the same
identity is a no-op. Cross-source duplicates are detected by folding case and separators
(`normalize_identity`); when the same item appears from two sources, account for the one
that will be investigated and mark the other `excluded` with a scope decision naming the
duplicate.

`other` inventory is reported but never counted in the headline coverage number.

## Gates (§12.3) — what each failure means

| Gate | Passes when | Typical failure means |
|---|---|---|
| G01 Discovery | documentation inventory **and** at least one technical/runtime inventory exist, or a blocker explains the absence | you have only read docs, or only run the app; the other leg is missing |
| G02 Investigation | no `unaccounted`/`in_progress` inventory; no entity `uninvestigated`/`partial` | items were imported but never investigated, or decomposition stopped at names |
| G03 Evidence | every claim and every mandatory requirement has at least one `supported_by` evidence record | findings are assertions without support |
| G04 Specification | every capability/workflow/interface/data model entity has a derived requirement | the catalogue documents the reference app but specifies nothing |
| G05 Contracts | every mandatory requirement has a contract | behaviour is described in prose only; interfaces/data lack machine-readable contracts |
| G06 Verification readiness | every mandatory requirement has acceptance criteria and a `verified_by` test | the successor cannot be checked |
| G07 Integrity | no dangling relationships, no missing/corrupt artifacts, no duplicate identities, evidence projections consistent | the database or its files were damaged or hand-edited |
| G08 Independent audit | no open high-severity gaps; every mandatory test is `passed` | the specification is ready but the successor has not been verified, or a blocker remains |

`validate` returns `ready: true` only when all eight gates pass. `export` refuses otherwise.
`export allow_incomplete=true` produces a draft package that states its blocking gates in
`manifest.json.validation` and `coverage.json`.

## Exclusions and inaccessible items

An exclusion requires `gap.scope_decision` naming the approved decision. Examples: "duplicate
of `INV-000123`", "out of scope per user instruction on 2026-01-05: web version only".
`inaccessible` requires a stated reason (server not reachable, build withheld, paywalled).
Neither is a silent deletion: both are reported separately in coverage and in the package.

## Working the gap list

`gaps` returns types in priority order:

1. `blocked` — cannot proceed; must be resolved or escalated to the user.
2. `unaccounted_inventory` — imported but not investigated.
3. `entity_not_sufficient` — named but not decomposed.
4. `accounted_without_evidence` — claimed accounted, nothing supports it.
5. `recorded_gap` — explicit unknowns (missing information, contradictions, revalidation).
6. `requirement_incomplete` — mandatory requirement missing evidence or a test.

Each entry names its resolution. Closing a gap means changing the data that produced it —
never editing a status you have not earned, and never deleting the gap record.

## Revalidation after a reference build change

When a new reference build arrives, do not silently reuse findings: record the new `build`
entity, and for each affected finding either re-observe it (a fresh evidence record) or
mark the record with the build it applies to. `record.scope.reference_build` is the field the
successor implementation relies on to know which behaviours are pinned to which build.
