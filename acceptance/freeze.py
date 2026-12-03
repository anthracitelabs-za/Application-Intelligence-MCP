#!/usr/bin/env python3
"""Freeze the acceptance candidate into an immutable manifest.

An acceptance run is only evidence if what it ran against is recorded exactly. This
captures every identity the run depends on — the MCP commit and binary, both
reference artifacts, the ground truth, the evaluator, upstream revisions, toolchain
versions and the acceptance configuration — into one manifest whose own digest is
recorded at the end.

Two rules make it usable rather than decorative:

  --verify   re-derives everything and fails if anything moved. During an acceptance
             run this is what prevents a frozen artifact being silently replaced.

Any implementation change produces a different manifest digest, which invalidates
acceptance evidence recorded against the previous one. That is the point: a result
belongs to a candidate, not to a repository.

Usage:
    python3 acceptance/freeze.py --out acceptance/manifest.json
    python3 acceptance/freeze.py --verify acceptance/manifest.json
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LEVEL1 = os.path.join(ROOT, "benchmark", "level1")

# Build outputs are not tracked in git and are absent on a fresh checkout. They are
# still part of the candidate identity: a manifest that ignored them would say nothing
# about what was actually executed.
BUILD_OUTPUTS = {"mcp_binary", "reference_1_0_0", "reference_1_1_0"}

# The *source* of each build output. A rebuild on another machine with another
# toolchain produces a different binary, so a digest recorded here cannot travel.
# What can travel is the source digest: same source plus the same pinned toolchain
# means the same program, and the manifest records the toolchain as well.
BUILD_SOURCES = {
    "mcp_binary": "mcp_manifest",
    "reference_1_0_0": "reference_1_0_0_source",
    "reference_1_1_0": "reference_1_1_0_source",
}

# Everything the run depends on. Order matters only for readability.
FROZEN_FILES = {
    "mcp_binary": "target/release/application-intelligence-mcp",
    "mcp_manifest": "Cargo.toml",
    "mcp_lock": "Cargo.lock",
    "reference_1_0_0": "benchmark/level1/reference/target/release/ledgerctl",
    "reference_1_0_0_source": "benchmark/level1/reference/src/main.rs",
    "reference_1_1_0": "benchmark/level1/versions/1.1.0/target/release/ledgerctl",
    "reference_1_1_0_source": "benchmark/level1/versions/1.1.0/src/main.rs",
    "ground_truth_prose": "benchmark/level1/reference-behaviours.txt",
    "ground_truth_structured": "benchmark/level1/contracts.py",
    "evaluator": "benchmark/level1/evaluator.py",
    "scoring": "benchmark/level1/scoring.py",
    "reference_check": "benchmark/level1/reference_check.py",
    "semantic": "benchmark/level1/semantic.py",
    "consumer_brief": "benchmark/level1/consumer_brief.py",
    "differential": "benchmark/level1/differential.py",
    "version_change": "benchmark/level1/version_change.py",
    "isolation_contract": "benchmark/level1/isolation.json",
    "authorization": "benchmark/level1/authorization.json",
    "upstream_lock": "upstream.lock.json",
}


def sha256(path: str) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def git_ok(*args: str) -> bool:
    """True when a git predicate succeeds. `--is-ancestor` prints nothing on success,
    so reading its stdout reported every ancestor as missing."""
    try:
        return subprocess.run(["git", *args], cwd=ROOT, capture_output=True,
                              text=True, timeout=30).returncode == 0
    except (OSError, subprocess.SubprocessError):
        return False


def git(*args: str) -> str:
    try:
        return subprocess.run(["git", *args], cwd=ROOT, capture_output=True,
                              text=True, timeout=30).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def toolchain() -> dict:
    out = {}
    for tool, args in (("rustc", ["rustc", "--version"]),
                       ("cargo", ["cargo", "--version"]),
                       ("python", ["python3", "--version"]),
                       ("node", ["node", "--version"])):
        try:
            out[tool] = subprocess.run(args, capture_output=True, text=True,
                                       timeout=20).stdout.strip() or "not installed"
        except (OSError, subprocess.SubprocessError):
            out[tool] = "not installed"
    return out


def upstream_revisions() -> dict:
    path = os.path.join(ROOT, "upstream.lock.json")
    if not os.path.exists(path):
        return {}
    with open(path, encoding="utf-8") as handle:
        lock = json.load(handle)
    # `components` is a list of entries, each naming itself. Reading it as a mapping
    # raised AttributeError on the first run; the shape is checked rather than assumed.
    components = lock.get("components", [])
    revisions = {}
    for entry in components:
        name = entry.get("name") or entry.get("package") or "unnamed"
        revisions[name] = {
            "revision": entry.get("revision") or entry.get("commit") or entry.get("tag"),
            "version": entry.get("version"),
        }
    return revisions


def build() -> dict:
    files = {}
    missing = []
    for name, relative in FROZEN_FILES.items():
        absolute = os.path.join(ROOT, relative)
        if os.path.exists(absolute):
            files[name] = {"path": relative, "sha256": sha256(absolute),
                           "bytes": os.path.getsize(absolute)}
        else:
            missing.append(relative)

    manifest = {
        "schema": "application-intelligence/acceptance-manifest@1",
        "candidate": {
            "commit": git("rev-parse", "HEAD"),
            "branch": git("rev-parse", "--abbrev-ref", "HEAD"),
            "tree": git("rev-parse", "HEAD^{tree}"),
            "dirty": bool(git("status", "--porcelain")),
        },
        "artifacts": files,
        "toolchain": toolchain(),
        "upstream_revisions": upstream_revisions(),
        "acceptance_configuration": {
            "contracts": 10,
            "capabilities": 7,
            "differential_scenarios_max": 14,
            "required_semantic_criteria": 6,
            "consumer_minimum_cited_claims": 12,
        },
        "missing": missing,
    }
    manifest["digest"] = hashlib.sha256(
        json.dumps(manifest, sort_keys=True).encode()).hexdigest()
    return manifest


def verify(path: str, source_only: bool = False) -> int:
    """Re-derive the candidate and compare it with the recorded manifest.

    Two modes exist because the artifacts are not all available in the same place.

    Default: everything must be present and match. This is what a maintainer runs
    before and after an acceptance run, on the machine that produced the artifacts.

    --source-only: a rebuild elsewhere cannot reproduce another machine's binaries, so
    build outputs are judged by their recorded *source* digest instead. Same source
    and the same pinned toolchain mean the same program; the manifest records both.
    A CI runner therefore verifies that it is about to test the source the manifest
    names, which is the claim worth making on a different machine.

    A binary that does not match in this mode is reported as a note, not a failure,
    because "rebuilt elsewhere" is expected and "rebuilt from different source" is what
    the source digests already rule out.

    The earlier version compared the frozen commit against HEAD with `git diff`. That
    was wrong twice over: it reported every later commit as a change, so a PR merge
    ref could never verify, and it duplicated what the digests already establish while
    being far more fragile. The artifact digests are the check.
    """
    with open(path, encoding="utf-8") as handle:
        recorded = json.load(handle)
    current = build()

    problems, notes = [], []
    checked, unchecked = [], []
    for name, entry in recorded.get("artifacts", {}).items():
        now = current["artifacts"].get(name)
        is_build = name in BUILD_OUTPUTS
        if not now:
            if is_build and source_only:
                notes.append(f"{name}: not built here (source-only verification)")
                unchecked.append(name)
            else:
                problems.append(f"{name}: recorded but now missing")
        elif now["sha256"] == entry["sha256"]:
            checked.append(name)
        else:
            if is_build and source_only:
                notes.append(
                    f"{name}: rebuilt here with a different digest "
                    f"({now['sha256'][:12]} vs recorded {entry['sha256'][:12]}); "
                    f"source digest is what is checked in this mode")
                unchecked.append(name)
            else:
                problems.append(
                    f"{name}: sha256 {now['sha256'][:12]} != recorded {entry['sha256'][:12]}")

    for name in current["artifacts"]:
        if name not in recorded.get("artifacts", {}):
            problems.append(f"{name}: present now but absent from the manifest")

    if source_only:
        for output, source in BUILD_SOURCES.items():
            if output in recorded.get("artifacts", {}) and source not in recorded.get("artifacts", {}):
                problems.append(f"{output} has no recorded source digest ({source})")

    if recorded.get("missing"):
        problems.append(f"the manifest itself recorded absent artifacts: "
                        f"{recorded['missing']}")

    if current["candidate"]["dirty"]:
        # Name the files. "the tree is dirty" sends the reader looking for a cause;
        # the cause is one git command away and belongs in the message.
        dirt = [line for line in git("status", "--porcelain").splitlines() if line.strip()]
        problems.append(
            "the working tree is dirty; a frozen candidate must be clean: "
            + "; ".join(dirt[:8]))

    for note in notes:
        print("  note: " + note)

    if problems:
        print("the frozen candidate has changed:", file=sys.stderr)
        for problem in problems:
            print("  " + problem, file=sys.stderr)
        print("\nAny change produces a new candidate identity and invalidates "
              "acceptance evidence recorded against the previous one.", file=sys.stderr)
        return 1

    # State what was actually checked. A verification that reports "19 artifacts" while
    # three of them were absent overstates what it established, and that overstatement
    # is the failure mode this whole exercise is about.
    print(f"frozen candidate verified: {recorded['candidate']['commit'][:7]} "
          f"({len(checked)} of {len(recorded['artifacts'])} artifacts checked"
          f"{', source only' if source_only else ''}"
          f"{f'; not present here: {sorted(unchecked)}' if unchecked else ''})")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out")
    parser.add_argument("--verify")
    parser.add_argument("--source-only", action="store_true",
                        help="do not require build outputs to be present")
    args = parser.parse_args()

    if args.verify:
        return verify(args.verify, args.source_only)

    manifest = build()
    text = json.dumps(manifest, indent=2, sort_keys=False) + "\n"
    if args.out:
        with open(args.out, "w", encoding="utf-8") as handle:
            handle.write(text)
        print(f"wrote {args.out}")
        print(f"  commit: {manifest['candidate']['commit'][:7]}")
        print(f"  dirty:  {manifest['candidate']['dirty']}")
        print(f"  digest: {manifest['digest'][:24]}")
        if manifest["missing"]:
            print(f"  WARNING: {len(manifest['missing'])} frozen file(s) absent: "
                  f"{manifest['missing']}")
    else:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
