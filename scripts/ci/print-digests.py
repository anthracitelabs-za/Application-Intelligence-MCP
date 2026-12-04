#!/usr/bin/env python3
"""Print the built artifact digests as annotations.

A full SHA-256 is 64 characters and the run's artifact downloads are not always
retrievable; a 16-character prefix cannot be recorded in a manifest. These are printed as
annotations so they are visible on the run page without a download.
"""
import hashlib
import os

PAIRS = (
    ("mcp_binary", "target/release/application-intelligence-mcp"),
    ("reference_1_0_0", "benchmark/level1/reference/target/release/ledgerctl"),
    ("reference_1_1_0", "benchmark/level1/versions/1.1.0/target/release/ledgerctl"),
)

for name, path in PAIRS:
    if os.path.exists(path):
        with open(path, "rb") as handle:
            digest = hashlib.sha256(handle.read()).hexdigest()
        print(f"::warning title={name}::{digest}")
    else:
        print(f"::warning title={name}::MISSING")
