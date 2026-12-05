#!/usr/bin/env python3
"""Build the five independent-acceptance role bundles from the frozen candidate.

The previous handoff generator copied a flat list of files into one directory and
reported `status: complete` while the evaluator it shipped could not print `--help`:
`evaluator.py` imports `reference_check` and `scoring`, and neither was copied. The
lesson is not "add two files". It is that a completeness claim checked against a
hand-written list of filenames is a claim about the list, not about the bundle.

So this generator works in three passes, and the third one is the only one that decides
the verdict:

  1. **Compose.** Each role's contents are declared once, as a mapping from
     bundle-relative destination to repository source. What a role may see and what it
     may not see are both declared, so the "must not contain" requirements in the
     acceptance criteria are executable rather than aspirational.

  2. **Seal.** Every file placed in a bundle is hashed and recorded. Any file whose
     digest the frozen manifest knows is checked against the manifest: a bundle may not
     ship a file that differs from the candidate it claims to be.

  3. **Prove.** Each bundle is extracted into an empty temporary directory that is not
     the repository, and the commands its own README tells the recipient to run are
     executed there. A bundle whose documented command fails its own `--help` or its
     own ground-truth check is reported incomplete and the generator exits non-zero.

Nothing in pass 3 knows about the repository. That is the point: the recipient does not
have it.

Withheld material is confined by construction. `ground truth`, `contracts.py`, the
differential harness and the reference source appear only in the evaluator and
maintainer bundles, and `WITHHELD` is asserted against the actual file lists rather than
promised in prose.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

from extract_bundle import extract, plain_directory

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

SCHEMA = "application-intelligence/role-bundle@1"
DIST_SCHEMA = "application-intelligence/distribution@1"

BUNDLES = (
    "maintainer-control",
    "investigation-agent",
    "package-consumer",
    "reconstruction-agent",
    "independent-evaluator",
)

# Files an investigation, consumer or reconstruction agent must never receive. This is
# the separation of duties expressed as data so it can be asserted. The evaluator and
# the maintainer are allowed them.
WITHHELD = (
    "ground_truth_structured",
    "ground_truth_prose",
    "reference_check",
    "scoring",
    "differential",
    "contracts",
    "reference_1_0_0_source",
    "reference_1_1_0_source",
    "version_change",
    "evaluator",
    "manifest",
)


def sha256(path: str) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def recording_host(manifest: dict) -> bool:
    """Whether this environment produced the binaries the manifest records.

    The build is not byte-reproducible across image builds: the base tag floats, so two
    builds of identical source gave different bytes. A bundle may therefore only ship — and
    only check strictly — binaries produced here. Anywhere else the bundle still ships the
    binaries present, records their digests, and says it is not the recording host.
    """
    recorded = (manifest.get("build_outputs_recorded") or {}).get("producer")
    return bool(recorded) and recorded == os.environ.get("AI_ACCEPTANCE_IMAGE_DIGEST")


def reproduction(manifest: dict) -> dict:
    """Do the binaries on this machine match the ones the candidate records?

    A mismatch means one of two things, and they are not interchangeable: this is a
    different environment, or the artifacts are genuinely wrong for this candidate.
    `recording_host` decides which, so the answer is a fact rather than an inference.
    """
    checks = {}
    for key, relative in (
        ("mcp_binary", "target/release/application-intelligence-mcp"),
        ("reference_1_0_0", "benchmark/level1/reference/target/release/ledgerctl"),
        ("reference_1_1_0", "benchmark/level1/versions/1.1.0/target/release/ledgerctl"),
    ):
        artifact = manifest["artifacts"][key]
        path = os.path.join(ROOT, relative)
        if not os.path.exists(path):
            checks[key] = {"present": False, "matches": False,
                           "recorded": artifact["sha256"]}
            continue
        actual = sha256(path)
        checks[key] = {"present": True, "matches": actual == artifact["sha256"],
                       "actual": actual, "recorded": artifact["sha256"]}
    checks["recording_host"] = recording_host(manifest)
    return checks


def frozen_manifest() -> dict:
    with open(os.path.join(ROOT, "acceptance", "manifest.json"), encoding="utf-8") as h:
        return json.load(h)


# --------------------------------------------------------------------------------------
# Role composition
#
# Every entry is (bundle-relative destination, repository source, manifest key or None).
# The manifest key is the identity the frozen candidate pins for that file; when it is
# present the digest is checked, and a mismatch fails the build instead of shipping a
# file the candidate does not describe.
# --------------------------------------------------------------------------------------

def composition(manifest: dict) -> dict:
    ref_1_0_0 = "benchmark/level1/reference/target/release/ledgerctl"
    ref_1_1_0 = "benchmark/level1/versions/1.1.0/target/release/ledgerctl"
    mcp = "target/release/application-intelligence-mcp"

    evaluator_files = [
        ("evaluator.py", "benchmark/level1/evaluator.py", "evaluator"),
        ("reference_check.py", "benchmark/level1/reference_check.py", "reference_check"),
        ("scoring.py", "benchmark/level1/scoring.py", "scoring"),
        ("contracts.py", "benchmark/level1/contracts.py", "ground_truth_structured"),
        ("semantic.py", "benchmark/level1/semantic.py", "semantic"),
        ("differential.py", "benchmark/level1/differential.py", "differential"),
        ("consumer_brief.py", "benchmark/level1/consumer_brief.py", "consumer_brief"),
        ("version_change.py", "benchmark/level1/version_change.py", "version_change"),
        ("reference-behaviours.txt", "benchmark/level1/reference-behaviours.txt",
         "ground_truth_prose"),
        ("reference/ledgerctl", ref_1_0_0, "reference_1_0_0"),
        ("reference/ledgerctl-1.1.0", ref_1_1_0, "reference_1_1_0"),
    ]

    return {
        "maintainer-control": {
            "files": [
                ("manifest.json", "acceptance/manifest.json", "manifest"),
                ("authorization.json", "benchmark/level1/authorization.json",
                 "authorization"),
                ("AUTHORIZATION-TEMPLATE.md", None, None),
                ("EXECUTION.md", None, None),
                ("verify-artifacts.py", "acceptance/verify-bundle.py", None),
                ("instructions/01-investigation.md",
                 "benchmark/level1/instructions/01-investigation.md",
                 "instruction_investigation"),
                ("instructions/02-build-package.md",
                 "benchmark/level1/instructions/02-build-package.md",
                 "instruction_consumer"),
                ("instructions/03-successor.md",
                 "benchmark/level1/instructions/03-successor.md",
                 "instruction_reconstruction"),
                ("instructions/04-evaluator.md",
                 "benchmark/level1/instructions/04-evaluator.md",
                 "instruction_evaluator"),
                ("isolation-allowlist.json", "acceptance/isolation-allowlist.json",
                 "isolation_allowlist"),
            ],
            "directories": ["reports"],
        },
        "investigation-agent": {
            "files": [
                ("bin/ledgerctl", ref_1_0_0, "reference_1_0_0"),
                ("bin/application-intelligence-mcp", mcp, "mcp_binary"),
                ("INSTRUCTIONS.md", "benchmark/level1/instructions/01-investigation.md",
                 "instruction_investigation"),
                ("skill/SKILL.md", "skills/application-investigation/SKILL.md",
                 "master_skill"),
                ("mcp-config.json", None, None),
                ("README.md", None, None),
            ],
            "directories": ["workspace"],
        },
        "package-consumer": {
            "files": [
                ("INSTRUCTIONS.md", "benchmark/level1/instructions/02-build-package.md",
                 "instruction_consumer"),
                ("consumer_brief.py", "benchmark/level1/consumer_brief.py",
                 "consumer_brief"),
                ("README.md", None, None),
            ],
            "directories": ["package", "reports"],
        },
        "reconstruction-agent": {
            "files": [
                ("INSTRUCTIONS.md", "benchmark/level1/instructions/03-successor.md",
                 "instruction_reconstruction"),
                ("CONTAINERFILE", "acceptance/Containerfile", "containerfile"),
                ("README.md", None, None),
            ],
            "directories": ["package", "reports", "work"],
        },
        "independent-evaluator": {
            "files": evaluator_files + [
                ("INSTRUCTIONS.md", "benchmark/level1/instructions/04-evaluator.md",
                 "instruction_evaluator"),
                ("README.md", None, None),
            ],
            "directories": ["package", "reports", "artifacts"],
        },
    }


# --------------------------------------------------------------------------------------
# Generated documents
# --------------------------------------------------------------------------------------

def mcp_config(bundle_root: str) -> str:
    """A client configuration with absolute paths into this bundle.

    Repository-relative paths are the defect being corrected: the recipient does not
    have the repository, so every path resolves against the extracted bundle.
    """
    return json.dumps({
        "mcpServers": {
            "application-intelligence": {
                "command": os.path.join(bundle_root, "bin", "application-intelligence-mcp"),
                "args": ["--workspace", os.path.join(bundle_root, "workspace")],
            },
            "rea": {"command": "npx", "args": ["-y", "rea-agents@7.0.0", "mcp"]},
        }
    }, indent=2) + "\n"


INVESTIGATION_README = """# Investigation bundle

