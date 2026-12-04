#!/usr/bin/env python3
"""Produce the independent-agent handoff bundle.

The maintainer must be able to hand this to a party that did not write the reference
application, without reading source or guessing at flags. Everything the handoff asserts
is derived from the repository at generation time, and anything it cannot establish is
reported as missing rather than described as available.

What this deliberately does not do: run any role, or write an agent's conclusions. A
handoff that arrives pre-filled with a "report" is a fabrication, and the whole point of
AT-19 and AT-20 is that they must be performed by somebody independent.

Usage:
    python3 acceptance/handoff.py --out handoff/
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LEVEL1 = os.path.join(ROOT, "benchmark", "level1")


def sha256(path: str) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def git(*args: str) -> str:
    try:
        return subprocess.run(["git", *args], cwd=ROOT, capture_output=True,
                              text=True, timeout=60).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


ROLES = {
    "investigation": {
        "instruction": "benchmark/level1/instructions/01-investigation.md",
        "inputs": ["artifact", "mcp_binary"],
        "outputs": ["workspace/package/"],
        "may_not_see": ["ground truth", "contracts", "evaluator", "reference source"],
        "capabilities": [
            "an MCP client that speaks stdio JSON-RPC",
            "the ability to run a compiled binary it is given",
            "no network access to the repository or to the maintainer's machines",
        ],
    },
    "consumer": {
        "instruction": "benchmark/level1/instructions/02-build-package.md",
        "inputs": ["investigation package", "consumer_brief.py"],
        "outputs": ["brief.json"],
        "may_not_see": ["the binary", "ground truth", "contracts", "evaluator"],
        "capabilities": [
            "a filesystem containing only the package and the brief validator",
            "no ability to run the investigated application",
        ],
    },
    "reconstruction": {
        "instruction": "benchmark/level1/instructions/03-successor.md",
        "inputs": ["investigation package"],
        "outputs": ["project/"],
        "may_not_see": ["the reference binary", "ground truth", "evaluator"],
        "capabilities": [
            "a Rust toolchain",
            "no access to the original executable: a reconstruction agent that can run "
            "the original is not reconstructing anything",
        ],
    },
    "evaluator": {
        "instruction": "benchmark/level1/instructions/04-evaluator.md",
        "inputs": ["package", "consumer brief", "semantic assessment", "successor"],
        "outputs": ["evaluation report"],
        "may_not_see": [],
        "capabilities": [
            "the ground truth, which no blind role may hold",
            "python3 and the reference binary",
        ],
    },
}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    args = parser.parse_args()
    out = os.path.abspath(args.out)
    if os.path.exists(out):
        print(f"refusing: {out} exists", file=sys.stderr)
        return 2
    os.makedirs(out)

    missing = []
    artifacts = {}

    def stage(name: str, relative: str, required: bool = True) -> None:
        source = os.path.join(ROOT, relative)
        if not os.path.exists(source):
            if required:
                missing.append(relative)
            return
        destination = os.path.join(out, "artifacts", name)
        os.makedirs(os.path.dirname(destination), exist_ok=True)
        shutil.copy2(source, destination)
        artifacts[name] = {"origin": relative, "sha256": sha256(destination),
                           "bytes": os.path.getsize(destination)}

    stage("ledgerctl", "benchmark/level1/reference/target/release/ledgerctl")
    stage("application-intelligence-mcp", "target/release/application-intelligence-mcp")
    stage("consumer_brief.py", "benchmark/level1/consumer_brief.py")
    stage("evaluator.py", "benchmark/level1/evaluator.py")
    stage("semantic.py", "benchmark/level1/semantic.py")
    stage("differential.py", "benchmark/level1/differential.py")
    stage("contracts.py", "benchmark/level1/contracts.py")
    stage("reference-behaviours.txt", "benchmark/level1/reference-behaviours.txt")
    stage("manifest.json", "acceptance/manifest.json")
    stage("Containerfile", "acceptance/Containerfile")

    for role, spec in ROLES.items():
        os.makedirs(os.path.join(out, "roles", role))
        instruction = os.path.join(ROOT, spec["instruction"])
        if os.path.exists(instruction):
            shutil.copy2(instruction, os.path.join(out, "roles", role, "INSTRUCTIONS.md"))
        else:
            missing.append(spec["instruction"])

    manifest = {}
    manifest_path = os.path.join(ROOT, "acceptance", "manifest.json")
    if os.path.exists(manifest_path):
        manifest = json.load(open(manifest_path))

    handoff = {
        "schema": "application-intelligence/independent-handoff@1",
        "generated_from": {
            "commit": git("rev-parse", "HEAD"),
            "branch": git("rev-parse", "--abbrev-ref", "HEAD"),
            "candidate_digest": manifest.get("digest"),
            "source_tree_sha256": manifest.get("candidate", {}).get("source_tree_sha256"),
        },
        "environment": {
            "containerfile": "acceptance/Containerfile",
            "build": "docker build -t ai-mcp-acceptance:1 -f acceptance/Containerfile .",
            "verify": ("docker run --rm ai-mcp-acceptance:1 verify-environment.sh"),
            "verified_in_ci": ("the acceptance-environment workflow builds this image "
                               "and runs the full verification on a GitHub-hosted runner"),
            "image_digest": manifest.get("image", {}).get("image_digest") or "",
            "note": ("an empty image_digest means no image was recorded for this "
                     "candidate; the maintainer must build and verify before use"),
        },
        "artifacts": artifacts,
        "roles": ROLES,
        "separation_of_duties": [
            "The author of the reference application may not perform any role, and may "
            "not role-play one.",
            "The investigation agent must not see the ground truth, the contracts, the "
            "evaluator or the reference source.",
            "The consumer and reconstruction agents must not see the binary they are "
            "reasoning about.",
            "Only the evaluator may hold the withheld material.",
        ],
        "isolation": {
            "filesystem": ("acceptance/provision-role.sh builds each role's workspace "
                           "from acceptance/isolation-allowlist.json and verifies the "
                           "positive property: everything present is allowlisted"),
            "not_established_here": [
                "network isolation",
                "connector isolation",
                "conversation-context isolation",
                "credential isolation",
            ],
            "note": ("a filesystem allowlist cannot rule out another channel. The "
                     "maintainer must enforce network, connector and context isolation "
                     "at the agent-host level, and should treat an agent's own claim "
                     "that it was isolated as unverified"),
        },
        "required_reports": {
            "investigation": "a Build Package under workspace/package/",
            "consumer": "brief.json conforming to consumer_brief.py, every factual claim "
                        "citing a package record that exists",
            "reconstruction": "a built successor binary and its source",
            "evaluator": "a semantic assessment naming a non-producing assessor, with a "
                         "justification per criterion",
        },
        "acceptance_criteria": {
            "structure": "consumer_brief.py accepts the brief and rejects fabricated "
                         "citations",
            "truth": "semantic.py records six satisfied criteria with justifications "
                     "from a named assessor who did not produce the package",
            "behaviour": "the evaluator's ten contracts hold and the differential "
                         "harness agrees",
        },
        "commands": {
            "provision": "./acceptance/provision-role.sh <role> <outdir>",
            "evaluate": ("python3 evaluator.py --reference ledgerctl --package <pkg> "
                         "--consumer-report <brief.json> --semantic-assessment <s.json>"),
            "differential": ("python3 differential.py --reference ledgerctl "
                             "--candidate <successor> --report <path>"),
        },
        "missing": missing,
        "status": "complete" if not missing else "incomplete",
    }

    with open(os.path.join(out, "handoff.json"), "w", encoding="utf-8") as handle:
        json.dump(handoff, handle, indent=2)
        handle.write("\n")

    print(f"handoff written to {out}")
    print(f"  candidate: {handoff['generated_from']['commit'][:7]}")
    print(f"  artifacts: {len(artifacts)}")
    print(f"  status:    {handoff['status']}")
    if missing:
        print(f"  MISSING:   {missing}")
        print("  A handoff missing required pieces is reported incomplete rather than")
        print("  shipped as though it were usable.")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
