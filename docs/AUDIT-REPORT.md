# Audit reconciliation — state against the independent audit

This document records, for each finding in the independent engineering audit, what
the repository now contains and what is still outstanding. It is deliberately
pessimistic: an item is only "closed" where a test fails if the fix is removed, and
where the test runs in CI.

Branch: `arena/f00d2995-application-intelligence-mcp`. Baseline commit for the
diff: `4cebd85`.

## Summary

| State | Count | Findings |
|---|---:|---|
| Closed with a test | 31 | AUD-001…032 and AUD-034, except the two below |
| Partially closed | 0 | — |
| Blocked on a decision or external input | 1 | §10 benchmark (no audit ID) |

The identifiers run 001–034. AUD-022, 023 and 029 have no row of their own because
each was closed alongside a partner finding and is recorded in that combined row
(`AUD-004/022`, `AUD-020, 023`, `AUD-016/029`); AUD-033 was never allocated. An
earlier version of this table said "30" and cited an "AUD-032/033" that does not
exist — the count was wrong and one identifier was invented.

Every finding in both audit rounds is closed with a reproduction test except the two
listed. Neither is a code defect:

- **§10 benchmark (no audit ID — this is phase 10 of the specification)** needs an
authorised benchmark application and genuinely
  independent agents. Fabricating parity evidence against fixtures would be the
  failure the audit was written to prevent, so it stays blocked and is reported as
  blocked.
- **Branch consolidation (AUD-034)** was reported as blocked on a maintainer decision.
  That was based on a false reading of a shallow clone: the branches do share the base
  `4cebd855`. It is now resolved on an integration branch and proposed as a pull
  request; see the section below for the corrected graph and the error that produced
  the original claim.

The earlier claims in this document that "all findings were remediated", and later
that AUD-013 and AUD-014 were open, were both wrong at the time they were written.
The per-finding sections were kept as the record; this table was not.

## Closed

| ID | Correction | Test evidence |
|---|---|---|
| AUD-001 | Security steps fail closed: no `|| true`, `cargo audit --deny warnings`, pinned tool archives, SBOM asserted non-empty and upload required | CI security job; `scripts/ci/test_install_security_tools.py` |
| AUD-002 | `set_status` rejects any test status change; passes come only from a `verdicts` row derived from a validated result record; G08 reads `verdicts`, not `records.status` | `at_16_an_unexecuted_test_cannot_be_marked_passed` |
| AUD-003 | `verify_package` confines every manifest path, resolves symlinks before containment, requires the mandatory member set, rejects unlisted files and empty manifests | `at_13_modifying_exported_evidence_fails_integrity_validation` |
| AUD-005 | `excluded`/`inaccessible` require a recorded approval; `unapproved_exclusions` is measured in G08 | `an_artifact_is_not_exported_without_a_disclosure_decision`; G08 measured values |
| AUD-006 | Quality job runs `cargo test --all-targets` and retains a report | CI quality job |
| AUD-007 | REA evidence identity recomputed with RFC 8785 canonical JSON and REA's semantic projection; mismatch rejects | `src/integrations/rea.rs` unit tests |
| AUD-009 | `ingest_with` writes the record and its relationships in one transaction | `at_07_interrupted_ingestion_leaves_no_partial_record` |
| AUD-010 | Identity derived from body content, not the name; `rename` preserves the identifier | `at_04_rename_an_entity_keeps_its_permanent_identifier` |
| AUD-011 | `knowledge.jsonl` carries outgoing and incoming relationships | `at_18_exporting_an_unchanged_revision_is_deterministic` |
| AUD-012 | Per-artifact disclosure decision required; withheld hashes recorded | `an_explicitly_withheld_artifact_stays_out_of_the_package` |
| AUD-015 | `topological_tasks` orders by dependency and rejects cycles | `src/export.rs` unit tests |

## Partially closed

### AUD-004 — readiness gate corrections

Fixed: the three-capability floor is gone; the empty-project case fails; gates
report measured values; AT labels were renamed to match §19.

