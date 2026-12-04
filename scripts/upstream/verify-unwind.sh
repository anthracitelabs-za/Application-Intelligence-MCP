#!/usr/bin/env bash
# Phase 06 / AUD-025: Unwind's coverage arithmetic and ours agree on the same
# scan-manifest.json.
#
# Two distinct checks run here and they are reported separately, because conflating
# them is how the original defect happened:
#
#   1. Fixture regression — the committed manifest and candidate expectations are
#      real Unwind output, and our importer reproduces Unwind's arithmetic on them.
#      Always runs. Fast.
#   2. Live integration — the actual upstream scanner at the pinned revision is
#      executed against the fixture source tree, and its output is compared field by
#      field with the committed manifest. This is the check that proves the fixture
#      is still a recording rather than a story.
#
# Check 2 cannot run without node and pnpm. When they are missing the script exits
# non-zero unless UNWIND_ALLOW_FIXTURE_ONLY=1 is set, in which case it prints an
# explicit "NOT VERIFIED" and still exits non-zero — the only difference is the
# message. Reporting fixture success as live success is the defect this replaces.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

UNWIND_REPOSITORY="https://github.com/nearform/unwind"
expected_revision="$(python3 -c '
import json, sys
lock = json.load(open("upstream.lock.json"))
for item in lock["components"]:
    if item["name"] == "unwind":
        print(item["revision"])
        sys.exit(0)
sys.exit("upstream.lock.json has no unwind component")
')"
fixture="fixtures/unwind/scan-manifest.json"
workdir=""
trap '[ -n "$workdir" ] && rm -rf "$workdir"' EXIT

annotate() {
  echo "$1" >&2
  if [ -n "${GITHUB_ACTIONS:-}" ]; then
    echo "::error title=Unwind verification::$1"
  fi
}

blocked() {
  # A prerequisite is missing. This is NOT a pass and must not read as one.
  annotate "UNWIND LIVE INTEGRATION NOT VERIFIED: $1"
  annotate "The fixture regression above passed; that is a different claim."
  exit 1
}

echo "== check 1/2: fixture regression (committed manifest + candidate expectations)"
cargo test --test unwind_parity -- --nocapture

echo "== check 2/2: live integration (upstream scanner at pinned revision)"

command -v node >/dev/null 2>&1 || blocked "node is not installed"
command -v pnpm >/dev/null 2>&1 || blocked "pnpm is not installed (need pnpm 9.x)"

[ -d upstream/unwind ] || blocked "upstream/unwind is not checked out; run scripts/upstream/fetch.sh"

actual_revision="$(git -C upstream/unwind rev-parse HEAD 2>/dev/null || echo none)"
if [ "$actual_revision" != "$expected_revision" ]; then
  blocked "upstream/unwind is at ${actual_revision}, expected pinned ${expected_revision}"
fi
echo "   upstream revision ok: $actual_revision"

workdir="$(mktemp -d)"
cp -r fixtures/unwind/source-tree/. "$workdir/"

(
  cd upstream/unwind
  pnpm install --frozen-lockfile >/dev/null
  pnpm build >/dev/null
) || blocked "pnpm install/build failed for the pinned Unwind revision"

node upstream/unwind/skills/scripts/scan.mjs "$workdir" >/dev/null \
  || blocked "the upstream scanner exited non-zero"

produced="$workdir/docs/unwind/.cache/scan-manifest.json"
[ -f "$produced" ] || blocked "the upstream scanner produced no scan-manifest.json"

python3 - "$produced" "$fixture" <<'PY'
import json
import sys

produced = json.load(open(sys.argv[1]))
committed = json.load(open(sys.argv[2]))

# These two fields vary per run and per checkout; everything else derives from the
# input tree and must match exactly.
VOLATILE = {"generatedAt", "gitCommitHash"}
differences = []


def compare(a, b, path=""):
    if isinstance(a, dict) and isinstance(b, dict):
        for key in sorted(set(a) | set(b)):
            if path == "" and key in VOLATILE:
                continue
            if key not in a:
                differences.append(f"{path}.{key}: present in committed, absent in produced")
            elif key not in b:
                differences.append(f"{path}.{key}: produced, absent in committed")
            else:
                compare(a[key], b[key], f"{path}.{key}")
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            differences.append(f"{path}: produced {len(a)} entries, committed {len(b)}")
        for index, (left, right) in enumerate(zip(a, b)):
            compare(left, right, f"{path}[{index}]")
    elif a != b:
        differences.append(f"{path}: produced {a!r}, committed {b!r}")


compare(produced, committed)
if differences:
    print("The committed fixture is not what the upstream scanner produces:", file=sys.stderr)
    for line in differences[:25]:
        print("  " + line, file=sys.stderr)
    if len(differences) > 25:
        print(f"  ... and {len(differences) - 25} more", file=sys.stderr)
    raise SystemExit(1)

files = len(produced["files"])
print(f"Live Unwind scan agrees with the committed manifest on {files} files")
PY

echo "Unwind verification passed: fixture regression and live integration"
