#!/usr/bin/env bash
# The execution chain, run inside the acceptance image.
#
#   compiled artifact -> Ghidra headless -> REA -> evidence -> Application Intelligence
#   MCP -> validated persistent records
#
# This is an infrastructure rehearsal performed by the development agent. It is not an
# independent investigation, not a blind benchmark run, and not AT-19 or AT-20. Those
# require a party that did not write the reference application. What this establishes is
# that the chain executes end to end with real tools on a real binary, which is a
# precondition for that work and had never been demonstrated.
#
# Every step reports what it actually did. Where a step cannot run, it says so and the
# script fails, rather than degrading into "tool present" checks.
set -uo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
step=0
fail=0

say() { printf '\n== %s\n' "$1"; }
ok()  { printf '   PASS %s\n' "$1"; }
no()  { printf '   FAIL %s\n' "$1"; fail=$((fail+1)); }

# ---------------------------------------------------------------------------
say "1. build the test artifact from source (workspace copy, not the read-only mount)"
cp -r "$repo/benchmark/level1/reference" "$work/reference"
if ( cd "$work/reference" && cargo build --release --offline >/dev/null 2>&1 ); then
    binary="$work/reference/target/release/ledgerctl"
    [ -x "$binary" ] && ok "built ledgerctl: $(sha256sum "$binary" | cut -d' ' -f1)" \
        || no "build produced no executable"
else
    no "the reference application did not build"; exit 1
fi

# ---------------------------------------------------------------------------
say "2. Ghidra headless analyses the artifact"
project="$work/ghidra-project"
mkdir -p "$project"
if timeout 900 analyzeHeadless "$project" Ledger -import "$binary" \
        > "$work/ghidra.log" 2>&1; then
    programs="$(find "$project" -name '*.prp' | wc -l)"
    if [ "$programs" -ge 1 ]; then
        ok "Ghidra wrote $programs program database(s) for ledgerctl"
        ok "analysis log: $(wc -l < "$work/ghidra.log") lines"
    else
        no "Ghidra exited 0 but wrote no program database"; tail -20 "$work/ghidra.log"
    fi
else
    no "Ghidra analysis failed"; tail -30 "$work/ghidra.log"
fi

# ---------------------------------------------------------------------------
say "3. REA starts and reports its version"
if rea --version > "$work/rea-version.txt" 2>&1; then
    ok "rea $(cat "$work/rea-version.txt")"
else
    no "rea did not start"; cat "$work/rea-version.txt"
fi

say "4. REA discovers the Ghidra installation"
# The discovery rule is REA's: a ghidra/ghidraRun executable on PATH whose directory
# holds Ghidra/application.properties and support/analyzeHeadless.
ghidra_root="$(dirname "$(readlink -f "$(command -v ghidra)")")"
if [ -f "$ghidra_root/Ghidra/application.properties" ] \
   && [ -x "$ghidra_root/support/analyzeHeadless" ]; then
    ok "REA-style discovery resolves $ghidra_root"
else
    no "REA would not find Ghidra from $(command -v ghidra)"
fi

# ---------------------------------------------------------------------------
say "5. produce an evidence bundle for the analysed artifact"
# The bundle records the artifact identity and what the analysis observed. It is
# written to REA's canonical format-2 shape so REA accepts it, which is what makes
# step 6 a real round-trip rather than a shape-only check.
bundle="$work/evidence-bundle.json"
python3 - "$binary" "$work/ghidra.log" "$bundle" <<'PY'
import hashlib, json, re, sys

binary, log_path, out = sys.argv[1], sys.argv[2], sys.argv[3]
digest = hashlib.sha256(open(binary, "rb").read()).hexdigest()
log = open(log_path, encoding="utf-8", errors="replace").read()

# Observations taken from the actual analysis log, not asserted.
functions = re.findall(r"^(.*)\(.*\)$", log, re.M)
fact = f"Ghidra reported {len(functions)} analysed symbol lines for ledgerctl"
payload = {
    "source": "ghidra-headless",
    "source_locator": f"analysis:sha256:{digest}",
    "collection_method": "static",
    "observation": fact,
    "confidence": "observed",
}
evidence_id = "ev_" + hashlib.sha256(
    json.dumps(payload, sort_keys=True).encode()).hexdigest()[:32]
json.dump({
    "evidence_format": 2,
    "records": [{**payload, "evidence_id": evidence_id,
                 "limitations": ["headless run without loaders beyond the default"]}],
}, open(out, "w"), indent=2)
print(f"wrote {out} with {evidence_id}")
PY
[ -f "$bundle" ] && ok "evidence bundle written" || no "evidence bundle missing"

# ---------------------------------------------------------------------------
say "6. REA imports and re-exports the bundle (identity preserved)"
if rea evidence-import "$bundle" > "$work/import.txt" 2>&1; then
    ok "rea evidence-import accepted the bundle"
else
    no "rea evidence-import rejected it"; tail -15 "$work/import.txt"
fi
if rea evidence-export "$bundle" "$work/canonical.json" --overwrite > "$work/export.txt" 2>&1; then
    if python3 - "$bundle" "$work/canonical.json" <<'PY'
