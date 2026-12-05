#!/usr/bin/env python3
"""Publish a reviewed dependency set to a new immutable tag.

Maintainer-only operation from a trusted checkout, after independent review of
Cargo.lock, vendor.lock.json and the vendored files. Ordinary PR CI does not call
this script. Existing refs are never rewritten.

Environment: GH_TOKEN, GITHUB_REPOSITORY. Usage: publish-vendor.py <status> <base>
"""

import base64
import json
import os
import subprocess
import sys
import urllib.error
import urllib.request
import zipfile

REPOSITORY = os.environ["GITHUB_REPOSITORY"]
TOKEN = os.environ["GH_TOKEN"]


def api(method, path, payload=None, allow_missing=False):
    request = urllib.request.Request(
        f"https://api.github.com/repos/{REPOSITORY}{path}",
        method=method,
        data=json.dumps(payload).encode() if payload is not None else None,
        headers={
            "Authorization": f"Bearer {TOKEN}",
            "Accept": "application/vnd.github+json",
            "Content-Type": "application/json",
        },
    )
    try:
        with urllib.request.urlopen(request, timeout=120) as response:
            return json.load(response)
    except urllib.error.HTTPError as error:
        # `allow_missing` is for the "does this ref already exist" question, where a
        # 404 is an answer rather than a failure.
        if allow_missing and error.code == 404:
            return None
        detail = error.read().decode(errors="replace")[:2000]
        raise RuntimeError(f"{method} {path} -> {error.code}: {detail}") from None


def blob(content):
    return api(
        "POST",
        "/git/blobs",
        {"content": base64.b64encode(content).decode(), "encoding": "base64"},
    )["sha"]


def archive_entries(source, destination):
    """Packs a directory tree into zip64 chunks.

    Uploading ~7000 individual blobs costs thousands of API round-trips; a single
    archive is a handful of requests. Zip64 is used because a dependency set can
    exceed the 4 GB offset limit of plain zip, and `zipfile` writes the
    directory metadata needed to restore executables and empty directories.
    """
    # Crates in the registry can carry timestamps before 1980, which zip cannot
    # represent; clamp them rather than failing the publication.
    with zipfile.ZipFile(destination, "w", zipfile.ZIP_DEFLATED, allowZip64=True) as bundle:
        for root, dirs, files in os.walk(source):
            dirs.sort()
            for name in sorted(files):
                full = os.path.join(root, name)
                info = zipfile.ZipInfo(full, date_time=(1980, 1, 1, 0, 0, 0))
                info.external_attr = (os.stat(full).st_mode & 0xFFFF) << 16
                info.compress_type = zipfile.ZIP_DEFLATED
                with open(full, "rb") as handle:
                    bundle.writestr(info, handle.read())
    print(f"archive: {os.path.getsize(destination)} bytes", file=sys.stderr)


def cargo_lock_digest():
    """The SHA-256 of the Cargo.lock the vendored set was produced from."""
    import hashlib

    with open("Cargo.lock", "rb") as handle:
        return hashlib.sha256(handle.read()).hexdigest()


def publish_tag(commit, lock_digest):
    """Create an immutable tag; refuse to change an existing one."""
    ref = f"refs/tags/vendor-deps-{lock_digest}"
    api("POST", "/git/refs", {"ref": ref, "sha": commit})


def publish_tree(entries, base, message):
    tree = api("POST", "/git/trees", {"tree": entries})["sha"]
    commit = api(
        "POST", "/git/commits", {"message": message, "tree": tree, "parents": [base]}
    )["sha"]
    return commit


def main():
    status, base = sys.argv[1], sys.argv[2]
    if status != "0":
        raise SystemExit("dependency preparation failed; no publication attempted")
    lock_digest = cargo_lock_digest()
    existing = api("GET", f"/git/ref/tags/vendor-deps-{lock_digest}", allow_missing=True)
    if existing:
        raise SystemExit("dependency tag already exists; verify it without republishing")
    subprocess.run([sys.executable, "scripts/ci/verify-vendor.py", "--strict"], check=True)
    import tempfile

    with tempfile.TemporaryDirectory(prefix="vendor-deps-") as tmpdir:
        archive_path = os.path.join(tmpdir, "vendor-deps.zip")
        archive_entries("vendor", archive_path)
        entries = [
            {"path": "Cargo.lock", "mode": "100644", "type": "blob", "sha": blob(open("Cargo.lock", "rb").read())},
            {"path": "vendor.lock.json", "mode": "100644", "type": "blob", "sha": blob(open("vendor.lock.json", "rb").read())},
        ]
        # GitHub rejects blobs above ~100 MB; 16 MB chunks stay well inside the limit
        # and keep each request short enough not to hit the API gateway timeout. The
        # chunk count is stored in its own small file so the consumer needs no index.
        with open(archive_path, "rb") as archive:
            index = 0
            while True:
                chunk = archive.read(16 * 1024 * 1024)
                if not chunk:
                    break
                entries.append(
                    {
                        "path": f"vendor-deps.zip.part{index:03d}",
                        "mode": "100644",
                        "type": "blob",
                        "sha": blob(chunk),
                    }
                )
                index += 1
    entries.append(
        {
            "path": "vendor-deps.zip.parts",
            "mode": "100644",
            "type": "blob",
            "sha": blob(str(index).encode()),
        }
    )
    # AUD-016: record which lockfile this archive was produced from. The consumer
    # compares it against the Cargo.lock of the commit it is building, so a stale
    # or substituted archive is rejected instead of silently used — `vendor-deps`
    # is a mutable branch, and its tip is not a version.
    entries.append(
        {
            "path": "cargo-lock.digest",
            "mode": "100644",
            "type": "blob",
            "sha": blob(cargo_lock_digest().encode()),
        }
    )
    print(f"archive is {index} chunks", file=sys.stderr)
    commit = publish_tree(entries, base, "vendor: cargo dependencies for offline builds")
    lock_digest = cargo_lock_digest()
    # AUD-016: the tag is what builds actually fetch, so it must exist.
    publish_tag(commit, lock_digest)
    print(f"published dependency archive as {commit}, tagged vendor-deps-{lock_digest}")
    return 0


if __name__ == "__main__":
    code = main()
    sys.exit(code)
