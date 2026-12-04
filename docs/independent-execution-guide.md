# Independent Level 1 execution — maintainer launch guide

This is the operating instruction for running the Level 1 benchmark with agents that did
not write anything in this repository. It is written to be followed without reading source.

Everything here was executed before it was written: the bundles are built and proved on a
GitHub runner, extracted into directories that are not the repository, and the evaluator is
run from the extracted copy. Where a step has not been executed, it says so.

---

## 1. What you are downloading

From the **Acceptance environment** workflow run, job *Build and prove the role bundles*:

| artifact | contents | keep it? |
|---|---|---|
| `independent-acceptance-bundles` | the five role `.zip` files and `distribution.json` | yes — distribute these |
| `independent-acceptance-verification` | every proof log, the evaluator and differential output | yes — this is your evidence |
| `acceptance-environment` | image digest, toolchain verification, build log | yes — the environment record |
| `acceptance-chain` | the artifact→Ghidra→REA→MCP chain log | yes — proves the toolchain works |

`distribution.json` must say `"complete": true`. If it does not, read its `problems` array
and stop: a bundle set that is incomplete has no role that may be run against it.

## 2. Verify before you distribute

```bash
unzip independent-acceptance-bundles.zip -d dist && cd dist
python3 - <<'EOF'
import json
report = json.load(open("distribution.json"))
assert report["complete"], report["problems"]
for name, info in report["bundles"].items():
    print(f"{name:24} {info['bytes']:>10,} bytes")
EOF
```

Each archive also carries its own `verify.py` and `frozen-identities.json`. A recipient can
run `python3 verify.py` inside the extracted bundle and get a pass or a list of files whose
digests do not match. That check does not consult this repository, which is the point.

## 3. The environment

The investigation role needs a container, because it needs REA, Ghidra, Java and the
investigation tools. The other three roles are Python and a filesystem; they do not.

```bash
# Rebuild the image at the candidate commit. The digest in image-digest.txt identifies the
# image the acceptance chain ran in; verify-environment.sh proves this build is complete.
git clone https://github.com/anthracitelabs-za/Application-Intelligence-MCP
cd Application-Intelligence-MCP && git checkout <candidate commit>
docker build -f acceptance/Containerfile -t ai-mcp-acceptance:<candidate> .
docker run --rm ai-mcp-acceptance:<candidate> verify-environment.sh
```

`verify-environment.sh` runs a real headless Ghidra analysis and exits non-zero if any tool
is missing or unhealthy. It is the statement that the environment is complete.

> The image is not published to a registry. Publishing one is a release action and this
> work is not authorised to release. Rebuilding from the pinned Containerfile is the
> supported route, and it downloads the same checksum-verified components.

## 4. Starting each role

Each role gets one archive, one fresh conversation, and nothing else. **One role per
conversation.** Two roles in one conversation is two roles that can see each other's
reasoning.

### Role A — investigation (needs the container)

```bash
unzip investigation-agent.zip -d role-a && cd role-a
docker run --rm -it --network=none \
    -v "$PWD:/role" -w /role ai-mcp-acceptance:<candidate> \
    sh -c 'echo "MCP: $(./bin/application-intelligence-mcp --version)"; \
           echo "REA: $(rea --version)"; exec sh'
```

Then, in the agent host:

- Register the MCP server from `mcp-config.json` — `application-intelligence` at
  `./bin/application-intelligence-mcp --workspace ./workspace`, and `rea` as `rea mcp`.
- Add `skill/application-investigation` to the agent's skills directory.
- Give it `INSTRUCTIONS.md` and nothing else.
- **Network must be off.** The MCP server, REA and Ghidra are local; an investigator that
  can reach the internet can look up the application instead of investigating it.

**Must produce:** a Build Package under `workspace/`. Copy the whole directory out. The MCP
store it used is working state, not deliverable, and does not travel.

**Must not receive:** the reference source, the ground truth, the evaluator, the
differential harness.

### Role B — package consumer

```bash
unzip package-consumer.zip -d role-b && cd role-b
# place the Build Package in package/, then:
agent-host --conversation fresh --no-network --no-connectors \
    --instructions INSTRUCTIONS.md --workspace "$PWD"
```

