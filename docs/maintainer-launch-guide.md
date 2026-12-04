# Independent acceptance — maintainer launch guide

This guide is for the person distributing the benchmark to four agents. It answers the
operational questions only: where the files are, what to give each role, what to start,
and what to do with the outputs. It does not explain the design.

**Nothing in this repository has been independently accepted.** This guide describes how
to run Level 1 so that acceptance becomes possible. A run is accepted only when an
evaluator that did not write the reference scores a package and a successor produced by
agents that did not write the reference.

---

## 1. Download the bundles

The bundles are built and proven on every push to `acceptance/**`, and on demand:

<https://github.com/anthracitelabs-za/Application-Intelligence-MCP/actions/workflows/acceptance-environment.yml>

Open the most recent successful run and download, from the **Artifacts** section:

| artifact | contents |
|---|---|
| `independent-acceptance-bundles` | the five `.zip` files and `distribution.json` |
| `independent-acceptance-verification` | every log the build produced, plus the rehearsal evaluation report |

`distribution.json` records the candidate commit, each bundle's SHA-256 and byte count,
and whether the proof pass succeeded. **Check `"complete": true` before distributing
anything.** If it is false, the run that built the bundles will also have failed, and the
`problems` list names what went wrong.

These artifacts expire. `70` days is the default for this repository; re-dispatch the
workflow if they are gone.

## 2. Check the candidate

The bundles were built from one commit. Before distributing, confirm that this guide,
`distribution.json` and the bundles all name the same commit:

```bash
cat distribution.json | python3 -c 'import json,sys; d=json.load(sys.stdin); print(d["candidate"]["commit"])'
```

Every bundle carries `bundle-manifest.json` (what it contains) and
`frozen-identities.json` (which of those files the candidate pins, filtered to what that
role is allowed to know). Each also contains `verify.py`. A recipient can therefore
establish for themselves that they hold the frozen reference, without trusting you and
without receiving the withheld digests.

**Do this before you hand anything over:**

```bash
unzip investigation-agent.zip -d investigator
cd investigator && python3 verify.py
```

It should print `verified`. If it does not, the bundle is corrupt or wrong, and the
recipient would be investigating something other than the reference.

## 3. What each agent receives

| role | bundle | receives | must not receive |
|---|---|---|---|
| **A** investigator | `investigation-agent.zip` | `bin/ledgerctl`, `bin/application-intelligence-mcp`, skill, MCP config, empty `workspace/` | source, ground truth, evaluator, contracts, differential |
| **B** package consumer | `package-consumer.zip` | instructions, `consumer_brief.py`, empty `package/` | any binary, any source, evaluator |
| **C** reconstruction | `reconstruction-agent.zip` | instructions, build environment, empty `package/` | the reference binary, any source, evaluator |
| **D** evaluator | `independent-evaluator.zip` | evaluator and all its modules, contracts, ground truth, both reference binaries | the Build Package until A produces it |

C never sees the binary. D never sees it before the package arrives. That is the whole
point of the exercise; a run in which C was given the reference produces a differential
that measures nothing.

The withheld material is confined by the bundle generator, not by instruction: the
investigation, consumer and reconstruction bundles cannot contain `contracts.py`,
`evaluator.py`, `reference-behaviours.txt`, the differential harness or the
reference source, and `verify.py` additionally rejects any file added after sealing.

## 4. Environment

Role **A** needs the investigation stack: the Application Intelligence MCP, REA, Ghidra,
Reconstruction Companion, Unwind and the runtime investigation tools. Role **C** needs a
Rust toolchain. Roles **B** and **D** need only Python 3 — all their modules are stdlib.

The verified environment is the acceptance image, built by the same workflow:

```bash
docker build -t ai-mcp-acceptance -f acceptance/Containerfile .
docker run --rm ai-mcp-acceptance verify-environment.sh
```

That image is exercised on every run of the workflow: it builds, the toolchain verifies,
and the full chain — compiled artifact, Ghidra analysis, REA evidence, MCP ingestion —
executes inside it. The image is not published to a registry; it is reproducible from the
pinned `Containerfile`, and its identity is recorded in `distribution.json` alongside the
candidate commit.

### MCP servers for role A

The investigation bundle contains `mcp-config.json` with paths already resolved into the
bundle:

```json
{
  "mcpServers": {
    "application-intelligence": {
      "command": "<bundle>/bin/application-intelligence-mcp",
      "args": ["--workspace", "<bundle>/workspace"]
    },
    "rea": { "command": "npx", "args": ["-y", "rea-agents@7.0.0", "mcp"] }
  }
}
```

Both must be reachable **and actually invoked**. A registered server that is never called
produces an empty package, and an empty package is indistinguishable from an agent that
did nothing. Check `workspace/projects/` after the first few operations: if it is empty,
the server is not being used.

### Approving a scope exclusion or an artifact decision

Two decisions belong to the owner and cannot be made by the agent: excluding an
inventory item from scope, and releasing a withheld artifact into a package. Both
need a token bound to one project, one action, one subject and one reference build.

The key lives in **your** per-user configuration directory, not in the workspace:
`$XDG_CONFIG_HOME/application-intelligence/approvals/` (or
`%APPDATA%\application-intelligence\approvals`), 0600 and owner-only. Nothing under
the investigation workspace can read it, which is what makes the approval yours.
Set `AI_MCP_APPROVAL_HOME` to an absolute path if you want it somewhere else — but
that directory is the one thing the investigation container must **not** mount.

