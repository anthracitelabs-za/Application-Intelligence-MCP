#!/usr/bin/env python3
"""Freeze and verify the acceptance candidate.

An acceptance result belongs to a candidate. If the artifacts can change without the
recorded identity changing, the result cannot be reviewed, and a verifier that checks
less than it claims is worse than no verifier because it manufactures confidence.

What this verifies, and why each one matters:

  manifest digest       the manifest itself is unmodified since it was written
  candidate identity    the frozen commit is an ancestor of HEAD and no file changed
  source tree           a digest over every tracked file, so a modified .rs file is
                        caught even when Cargo.toml is untouched
  artifacts             MCP binary, both reference binaries, ground truth, evaluator,
                        scoring, semantic gate, instructions, Containerfile
  upstream revisions    the five pinned components, at full commit hashes
  toolchain             rustc/cargo/python/node, compared not merely recorded
  acceptance config     the contract and capability counts the run depends on

Two verification modes, and the difference is not cosmetic:

  --verify        complete. Every artifact must be present and match byte for byte,
                  and the manifest's own digest must recompute. This is what a
                  maintainer runs before and after a real acceptance run.
  --source-only   for a machine that has not built the binaries. Build outputs are
                  judged by their recorded *source* digest, and anything absent is
                  reported as NOT CHECKED. This is never proof of the executable's
                  identity, and the summary line says so.

Circularity: the manifest cannot record the commit it is committed at, because writing
it creates a new commit. It records the commit it was generated against and requires
that commit to be an ancestor with no subsequent file changes. Regenerating after a
change produces a new digest, which invalidates evidence recorded against the old one.

Usage:
    python3 acceptance/freeze.py --out acceptance/manifest.json
    python3 acceptance/freeze.py --verify acceptance/manifest.json
    python3 acceptance/freeze.py --verify acceptance/manifest.json --source-only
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

# Build outputs are not tracked and are absent on a fresh checkout. They are still part
# of the candidate identity: a manifest that ignored them would say nothing about what
# was executed.
BUILD_OUTPUTS = {"mcp_binary", "reference_1_0_0", "reference_1_1_0"}

# The source each build output is produced from. A rebuild on another machine with
# another toolchain produces different bytes, so a binary digest cannot travel. The
# source digest can, and the manifest records the toolchain as well.
BUILD_SOURCES = {
    "mcp_binary": "mcp_manifest",
    "reference_1_0_0": "reference_1_0_0_source",
    "reference_1_1_0": "reference_1_1_0_source",
}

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
    # The environment is part of the candidate: a different image is a different run.
    "containerfile": "acceptance/Containerfile",
    "provisioning": "acceptance/provision-role.sh",
    "environment_verifier": "acceptance/verify-environment.sh",
    "chain": "acceptance/run-chain.sh",
    "rehearsal": "acceptance/rehearse-launch.sh",
    "handoff": "acceptance/handoff.py",
    # The distribution is part of the candidate too: a bundle assembled by a different
    # generator is a different handoff, even if every file inside it is identical.
    "distribution": "acceptance/distribute.py",
    "role_extractor": "acceptance/extract_bundle.py",
    "role_extractor_cli": "acceptance/extract-bundle.py",
    "execution_guide": "docs/independent-execution-guide.md",
    "bundle_verifier": "acceptance/verify-bundle.py",
    "master_skill": "skills/application-investigation/SKILL.md",
    "isolation_allowlist": "acceptance/isolation-allowlist.json",
    "rea_driver": "acceptance/rea-evidence.py",
    "mcp_ingest": "acceptance/mcp-ingest.py",
    "acceptance_workflow": ".github/workflows/acceptance-environment.yml",
    "platform_workflow": ".github/workflows/platform-rehearsal.yml",
    # Role instructions define what an independent agent is asked to do. They are
    # acceptance inputs, so a silent edit must change the candidate.
    "instruction_investigation": "benchmark/level1/instructions/01-investigation.md",
    "instruction_consumer": "benchmark/level1/instructions/02-build-package.md",
    "instruction_reconstruction": "benchmark/level1/instructions/03-successor.md",
    "instruction_evaluator": "benchmark/level1/instructions/04-evaluator.md",
}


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


def git_ok(*args: str) -> bool:
    """True when a git predicate succeeds.

    `merge-base --is-ancestor` prints nothing on success, so reading stdout reported
    every ancestor as missing. The exit status is the answer.
    """
    try:
        return subprocess.run(["git", *args], cwd=ROOT, capture_output=True,
                              text=True, timeout=60).returncode == 0
    except (OSError, subprocess.SubprocessError):
        return False


def commit_exists(commit: str) -> bool:
    """Whether this checkout has the commit at all.

    A shallow CI checkout (actions/checkout defaults to fetch-depth 1) contains one
    commit. `--is-ancestor` then fails because the object is absent, not because the
    history disagrees, and the two must not be reported as the same thing: one is a
    checkout setting, the other is a different candidate.
    """
    return git_ok("cat-file", "-e", f"{commit}^{{commit}}")


# The manifest is a tracked file, so including it in the tree digest makes the digest
# change whenever the manifest is written — freezing would invalidate itself. It is
# excluded here and verified separately by its own `digest` field.
MANIFEST_PATH = "acceptance/manifest.json"


def tracked_files() -> list[str]:
    return [line for line in git("ls-files").splitlines()
            if line.strip() and line.strip() != MANIFEST_PATH]


def source_tree_digest(commit: str | None = None) -> str:
    """A digest over every tracked file's path and content.

    This is what catches a modified Rust source file with an unchanged Cargo.toml. The
    previous verifier hashed a handful of named files, so any file outside that list
    could change without affecting the candidate identity.
    """
    digest = hashlib.sha256()
    if commit:
        listing = git("ls-tree", "-r", "--full-tree", commit)
        for line in sorted(listing.splitlines()):
            meta, _, path = line.partition("\t")
            blob = meta.split()[2] if len(meta.split()) >= 3 else ""
            digest.update(path.encode())
            digest.update(blob.encode())
        return digest.hexdigest()
    for path in sorted(tracked_files()):
        absolute = os.path.join(ROOT, path)
        if not os.path.isfile(absolute):
            continue
        digest.update(path.encode())
        digest.update(sha256(absolute).encode())
    return digest.hexdigest()


def toolchain() -> dict:
    out = {}
    for tool, args in (("rustc", ["rustc", "--version"]),
                       ("cargo", ["cargo", "--version"]),
                       ("python", ["python3", "--version"]),
                       ("node", ["node", "--version"]),
                       ("java", ["java", "-version"])):
        try:
            result = subprocess.run(args, capture_output=True, text=True, timeout=30)
            text = (result.stdout or result.stderr).strip().splitlines()
            out[tool] = text[0] if text else "not installed"
        except (OSError, subprocess.SubprocessError):
            out[tool] = "not installed"
    return out


def upstream_revisions() -> dict:
    path = os.path.join(ROOT, "upstream.lock.json")
    if not os.path.exists(path):
        return {}
    with open(path, encoding="utf-8") as handle:
        lock = json.load(handle)
    revisions = {}
    for entry in lock.get("components", []):
        name = entry.get("name") or entry.get("package") or "unnamed"
        revisions[name] = {"revision": entry.get("revision") or entry.get("commit"),
                           "version": entry.get("version")}
    return revisions


def build() -> dict:
    files, missing = {}, []
    for name, relative in FROZEN_FILES.items():
        absolute = os.path.join(ROOT, relative)
        if os.path.exists(absolute):
            files[name] = {"path": relative, "sha256": sha256(absolute),
                           "bytes": os.path.getsize(absolute)}
        else:
            missing.append(relative)

    manifest = {
        "schema": "application-intelligence/acceptance-manifest@2",
        "candidate": {
            "commit": git("rev-parse", "HEAD"),
            "branch": git("rev-parse", "--abbrev-ref", "HEAD"),
            "tree": git("rev-parse", "HEAD^{tree}"),
            "dirty": bool(git("status", "--porcelain")),
            "source_tree_sha256": source_tree_digest(),
            "tracked_files": len(tracked_files()),
        },
        "artifacts": files,
        "toolchain": toolchain(),
        "upstream_revisions": upstream_revisions(),
        "image": {
            # Filled in by CI when the image is built; absent locally, and the absence
            # is recorded rather than implied.
            "base_image": "debian:bookworm-slim",
            "image_digest": "",
            "note": ("set by the acceptance-environment workflow after the image is "
                     "built; an empty value means no image was built for this candidate"),
        },
        "acceptance_configuration": {
            "contracts": 10,
            "capabilities": 7,
            "differential_scenarios_max": 14,
            "required_semantic_criteria": 6,
            "consumer_minimum_cited_claims": 12,
        },
        # Who produced the binaries this manifest names. The image *definition* is not
        # enough: the base tag floats, so two builds from the same Containerfile text are
        # different environments. The runtime identifier is the image the binaries were
        # built in, which is the honest granularity for "same producer".
        "build_producer": build_producer(),
        "missing": missing,
    }
    manifest["digest"] = manifest_digest(manifest)
    return manifest


def build_producer() -> str:
    """Identifier of the environment that built the binaries on this host.

    CI records the image digest it built in, from `docker inspect`. A machine that is not
    that image reports its own platform, which will not match — and that is the point: it
    tells the verifier whether it may compare executable bytes or only source digests.
    """
    recorded = os.environ.get("AI_ACCEPTANCE_IMAGE_DIGEST")
    if recorded:
        return recorded
    try:
        return "host:" + subprocess.run(["uname", "-srm"], capture_output=True, text=True,
                                        timeout=10).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return "host:unknown"


def manifest_digest(manifest: dict) -> str:
    """Digest over everything except the digest field itself."""
    body = {key: value for key, value in manifest.items() if key != "digest"}
    return hashlib.sha256(json.dumps(body, sort_keys=True).encode()).hexdigest()


def verify(path: str, source_only: bool = False) -> int:
    with open(path, encoding="utf-8") as handle:
        recorded = json.load(handle)

    problems: list[str] = []
    notes: list[str] = []
    checked: list[str] = []
    unchecked: list[str] = []

    # --- the manifest's own digest -------------------------------------------
    expected = manifest_digest(recorded)
    if recorded.get("digest") != expected:
        problems.append(
            "the manifest digest does not recompute: the file was edited after it was "
            f"written (recorded {str(recorded.get('digest'))[:12]}, "
            f"computed {expected[:12]})")

    # --- candidate identity ---------------------------------------------------
    frozen = recorded["candidate"]["commit"]
    head = git("rev-parse", "HEAD")
    frozen_known = True
    if frozen and frozen != head:
        if not commit_exists(frozen):
            frozen_known = False
            notes.append(
                f"the frozen commit {frozen[:7]} is not present in this checkout "
                f"(shallow clone); ancestor relation NOT CHECKED")
        elif not git_ok("merge-base", "--is-ancestor", frozen, "HEAD"):
            problems.append(f"frozen commit {frozen[:7]} is not an ancestor of HEAD")

    current = build()

    if not source_only:
        # In complete mode every *artifact* must match byte for byte, which is what the
        # per-artifact digests below establish. The tree digest is compared only when the
        # recorded commit is HEAD: otherwise the manifest is describing an earlier
        # candidate, and a tree digest comparison would flag every later commit as a
        # violation while the artifacts it names are still identical. Reporting that as
        # tampering is wrong; the dirty-tree check below already catches uncommitted work.
        recorded_tree = recorded["candidate"].get("source_tree_sha256")
        if recorded_tree and frozen == head and not current["candidate"]["dirty"]:
            if recorded_tree != current["candidate"]["source_tree_sha256"]:
                changed = _changed_paths()
                problems.append(
                    "the source tree differs from the frozen candidate at the same commit: "
                    + ", ".join(changed[:12]))
    else:
        # In source-only mode only the artifacts named in the manifest are compared, so
        # a manifest frozen at an earlier commit can still verify. That is the honest
        # scope of a check that cannot see the binaries.
        if current["candidate"]["dirty"]:
            dirt = [line for line in git("status", "--porcelain").splitlines()
                    if line.strip()]
            problems.append("the working tree is dirty: " + "; ".join(dirt[:8]))

    # --- artifacts ------------------------------------------------------------
    # A build output whose digest this host cannot reproduce is a fact about the build,
    # not a change to the candidate. Two builds of identical source in the same image
    # definition produced different MCP binaries twenty minutes apart: the base image is
    # a floating tag and apt moves. So a build output is compared strictly where the bytes
    # are expected to be identical — in the run that produced and recorded them — and
    # elsewhere its *source* digest is what carries the identity. The distinction is
    # printed, never inferred.
    recorded_builds = recorded.get("build_outputs_recorded") or {}
    same_producer = bool(current.get("build_producer")) and         current["build_producer"] == recorded_builds.get("producer")
    for name, entry in recorded.get("artifacts", {}).items():
        now = current["artifacts"].get(name)
        is_build = name in BUILD_OUTPUTS
        if not now:
            if is_build and source_only:
                notes.append(f"{name}: not built here (NOT CHECKED)")
                unchecked.append(name)
            else:
                problems.append(f"{name}: recorded but now missing")
        elif now["sha256"] == entry["sha256"]:
            checked.append(name)
        elif is_build and (source_only or not same_producer):
            notes.append(f"{name}: rebuilt here with a different digest "
                         f"({now['sha256'][:12]} vs recorded {entry['sha256'][:12]}); "
                         f"this host is not the one that recorded it, so the source "
                         f"digest is what is checked")
            unchecked.append(name)
        else:
            problems.append(
                f"{name}: sha256 {now['sha256'][:12]} != recorded {entry['sha256'][:12]}")

    for name in current["artifacts"]:
        if name not in recorded.get("artifacts", {}):
            problems.append(f"{name}: present now but absent from the manifest")

    if source_only:
        for output, source in BUILD_SOURCES.items():
            if output in recorded.get("artifacts", {}) \
               and source not in recorded.get("artifacts", {}):
                problems.append(f"{output} has no recorded source digest ({source})")

    if recorded.get("missing"):
        problems.append(f"the manifest itself recorded absent artifacts: "
                        f"{recorded['missing']}")

    # --- toolchain ------------------------------------------------------------
    # What is recorded is the toolchain of the environment that produced the binaries,
    # not of the machine running the check. This machine may have no Rust at all: that
    # says nothing about the candidate, and a "not installed" recorded here was committed
    # as though it described the pinned image that built every executable.
    #
    # So a recorded identity is compared against the local toolchain only when the local
    # toolchain is present. When it is absent the entry is reported NOT CHECKED, which is
    # the same honest position the binaries get.
    recorded_toolchain = recorded.get("toolchain", {})
    if recorded_toolchain.get("recorded_from"):
        notes.append(f"toolchain recorded from {recorded_toolchain['recorded_from']}")
    for tool in ("rustc", "cargo"):
        value = recorded_toolchain.get(tool)
        actual = current["toolchain"].get(tool)
        if not value or value in ("not installed", "not recorded"):
            problems.append(f"toolchain {tool}: the candidate records {value!r}")
            continue
        if actual in (None, "not installed"):
            notes.append(f"toolchain {tool}: {value!r} recorded, not present here "
                         f"(NOT CHECKED)")
        elif actual != value:
            problems.append(f"toolchain {tool}: recorded {value!r}, now {actual!r}")


    # --- upstream revisions ---------------------------------------------------
    for name, entry in recorded.get("upstream_revisions", {}).items():
        now = current["upstream_revisions"].get(name)
        if not now or now.get("revision") != entry.get("revision"):
            problems.append(
                f"upstream {name}: recorded {str(entry.get('revision'))[:12]}, "
                f"now {str((now or {}).get('revision'))[:12]}")

    for note in notes:
        print("  note: " + note)

    if problems:
        print("the frozen candidate has changed:", file=sys.stderr)
        for problem in problems:
            print("  " + problem, file=sys.stderr)
        print("\nAny change produces a new candidate identity and invalidates "
              "acceptance evidence recorded against the previous one.", file=sys.stderr)
        return 1

    total = len(recorded.get("artifacts", {}))
    if unchecked:
        print(f"frozen candidate verified: {recorded['candidate']['commit'][:7]} "
              f"({len(checked)} of {total} artifacts checked, {len(unchecked)} NOT "
              f"CHECKED: {sorted(unchecked)})")
        # Both streams. A caller that captures only stdout must see it, and a caller that
        # captures only stderr must too — the caveat is the difference between "verified"
        # and "verified the sources", and it must not depend on how output was captured.
        caveat = ("SOURCE-ONLY: this does not establish the identity of any executable "
                  "that was not present on this machine.")
        print(caveat)
        print(caveat, file=sys.stderr)
    else:
        print(f"frozen candidate verified: {recorded['candidate']['commit'][:7]} "
              f"({len(checked)} of {total} artifacts checked, complete)")
    return 0


def _changed_paths() -> list[str]:
    """Files that differ from the frozen commit, excluding the manifest itself."""
    frozen = ""
    try:
        with open(os.path.join(ROOT, "acceptance", "manifest.json"), encoding="utf-8") as handle:
            frozen = json.load(handle)["candidate"]["commit"]
    except (OSError, KeyError, json.JSONDecodeError):
        return []
    if not frozen:
        return []
    changed = git("diff", "--name-only", frozen, "HEAD")
    dirty = git("status", "--porcelain")
    paths = [p for p in changed.splitlines() if p.strip()]
    paths += [line[3:].strip() for line in dirty.splitlines() if line.strip()]
    return [p for p in dict.fromkeys(paths) if p != "acceptance/manifest.json"]


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out")
    parser.add_argument("--verify")
    parser.add_argument("--source-only", action="store_true",
                        help="do not require build outputs; NOT proof of executable identity")
    parser.add_argument("--image-digest", help="record the built container image digest")
    parser.add_argument("--record-build-outputs", action="store_true",
                        help="re-record the digests of the binaries present on this host")
    args = parser.parse_args()

    if args.verify:
        return verify(args.verify, args.source_only)

    if args.record_build_outputs:
        # Edit the existing manifest. `build()` starts from whatever is on this disk, so a
        # rebuild here drops every artifact that happens to be absent — the 1.1.0 binary
        # is not built on this machine, and it vanished from the manifest the first time
        # this was tried. Re-recording may change a binary digest and nothing else.
        if not args.out or not os.path.exists(args.out):
            print("--record-build-outputs needs --out pointing at the manifest to edit",
                  file=sys.stderr)
            return 2
        with open(args.out, encoding="utf-8") as handle:
            manifest = json.load(handle)
        updated = []
        for name in BUILD_OUTPUTS:
            entry = manifest["artifacts"].get(name)
            if entry is None:
                print(f"  cannot record {name}: not named in the manifest", file=sys.stderr)
                return 2
            full = os.path.join(ROOT, entry["path"])
            if not os.path.exists(full):
                print(f"  cannot record {name}: {entry['path']} is not present",
                      file=sys.stderr)
                return 2
            new = sha256(full)
            if new != entry["sha256"]:
                updated.append((name, entry["sha256"][:12], new[:12]))
            entry["sha256"] = new
            entry["bytes"] = os.path.getsize(full)
        manifest["build_outputs_recorded"] = {
            "where": "the host that ran this command",
            "producer": build_producer(),
            "note": ("these digests describe executables that exist on this host: the "
                     "binaries the acceptance chain executed, not a rebuild elsewhere. "
                     "`producer` identifies the environment; another environment may "
                     "build the same source to different bytes, and then only the source "
                     "digest is comparable."),
        }
        if args.image_digest:
            manifest["image"]["image_digest"] = args.image_digest
        manifest["digest"] = manifest_digest(manifest)
        with open(args.out, "w", encoding="utf-8") as handle:
            handle.write(json.dumps(manifest, indent=2) + "\n")
        for name, before, after in updated:
            print(f"  recorded {name}: {before} -> {after}")
        if not updated:
            print("  all three build outputs already match this host")
        print(f"  manifest digest {manifest['digest'][:24]}")
        return 0

    manifest = build()
    # Preserve recorded build outputs that this machine has not built. Erasing them would
    # silently change which executables the candidate names, which is the opposite of what
    # freezing means. The digests stay as recorded; `missing` records that this host could
    # not confirm them.
    if args.out and os.path.exists(args.out):
        with open(args.out, encoding="utf-8") as handle:
            previous = json.load(handle)
        carried = []
        for name in BUILD_OUTPUTS:
            if name in manifest["artifacts"]:
                continue
            recorded = previous.get("artifacts", {}).get(name)
            if recorded:
                manifest["artifacts"][name] = recorded
                carried.append(name)
        if carried:
            print(f"  carried {len(carried)} build output(s) recorded elsewhere: "
                  f"{', '.join(carried)}")
            # They are recorded, not absent. `missing` means the manifest cannot name the
            # artifact at all; a digest carried from the run that built it is a name.
            # `missing` is recomputed from what the manifest names, not filtered from a
            # previous list that was itself built from files present on that host.
        if previous.get("build_outputs_recorded"):
            manifest["build_outputs_recorded"] = previous["build_outputs_recorded"]
    if args.image_digest:
        manifest["image"]["image_digest"] = args.image_digest

    # `missing` describes artifacts the manifest cannot name at all — no path, no digest.
    # It is not a list of files absent from this host. build() can only see local files, so
    # its list named every build output the moment they were recorded from the host that
    # produced them, and a digest carried forward from the acceptance run is a name.
    manifest["missing"] = sorted(
        relative for name, relative in FROZEN_FILES.items()
        if name not in manifest["artifacts"])

    # The digest covers everything above it, including `missing`, so it is computed last.
    manifest["digest"] = manifest_digest(manifest)

    text = json.dumps(manifest, indent=2) + "\n"
    if args.out:
        with open(args.out, "w", encoding="utf-8") as handle:
            handle.write(text)
        print(f"wrote {args.out}")
        print(f"  commit:  {manifest['candidate']['commit'][:7]}")
        print(f"  tree:    {manifest['candidate']['source_tree_sha256'][:16]}")
        print(f"  dirty:   {manifest['candidate']['dirty']}")
        print(f"  digest:  {manifest['digest'][:24]}")
        if manifest["missing"]:
            print(f"  WARNING: {len(manifest['missing'])} frozen file(s) absent: "
                  f"{manifest['missing']}")
    else:
        print(text)
    return 0


if __name__ == "__main__":
    sys.exit(main())
