#!/usr/bin/env python3
"""Check that a released SBOM is well formed and covers the dependency set.

Run as a script rather than an inline heredoc: a heredoc body inside a YAML block scalar
has to be indented to the scalar's level, and this one was correct only because nobody
had reindented it.
"""

from __future__ import annotations

import json
import sys

MINIMUM_COMPONENTS = 50


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: validate-sbom.py <sbom.json>", file=sys.stderr)
        return 2
    with open(sys.argv[1], encoding="utf-8") as handle:
        document = json.load(handle)
    components = document.get("components", [])
    if document.get("bomFormat") != "CycloneDX":
        print(f"not a CycloneDX document: {document.get('bomFormat')}", file=sys.stderr)
        return 1
    if len(components) <= MINIMUM_COMPONENTS:
        print(f"only {len(components)} components; the dependency set is larger than that",
              file=sys.stderr)
        return 1
    print(f"SBOM valid: CycloneDX {document.get('specVersion')}, "
          f"{len(components)} components")
    return 0


if __name__ == "__main__":
    sys.exit(main())
