#!/usr/bin/env python3
"""Publish the vendored dependency set to the `vendor-deps` branch.

Runs inside the CI `vendor` job. Uses the GitHub git objects API rather than
`git push` so that (a) a failed `checkout --orphan` can never force-push the
working branch, and (b) every outcome leaves a readable log on the branch, which
is the only diagnostics channel in an environment that cannot download step logs.

Environment: GH_TOKEN, GITHUB_REPOSITORY. Usage: publish-vendor.py <status> <base>
"""

import base64
import json
import os
import re
import shutil
import sys
import traceback
import urllib.error
import urllib.request
import zipfile

REPOSITORY = os.environ["GITHUB_REPOSITORY"]
TOKEN = os.environ["GH_TOKEN"]
LOG = "/tmp/job-log.txt"


def api(method, path, payload=None):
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


def publish_tree(entries, base, message):
    tree = api("POST", "/git/trees", {"tree": entries})["sha"]
    commit = api(
        "POST", "/git/commits", {"message": message, "tree": tree, "parents": [base]}
    )["sha"]
    api("PATCH", "/git/refs/heads/vendor-deps", {"sha": commit, "force": True})
    return commit


def publish_diagnostics(base, note):
    log = open(LOG, "rb").read()
    return publish_tree(
        [
            {
                "path": "vendor-log.txt",
                "mode": "100644",
                "type": "blob",
                "sha": blob(log),
            }
        ],
        base,
        f"vendor: {note}",
    )


def register():
    """Writes vendor.lock.json from the vendored crates.

    Content digests are always re-derived. Archive digests come from the crates
    that `cargo vendor` produced, which carry the registry's own package digest;
    a crate this repository had to build from a source release keeps a null
    archive digest and is recorded with its content digest only.
    """
    import hashlib

    previous = {}
    if os.path.exists("vendor.lock.json"):
        try:
            with open("vendor.lock.json", "rb") as handle:
                previous = json.load(handle).get("crates") or {}
        except (json.JSONDecodeError, OSError):
            previous = {}

    crates = {}
    for name in sorted(os.listdir("vendor")):
        path = os.path.join("vendor", name)
        if not os.path.isdir(path):
            continue
        match = re.match(r"^(?P<name>.+)-(?P<version>\d+\.\d+\.\d+.*)$", name)
        if match is None:
            raise SystemExit(f"vendor/{name}: directory is not name-version")
        key = f'{match.group("name")} {match.group("version")}'
        with open(os.path.join(path, ".cargo-checksum.json"), "rb") as handle:
            record = json.load(handle)
        files = record.get("files") or {}
        if not files:
            raise SystemExit(f"vendor/{name}: no file digests to pin")
        digest = hashlib.sha256()
        for relative in sorted(files):
            digest.update(relative.encode())
            digest.update(b"\0")
            digest.update(files[relative].encode())
            digest.update(b"\n")
        archive = record.get("package")
        if archive in (None, "0" * 64) or not re.fullmatch(r"[0-9a-f]{64}", archive or ""):
            archive = (previous.get(key) or {}).get("archive")
        crates[key] = {"archive": archive, "content": digest.hexdigest()}

    document = {
        "_comment": [
            "Register of the crates vendored into vendor/ on the vendor-deps branch.",
            "archive: SHA-256 of the published .crate tarball, or null when the crate was",
            "rebuilt from its source release because the published archive would not build",
            "in this environment (rusqlite 0.41.1 and its dependency tree) and the",
            "registry digest has not been read yet.",
            "content: SHA-256 over the crate's verified file set, which is what the build",
            "actually compiles. scripts/ci/verify-vendor.py enforces content digests on",
            "every build and re-derives archive digests in the vendoring job."
        ],
        "format": 2,
        "crates": crates,
    }
    with open("vendor.lock.json", "w", encoding="utf-8") as handle:
        json.dump(document, handle, indent=2)
        handle.write("\n")
    print(f"pinned {len(crates)} crates in vendor.lock.json", file=sys.stderr)


def main():
    status, base = sys.argv[1], sys.argv[2]
    print(f"status={status} base={base}", file=sys.stderr)
    print(f"cwd={os.getcwd()}", file=sys.stderr)
    print(f"entries={sorted(os.listdir('.'))[:20]}", file=sys.stderr)
    shutil.copyfile(LOG, "vendor-log.txt")
    if status != "0":
        print("published diagnostics:", publish_diagnostics(base, "dependency fetch failed"))
        return 1
    # Re-derive and publish the reviewed digest register with the archive so a
    # new dependency is pinned in the same commit it is introduced, and a
    # swapped archive is visible against the previous register.
    register()
    archive_entries("vendor", "/tmp/vendor-deps.zip")
    entries = [
        {"path": "Cargo.lock", "mode": "100644", "type": "blob", "sha": blob(open("Cargo.lock", "rb").read())},
        {"path": "vendor.lock.json", "mode": "100644", "type": "blob", "sha": blob(open("vendor.lock.json", "rb").read())},
        {"path": "vendor-log.txt", "mode": "100644", "type": "blob", "sha": blob(open("vendor-log.txt", "rb").read())},
    ]
    # GitHub rejects blobs above ~100 MB; 16 MB chunks stay well inside the limit
    # and keep each request short enough not to hit the API gateway timeout. The
    # chunk count is stored in its own small file so the consumer needs no index.
    with open("/tmp/vendor-deps.zip", "rb") as archive:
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
    print(f"archive is {index} chunks", file=sys.stderr)
    commit = publish_tree(entries, base, "vendor: cargo dependencies for offline builds")
    print(f"published dependency archive as {commit}")
    return 0


if __name__ == "__main__":
    try:
        code = main()
    except Exception:
        traceback.print_exc()
        try:
            print("published diagnostics:", publish_diagnostics(sys.argv[2], "publish failed"))
        except Exception as nested:
            print("could not publish diagnostics:", nested)
        sys.exit(1)
    sys.exit(code)
