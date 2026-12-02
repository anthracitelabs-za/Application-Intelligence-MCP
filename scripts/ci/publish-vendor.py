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
import shutil
import sys
import traceback
import urllib.request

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
    with urllib.request.urlopen(request, timeout=120) as response:
        return json.load(response)


def blob(content):
    return api(
        "POST",
        "/git/blobs",
        {"content": base64.b64encode(content).decode(), "encoding": "base64"},
    )["sha"]


def archive_entries(prefixes):
    """Turns the vendored tree into one git archive blob.

    Uploading ~7000 individual blobs costs thousands of API round-trips and can
    take ten minutes; a single tar passed through `git archive`-compatible
    extraction is a handful of requests. The archive is extracted with
    `git archive` in `checkout-vendor`, so both paths use the same format.
    """
    import subprocess

    result = subprocess.run(
        ["tar", "--create", "--format=gnu", *prefixes],
        check=True,
        capture_output=True,
    )
    print(f"archive: {len(result.stdout)} bytes", file=sys.stderr)
    return result.stdout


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


def main():
    status, base = sys.argv[1], sys.argv[2]
    # The archive member list must be relative to the repository root.
    shutil.copyfile(LOG, "vendor-log.txt")
    if status != "0":
        print("published diagnostics:", publish_diagnostics(base, "dependency fetch failed"))
        return 1
    entries = [
        {
            "path": "vendor-deps.tar",
            "mode": "100644",
            "type": "blob",
            "sha": blob(archive_entries(["vendor", "Cargo.lock", "vendor-log.txt"])),
        },
        {"path": "Cargo.lock", "mode": "100644", "type": "blob", "sha": blob(open("Cargo.lock", "rb").read())},
        {"path": "vendor-log.txt", "mode": "100644", "type": "blob", "sha": blob(open("vendor-log.txt", "rb").read())},
    ]
    commit = publish_tree(entries, base, "vendor: cargo dependencies for offline builds")
    print(f"published dependency archive as {commit}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except BaseException:
        traceback.print_exc()
        try:
            print("published diagnostics:", publish_diagnostics(sys.argv[2], "publish failed"))
        except Exception as nested:
            print("could not publish diagnostics:", nested)
        raise