**Corrected on re-reading the source.** I first wrote that
`accounted_without_evidence` only annotated the result. That was wrong: G02 fails
on it (`"accounting is structural, not behavioural"`), and `ready` was therefore
already false. Verified by removing the gate condition and watching
`accounted_inventory_without_evidence_blocks_readiness` pass G02 while G08 stayed
green — the blocking behaviour is G02's and it is real. The genuine residue of
AUD-004 is reduced to the two gaps below.

The two items listed here as outstanding when this section was first written have
since been closed, and the text was not updated at the time:

- **G01 accepting any one technical inventory source** — closed by AUD-004/022. All
  nine discovery methods now carry an obligation each, and G01 fails a completed
  method with no observing run behind it (AUD-025).
- **G02 accepting agent-assigned sufficiency statuses** — the status alone does not
  satisfy G02; `accounted_inventory_without_evidence_blocks_readiness` pins the
  blocking behaviour so it cannot regress into a note.

Left in the record rather than deleted, because a finding whose "partially closed"
note has silently rotted is how a register stops being trustworthy.

## Closed — second audit round

### AUD-008 — reference change invalidation — now closed

Only verdicts were invalidated, so evidence, requirements, contracts, entities and
inventory survived a reference-version change looking current. That would let a
v1.0 investigation be relabelled v2.0 with its readiness intact.

Migration `0008_record_revalidation` adds `observed_build` (which build a record was
established against) and `revalidate`. Ingest stamps `observed_build` from project
metadata; a reference change flags every record whose `observed_build` differs, and
`validate` reports a `revalidation` block with the backlog by kind.

The backlog blocks rather than annotates: G07 fails while any record awaits
revalidation, so a stale investigation cannot be `package_ready`. Records are
flagged, not deleted — the prior work is the best available starting point, it is
simply no longer trustworthy as-is.

A second defect was found on the way: `reference_build` was only written to project
metadata on `action=update`, never on `create`, so nothing was ever stamped.
Creation now records it. `a_reference_change_marks_records_for_revalidation` fails
if the invalidation or the G07 block is removed.

### AUD-016 — vendor reproducibility — FIXED

`vendor.lock.json` binds every crate's archive and content digests and
`verify-vendor.py --strict` fails the job on any mismatch. The remaining gap was the
audit's main point: the archive came from the tip of a mutable `vendor-deps` branch,
so a rebuild could silently consume a different dependency set.

`publish-vendor.py` now publishes `cargo-lock.digest` (SHA-256 of the `Cargo.lock`
the archive was produced from) alongside the archive, and `checkout-vendor` refuses
to extract unless that digest matches the lockfile of the commit being built. A
stale or substituted archive now fails loudly instead of building.

That digest check was sound but was the *only* thing tying a build to the reviewed
set: the ref it resolved was a mutable branch tip, so the guarantee lived entirely in
the comparison. The archive is now addressed by content —
`refs/tags/vendor-deps-<lockfile digest>` — and `checkout-vendor` fetches that tag,
so the ref a build resolves is the reviewed set. The digest comparison remains as an
independent second check, and a missing tag fails the job rather than silently
falling back to the branch.

`publish-vendor.py` creates the tag and leaves an existing one where it is. My first
attempt refused any tag that did not point at the *current* commit, which failed every
CI run: the vendor job republishes on each push, so the tag legitimately points at an
older commit with identical content. Immutability is about content — the tag is
verified to point at an object carrying the published `cargo-lock.digest`, and a tag
pointing at a tree without one still fails.

The existing archive was tagged at its current commit before the fetch was changed, so
builds did not break in between.

### AUD-013 — Build Package readiness vs successor verification — now closed

Previously there was no separate successor lifecycle: G08 required mandatory
acceptance tests to have passed, which made a package impossible to export in
normal use, since the successor does not exist at export time.

`ValidationReport` now carries an explicit `lifecycle` (`investigating`,
`package_ready`, `successor_verified`) and a separate `successor` block. G08
requires each mandatory requirement to have an executable verification procedure;
whether it has *passed* moved to successor verification, which is reachable only
after the package is buildable. A test that has not run is reported as successor
work, not as a readiness failure.