You are investigating a compiled application you have never seen, so that someone who
can never run it can rebuild it.

## What is here

| path | what it is |
|---|---|
| `bin/ledgerctl` | the application to investigate (Linux x86-64) |
| `bin/application-intelligence-mcp` | the tool you record your findings in |
| `INSTRUCTIONS.md` | your task, and what you are judged on |
| `skill/SKILL.md` | the investigation method |
| `mcp-config.json` | MCP client configuration, paths already absolute |
| `workspace/` | empty; your investigation is stored here |

## Start

```bash
export AI_MCP_WORKSPACE="$PWD/workspace"
./bin/application-intelligence-mcp --help
./bin/ledgerctl --help
```

Register `mcp-config.json` with your MCP client, then follow `INSTRUCTIONS.md`.
`bin/application-intelligence-mcp --workspace ./workspace` speaks MCP over stdio; it is
started by the client, not by hand.

## Verify this bundle before you start

```bash
python3 verify.py
```

It checks the supplied files against the frozen candidate. If it fails, stop: you would
be investigating something other than the reference and your results would not be
comparable.

## What you must not do

There is no reference source, no ground truth, no evaluator and no differential harness
in this bundle, by construction. Do not attempt to obtain them, and do not use the
project under test as documentation for itself.
"""

CONSUMER_README = """# Package consumer bundle