```bash
# Once per project. Prints a fingerprint, never the key.
application-intelligence-mcp approval init --project <slug>

# One token, for one decision. --subject is the record id or artifact sha256.
application-intelligence-mcp approval token \
    --project <slug> --action scope_exclusion \
    --subject INV-000007 --reference-build "1.0.0 (1)"

application-intelligence-mcp approval token \
    --project <slug> --action artifact_disclosure \
    --subject <sha256>

# Invalidates every token ever issued for this project.
application-intelligence-mcp approval rotate --project <slug>
```

Give the token to the agent, which passes it as `approval_token` to `ingest`
`action=scope_approval` or `action=disclosure`. A token issued for one record will
not verify for another, and one issued against `1.0.0 (1)` stops verifying when the
reference moves, so re-issue after a reference change. If `approval token` reports
no key, the agent has not been given the approval directory — that is the intended
failure, not a misconfiguration to work around.

## 5. Which channels must stay closed

Each role runs in its own environment. Filesystem separation is **not** agent isolation:
an agent that can reach the network, the maintainer's other sessions, or the same
conversation context can obtain what its bundle withheld. The host must enforce:

- no network access for roles **B** and **C**;
- no shared conversation or context between roles — a fresh session per role, not a new
  turn in an existing one;
- no access to the development repository, the maintainer's working copy, or this
  chat, for any role;
- role **A** may reach the network only if the investigation genuinely requires it;
  record it if it does.

**This repository cannot enforce any of that, and does not claim to.** The filesystem
allowlist in `acceptance/isolation-allowlist.json` and the bundle contents are the whole
of what is enforced here. Conversation and connector isolation are the host's
responsibility, and a run without them is not independent.

## 6. Start each role

Distribute one archive per role. Each contains `README.md` (how to start) and
`INSTRUCTIONS.md` (what to do). The instruction files are the same ones pinned in the
frozen candidate, so an edited instruction is a different benchmark.

**A — investigate.** Give the bundle and the investigation instruction. A records into
the MCP workspace and exports a Build Package. Required output: the exported
`knowledge.jsonl` and any artifacts it references.

**B — consume.** Place A's exported package in `package/`. B produces
`reports/consumer-brief.json`: a structured brief with the eleven required sections, in
which **every claim cites a record id** from the package. Validate it before accepting:

```bash
python3 consumer_brief.py --package ./package --brief ./reports/consumer-brief.json
```

It reports uncited claims, citations of records that do not exist, and missing sections.
It cannot tell whether the brief is *correct*; that is D's judgement.

**C — reconstruct.** Place the same package in `package/`. C builds a successor in
`work/` from the package alone. Where the package is silent, C records the decision and
the reason in `reports/`.

**D — evaluate.** Place the package in `package/`, B's brief in `reports/`, and C's
successor binary in `artifacts/`. D first confirms the reference still holds:

```bash
python3 evaluator.py --reference ./reference/ledgerctl --verify-ground-truth
```

If that fails, stop — every score after it would be meaningless. Then:

```bash
python3 evaluator.py --reference ./reference/ledgerctl --package ./package \
    --consumer-report ./reports/consumer-brief.json \
    --semantic-assessment ./reports/semantic-assessment.json \
    --report ./reports/evaluation.json
```

## 7. Transfer between roles

Transfer by archive, and record the digest with it:

```bash
sha256sum package/knowledge.jsonl
```

The digest you record is the identity D scores. A package edited after B read it
invalidates B's brief, and the evaluator has no way to know that happened — so record it
at each handoff.

Do not pass B's brief to C, or C's reasoning to D beyond the successor binary. B and C are
independent measurements of the package, and cross-contamination destroys both.

## 8. How the result is decided

D's report is the result. Level 1 is accepted only when, in one run:

- ground truth verification passes;
- capability score is 7 of 7;
- contract score is 10 of 10, with at least six contracts not reachable from `--help`;
- the differential reports zero contract differences;
- the semantic assessment passes;
- the consumer brief passes.

The report says so itself, and it also says what it is not: **a passing evaluation is
still not AT-19 or AT-20 acceptance** unless the run was authorised and performed by
parties other than the author of the reference. D's report includes that sentence, and it
should stay in whatever you forward.

Anything short of that is recorded with the exact shortfall, and the classification
matters more than the number:

| classification | owner |
|---|---|
| investigation — a findable contract was missed | A |
| evidence — a record does not support its claim | A |
| completeness — an undeclared gap | A |
| specification — the package was ambiguous and C had to guess | A |
| consumption — B misread a correct package | B |
| reconstruction — C deviated from a correct specification | C |
| verification — D's instrument is wrong | the benchmark |
| environmental — a tool was missing | you |

An environmental failure is not a result about the benchmark. Do not record one as one.

## 9. What is not resolved

| item | state |
|---|---|
| AT-19 / AT-20 | **outstanding** — needs a real independent run, which this guide sets up and cannot perform |
| network, connector, conversation isolation | **host responsibility** — not enforced here |
| release signing and provenance | **outstanding** — no signing key, no `cosign`, OIDC only inside a workflow |
| macOS builds | **deferred** — no runner minutes on this repository |
| resource limits and cancellation | **partially fixed** — cooperative deadlines, not pre-emption |

None of these prevent a bounded Level 1 run. They do prevent calling its result a
production release.