`a_package_is_ready_before_any_successor_test_can_pass` pins both directions: an
unexecuted test still yields `package_ready` and a successful export, and a real
executed pass then yields `successor_verified`. Restoring the old G08 condition
makes that test fail on G08, so the separation is carried by a test rather than by
prose.

### AUD-014 — six coverage metrics — now closed

Three real defects were found and fixed, which the audit's summary had only
partly anticipated:

1. **Two metrics measured nothing.** `capabilities_investigated` and
   `capabilities_specified` queried `$.entity_type`, but `EntityBody` serialises
   its type as `$.type`. Both always reported `applicable: 0`, which reads as
   "nothing measured" while looking valid. Proven by
   `capability_coverage_counts_real_capabilities`, which failed with
   `applicable: 0` against a populated project.
2. **No gate consumed the metrics.** They were produced by `gaps` and read by
   nothing, so a capability could be "insufficiently specified" in the metric while
   G04 passed. G04 now enforces `capabilities_specified`: every requirement about a
   capability must carry acceptance criteria. `a_capability_with_an_unspecified_requirement_fails_g04`
   fails if the enforcement is removed.
3. **Empty denominators and `other` inventory** were already correct — 0/0 reports
   `pct: 0`, and `other` is excluded from the applicable totals.

Still informational, and stated as such: the per-domain breakdown does not enforce
applicability, and cross-source duplicate reconciliation is carried by
`duplicate_identities` in the integrity block rather than by a coverage metric.

## Verification status

- `cargo test --offline`: 114 tests across 10 suites, all passing. (This line said 89
  across 8 for several rounds after the suite had grown; it is the kind of number that
  goes stale silently, so it is stated here and checked whenever the suite changes.)
- The AT-01..AT-20 suite is `tests/acceptance_at.rs`, with identifiers matching
  §19 rather than the earlier mismatched ones.
- AT-19 and AT-20 remain blocked: they require an independent agent and an
  authorised benchmark, neither of which this repository can supply.

## Phases

Phases 00–09 are *implemented*. Per the audit, they are not *accepted*: the live
Ghidra binary investigation, the Companion-driven specification run, runtime
mapping and the Level 1 benchmark are all outstanding, and are not closable from
inside this repository alone.

## Dependency remediation, final state

The `supply/` directory is gone. It existed only because this sandbox could not
reach crates.io, and it put 26 MB of vendored source — including two copies of the
amalgamated SQLite C file — into a change set, while exempting six crates from
checksum verification. The registry index turned out to be reachable over git, so
`Cargo.lock` now records authentic checksums for all 125 registry crates and
nothing is patched onto a local path.

Three real defects were found by getting CI green rather than by suppressing it:

* `pin-project-lite 0.2.18` was yanked, and so were 0.2.14–0.2.17. Moved to
  0.2.19. `cargo audit --deny warnings` was reporting this correctly; the reason
  it read as a tool failure was that a yanked crate is reported as a warning, not
  an advisory, so nothing in the output matched `RUSTSEC-`.
* `deny.toml` used `[bans] wildcard`, but the schema key is `wildcards`. cargo-deny
  0.18 tolerated it and 0.22 rejects the file outright, so the wildcard ban had
  never actually been in effect.
* The security tooling was pinned to stale releases: cargo-audit 0.22.1 against
  0.23.0, cargo-deny 0.18.3 against 0.22.2.

CI run 47027873899: vendor, security, quality and upstream all pass.

### AUD-034 — branch consolidation — CORRECTED, then resolved

**What I said was wrong, and why.** I wrote that `main` and this branch had no common
ancestor and that `main` was a single root commit. Both claims were false. They came
from `git merge-base` returning nothing — which I read as "unrelated histories" when
it was really this sandbox's clone being **shallow**. `.git/shallow` named two grafted
boundaries, `4cebd855` and `b6d1aa1`, so both refs were truncated at their tips and
neither could reach the other. I should have run `git rev-parse
--is-shallow-repository` before making a structural claim about the graph. A single
command would have shown it, and I asserted the opposite in a document meant to be
authoritative.

