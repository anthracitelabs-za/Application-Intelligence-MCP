#!/usr/bin/env python3
"""Check that a syft-generated SBOM actually lists components.

`test -s` proves the file is not empty. An SBOM with a header and no components passes it
and is worthless, so the components are counted rather than the bytes.
"""

from __future__ import annotations

import json
import sys


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: check-sbom-components.py <sbom.json>", file=sys.stderr)
        return 2
    with open(sys.argv[1], encoding="utf-8") as handle:
        document = json.load(handle)
    components = document.get("components", [])
    if not components:
        print("SBOM lists no components", file=sys.stderr)
        return 1
    print(f"SBOM: {len(components)} components, spec {document.get('specVersion')}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
