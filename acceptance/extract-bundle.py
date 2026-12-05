#!/usr/bin/env python3
"""Extract a role bundle the way a recipient's unzip would.

Kept as a file rather than inline in a workflow for two reasons: `zipfile.extractall`
does not restore file modes, and a heredoc inside a YAML block scalar has to be indented
to the scalar's own level — a body at column 0 silently ends the scalar and the workflow
stops parsing. Both are the kind of thing that is invisible until a run produces zero
jobs.
"""

from __future__ import annotations

import os
import pathlib
import stat
import sys
import zipfile

MAX_MEMBERS = 10_000
MAX_DEPTH = 16
MAX_TOTAL_BYTES = 512 * 1024 * 1024


def _validate_member(info: zipfile.ZipInfo, dest_real: str) -> str:
    name = info.filename
    if not name or "\x00" in name:
        raise ValueError(f"unsafe archive member name: {name!r}")
    # Reject symlinks stored in zip external_attr.
    mode = info.external_attr >> 16
    if stat.S_ISLNK(mode):
        raise ValueError(f"symlink member rejected: {name!r}")
    pure = pathlib.PurePosixPath(name.replace("\\", "/"))
    if pure.is_absolute() or any(part == ".." for part in pure.parts):
        raise ValueError(f"path traversal member rejected: {name!r}")
    if len(pure.parts) > MAX_DEPTH:
        raise ValueError(f"member depth exceeds limit ({MAX_DEPTH}): {name!r}")
    target = os.path.realpath(os.path.join(dest_real, *pure.parts))
    if os.path.commonpath([dest_real, target]) != dest_real:
        raise ValueError(f"member escapes extraction root: {name!r}")
    return target


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__.strip().splitlines()[0], file=sys.stderr)
        print("usage: extract-bundle.py <archive.zip> <destination>", file=sys.stderr)
        return 2
    archive, destination = sys.argv[1], sys.argv[2]
    os.makedirs(destination, exist_ok=True)
    dest_real = os.path.realpath(destination)
    with zipfile.ZipFile(archive) as bundle:
        infos = bundle.infolist()
        if len(infos) > MAX_MEMBERS:
            raise ValueError(f"archive exceeds max member count ({MAX_MEMBERS})")
        total_size = 0
        seen: set[str] = set()
        validated: list[tuple[zipfile.ZipInfo, str]] = []
        for info in infos:
            total_size += info.file_size
            if total_size > MAX_TOTAL_BYTES:
                raise ValueError(f"archive exceeds max uncompressed size ({MAX_TOTAL_BYTES})")
            target = _validate_member(info, dest_real)
            if target in seen:
                raise ValueError(f"duplicate destination path in archive: {info.filename!r}")
            seen.add(target)
            validated.append((info, target))
        for info, target in validated:
            bundle.extract(info, dest_real)
            mode = info.external_attr >> 16
            if mode and not os.path.islink(target) and os.path.exists(target):
                os.chmod(target, mode & 0o777)
    print(f"extracted {archive} to {destination}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
