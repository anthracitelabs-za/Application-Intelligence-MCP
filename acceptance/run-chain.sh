#!/usr/bin/env bash
# The execution chain, run inside the acceptance image.
#
#   compiled artifact -> Ghidra -> REA -> evidence -> Application Intelligence MCP -> records
#
# REA produces the evidence. That ordering is the point: REA validates its own bundle
# schema and derives evidence identities from record content, so a bundle written by
# hand cannot be imported — an earlier version of this script tried, and REA rejected it
# with evidence_integrity_mismatch. Evidence has to come from the tool that observed it.
#
# This is an infrastructure rehearsal performed by the development agent. It is not an
# independent investigation, not a blind benchmark run, and not AT-19 or AT-20.
set -uo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
fail=0
say() { printf '\n== %s\n' "$1"; }
ok()  { printf '   PASS %s\n' "$1"; }
no()  { printf '   FAIL %s\n' "$1"; fail=$((fail+1)); }

say "1. build the test artifact from source"
cp -r "$repo/benchmark/level1/reference" "$work/reference"
if ( cd "$work/reference" && CARGO_TARGET_DIR="$work/ref-target" cargo build --release --offline >/dev/null 2>&1 ); then
    binary="$work/ref-target/release/ledgerctl"
    digest="$(sha256sum "$binary" | cut -d' ' -f1)"
    ok "built ledgerctl sha256=$digest"
else
    no "the reference application did not build"; exit 1
fi

say "2. Ghidra headless analyses the artifact"
project="$work/ghidra-project"; mkdir -p "$project"
headless=/opt/ghidra/support/analyzeHeadless
if timeout 900 "$headless" "$project" Ledger -import "$binary" > "$work/ghidra.log" 2>&1; then
    programs="$(find "$project" -name '*.prp' | wc -l)"
    if [ "$programs" -ge 1 ]; then
        ok "Ghidra wrote $programs program database(s); log $(wc -l < "$work/ghidra.log") lines"
    else
        no "Ghidra exited 0 but wrote no program database"; tail -20 "$work/ghidra.log"
    fi
else
    no "Ghidra analysis failed"; tail -30 "$work/ghidra.log"
fi

say "3. REA starts and discovers Ghidra"
rea --version > "$work/rea-version.txt" 2>&1 \
    && ok "rea $(cat "$work/rea-version.txt")" || no "rea did not start"
ghidra_root="$(dirname "$(readlink -f "$(command -v ghidra)")")"
if [ -f "$ghidra_root/Ghidra/application.properties" ] \
   && [ -x "$ghidra_root/support/analyzeHeadless" ]; then
    ok "REA-style discovery resolves $ghidra_root"
else
    no "REA would not find Ghidra from $(command -v ghidra)"
fi

say "4. REA analyses the binary and emits its own evidence bundle"
# Success is records, not a file. The previous check tested that the bundle file
# existed, so a failing run that wrote an empty bundle was reported as a pass.
if python3 "$repo/acceptance/rea-evidence.py" "$binary" "$work/rea-bundle.json" \
        > "$work/rea-run.log" 2>&1; then
    ok "REA produced $(python3 -c 'import json,sys;d=json.load(open(sys.argv[1]));print(len(d["records"]),"record(s),",len(d.get("artifacts",[])),"artifact(s)")' "$work/rea-bundle.json")"
else
    no "REA produced no usable evidence"
    echo "--- rea run log ---"; cat "$work/rea-run.log" | head -60
fi

say "5. build the Application Intelligence MCP"
# The checkout is mounted read-only, so cargo cannot create target/ inside it and
# reports "Read-only file system". Dependencies resolve over the network from the lock
# file; only the output directory has to be writable, so it is redirected.
export CARGO_TARGET_DIR="$work/target"
if ( cd "$repo" && cargo build --release > "$work/mcp-build.log" 2>&1 ); then
    mcp="$work/target/release/application-intelligence-mcp"
    ok "MCP built sha256=$(sha256sum "$mcp" | cut -d' ' -f1)"
else
    no "the MCP did not build"; tail -25 "$work/mcp-build.log"; exit 1
fi

say "6. the MCP ingests REA evidence and persists it"
if python3 "$repo/acceptance/mcp-ingest.py" "$mcp" "$work/rea-bundle.json" "$work/workspace" \
        > "$work/ingest.log" 2>&1; then
    grep '^   ' "$work/ingest.log" || true
    ok "evidence ingested and read back through the MCP"
else
    no "the MCP did not ingest the evidence"; tail -25 "$work/ingest.log"
fi

say "result"
echo "workdir: $work"
[ "$fail" -gt 0 ] && { echo "CHAIN INCOMPLETE: $fail step(s) failed"; exit 1; }
echo "chain executed: artifact -> ghidra -> rea -> evidence -> mcp -> store"
echo "Infrastructure rehearsal. Not an independent investigation, not AT-19 or AT-20."
