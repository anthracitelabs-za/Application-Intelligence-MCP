#!/usr/bin/env python3
"""The pin is only worth something if a bad digest is actually rejected."""

from __future__ import annotations

import hashlib
import importlib.util
import io
import os
import tarfile
import tempfile
import unittest
from unittest import mock

SPEC = os.path.join(
    os.path.dirname(os.path.abspath(__file__)), "install-security-tools.py"
)
loader = importlib.util.spec_from_file_location("install_security_tools", SPEC)
module = importlib.util.module_from_spec(loader)
loader.loader.exec_module(module)  # type: ignore[union-attr]


def archive_with_binary(name: str, contents: bytes = b"#!/bin/sh\n") -> bytes:
    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w:gz") as bundle:
        info = tarfile.TarInfo(name)
        info.size = len(contents)
        info.mode = 0o755
        bundle.addfile(info, io.BytesIO(contents))
    return buffer.getvalue()


class PinnedInstall(unittest.TestCase):
    def test_a_matching_archive_installs_the_binary(self) -> None:
        payload = archive_with_binary("cargo-audit")
        digest = hashlib.sha256(payload).hexdigest()
        tool = {"name": "cargo-audit", "version": "0.0.0", "url": "unused", "sha256": digest}
        with tempfile.TemporaryDirectory() as destination:
            with mock.patch.object(module.urllib.request, "urlopen") as open_url:
                open_url.return_value.__enter__.return_value = io.BytesIO(payload)
                binary = module.install(tool, destination)
            self.assertTrue(os.path.exists(binary))
            self.assertTrue(os.access(binary, os.X_OK))

    def test_a_wrong_digest_is_refused(self) -> None:
        payload = archive_with_binary("cargo-audit")
        tool = {"name": "cargo-audit", "version": "0.0.0", "url": "unused", "sha256": "0" * 64}
        with tempfile.TemporaryDirectory() as destination:
            with mock.patch.object(module.urllib.request, "urlopen") as open_url:
                open_url.return_value.__enter__.return_value = io.BytesIO(payload)
                with self.assertRaises(SystemExit) as raised:
                    module.install(tool, destination)
            self.assertIn("refusing to install", str(raised.exception))
            self.assertFalse(os.path.exists(os.path.join(destination, "cargo-audit")))

    def test_an_archive_without_the_binary_is_refused(self) -> None:
        payload = archive_with_binary("something-else")
        digest = hashlib.sha256(payload).hexdigest()
        tool = {"name": "cargo-deny", "version": "0.0.0", "url": "unused", "sha256": digest}
        with tempfile.TemporaryDirectory() as destination:
            with mock.patch.object(module.urllib.request, "urlopen") as open_url:
                open_url.return_value.__enter__.return_value = io.BytesIO(payload)
                with self.assertRaises(SystemExit):
                    module.install(tool, destination)

    def test_every_pin_declares_a_full_digest(self) -> None:
        for tool in module.TOOLS:
            self.assertRegex(tool["sha256"], r"^[0-9a-f]{64}$", tool["name"])
            self.assertIn(tool["version"], tool["url"], tool["name"])


if __name__ == "__main__":
    unittest.main()