The actual graph, after `git fetch --unshallow`:

| Commit | What it is |
|---|---|
| `4cebd855` | "Initial commit" — **the true merge base** of `main` and this branch |
| `1dfeee4` | main: "Add files via upload", adds `Application-Intelligence-MCP-v1.0.md` |
| `b6d1aa1` | main: "Add files via upload" — an **empty commit** (no tree change) |
| this branch | 93 commits from `4cebd855`, carrying the whole implementation |

So `main` is *2 ahead*, not a lone root, and the two branches **share a base**. This
was never an unrelated-history situation. The specification is also unambiguous:
`origin/main:Application-Intelligence-MCP-v1.0.md` and this branch's
`docs/spec/Application-Intelligence-MCP-v1.0.md` are the same blob,
`13be9210813fa1ddea2173ea1156ebf957ff59f0`.

**Resolution.** A normal merge onto a temporary integration branch — no force-push, no
history rewritten, nothing force-deleted. The only conflict is that adding a file at
the same path with identical content; Git merges it cleanly as "both added" because
the blob is byte-identical. `main`'s copy is then removed in a follow-up commit on the
integration branch so that exactly one canonical specification remains, at
`docs/spec/Application-Intelligence-MCP-v1.0.md`, with the original content preserved
(the blob SHA above is the proof). The merge is proposed as a pull request and is not
pushed to `main` without maintainer approval.

This replaces the earlier "blocked on a maintainer decision" text, which was based on
a false premise. Historical note kept here rather than deleted: the wrong claim sat in
this document for a full round.

## Second audit round — AUD-017 through AUD-034

Findings raised by the second independent audit, verified against the source before
any correction was attempted.

| ID | State | Evidence |
|---|---|---|
| AUD-019 | **Fixed** | `export` staged and verified before replacement; two tests reproduce the original destruction |
| AUD-017 | **Fixed** | one governing verdict; later failure revokes a pass; cross-build evidence rejected |
| AUD-020, 023 | **Fixed** | staleness measured against project metadata; G03 numerator counts only mandatory evidence |
| AUD-018, 021 | **Fixed** | passes require execution provenance; approvals require a token the investigator cannot obtain |
| AUD-030 | **Fixed** | every "is this test passing" answer uses the governing verdict |
| AUD-004/022 | **Fixed** | nine discovery methods, one obligation each |
| AUD-004/030 | **Fixed** | blocked counts as insufficient; decomposition needs substance |
| AUD-031 | **Fixed** | duplicate ingestion records its relationships |
| AUD-027 | **Fixed** | evidence existence separated from validity; source-appropriate locators |
| AUD-026 | **Fixed** | revalidation can complete; explicit `revalidate` action |
| AUD-024 | **Fixed** | requirements declare contract categories; G05 requires each |
| AUD-025 | **Fixed** | runs record kind/version/runner; only live and e2e count as observing the reference |
| AUD-016/029 | **Fixed** | Cargo.lock checksum compared to the registered archive; two tests reproduce the gap |
| AUD-028 | **Fixed** | per-target runners, `--locked --offline`, SBOM, provenance attestation, signing fails closed |
| AUD-032 | **Fixed** | gate table cites real tests; `the_traceability_document_names_real_tests_for_every_gate` |

### AUD-017 — governing verdict — FIXED

Reproduced first. A mandatory test passed at 10:00 and failed at 12:00 against the
same build; `validate` still answered `lifecycle: successor_verified`,
`mandatory_tests_passed: 1`. The verdicts table is append-only history (one row per
result, keyed by `result_id`), but the gates asked `EXISTS (... outcome = 'passed')`
— "was this ever passed". Three separate queries answered readiness that way, and a
fourth, `governing_verdict`, answered it correctly and was read by nothing but the
ingest response.

`mandatory_test_verdicts` is now the single source: every mandatory test, those whose
governing verdict is a pass, and those whose governing result fails. G08, the
successor block and the failure text all read it, so revocation happens everywhere at
once. G08 names the revoked tests, because a number going down does not say why.

