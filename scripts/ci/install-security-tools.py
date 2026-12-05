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
        "version": "0.23.0",
        "url": "https://github.com/rustsec/rustsec/releases/download/cargo-audit/"
        "v0.23.0/cargo-audit-x86_64-unknown-linux-gnu-v0.23.0.tgz",
        "sha256": "b77993532b253fcbf550996d7716465ec3d734d4e74e7f87bfb65a19add0fb59",
    },
    {
        "name": "cargo-deny",
        "version": "0.22.2",
        "url": "https://github.com/EmbarkStudios/cargo-deny/releases/download/"
        "0.22.2/cargo-deny-0.22.2-x86_64-unknown-linux-musl.tar.gz",
        "sha256": "9f831cfb5d03a5093c0810091a7bd3b5e4724a1288cbe5718d8ce8cef2590adf",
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
                    os.chmod(target, 0o700)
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
