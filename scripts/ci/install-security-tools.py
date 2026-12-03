#!/usr/bin/env python3
"""Install cargo-audit and cargo-deny at pinned versions with pinned digests.

`cargo install` resolves whatever version satisfies a range and compiles it from
crates.io, so the security tools themselves were an unpinned, unreviewed
dependency of the security job — and the job failed outright when the pinned
range stopped resolving. This installs the official release binaries instead:
the version, the URL and the SHA-256 of the archive are all fixed here, and a
download that does not match its digest is rejected.

The digests were read from the GitHub release API (`assets[].digest`), i.e. from
the publisher's own record of the asset, not from the downloaded file.
"""

from __future__ import annotations

import hashlib
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request

TOOLS = [
    {
        "name": "cargo-audit",
        "version": "0.22.1",
        "url": "https://github.com/rustsec/rustsec/releases/download/cargo-audit/"
        "v0.22.1/cargo-audit-x86_64-unknown-linux-gnu-v0.22.1.tgz",
        "sha256": "1890badd5f15831a9af4b074399fcd21e6f7c0fe42c84e9254cdffc9f813765c",
    },
    {
        "name": "cargo-deny",
        "version": "0.18.3",
        "url": "https://github.com/EmbarkStudios/cargo-deny/releases/download/"
        "0.18.3/cargo-deny-0.18.3-x86_64-unknown-linux-musl.tar.gz",
        "sha256": "5037f3c167a8da8cea04c34a89e74cef95c646f2a537750b2db58e54f6a788e7",
    },
]


def digest_matches(path: str, expected: str) -> bool:
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest() == expected


def install(tool: dict, destination: str) -> str:
    with tempfile.TemporaryDirectory() as tmp:
        archive = os.path.join(tmp, "archive")
        print(f"downloading {tool['name']} {tool['version']}", flush=True)
        with urllib.request.urlopen(tool["url"], timeout=120) as response, open(
            archive, "wb"
        ) as handle:
            shutil.copyfileobj(response, handle)
        if not digest_matches(archive, tool["sha256"]):
            raise SystemExit(
                f"{tool['name']}: archive digest does not match the pinned "
                f"{tool['sha256']}; refusing to install"
            )
        with tarfile.open(archive) as bundle:
            for member in bundle.getmembers():
                member_name = os.path.basename(member.name)
                if member_name == tool["name"]:
                    source = bundle.extractfile(member)
                    if source is None:
                        raise SystemExit(f"{tool['name']}: archive has no binary")
                    target = os.path.join(destination, tool["name"])
                    with open(target, "wb") as handle:
                        shutil.copyfileobj(source, handle)
                    os.chmod(target, 0o755)
                    return target
    raise SystemExit(f"{tool['name']}: archive did not contain the expected binary")


def main() -> None:
    destination = os.path.expanduser("~/.cargo/bin")
    os.makedirs(destination, exist_ok=True)
    for tool in TOOLS:
        binary = install(tool, destination)
        version = subprocess.run(
            [binary, "--version"], capture_output=True, text=True, check=True
        ).stdout.strip()
        print(f"installed {version}")
        if tool["version"] not in version:
            raise SystemExit(
                f"{tool['name']}: installed {version}, expected {tool['version']}"
            )
    print("security tooling installed at pinned versions and digests")


if __name__ == "__main__":
    sys.exit(main())
