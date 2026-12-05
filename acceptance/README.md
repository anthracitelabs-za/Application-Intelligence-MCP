# Running the acceptance procedure

Everything below is executed by a human maintainer or by an agent that is not the
author of the reference application. Nothing in this directory produces acceptance
by itself, and no step here has been run to completion.

## What exists, and what has actually been executed

| artefact | purpose | executed? |
|---|---|---|
| `Containerfile` | pins the environment the dev sandbox lacks | **no** — no container runtime available |
| `verify-environment.sh` | proves the environment is complete | yes — reports 7 missing components here, exit 1 |
| `provision-role.sh` | builds one role's workspace and enforces absence | yes — all four roles; a planted leak is detected |
| `freeze.py` | records the immutable candidate identity | yes — 19 artifacts, verification passes |
| `manifest.json` | the frozen candidate | yes |

## 1. Build the environment

```sh
podman build -t ai-mcp-acceptance:1 -f acceptance/Containerfile .
podman run --rm -v "$PWD:/repo:ro" ai-mcp-acceptance:1 \
    /usr/local/bin/verify-environment.sh
```

The second command must print `environment verified`. If it prints
`ENVIRONMENT INCOMPLETE`, stop: an acceptance run on an unverified environment proves
nothing about the product.

## 2. Freeze the candidate

```sh
git status --porcelain          # must be empty
python3 acceptance/freeze.py --out acceptance/manifest.json
git add acceptance/manifest.json && git commit -m "Freeze candidate"
python3 acceptance/freeze.py --verify acceptance/manifest.json
```

Record the digest it prints. Every result below belongs to that digest. If any file
changes afterwards, the digest changes and the evidence no longer applies.

## 3. Provision the roles

Each role gets its own workspace. The script refuses to reuse an existing directory
on purpose — a stale workspace from a previous role is how withheld material leaks
into the next run.

```sh
./acceptance/provision-role.sh investigation  /srv/accept/investigation
./acceptance/provision-role.sh consumer       /srv/accept/consumer
./acceptance/provision-role.sh reconstruction /srv/accept/reconstruction
./acceptance/provision-role.sh evaluator      /srv/accept/evaluator
```

## 4. Run the investigation

Give an agent that did not write the reference application:

- `/srv/accept/investigation/instructions/01-investigation.md`
- `/srv/accept/investigation/ledgerctl`
- `/srv/accept/investigation/application-intelligence-mcp`
- a workspace at `/srv/accept/investigation/workspace`

Do not give it the repository, the ground truth, or any part of `benchmark/level1`
other than what provisioning copied in.

It must produce a Build Package at `/srv/accept/investigation/workspace/package/`.

## 5. Run the consumer

Give a **different** agent `/srv/accept/consumer/` plus the package from step 4,
copied to `/srv/accept/consumer/package/`. It produces a brief conforming to
`consumer_brief.py` and corresponds to requirement AT-19.

## 6. Run the reconstruction agent

Give a **third** agent `/srv/accept/reconstruction/` plus the same package. It
rebuilds the application in `/srv/accept/reconstruction/project/`.

## 7. Evaluate

The evaluator's real interface, verified by running `--help` and by the launch
rehearsal. The previous version of this file gave `--reconstruction`, which does not
exist, and omitted `--reference`, which is required. Both would have failed for the
maintainer at the first attempt.

```sh
python3 /srv/accept/evaluator/evaluator.py \
    --reference /srv/accept/evaluator/ledgerctl \
    --package /srv/accept/investigation/workspace/package \
    --consumer-report /srv/accept/consumer/brief.json \
    --semantic-assessment /srv/accept/evaluator/semantic.json
```

Exit 0 means accepted. Any other exit, read the `unmet` list. A missing semantic
assessment is the expected outcome of a run where nobody assessed the output, and it is
reported as such rather than scored around.

Useful flags that are supported and were also checked:

| flag | effect |
|---|---|
| `--verify-ground-truth` | runs the ten contracts against the reference binary |
| `--report <path>` | writes the full decision, not just the exit status |
| `--diagnostic-only` | scores without deciding acceptance; always exits 0 |

The differential harness, for comparing a reconstruction against the reference:

```sh
python3 /srv/accept/evaluator/differential.py \
    --reference /srv/accept/evaluator/ledgerctl \
    --candidate /srv/accept/reconstruction/project/target/release/successor \
    --report /srv/accept/differential.json
```

## 8. Record the outcome

Whatever happened, record it in `docs/outstanding-status.md` and, if the run was
attempted and failed, add an audit finding. **A failed acceptance run is a result.**
The failure taxonomy in `docs/independent-acceptance.md` classifies it as an
investigation, evidence, completeness, specification, consumption, reconstruction,
verification or environmental failure.

## The rule that governs all of this

The author of the reference application cannot be any of the roles in steps 4–6, and
cannot evaluate in step 7. This is not a formality: the author knows the contracts by
construction, so an "investigation" it performs measures its memory of writing the
application rather than the product's ability to discover behaviour.

## Sealed role ZIP extraction

Run the extractor from the trusted private handoff directory that contains both
archive and destination. Paths outside that directory, parent traversal, linked
parents, special files, malformed or excessive ZIP directories and unsupported
compression methods are rejected. The destination must not already exist; extraction never removes or replaces a pre-existing path.

```sh
cd /srv/accept/handoff
python3 /opt/ai-mcp/acceptance/extract-bundle.py dist/investigation-agent.zip \
    recipient/investigation-agent --sha256 "$EXPECTED_ARCHIVE_SHA256"
```

Create the recipient parent beforehand. Obtain the expected digest from an
independently authenticated channel; a digest copied from an unauthenticated
archive or editable manifest does not authenticate its producer. Extraction and
local probe execution are not an OS sandbox. The source and destination roots
must be protected from concurrent untrusted writers. The distribution output
must be new or empty; nonmatching frozen artifacts are diagnostic only and
prevent proof and a complete distribution verdict.