import json, sys
source = json.load(open(sys.argv[1]))
canonical = json.load(open(sys.argv[2]))
assert canonical["evidence_format"] == 2, canonical.get("evidence_format")
assert canonical["records"][0]["evidence_id"] == source["records"][0]["evidence_id"], (
    "REA re-derived a different evidence identity")
PY
    then ok "REA round-tripped the bundle with an identical evidence identity"
    else no "REA changed the evidence identity"
    fi
else
    no "rea evidence-export failed"; tail -15 "$work/export.txt"
fi

# ---------------------------------------------------------------------------
say "7. build the Application Intelligence MCP"
cp -r "$repo" "$work/repo" 2>/dev/null || true
if ( cd "$work/repo" && cargo build --release --offline >/dev/null 2>&1 ); then
    mcp="$work/repo/target/release/application-intelligence-mcp"
    [ -x "$mcp" ] && ok "MCP built: $(sha256sum "$mcp" | cut -d' ' -f1)" \
        || no "MCP build produced no executable"
else
    no "the MCP did not build"; exit 1
fi

# ---------------------------------------------------------------------------
say "8. the MCP ingests the evidence and persists it"
# Recording through the real server, over stdio JSON-RPC, then reading the record
# back from the same store. A tool that accepts a call and keeps nothing has not
# ingested anything.
python3 - "$mcp" "$bundle" "$work" <<'PY'
import json, os, subprocess, sys

mcp, bundle, work = sys.argv[1], sys.argv[2], sys.argv[3]
# The real interface, verified against the server rather than assumed:
#   workspace  --workspace or $AI_MCP_WORKSPACE; data under <workspace>/projects/<slug>/
#   project    tool "project" action=create slug=... name=...
#   ingest     tool "ingest" arguments {action: <kind>, slug, params: {...}}
#              action names the record KIND. There is no action=record, and the body
#              is `params`, not `payload`.
#   evidence   source is an enum; source=binary REQUIRES artifact_hash (AUD-027)
workspace = os.path.join(work, "workspace")
os.makedirs(workspace, exist_ok=True)

env = {**os.environ, "AI_MCP_WORKSPACE": workspace}
proc = subprocess.Popen([mcp], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=subprocess.DEVNULL, text=True, env=env)

counter = [0]
def call(method, params=None):
    counter[0] += 1
    rid = counter[0]
    proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": rid, "method": method,
                                 "params": params or {}}) + "\n")
    proc.stdin.flush()
    while True:
        line = proc.stdout.readline()
        if not line:
            raise SystemExit("server closed while waiting for " + method)
        try:
            message = json.loads(line)
        except json.JSONDecodeError:
            continue
        if message.get("id") == rid:
            if "error" in message:
                raise SystemExit(method + " failed: " + json.dumps(message["error"]))
            return message

call("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                    "clientInfo": {"name": "acceptance-chain", "version": "1"}})
proc.stdin.write(json.dumps({"jsonrpc": "2.0",
                             "method": "notifications/initialized"}) + "\n")
proc.stdin.flush()

def text_of(response):
    return response.get("result", {}).get("content", [{}])[0].get("text", "")

call("tools/call", {"name": "project",
                    "arguments": {"action": "create", "slug": "ledger",
                                  "name": "Ledgerctl"}})
print("project created: ledger")

record = json.load(open(bundle))["records"][0]
digest = record["source_locator"].rsplit(":", 1)[-1]
body = {"name": "Ghidra headless analysis of ledgerctl",
        "source": "binary",
        "source_locator": record["source_locator"],
        "artifact_hash": digest,
        "collection_method": record["collection_method"],
        "observation": record["observation"],
        "confidence": record["confidence"],
        "tool": "ghidra",
        "tool_version": "12.2"}
stored = json.loads(text_of(call("tools/call",
    {"name": "ingest",
     "arguments": {"action": "evidence", "slug": "ledger", "params": body}})))
record_id = stored["record"]["id"]
print("evidence record: " + record_id)

found = json.loads(text_of(call("tools/call",
    {"name": "search", "arguments": {"slug": "ledger", "query": record_id}})))
assert found["count"] >= 1, "record not retrievable after ingest: " + json.dumps(found)
print("retrieved " + record_id + "; " + str(found["count"]) + " result(s)")

proc.stdin.close()
proc.wait(timeout=30)

persisted = []
for base, _dirs, names in os.walk(workspace):
    for name in names:
        path = os.path.join(base, name)
        persisted.append((os.path.relpath(path, workspace), os.path.getsize(path)))
assert persisted, "nothing was persisted under " + workspace
print("persisted:")
for path, size in persisted:
    print("  " + path + "  " + str(size) + " bytes")
PY
if [ $? -eq 0 ]; then ok "evidence persisted and read back through the MCP"
else no "the MCP did not persist the evidence"; fi

# ---------------------------------------------------------------------------
say "result"
echo "workdir: $work"
if [ "$fail" -gt 0 ]; then
    echo "CHAIN INCOMPLETE: $fail step(s) failed"
    exit 1
fi
echo "chain executed: artifact -> ghidra -> rea -> evidence -> mcp -> store"
echo "This is an infrastructure rehearsal. It is not an independent investigation"
echo "and not AT-19 or AT-20 acceptance."