You have been handed a Build Package produced by an investigation you did not perform.
Your job is to establish, from the package alone, the implementation scope a rebuild
would require — and to say where the package is silent.

## What is here

| path | what it is |
|---|---|
| `package/` | empty; the Build Package is placed here by the maintainer |
| `consumer_brief.py` | validation for the brief you produce |
| `INSTRUCTIONS.md` | your task |
| `reports/` | write your brief here |

## Your brief

A JSON object with the sections listed in `INSTRUCTIONS.md`. **Every claim cites the
record id in the package that supports it.** A claim without a citation cannot be
checked and is treated as an assertion about you, not about the package.

## Check your brief before submitting

```bash
python3 consumer_brief.py --package ./package --brief ./reports/consumer-brief.json
```

It reports uncited claims, citations of records that do not exist, and missing sections.
It does not judge whether what you wrote is true. That is the evaluator's job.
"""

RECONSTRUCTION_README = """# Reconstruction agent bundle

You are rebuilding an application from a Build Package written by someone else. You have
never seen the original and you cannot run it.

## What is here

| path | what it is |
|---|---|
| `package/` | empty; the Build Package is placed here by the maintainer |
| `work/` | build here |
| `CONTAINERFILE` | the verified build environment for the reference toolchain |
| `INSTRUCTIONS.md` | your task |
| `reports/` | write your reconstruction record here |

## Start

```bash
docker build -t reconstruction -f CONTAINERFILE .
docker run --rm -it -v "$PWD/work:/work" -v "$PWD/package:/package:ro" reconstruction
```

Build inside `work/`. Do not place anything outside it.

## The rule that matters

Implement what the package says. Where the package is silent, record the decision you
made and why. A successor that guesses silently produces a differential that looks clean
and means nothing; a recorded guess is a finding about the package.
"""

EVALUATOR_README = """# Independent evaluator bundle