Verification also requires one build. Two mandatory tests passing against
`2.0.0-a` and `2.0.0-b` used to produce a verified successor — evidence about two
different programs assembled into a claim about neither. `governing_successor_builds`
now detects the mixture and G08 fails.

Two adjacent defects surfaced through the new tests, both documented behaviour that
was never enforced:

* `governing_verdict`'s doc comment says a stale pass does not govern; the query had
  no `stale = 0` filter. Added. Ingestion now reads the row it just wrote
  (`latest_verdict_any`), otherwise declaring an outdated build failed with
  "verdict was written but cannot be read back".
* Two fixtures depended on ordering nothing enforced — an unexecuted result with no
  `executed_at` sorted above the pass that followed it.

Regressions: `a_later_failure_revokes_an_earlier_pass` (RT-01) and
`results_from_different_successor_builds_cannot_be_combined` (RT-02). Each fails
when its fix is reverted.

### AUD-018 — execution provenance — FIXED

Reproduced first: `outcome: "passed"` with an observation, a timestamp and a build
was accepted as verification, though nothing recorded what executed the procedure,
where it ran, or which revision of the procedure it was. A verdict that cannot be
attributed cannot be reproduced, and independent verification is the act of
reproducing it.

A pass now requires `runner_id`, `environment` and `test_revision`, on the same
footing as the existing `executed_at` and `reference_build` requirements. This
extends a rule the evidence model already states (§8.2 asks every observation for
its collection method and tool version) to the one record family that did not
follow it.

The attribution is stored on the verdict (migration `0009_execution_provenance`),
not only in the result record, so `validate` and `inspect` can show who ran what,
where, without reconstructing history. Fixtures take their provenance from one
shared helper, so "a test genuinely ran" has a single definition.

Regressions: `a_pass_must_carry_execution_provenance` (RT-03) and
`a_recorded_verdict_exposes_its_execution_provenance`.

### AUD-021 — approval separation — FIXED

Reproduced first: an agent recorded a scope approval with
`approved_by: "investigation-agent"` and the platform accepted it. The approver was
a free-text string the agent wrote, so an agent could reduce the scope of its own
audit — the control §12.2 requires, exercised by the party it is meant to constrain.

The first correction put the key at `<workspace>/.approval-key` and argued that no
tool returns it. That argument is about the tool surface, not about access: the key
sat inside the directory the investigated agent is given, so an agent with a shell, a
file-reading connector or a backup of its own workspace held the approval authority.
A later review (REV-001) rejected it on exactly that ground.

Approving now requires a token derived from a key that lives in the owner's per-user
configuration directory (`$XDG_CONFIG_HOME/application-intelligence/approvals/` or
`%APPDATA%\application-intelligence\approvals`), 0600 on Unix and restricted by
`icacls` on Windows, created only by `application-intelligence-mcp approval init`.
The workspace can be mounted read-write into an investigation container and the key
is still absent.

The token is not a workspace-wide capability. It commits to the project, the action,
the subject (a record id, an artifact hash) and the reference build, so a token issued
to exclude one item cannot exclude another and an approval recorded against 1.0.0 stops
verifying when the reference moves to 1.1.0. `approval rotate` replaces the key and
invalidates every outstanding token at once, which is the revocation primitive: a token
is a function of the secret, so there is no list to walk. Every decision records the
canonical binding it was verified against, and readiness counts only decisions whose
`token_verified` flag is set — a row written before signing is history, not authority.

The MCP surface can verify a token and cannot mint one. That is enforced by process
boundary rather than by instruction: minting reads a file the investigation container
does not mount.

This is the minimum that provides the property — no accounts, no service, no PKI, no
new dependency. `/dev/urandom` supplies the entropy and the SHA-256 already used for
content addressing supplies the derivation. The token comparison is constant-time,
so a wrong token does not leak how wrong it was.

