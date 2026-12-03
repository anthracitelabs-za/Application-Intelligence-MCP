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
import sys
import zipfile


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__.strip().splitlines()[0], file=sys.stderr)
        print("usage: extract-bundle.py <archive.zip> <destination>", file=sys.stderr)
        return 2
    archive, destination = sys.argv[1], sys.argv[2]
    os.makedirs(destination, exist_ok=True)
    with zipfile.ZipFile(archive) as bundle:
        bundle.extractall(destination)
        for info in bundle.infolist():
            mode = info.external_attr >> 16
            if mode:
                target = os.path.join(destination, info.filename)
                if os.path.exists(target):
                    os.chmod(target, mode & 0o777)
    print(f"extracted {archive} to {destination}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