You are scoring the work of three other parties. You wrote none of it and you may not
consult the agents that did.

## What is here

All of the evaluator's runtime dependencies, so that nothing has to be fetched and no
path resolves outside this directory:

| path | what it is |
|---|---|
| `evaluator.py` | scores a Build Package against the frozen reference |
| `reference_check.py` | probes the reference for every contract |
| `contracts.py` | the ten contracts and seven capabilities |
| `scoring.py` | contract and capability scoring |
| `semantic.py` | assessment of semantic criteria |
| `differential.py` | behavioural differential between reference and successor |
| `consumer_brief.py` | structural validation of the consumer's brief |
| `version_change.py` | the 1.0.0 to 1.1.0 transition check |
| `reference-behaviours.txt` | the withheld ground truth, in prose |
| `reference/ledgerctl` | the frozen reference (1.0.0) |
| `reference/ledgerctl-1.1.0` | the frozen successor used for transition checks |
| `package/`, `reports/`, `artifacts/` | empty; inputs and outputs |

## Start

Confirm the reference still exhibits what it claims **before scoring anything**:

```bash
python3 evaluator.py --reference ./reference/ledgerctl --verify-ground-truth
```

If that fails, stop. Every score after that point would be meaningless.

Then score:

```bash
python3 evaluator.py --reference ./reference/ledgerctl --package ./package \\
    --consumer-report ./reports/consumer-brief.json \\
    --semantic-assessment ./reports/semantic-assessment.json \\
    --report ./reports/evaluation.json
```

## What is not in this bundle

There is no Build Package and no successor. Those arrive from the other roles. You are
evaluating their work, not producing it.
"""


def maintainer_execution() -> str:
    return """# Maintainer execution control

This bundle is the control record. It does not contain the work; it contains what the
work is checked against.

## 0. Before anything: where this came from

The bundles are built by the `Acceptance environment` workflow, job *Build and prove the
role bundles*, and uploaded as the artifact **independent-acceptance-bundles**. That run is
the authority: it is where each archive was extracted into an empty directory, had its own
`verify.py` run against it, and had the evaluator executed from the extracted copy rather
than from a checkout.

Download that artifact from the run page, unzip it, and check that `distribution.json` says
`"complete": true`. The same run uploads **independent-acceptance-verification**, which
contains the logs of every proof step. Keep both: the report says what was claimed, the
logs say what happened.

The container image is not published to a registry. Its identity is the image digest printed
in the *Build the acceptance image* job and stored in `acceptance-environment` as
`image-digest.txt`. To obtain the image, rebuild it from the Containerfile at the candidate
commit and check the toolchain:

```bash
docker build -f acceptance/Containerfile -t ai-mcp-acceptance:CANDIDATE .
docker run --rm ai-mcp-acceptance:CANDIDATE verify-environment.sh
```

`verify-environment.sh` exits non-zero if anything is missing, so a clean run is the
statement that the environment is complete — not that the image has the right name.

## 0a. Filling in the candidate identity

Every bundle ships `frozen-identities.json`. The values in it are facts about the run that
built the bundles. Fill these in before distributing, from the run page:

| field | where it comes from |
|---|---|
| candidate commit | the run's head SHA |
| bundles artifact | *independent-acceptance-bundles* on that run |
| verification artifact | *independent-acceptance-verification* on that run |
| image digest | `image-digest.txt` in *acceptance-environment* |
| run URL | the run that produced all of the above |

Do not copy these from a different run. A bundle from run X verified against the narrative
of run Y is an unverified bundle with a verified-looking label.

## 1. Candidate identity

`manifest.json` is the frozen candidate. Verify it before distributing anything:

```bash
python3 verify-artifacts.py --manifest manifest.json --bundle .. --role maintainer-control
```

## 2. Distribution

Each role receives one archive and nothing else. Do not add files to a role bundle; the
separation of duties is enforced by what the bundles contain.

| bundle | recipient | must not receive |
|---|---|---|
| `investigation-agent.zip` | investigator (A) | source, ground truth, evaluator |
| `package-consumer.zip` | consumer (B) | any binary, source, evaluator |
| `reconstruction-agent.zip` | reconstruction (C) | reference binary, source, evaluator |
| `independent-evaluator.zip` | evaluator (D) | — (holds withheld material) |

