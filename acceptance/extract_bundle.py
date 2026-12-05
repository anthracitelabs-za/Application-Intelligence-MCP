#!/usr/bin/env python3
"""Extract a role ZIP into a new or empty recipient directory.

The caller supplies trusted source and destination roots. The CLI uses the
operator-selected current working directory for both. A digest, if supplied, is
checked over a private snapshot before extraction. Trust in the digest and
protection of the roots against concurrent untrusted writers are external.
"""
from __future__ import annotations

import argparse
import hashlib
import os
import re
import struct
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
MAX_DIRECTORY_BYTES = 16 * 1024 * 1024
CHUNK_BYTES = 1024 * 1024


def member_parts(info: zipfile.ZipInfo) -> tuple[str, ...]:
    name = info.orig_filename
    parts = tuple(name.removesuffix("/").split("/"))
    if (not name or "\\" in name or len(parts) > MAX_DEPTH
            or any(p in ("", ".", "..") or p.endswith((".", " "))
                   or any(ord(c) < 32 or c in '<>:"|?*' for c in p)
                   or PureWindowsPath(p).is_reserved() for p in parts)):
        raise ValueError(f"unsafe archive member: {name!r}")
    if info.compress_type not in (zipfile.ZIP_STORED, zipfile.ZIP_DEFLATED):
        raise ValueError(f"unsupported archive compression method: {name!r}")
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


def confined_path(root: Path, candidate: str | Path) -> Path:
    """Resolve a descendant without accepting traversal or linked parents.

    The root is trusted configuration, not inferred from the candidate path.
    The caller must prevent concurrent untrusted directory changes.
    """
    root = Path(os.path.abspath(root))
    for parent in reversed(root.parents):
        plain_directory(parent)
    plain_directory(root)
    path = Path(candidate)
    if ".." in path.parts or (path.anchor and not path.is_absolute()):
        raise ValueError("path contains traversal or an ambiguous anchor")
    if not path.is_absolute():
        path = root / path
    relative = path.relative_to(root)
    if not relative.parts:
        raise ValueError("path must be a descendant of the trusted root")
    parent = root
    for component in relative.parts[:-1]:
        parent = parent / component
        plain_directory(parent)
    return path


def preflight_directory(source) -> None:
    """Bound and validate the ordinary ZIP directory before ZipFile allocates entries.

    Multi-disk, ZIP64 directory and trailing payload formats are not needed for
    these bounded role/vendor archives and are refused rather than guessed.
    """
    size = source.seek(0, os.SEEK_END)
    tail_start = max(0, size - 65557)
    source.seek(tail_start)
    tail = source.read(65557)
    end = tail.rfind(b"PK\x05\x06")
    if end < 0 or len(tail) - end < 22:
        raise ValueError("missing ZIP end record")
    _, disk, directory_disk, disk_count, count, directory_size, offset, comment = struct.unpack_from(
        "<4s4H2LH", tail, end
    )
    if (disk or directory_disk or disk_count != count or count > MAX_MEMBERS
            or directory_size > MAX_DIRECTORY_BYTES or len(tail) - end != 22 + comment
            or offset + directory_size != tail_start + end):
        raise ValueError("unsupported or excessive ZIP directory")
    source.seek(offset)
    remaining = directory_size
    for _ in range(count):
        if remaining < 46:
            raise ValueError("truncated ZIP directory")
        header = source.read(46)
        if len(header) != 46 or header[:4] != b"PK\x01\x02":
            raise ValueError("invalid ZIP directory header")
        name, extra, entry_comment, entry_disk = struct.unpack_from("<4H", header, 28)
        length = 46 + name + extra + entry_comment
        if not name or entry_disk or length > remaining:
            raise ValueError("invalid ZIP directory entry")
        source.seek(length - 46, os.SEEK_CUR)
        remaining -= length
    if remaining:
        raise ValueError("ZIP directory count mismatch")
    source.seek(0)


def open_regular_archive(archive: Path):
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


def extract(archive: str | Path, destination: str | Path, *, source_root: Path,
            destination_root: Path, expected_sha256: str | None = None) -> None:
    archive = confined_path(source_root, archive)
    dest = confined_path(destination_root, destination)
    if expected_sha256 is not None and not re.fullmatch(r"[0-9a-f]{64}", expected_sha256):
        raise ValueError("expected SHA-256 must be 64 lowercase hexadecimal characters")
    try:
        plain_directory(dest)
    except FileNotFoundError:
        pass
    else:
        if any(dest.iterdir()):
            raise ValueError("recipient directory is not empty")
    with tempfile.TemporaryDirectory(prefix=".role-extract-", dir=dest.parent) as temp:
        stage = Path(temp) / "recipient"
        stage.mkdir(mode=0o700)
        # The exact bytes validated and unpacked are a private bounded snapshot,
        # rather than a path reopened after digest verification.
        with tempfile.TemporaryFile(dir=temp) as snapshot:
            digest = hashlib.sha256()
            copied = 0
            with open_regular_archive(archive) as source:
                while chunk := source.read(CHUNK_BYTES):
                    copied += len(chunk)
                    if copied > MAX_ARCHIVE_BYTES:
                        raise ValueError("archive compressed size limit exceeded")
                    digest.update(chunk)
                    snapshot.write(chunk)
            if expected_sha256 is not None and digest.hexdigest() != expected_sha256:
                raise ValueError("archive SHA-256 mismatch")
            preflight_directory(snapshot)
            with zipfile.ZipFile(snapshot) as bundle:
                validated = validate(bundle)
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
        # Recheck confinement before publishing. Trusted parent directories are
        # still required: this is not protection from concurrent same-UID writes.
        dest = confined_path(destination_root, dest)
        try:
            plain_directory(dest)
        except FileNotFoundError:
            pass
        else:
            dest.rmdir()
        stage.rename(dest)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive")
    parser.add_argument("destination")
    parser.add_argument("--sha256", help="expected archive digest from a trusted channel")
    args = parser.parse_args()
    root = Path.cwd()
    try:
        extract(args.archive, args.destination, source_root=root, destination_root=root,
                expected_sha256=args.sha256)
    except (OSError, ValueError, RuntimeError, zipfile.BadZipFile) as error:
        print(f"role extraction refused: {error}", file=sys.stderr)
        return 1
    print(f"extracted {args.archive} to {args.destination}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
