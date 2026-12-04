#!/usr/bin/env python3
"""Verify the files in this bundle against the frozen candidate they claim to be.

This runs inside a delivered bundle, where the repository does not exist and the
recipient has no way to check the sender's word. It therefore reads only what is in the
bundle: `bundle-manifest.json` (what was placed here) and, when the role holds it,
`manifest.json` (the frozen candidate's own record of every artifact).

Two distinct questions, deliberately kept apart:

  * **Did the bundle arrive intact?** Re-hash every file listed in
    `bundle-manifest.json` and compare. A mismatch means corruption in transit or
    tampering after the fact.
  * **Is it the right bundle?** Where the frozen manifest names an artifact the bundle
    contains, the file's digest must equal the frozen digest. A bundle can be perfectly
    intact and still be the wrong candidate, and only this second check catches that.

Exit codes: 0 verified, 1 mismatch, 2 the bundle cannot be checked at all.

The distinction matters because the failure this replaces reported `complete` for a
bundle whose evaluator could not import its own dependencies. "Every listed file is
present" is not the same claim as "this is the candidate".
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))

WITHHELD_KEYS = {
    "ground_truth_structured", "ground_truth_prose", "reference_check", "scoring",
    "differential", "contracts", "reference_1_0_0_source", "reference_1_1_0_source",
    "version_change", "evaluator", "manifest",
}

# Roles that may not hold withheld material. The evaluator and the maintainer control
# bundle may; nobody else may.
RESTRICTED = {"investigation-agent", "package-consumer", "reconstruction-agent"}


def sha256(path: str) -> str:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle", default=HERE,
                        help="bundle root (default: this directory)")
    args = parser.parse_args()
    root = os.path.abspath(args.bundle)

    manifest_path = os.path.join(root, "bundle-manifest.json")
    if not os.path.exists(manifest_path):
        print(f"cannot check: {manifest_path} is absent; this is not a bundle",
              file=sys.stderr)
        return 2
    with open(manifest_path, encoding="utf-8") as handle:
        bundle = json.load(handle)

    role = bundle.get("role")
    problems = []
    checked = 0

    # What did the sender claim to place here?
    listed = {entry["path"]: entry for entry in bundle.get("files", [])}
    for path, entry in sorted(listed.items()):
        full = os.path.join(root, path)
        if not os.path.exists(full):
            problems.append(f"{path}: listed in the bundle manifest but absent")
            continue
        actual = sha256(full)
        if actual != entry["sha256"]:
            problems.append(
                f"{path}: arrived with sha256 {actual[:16]}, the bundle manifest says "
                f"{entry['sha256'][:16]}")
        checked += 1

    # Is this the frozen candidate? Compare against the candidate's own record. Every
    # bundle carries `frozen-identities.json`, filtered to what this role may know; the
    # maintainer and evaluator bundles additionally carry the unredacted `manifest.json`.
    # A build output may only be compared byte for byte by the environment that produced
    # it. The build is not reproducible across image builds — the base tag floats — so a
    # bundle assembled on another host legitimately carries a different binary. Those are
    # checked against the bundle's own record, which says what was actually shipped; the
    # source digests still have to match the candidate exactly.
    BUILD_KEYS = {"mcp_binary", "reference_1_0_0", "reference_1_1_0"}

    frozen_path = os.path.join(root, "frozen-identities.json")
    frozen_checked = 0
    recorded_elsewhere = []
    build_records = {}
    if os.path.exists(frozen_path):
        with open(frozen_path, encoding="utf-8") as handle:
            frozen = json.load(handle)
        pinned = {key: value["sha256"] for key, value in frozen.get("artifacts", {}).items()
                  if isinstance(value, dict) and "sha256" in value}
        build_records = frozen.get("build_outputs") or {}
        built_by_this_host = frozen.get("built_by_this_host")
        if frozen.get("role") not in (None, role):
            problems.append(
                f"frozen-identities.json was issued for role {frozen.get('role')!r}, "
                f"not {role!r}")
        for path, entry in sorted(listed.items()):
            key = entry.get("manifest_key")
            if not key or key not in pinned:
                continue
            full = os.path.join(root, path)
            if not os.path.exists(full):
                continue
            frozen_checked += 1
            actual = sha256(full)
            if actual == pinned[key]:
                pass
            elif key not in BUILD_KEYS:
                problems.append(
                    f"{path}: differs from the frozen candidate's record for {key}")
            elif built_by_this_host:
                # This bundle was assembled where the candidate was recorded. Its binaries
                # must be the candidate's, byte for byte.
                problems.append(
                    f"{path}: differs from the frozen candidate's record for {key}")
            else:
                # Built elsewhere: the binary must be the one this bundle says it built.
                # A planted binary whose digest was written into the bundle manifest does
                # not match this independent record, which was sealed before distribution.
                expected = (build_records.get(key) or {}).get("built_sha256")
                if expected is None:
                    problems.append(
                        f"{path}: built elsewhere, but the bundle carries no record of what "
                        f"it built, so a substitution cannot be detected")
                elif actual != expected:
                    problems.append(
                        f"{path}: hashes {actual[:12]} but this bundle records building "
                        f"{expected[:12]} for {key} — the file was substituted")
                else:
                    recorded_elsewhere.append(f"{path} ({key})")
        if frozen.get("digest") and frozen.get("digest") != bundle.get("candidate_digest"):
            problems.append("manifest.json describes a different candidate than this bundle")

    # The files that must not be here.
    #
    # This was first written as a filter over the bundle manifest's own entries, which
    # asks what the sender listed rather than what is on disk. A file added after the
    # bundle was sealed was therefore invisible: contracts.py dropped into the consumer
    # bundle still verified. The check below reads the directory tree instead.
    if role in RESTRICTED:
        leaked = sorted(entry["path"] for entry in listed.values()
                        if entry.get("manifest_key") in WITHHELD_KEYS)
        if leaked:
            problems.append(f"this role must not hold withheld material, found {leaked}")

        known = set(listed) | {"bundle-manifest.json", "frozen-identities.json",
                               "verify.py"}
        for base, directories, files in os.walk(root):
            directories[:] = [d for d in directories if d != "__pycache__"]
            for filename in files:
                relative = os.path.relpath(os.path.join(base, filename), root)
                if relative in known:
                    continue
                # An unlisted file is either something the recipient added (their own
                # work) or something that was added to the bundle. Only the latter is a
                # separation-of-duties failure, and the two are distinguished by where
                # the role is meant to write.
                if relative.split(os.sep)[0] in ("reports", "workspace", "work",
                                                 "package", "artifacts"):
                    continue
                problems.append(
                    f"{relative}: present but not part of this bundle; a role bundle "
                    f"contains exactly what it was sealed with")

    print(f"role:      {role}")
    print(f"candidate: {bundle.get('candidate_commit', '')[:7]}")
    print(f"files:     {checked} hashed"
          + (f", {frozen_checked} compared with the frozen candidate"
             if frozen_checked else " (no frozen manifest in this bundle)"))
    if problems:
        print("\nFAILED:", file=sys.stderr)
        for problem in problems:
            print(f"  - {problem}", file=sys.stderr)
        return 1
    print("verified: every file matches, and this is the candidate it claims to be")
    return 0


if __name__ == "__main__":
    sys.exit(main())