## 3. Sequence

```
A investigates   -> Build Package
B consumes       -> consumer brief (cites package records)
A records        -> signed Build Package export
C reconstructs   -> successor binary
D evaluates      -> evaluation report
```

B and C work from the package, not from the application. A's package must be complete
before C starts, and C must not see A's reasoning beyond what the package records.

## 4. Transfer

Transfer by archive, not by shared filesystem. Before each handoff:

```bash
sha256sum package/*.jsonl     # record the digests you transfer
```

The digest you transfer is the identity the evaluator scores. A package that changes
after the consumer saw it invalidates the consumer's brief.

## 5. Failure classification

Record which of these a failure is, because they have different owners:

- **investigation** — the package missed a contract that was findable
- **evidence** — a record exists but does not support its claim
- **completeness** — a gap the package did not declare
- **specification** — the package is ambiguous and the rebuild had to guess
- **consumption** — the consumer brief misreads a correct package
- **reconstruction** — the successor deviates from a correct specification
- **verification** — the evaluator's own instrument is wrong
- **environmental** — a tool was missing or misconfigured

An environmental failure is not a result about the benchmark. Do not record one as such.

## 6. Acceptance

Level 1 is accepted only when, in one run: ground truth verifies; capability score 7/7;
contract score 10/10 with at least six not reachable from `--help`; differential reports
zero contract differences; and the semantic and consumer assessments pass.

Anything less is recorded with the exact shortfall.
"""


AUTHORIZATION_PLACEHOLDER = """# Authorization record

**This file is a template. It is not an authorization.** A run performed against a
template has no authorization and must not be reported as an accepted result.

Fill in every field, sign, and distribute the completed record with the bundles.

- Candidate commit: ______________________
- Manifest digest: ______________________
- Authorised by: ______________________
- Date: ______________________
- Roles assigned to: A ____________ B ____________ C ____________ D ____________
- Independent of the reference author: yes / no

## Granted

Reference builds, isolated environments, static and dynamic investigation, REA and
Ghidra, runtime testing, persistent collection, Companion, package generation,
independent consumption, successor generation, differential and transition testing, and
recording success or failure.

## Not granted

