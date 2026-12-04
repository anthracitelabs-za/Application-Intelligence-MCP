#!/usr/bin/env bash
# Phase 00 acceptance for REA: the pinned release starts, exposes its MCP tools,
# and exports a valid evidence bundle. Written for CI (where diagnostics are read
# from check-run annotations), so every failure is reported both normally and as
# a GitHub annotation.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

annotate() {
  echo "$1" >&2
  if [ -n "${GITHUB_ACTIONS:-}" ]; then
    echo "::error title=REA verification::$1"
  fi
}
trap 'annotate "REA verification failed at line $LINENO"' ERR

rea_version="$(python3 -c 'import json;print(next(c["version"] for c in json.load(open("upstream.lock.json"))["components"] if c["name"]=="rea"))')"
workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT

echo "== installing rea-agents@$rea_version"
npm install --no-audit --no-fund --prefix "$workdir" "rea-agents@$rea_version" >/dev/null
rea="$workdir/node_modules/.bin/rea"

echo "== rea --version"
"$rea" --version
echo "== node $(node --version) at $(command -v node)"

echo "== rea mcp tool discovery"
node "$root/scripts/upstream/mcp-probe.mjs" "$rea" "mcp" > "$workdir/tools.json"
python3 - "$workdir/tools.json" <<'PY'
import json, sys
tools = json.load(open(sys.argv[1]))
names = sorted(tool["name"] for tool in tools)
print(f"REA exposes {len(names)} tools")
required = [
    "open_binary",
    "inspect_analysis_view",
    "inspect_api_contract",
    "inspect_adb_package",
    "capture_adb_screen",
    "evaluate_reconstruction_coverage",
    "verify_reconstruction",
]
missing = [name for name in required if name not in names]
if missing:
    raise SystemExit(f"REA is missing expected tools: {missing}\nFound: {names}")
print("required REA tools present:", ", ".join(required))
PY

echo "== evidence bundle round-trip through the rea evidence CLI"
# fixtures/rea/evidence-bundle.json is a genuine canonical format-2 bundle: each
# evidence_id is derived from that record's semantic content exactly as REA
# computes it, so REA accepts it and re-exports an identical identity.
bundle="$root/fixtures/rea/evidence-bundle.json"
"$rea" evidence-import "$bundle" > "$workdir/import.txt" 2>&1 || {
  cat "$workdir/import.txt"
  annotate "rea evidence-import rejected the fixture: $(tr '\n' ' ' < "$workdir/import.txt" | head -c 1500)"
  exit 1
}
cat "$workdir/import.txt"
"$rea" evidence-export "$bundle" "$workdir/canonical.json" --overwrite > "$workdir/export.txt" 2>&1 || {
  cat "$workdir/export.txt"
  annotate "rea evidence-export failed: $(tr '\n' ' ' < "$workdir/export.txt" | head -c 1500)"
  exit 1
}
cat "$workdir/export.txt"
python3 - "$bundle" "$workdir/canonical.json" <<'PY'
import json, sys
source = json.load(open(sys.argv[1]))
canonical = json.load(open(sys.argv[2]))
assert canonical["evidence_format"] == 2, canonical.get("evidence_format")
assert len(canonical["records"]) == 1
record = canonical["records"][0]
assert record["evidence_id"].startswith("ev_")
assert record["evidence_id"] == source["records"][0]["evidence_id"], (
    "REA re-derived a different evidence identity; the fixture is no longer canonical"
)
assert record["confidence"] == "observed"
assert record["limitations"] == ["packed sections were not unpacked"]
print("canonical bundle verified:", record["evidence_id"])
PY

echo "REA verification passed"
