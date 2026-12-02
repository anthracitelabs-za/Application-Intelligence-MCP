# The twenty mapping domains

These are investigation categories, not twenty analysis engines. Each one is a
checklist of questions; answers are recorded once, tagged with the domain, and linked
into the single catalogue. An entity carries exactly one `domain`, so coverage is
computable per domain.

For every domain record: entities, claims with evidence, and — where the information is
missing — a gap.

## MAP-01 Application identity

Which application, which company, which platforms, which versions and builds are you
investigating? How is it distributed (store, enterprise, sideload, installer)? What is
the bundle/package identifier, the signing identity, the minimum OS, the target CPU?
Record: `application`, `build`, `platform` entities with `scope.reference_build`; the
package artifact with its hash. Pin the exact reference build — every later finding is
scoped to it.

## MAP-02 Functional capabilities

What can a user do? Enumerate capabilities and sub-features until each is an operation a
user can recognise (see the PDF-editing tree in the specification §6.1). For each: use
cases, preconditions, outcome. Record: `capability` entities, `contains` relationships for
the hierarchy, claims per documented behaviour.

## MAP-03 Behaviour

What rules decide what happens? Business logic, calculations, validations, limits,
defaults, ordering, error handling, state machines. Record: `constraint` entities, claims
with runtime evidence, `transitions_to` relationships between `state` entities.

## MAP-04 User interface

What screens exist, what is on them, how are they laid out? Screens, dialogs, menus,
controls, list items, toolbars, empty states, error surfaces. Record: `screen`, `dialog`,
`control` entities; `contains` for composition. Interface evidence is a screenshot or a
UI-tree capture with its source locator.

## MAP-05 User experience

How does a user move and interact? Navigation graph, gestures, keyboard shortcuts, drag
and drop, multi-select, undo/redo surfaces, onboarding. Record: `workflow` and `gesture`
entities, `triggers` relationships, and a replayable Maestro flow for each workflow you
depend on.

## MAP-06 Architecture

How is the application structured? Components, modules, subsystems, layers, processes,
services, plugin boundaries. Record: `component` / `module` / `service` entities with
`contains` and `depends_on`. Architecture claims come from package layout and binary
structure, not from documentation marketing.

## MAP-07 Implementation

What code exists and what does it do? Classes, functions, methods, symbols, execution
paths, call relationships, native interface usage. Record: `function` / `symbol` /
`execution_path` entities linked `implemented_by` from capabilities, with REA evidence
carrying addresses and tool versions.

## MAP-08 Dependencies

Which libraries, SDKs, frameworks and runtimes, at which versions? Record: `library` /
`sdk` / `runtime` entities, `depends_on` from components. Presence is evidence of
presence only — record behaviour separately, with `invokes` evidence.

## MAP-09 Platform integration

Which OS APIs, system services and hardware interfaces are used (camera, files, print,
share sheet, biometrics, notifications, permissions)? Record: `native_api` /
`hardware_interface` entities with `invokes` evidence and the platform version each
behaviour requires.

## MAP-10 Interfaces

Which internal and external APIs, events, protocols and IPC channels exist? Record:
`interface` / `api` / `event` entities. Interfaces get a contract record (OpenAPI,
AsyncAPI, JSON Schema or Gherkin) before they can be specified for the successor.

## MAP-11 Data architecture

What data models, fields, types, constraints and relationships exist? Record: `data_model`
and `data_field` entities, `contains` and `depends_on`. Encode the shape as JSON Schema in
a `contract`.

## MAP-12 Persistence

What is stored, where, in what format, with what lifecycle? Databases, files, caches,
preferences, keychains, sync state, migrations. Record: `storage` / `cache` / `setting`
entities with `reads_from` / `writes_to` relationships.

## MAP-13 Processing

Which algorithms, transformations, pipelines and engines produce the outputs? Record:
`algorithm` / `pipeline` entities with `consumes` / `produces`. For each, the observable
input→output relation is what the successor must reproduce; capture fixtures for it.

## MAP-14 Network and cloud

Which remote services, endpoints, protocols, sync mechanisms and distributed processes are
involved? Record: `api` / `service` entities, `invokes` relationships, and the request and
response shapes as contracts. Record what was observed on the wire, not what the docs claim.

## MAP-15 Security and privacy

Authentication, authorization, encryption, key storage, permissions, data collection,
telemetry, privacy disclosures. Record: `permission` entities and `security` contracts.
Never bypass protections; record the observed protection as behaviour.

## MAP-16 Configuration

Settings, defaults, feature flags, environment variants, build variants. Record: `setting`
and `feature_flag` entities, including the default and the allowed values.

## MAP-17 Commercial systems

Subscriptions, entitlements, trials, purchase flows, availability restrictions. Record:
`subscription` / `entitlement` entities. Never purchase, subscribe or start a trial: observe
and document only what is visible without spending money.

## MAP-18 Operational behaviour

Performance, resource usage, concurrency, battery, startup time, recovery, background
limits. Record: `operational` claims with measured evidence (numbers with units and the
measurement method), and performance contracts with tolerances.

## MAP-19 Compatibility

File formats, import/export interchange, accessibility, localisation, RTL, device classes,
OS versions. Record: `file_format` entities, `platform` entities, and compatibility
contracts (for formats, a schema or a fixture pair).

## MAP-20 Verification

Expected behaviour, fixtures, edge cases, tolerances and tests. Every mandatory requirement
needs at least one test with a measurable oracle; differential tests need identical inputs
and a defined comparison. Record: `test` entities and `verified_by` relationships, with
`result` records once executed.

## Decomposition rule

A discovered capability is not investigated until each applicable operation has: inputs,
outputs, behaviour, implementation mechanism, dependencies, interfaces, state transitions,
constraints, errors, persistence and a verification requirement. If any of those is unknown,
record the gap explicitly — the gap list is what drives the next investigation pass.
