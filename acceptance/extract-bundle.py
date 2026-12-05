#!/usr/bin/env python3
"""Extract a role ZIP into a new or empty recipient directory.

The caller must supply a trusted, private parent directory and independently
verify the archive identity before executing its contents. This is an extraction
policy, not a signature verifier or an OS sandbox.
"""
from __future__ import annotations

import os
from pathlib import Path, PureWindowsPath
import stat
import sys
import tempfile
import unicodedata
import zipfile

MAX_MEMBERS = 10_000
MAX_DEPTH = 16
MAX_TOTAL_BYTES = 512 * 1024 * 1024
MAX_ARCHIVE_BYTES = 512 * 1024 * 1024
CHUNK_BYTES = 1024 * 1024


def member_parts(info: zipfile.ZipInfo) -> tuple[str, ...]:
    name = info.orig_filename
    parts = tuple(name.removesuffix("/").split("/"))
    if (not name or "\\" in name or len(parts) > MAX_DEPTH
            or any(p in ("", ".", "..") or p.endswith((".", " "))
                   or any(ord(c) < 32 or c in '<>:"|?*' for c in p)
                   or PureWindowsPath(p).is_reserved() for p in parts)):
        raise ValueError(f"unsafe archive member: {name!r}")
    kind = stat.S_IFMT(info.external_attr >> 16)
    expected = stat.S_IFDIR if info.is_dir() else stat.S_IFREG
    if kind not in (0, expected) or info.external_attr & 0x400:
        raise ValueError(f"non-regular archive member: {name!r}")
    if info.is_dir() and info.file_size:
        raise ValueError(f"directory has content: {name!r}")
    return parts


def validate(bundle: zipfile.ZipFile):
    infos = bundle.infolist()
    if len(infos) > MAX_MEMBERS:
        raise ValueError("archive member limit exceeded")
    total = 0
    nodes = {}
    entries = set()
    validated = []
    for info in infos:
        parts = member_parts(info)
        total += info.file_size
        if total > MAX_TOTAL_BYTES:
            raise ValueError("archive expanded size limit exceeded")
        for depth in range(1, len(parts) + 1):
            path = parts[:depth]
            key = tuple(unicodedata.normalize("NFC", p).casefold() for p in path)
            directory = depth < len(parts) or info.is_dir()
            previous = nodes.setdefault(key, (path, directory))
            if previous != (path, directory):
                raise ValueError(f"archive path collision: {info.filename!r}")
            if len(nodes) > MAX_MEMBERS:
                raise ValueError("archive filesystem node limit exceeded")
        if key in entries:
            raise ValueError(f"duplicate archive member: {info.filename!r}")
        entries.add(key)
        validated.append((info, parts))
    return validated


def plain_directory(path: Path) -> None:
    metadata = path.lstat()
    if (not stat.S_ISDIR(metadata.st_mode)
            or getattr(metadata, "st_file_attributes", 0) & 0x400):
        raise ValueError(f"not a plain directory: {path}")


def open_regular_archive(archive: str):
    """Reject special files before open; do not block on a replaced FIFO."""
    path = Path(archive)
    before = path.lstat()
    if (not stat.S_ISREG(before.st_mode)
            or getattr(before, "st_file_attributes", 0) & 0x400):
        raise ValueError("archive is not a plain regular file")
    flags = (os.O_RDONLY | getattr(os, "O_BINARY", 0)
             | getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_NOFOLLOW", 0))
    fd = os.open(path, flags)
    try:
        metadata = os.fstat(fd)
        if (not stat.S_ISREG(metadata.st_mode)
                or getattr(metadata, "st_file_attributes", 0) & 0x400
                or (metadata.st_dev, metadata.st_ino) != (before.st_dev, before.st_ino)
                or metadata.st_size > MAX_ARCHIVE_BYTES):
            raise ValueError("archive changed, is non-regular or exceeds compressed size limit")
        return os.fdopen(fd, "rb")
    except BaseException:
        os.close(fd)
        raise


def extract(archive: str, destination: str) -> None:
    dest = Path(os.path.abspath(destination))
    for parent in reversed(dest.parents):
        plain_directory(parent)
    try:
        plain_directory(dest)
    except FileNotFoundError:
        pass
    else:
        if any(dest.iterdir()):
            raise ValueError("recipient directory is not empty")
    with open_regular_archive(archive) as source:
        with zipfile.ZipFile(source) as bundle:
            validated = validate(bundle)
            with tempfile.TemporaryDirectory(prefix=".role-extract-", dir=dest.parent) as temp:
                stage = Path(temp) / "recipient"
                stage.mkdir(mode=0o700)
                total = 0
                for info, parts in validated:
                    target = stage.joinpath(*parts)
                    if info.is_dir():
                        target.mkdir(mode=0o700, parents=True, exist_ok=True)
                        continue
                    target.parent.mkdir(mode=0o700, parents=True, exist_ok=True)
                    written = 0
                    with bundle.open(info) as reader, target.open("xb") as writer:
                        while chunk := reader.read(CHUNK_BYTES):
                            written += len(chunk)
                            total += len(chunk)
                            if written > info.file_size or total > MAX_TOTAL_BYTES:
                                raise ValueError("archive actual size limit exceeded")
                            writer.write(chunk)
                    if written != info.file_size:
                        raise ValueError("archive member size mismatch")
                    target.chmod(0o700 if (info.external_attr >> 16) & 0o111 else 0o600)
                # Recheck before publishing. The parent must be protected against
                # concurrent untrusted writers; same-identity isolation is external.
                try:
                    plain_directory(dest)
                except FileNotFoundError:
                    pass
                else:
                    dest.rmdir()  # refuses to remove a nonempty destination
                stage.rename(dest)


def main() -> int:
    if len(sys.argv) != 3:
        print("usage: extract-bundle.py <archive.zip> <destination>", file=sys.stderr)
        return 2
    try:
        extract(sys.argv[1], sys.argv[2])
    except (OSError, ValueError, RuntimeError, zipfile.BadZipFile) as error:
        print(f"role extraction refused: {error}", file=sys.stderr)
        return 1
    print(f"extracted {sys.argv[1]} to {sys.argv[2]}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
