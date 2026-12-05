#!/usr/bin/env python3
"""Verify a vendor ZIP in private staging before publishing only vendor/."""
from __future__ import annotations

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "acceptance"))
from extract_bundle import extract


def materialize(archive: Path, root: Path, source_root: Path) -> None:
    root = root.resolve(strict=True)
    destination = root / "vendor"
    if os.path.lexists(destination):
        raise ValueError("vendor destination already exists; verify or remove it explicitly")
    with tempfile.TemporaryDirectory(prefix=".vendor-stage-", dir=root) as temp:
        stage = Path(temp) / "extracted"
        extract(archive, stage, source_root=source_root, destination_root=Path(temp))
        vendor = stage / "vendor"
        if set(stage.iterdir()) != {vendor} or not vendor.is_dir():
            raise ValueError("dependency archive must contain only the vendor directory")
        for name in ("Cargo.lock", "Cargo.toml", "vendor.lock.json"):
            shutil.copyfile(root / name, stage / name)
        subprocess.run(
            [sys.executable, str(ROOT / "scripts/ci/verify-vendor.py"), "--strict", "--root", str(stage)],
            check=True, timeout=120,
        )
        # A trusted checkout parent is required; the private staging directory
        # prevents archive members from modifying the checkout during validation.
        if os.path.lexists(destination):
            raise ValueError("vendor destination appeared during verification")
        vendor.rename(destination)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--root", type=Path, default=Path.cwd())
    args = parser.parse_args()
    try:
        materialize(args.archive, args.root, Path.cwd())
    except (OSError, ValueError, RuntimeError, zipfile.BadZipFile, subprocess.SubprocessError) as error:
        print(f"vendor materialization refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