Regressions: `the_investigating_agent_cannot_approve_its_own_scope_exclusion`
(RT-07, covering self-approval, a guessed token, the owner's approval, a token bound to
another record and a token bound to another reference build),
`the_approval_key_is_outside_the_workspace_and_never_reaches_a_package`, and the
unit tests in `src/approval.rs` for binding, rotation and path traversal.

### P1 findings — FIXED

Each was reproduced before being fixed, and each regression fails when its fix is
reverted.

**AUD-030 — one coverage predicate.** `tests_passed` in the six §12.2 metrics still
asked "was this ever passed", so `gaps` reported one passing test while G08 reported
zero. Three further sites used the same predicate: `mandatory_tests_without_verdict`
(whose doc comment already said "no current passing verdict"), the `gaps`
requirement listing, and the successor block. All now read
`mandatory_test_verdicts`. The G05 gate was found discarding its own collected
failures in favour of a count — the same shape of defect in a different gate.

**AUD-004/022 — discovery obligations.** G01 checked two lumped legs, so an
investigation with one binary item and one documentation item passed while six of
the nine §7 methods were never attempted. Obligations are now their own record
family with six states (pending, in_progress, completed, blocked,
authorised_exclusion, not_applicable), each carrying a rationale; an exclusion
without one is refused. G01 asks per method, and a blocker on Ghidra no longer
silences the eight methods it says nothing about.

**AUD-004/030 — recursive sufficiency.** `blocked` was excluded from the
insufficiency count, so a mandatory element the investigation could not establish
counted as done. Separately, decomposition was satisfied by any `contains` or
`derived_from` edge, so a capability could be "decomposed" into an inferred claim
nothing supported. Both corrected; failures name the element.

**AUD-031 — idempotent enrichment.** The relationship block was guarded by
`if created`, so a duplicate ingestion discarded the relationships it was given and
reported the record already existed, as though nothing had been lost.

**AUD-027 — evidence validity.** Binary evidence at an offset was accepted with no
artifact behind it: a digest proves the bytes were not altered, not that they came
from the reference application. Binary and package evidence must now name the
artifact; documentation evidence needs a locator that can be followed back;
inferred evidence must state at least one limitation, so uncertainty is preserved
rather than promoted to fact.

**AUD-026 — revalidation lifecycle.** `invalidate_records` set the flag and nothing
ever cleared it, so one reference upgrade made a clean project unreachable. Worse,
re-ingesting the evidence created a *second* record (identity includes the
observation, which genuinely differs), leaving the original invalid forever.
Revalidation is now explicit — `ingest action=revalidate` — and deliberately not a
side effect of re-ingestion, because re-observing is not the same as confirming.

**AUD-024 — per-category contracts.** G05 asked whether a requirement had a
contract of any category, so a requirement specifying behaviour, an interface and a
state transition passed on one behavioural file. Requirements declare
`contract_categories`; G05 requires each. State transitions, persistence and error
handling were missing from the enum and are now present. Existing standards are
reused (Gherkin, OpenAPI, AsyncAPI, JSON Schema) rather than replaced.

### AUD-019 — destructive export — FIXED

Reproduced before fixing. `export(package_dir=".", allow_incomplete=true)` wiped the
workspace root: `remove_dir_all` ran on any existing destination once
`allow_incomplete` was set, and a test confirmed a seeded `keep-me.txt` no longer
existed afterwards. A second reproduction replaced an unrelated populated directory.

The correction separates the two permissions the old code conflated:

* **Is this directory ours?** It must be inside the workspace, must not be the
  workspace root, the projects directory, a project root, the database, the
  artifact store or the backups directory, and must either not exist or contain
  `manifest.json` proving it is a Build Package.
* **Is replacing it intended?** `allow_incomplete` authorises a draft; a ready
  package may replace a stale package, a draft may only replace a draft.

Exports are built in a sibling staging directory, verified with `verify_package`,
and only then swapped in by rename, with the previous package restored if the
rename fails. Regressions: `a_draft_export_cannot_delete_an_unrelated_directory`,
`a_draft_export_cannot_target_the_workspace_root`,
`a_failed_export_leaves_the_previous_package_intact` (RT-05, RT-06).