**Must produce:** `brief.json` covering `capabilities`, `scope`, `inputs_outputs`,
`interfaces`, `data_contracts`, `behavioural_rules`, `error_conditions`, `dependencies`,
`sequencing`, `parity_requirements` — each claim citing a package record id that exists.
Validate it:

```bash
./tools/validate-brief.sh package brief.json
```

**Must not receive:** any binary, the reference source, the ground truth, the evaluator.

### Role C — reconstruction

```bash
unzip reconstruction-agent.zip -d role-c && cd role-c
# place the same Build Package in package/
agent-host --conversation fresh --no-network --no-connectors \
    --instructions INSTRUCTIONS.md --workspace "$PWD"
```

Runs before or after role B, but neither may see the other's output first. A brief written
after seeing a reconstruction describes the reconstruction.

**Must produce:** the successor source and a release binary under `project/`.

**Must not receive:** the reference executable. A reconstruction agent that can run the
original is not reconstructing; it is copying.

### Role D — independent evaluator

```bash
unzip independent-evaluator.zip -d role-d && cd role-d
./run-evaluation.sh <package> <brief.json> <semantic.json> <successor-binary>
```

`run-evaluation.sh` verifies the ground truth against `bin/ledgerctl`, scores the package,
and runs the differential. It is bundle-relative and does not read the repository.

**Produces:** `evaluation-report.json` and `differential-report.json`.

**Holds the withheld material.** This is the only bundle with the ground truth, the
contracts and the scoring code.

## 5. The semantic assessment

Required, and separate from the structural scoring. It must be written by a named assessor
who did not produce the package, and it must justify each of the six criteria rather than
marking them passed. Structure:

```json
{
  "assessor": "<name of a person or agent that did not produce the package>",
  "criteria": {
    "correctness":   {"satisfied": true, "justification": "..."},
    "evidence_relevance": {"satisfied": true, "justification": "..."},
    "contradictions": {"satisfied": true, "justification": "..."},
    "completeness":  {"satisfied": true, "justification": "..."},
    "scope_accuracy": {"satisfied": true, "justification": "..."},
    "instruction_adequacy": {"satisfied": true, "justification": "..."}
  }
}
```

An assessment by the package's author is not an assessment. The evaluator requires the
assessor to be named; it cannot verify that the name is honest, and neither can this guide.

## 6. What the host must enforce

| control | how |
|---|---|
| fresh conversation per role | a new session; no transcript, system prompt or tool log from another role |
| filesystem | one extracted bundle mounted, read-write only where the role writes |
| network | `--network=none` for A; no network for B, C, D |
| connectors | web search, Drive, chat, and any tool that answers from outside the bundle, disabled |
| transfer | the maintainer copies outputs forward; roles never share a mount |

**What this does not establish.** Filesystem and network separation are enforced by the
container and the host. Whether the agent used only what it was given is not something
these controls can verify. Record what was mounted and what was blocked; do not record an
assurance that independence held.

## 7. Recording the outcome

Accept only when, in one run:

- ground truth verifies against the reference (`--verify-ground-truth` exits 0);
- capability score 7/7;
- contract score 10/10, with at least six not discoverable from `--help`;
- the differential reports zero *unintended* contract differences;
- the semantic assessment has six justified criteria from a named non-producer;
- the consumer brief validates and its citations resolve.

Anything less is a result, recorded with its exact shortfall and its failure class.

## 8. What is not done, and cannot be done here

| item | state | exact prerequisite |
|---|---|---|
| AT-19 / AT-20 independent acceptance | **blocked** | an agent host, and an agent that did not write this repository |
| network/connector/context isolation, enforced | **blocked** | an agent host that can enforce them |
| production signing, release publication | **blocked** | a signing key and authorisation to release |
| macOS builds | **deferred** | macOS runner minutes on this repository |
| resource enforcement, cancellation pre-emption | **partial** | cooperative deadlines and DB limits exist; pre-emption does not |

This guide makes independent execution possible. It does not perform it, and no result
obtained by the author of the reference application counts as acceptance.