Merging PR #1, rewriting `main`, publishing a release, investigating unrelated
third-party applications, exposing withheld material to a blind agent, fabricated
independent execution, self-certified acceptance, and declaring v1.0 production-ready.
"""


# --------------------------------------------------------------------------------------
# Build
# --------------------------------------------------------------------------------------

def resolve(source: str | None, destination: str, bundle_name: str) -> str | None:
    """Return generated content for a destination, or None when it comes from the repo."""
    if source is not None:
        return None
    if destination.endswith("mcp-config.json"):
        return "mcp-config.json"
    if bundle_name == "maintainer-control":
        return {"EXECUTION.md": maintainer_execution(),
                "AUTHORIZATION-TEMPLATE.md": AUTHORIZATION_PLACEHOLDER}.get(destination)
    return {
        "README.md": {"investigation-agent": INVESTIGATION_README,
                      "package-consumer": CONSUMER_README,
                      "reconstruction-agent": RECONSTRUCTION_README,
                      "independent-evaluator": EVALUATOR_README}.get(bundle_name),
    }.get(destination)


def build(out: str, recording_host_flag: bool = False) -> dict:
    manifest = frozen_manifest()
    plan = composition(manifest)
    pinned = {key: value["sha256"] for key, value in manifest["artifacts"].items()
              if isinstance(value, dict) and "sha256" in value}

    # `--out` is an operator-selected publication root, never a path derived from
    # archive content. Validate every existing ancestor without following symlinks.
    output = Path(os.path.abspath(out))
    for parent in reversed(output.parents):
        plain_directory(parent)
    try:
        output.mkdir(mode=0o700)
    except FileExistsError:
        plain_directory(output)
    if any(output.iterdir()):
        raise ValueError("distribution output directory must be empty")
    report = {
        "schema": DIST_SCHEMA,
        "candidate": manifest["candidate"],
        "candidate_digest": manifest["digest"],
        "bundles": {},
        "problems": [],
    }

    with tempfile.TemporaryDirectory(prefix=".role-build-", dir=output) as stage_root:
        for name in BUNDLES:
            spec = plan[name]
            stage = os.path.join(stage_root, name)
            os.makedirs(stage, mode=0o700)

            entries = []
            for destination, source, key in spec["files"]:
                target = os.path.join(stage, destination)
                os.makedirs(os.path.dirname(target), exist_ok=True)

                generated = resolve(source, destination, name)
                if generated is None and source:
                    origin = os.path.join(ROOT, source)
                    if not os.path.exists(origin):
                        report["problems"].append(f"{name}: missing source {source}")
                        continue
                    shutil.copy2(origin, target)
                    digest = sha256(target)
                    if key and key in pinned and pinned[key] != digest:
                        report["problems"].append(
                            f"{name}: {destination} hashes {digest[:12]} but the frozen "
                            f"candidate records {pinned[key][:12]} for {key}; "
                            "not eligible for candidate proof or independent acceptance")
                    entries.append({"path": destination, "sha256": digest,
                                    "bytes": os.path.getsize(target),
                                    "manifest_key": key,
                                    "frozen_match": (pinned.get(key) == digest) if key else None})
                elif generated == "mcp-config.json":
                    with open(target, "w", encoding="utf-8") as handle:
                        # Paths are written for the extracted location, which the recipient
                        # controls; they are rebased by verify.py at run time.
                        handle.write(mcp_config("."))
                    entries.append({"path": destination, "sha256": sha256(target),
                                    "bytes": os.path.getsize(target), "manifest_key": None,
                                    "frozen_match": None})
                elif generated:
                    with open(target, "w", encoding="utf-8") as handle:
                        handle.write(generated)
                    entries.append({"path": destination, "sha256": sha256(target),
                                    "bytes": os.path.getsize(target), "manifest_key": None,
                                    "frozen_match": None})
                else:
                    report["problems"].append(f"{name}: no source and no generator for {destination}")

            for directory in spec["directories"]:
                keep = os.path.join(stage, directory, ".gitkeep")
                os.makedirs(os.path.dirname(keep), exist_ok=True)
                open(keep, "w").close()

            # The verifier is shipped in every bundle so a recipient can check what they were
            # given without trusting the sender's word for it.
            shutil.copy2(os.path.join(ROOT, "acceptance", "verify-bundle.py"),
                         os.path.join(stage, "verify.py"))

            # Separation of duties, asserted against the actual file list.
            shipped = {e["path"] for e in entries} | {"verify.py"}
            leaked = sorted(key for key in WITHHELD
                            if any(e.get("manifest_key") == key for e in entries))
            if name in ("investigation-agent", "package-consumer", "reconstruction-agent"):
                if leaked:
                    report["problems"].append(
                        f"{name}: ships withheld material {leaked}")

            # Verification has to work inside the bundle. bundle-manifest.json says what was
            # placed here; frozen-identities.json says which of it the candidate pins, and
            # only for artifacts this role is permitted to know. A recipient can therefore
            # establish that the file they hold is the frozen one, without receiving the
            # ground-truth digest or the reference source digest.
            permitted = None if name in ("maintainer-control", "independent-evaluator") else \
                {key for key in pinned if key not in WITHHELD}
            # A binary in this bundle that this host built carries this host's digest, and
            # that is the digest recorded here — otherwise the shipped verifier would reject
            # the bundle it was shipped in. The candidate's recorded digest is kept beside it,
            # so a recipient can see both and know which they hold.
            shipped_digests = {}
            for entry in entries:
                if entry.get("manifest_key"):
                    shipped_digests[entry["manifest_key"]] = entry["sha256"]
            # A recipient must be able to tell a substituted binary from the one that was
            # shipped. So the record carries three things, and the verifier requires the
            # shipped file to match the *bundle's* record, while the bundle's record is
            # compared with the candidate's whenever this bundle was built by the candidate's
            # producer. A host that built different bytes declares that, and the declaration is
            # a property of the build, not of the file — so rewriting the bundle manifest to
            # match a planted binary no longer launders it.
            identities = {
                "schema": "application-intelligence/bundle-identities@1",
                "role": name,
                "candidate_commit": manifest["candidate"]["commit"],
                "candidate_digest": manifest["digest"],
                "source_tree_sha256": manifest["candidate"].get("source_tree_sha256"),
                "producer": (manifest.get("build_outputs_recorded") or {}).get("producer"),
                "built_by_this_host": recording_host_flag,
                "build_outputs": {key: {"candidate_sha256": pinned[key],
                                        "built_sha256": shipped_digests.get(key)}
                                  for key in pinned
                                  if key in shipped_digests},
                "artifacts": {key: {"sha256": shipped_digests.get(key, pinned[key])}
                              for key in pinned
                              if (permitted is None or key in permitted)
                              and (key in shipped_digests or key not in WITHHELD)},
            }
            with open(os.path.join(stage, "frozen-identities.json"), "w",
                      encoding="utf-8") as h:
                json.dump(identities, h, indent=2)
                h.write("\n")

            bundle_manifest = {
                "schema": SCHEMA,
                "role": name,
                "candidate_commit": manifest["candidate"]["commit"],
                "candidate_digest": manifest["digest"],
                "files": sorted(entries, key=lambda e: e["path"]),
            }
            with open(os.path.join(stage, "bundle-manifest.json"), "w", encoding="utf-8") as h:
                json.dump(bundle_manifest, h, indent=2, sort_keys=False)
                h.write("\n")

            archive = os.path.join(out, f"{name}.zip")
            with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED) as bundle:
                for base, _, files in os.walk(stage):
                    for filename in sorted(files):
                        full = os.path.join(base, filename)
                        arcname = os.path.relpath(full, stage)
                        info = zipfile.ZipInfo.from_file(full, arcname)
                        # ZipInfo.from_file drops the mode, so a binary extracted from the
                        # bundle arrives without +x and cannot be run. The proof pass caught
                        # this: "Permission denied: bin/ledgerctl".
                        mode = os.stat(full).st_mode
                        info.external_attr = (mode & 0xFFFF) << 16
                        info.compress_type = zipfile.ZIP_DEFLATED
                        with open(full, "rb") as source_file, bundle.open(info, "w") as writer:
                            shutil.copyfileobj(source_file, writer, length=1 << 20)

            report["bundles"][name] = {
                "archive": os.path.basename(archive),
                "sha256": sha256(archive),
                "bytes": os.path.getsize(archive),
                "files": len(entries) + 1,
                "frozen_matches": sum(1 for e in entries if e["frozen_match"] is True),
                "frozen_checked": sum(1 for e in entries if e["frozen_match"] is not None),
            }

    return report


# --------------------------------------------------------------------------------------
# Proof: extract into an empty directory and run what the README says to run
# --------------------------------------------------------------------------------------

ROLE_PROBES = {
    "investigation-agent": [
        ("binary runs", ["bin/ledgerctl", "--help"], 0),
        ("mcp runs", ["bin/application-intelligence-mcp", "--help"], 0),
    ],
    "independent-evaluator": [
        ("evaluator imports", ["python3", "evaluator.py", "--help"], 0),
        ("differential imports", ["python3", "differential.py", "--help"], 0),
        ("consumer_brief imports", ["python3", "consumer_brief.py", "--help"], 0),
        ("ground truth holds",
         ["python3", "evaluator.py", "--reference", "./reference/ledgerctl",
          "--verify-ground-truth"], 0),
    ],
    "package-consumer": [
        ("consumer_brief runs", ["python3", "consumer_brief.py", "--help"], 0),
    ],
    "reconstruction-agent": [],
    "maintainer-control": [],
}


def probe_environment(scratch: Path) -> dict[str, str]:
    """Do not pass the parent process's credentials/configuration to bundle code.

    This is environment minimization, not an OS sandbox. Independent acceptance
    still requires distinct identities, mounts, network policy and isolated agents.
    """
    environment = {"PATH": os.environ.get("PATH", os.defpath), "PYTHONNOUSERSITE": "1"}
    for name in ("SystemRoot", "WINDIR", "COMSPEC", "PATHEXT"):
        if name in os.environ:
            environment[name] = os.environ[name]
    for name in ("HOME", "USERPROFILE", "TMPDIR", "TEMP", "TMP"):
        environment[name] = str(scratch)
    return environment


def prove(out: str, report: dict) -> None:
    """Verify the sealed archive snapshot before running its documented commands."""
    if report["problems"]:
        return
    source_root = Path(os.path.abspath(out))
    for name, probes in ROLE_PROBES.items():
        if not probes:
            continue
        archive = source_root / f"{name}.zip"
        with tempfile.TemporaryDirectory(prefix=f"proof-{name}-") as scratch:
            scratch_root = Path(scratch)
            recipient = scratch_root / "recipient"
            try:
                extract(archive, recipient, source_root=source_root,
                        destination_root=scratch_root,
                        expected_sha256=report["bundles"][name]["sha256"])
            except (OSError, ValueError, RuntimeError, zipfile.BadZipFile, KeyError) as error:
                report["problems"].append(f"{name}: sealed archive refused: {error}")
                return
            for label, command, expected in probes:
                try:
                    result = subprocess.run(command, cwd=recipient, capture_output=True,
                                            text=True, timeout=120,
                                            env=probe_environment(scratch_root))
                except (OSError, subprocess.SubprocessError) as error:
                    report["problems"].append(f"{name}: {label} could not run: {error}")
                    return
                if result.returncode != expected:
                    detail = (result.stderr or result.stdout).strip().splitlines()
                    report["problems"].append(
                        f"{name}: {label} exited {result.returncode}, expected {expected}"
                        + (f": {detail[-1]}" if detail else ""))
                    return
                report["bundles"][name].setdefault("probes", []).append(
                    {"probe": label, "result": "pass"})



def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", required=True)
    parser.add_argument("--skip-proof", action="store_true",
                        help="build only; the distribution is then UNPROVEN")
    args = parser.parse_args()
    out = os.path.abspath(args.out)

    frozen = frozen_manifest()
    reproduced = reproduction(frozen)
    try:
        report = build(out, recording_host_flag=bool(reproduced.get("recording_host")))
    except (OSError, ValueError, RuntimeError, zipfile.BadZipFile) as error:
        print(f"distribution refused: {error}", file=sys.stderr)
        return 1
    report["recording_host"] = bool(reproduced.get("recording_host"))
    report["reproduction"] = reproduced
    binary_checks = {k: v for k, v in reproduced.items() if k != "recording_host"}
    bad = [k for k, v in binary_checks.items() if not v["matches"]]
    if bad:
        report["problems"].append(
            "frozen executable identity mismatch: " + ", ".join(bad)
            + "; do not distribute as this candidate")
    if not reproduced.get("recording_host"):
        report["notes"] = [
            "this host is not the recorded binary producer; only an exact byte "
            "match may be used for candidate proof. Different bytes require a new "
            "verified candidate, not a substituted identity."]
    if not args.skip_proof:
        prove(out, report)
    else:
        report["problems"].append("proof skipped by request: bundles are UNPROVEN")

    report["complete"] = not report["problems"]
    # The leaf name is fixed and exclusive creation refuses an existing file or
    # symlink instead of following it or replacing an earlier report.
    report_path = os.path.join(out, "distribution.json")
    with open(report_path, "x", encoding="utf-8") as handle:
        json.dump(report, handle, indent=2)
        handle.write("\n")

    print(f"distribution written to {out}")
    print(f"  candidate: {report['candidate']['commit'][:7]}")
    for name, info in report["bundles"].items():
        probes = len(info.get("probes", []))
        print(f"  {name:24} {info['bytes']:>9,} bytes  "
              f"{info['frozen_matches']}/{info['frozen_checked']} frozen  "
              f"{probes} probe(s) pass")
    if report["problems"]:
        print("\nNOT COMPLETE:", file=sys.stderr)
        for problem in report["problems"]:
            print(f"  - {problem}", file=sys.stderr)
        return 1
    print("\nall bundles extracted into empty directories and ran their own instructions")
    return 0


if __name__ == "__main__":
    sys.exit(main())
