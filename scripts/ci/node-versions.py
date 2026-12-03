#!/usr/bin/env python3
"""Report the real Node release versions from a fetched index.

Used by the acceptance-environment workflow. A wrong version pin fails at download
time, and a download failure is indistinguishable from a corrupt archive; printing the
versions that actually exist turns the failure into a diagnosis.
"""
import json
import sys

index = json.load(open(sys.argv[1]))
for series in ("v24.", "v22."):
    versions = [entry["version"] for entry in index if entry["version"].startswith(series)]
    print(f"::notice title=node {series[:-1]} versions::" + ", ".join(versions[:8]))
latest = index[0]["version"] if index else "unknown"
print(f"::notice title=node latest::{latest}")
