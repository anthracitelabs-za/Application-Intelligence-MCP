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

echo "== evidence bundle round-trip through rea evidence-export"
cat > "$workdir/bundle.json" <<'JSON'
{
  "evidence_format": 2,
  "artifacts": [{"digest": {"sha256": "abababababababababababababababababababababababababababababababab"}, "format": "elf"}],
  "providers": [{"id": "ghidra", "name": "Ghidra", "version": "11.4.2"}],
  "environments": [],
  "scenarios": [],
  "captures": [],
  "unknowns": [],
  "records": [{
    "evidence_format": 2,
    "evidence_id": "ev_aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
    "subject": {"identity": {"kind": "file", "sha256": "abababababababababababababababababababababababababababababababab", "selection": null}, "name": "compress", "local_path": "/authorized/bin/compress"},
    "provider": {"id": "ghidra", "name": "Ghidra", "version": "11.4.2"},
    "analysis_profile": null,
    "predicate_type": "rea.analysis",
    "operation": "decompile",
    "parameters": {"address": "0x1000"},
    "raw_result": null,
    "normalized_result": {"decompiled": "int main(void) { return 0; }"},
    "confidence": "observed",
    "authority": "shipped-artifact",
    "environment": null,
    "limitations": ["packed sections were not unpacked"],
    "relationship_coverage": null,
    "locations": [{"kind": "address", "address": "0x1000"}],
    "evidence_links": []
  }]
}
JSON
"$rea" evidence-import "$workdir/bundle.json" > "$workdir/import.txt" 2>&1 || {
  cat "$workdir/import.txt"
  annotate "rea evidence-import rejected the format-2 fixture"
  exit 1
}
cat "$workdir/import.txt"
"$rea" evidence-export "$workdir/bundle.json" "$workdir/canonical.json" > "$workdir/export.txt" 2>&1 || {
  cat "$workdir/export.txt"
  annotate "rea evidence-export failed"
  exit 1
}
python3 - "$workdir/canonical.json" <<'PY'
import json, sys
bundle = json.load(open(sys.argv[1]))
assert bundle["evidence_format"] == 2, bundle.get("evidence_format")
assert len(bundle["records"]) == 1
assert bundle["records"][0]["evidence_id"].startswith("ev_")
print("canonical bundle verified:", bundle["records"][0]["evidence_id"])
PY

echo "REA verification passed"
