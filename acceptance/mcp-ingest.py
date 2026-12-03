#!/usr/bin/env python3
"""Ingest a REA evidence bundle into the Application Intelligence MCP and read it back.

Uses the MCP's real `import_rea_bundle` action rather than re-recording records by hand.
That is the operative claim: the server can accept upstream evidence, not merely a
record this script constructed to look like it.

Interfaces verified against the server:
  ingest action=import_rea_bundle  with params pointing at a bundle path
  search    to confirm the record is retrievable afterwards

Usage: mcp-ingest.py <mcp-binary> <bundle.json> <workspace-dir>
"""
import json
import os
import subprocess
import sys


def main() -> int:
    mcp, bundle, workspace = sys.argv[1], sys.argv[2], sys.argv[3]
    os.makedirs(workspace, exist_ok=True)
    # The server refuses to read outside its workspace root, which is correct and was
    # reported as workspace_violation on the first attempt. The bundle is staged inside
    # the workspace rather than widening the server's boundary.
    staged = os.path.join(workspace, "rea-bundle.json")
    with open(bundle) as source, open(staged, "w") as target:
        target.write(source.read())
    bundle = staged
    env = {**os.environ, "AI_MCP_WORKSPACE": workspace}
    proc = subprocess.Popen([mcp], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, text=True, env=env)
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
                detail = proc.stderr.read()[-600:]
                raise SystemExit(f"MCP closed while waiting for {method}: {detail}")
            try:
                message = json.loads(line)
            except json.JSONDecodeError:
                continue
            if message.get("id") == rid:
                return message

    call("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                        "clientInfo": {"name": "chain", "version": "1"}})
    proc.stdin.write(json.dumps({"jsonrpc": "2.0",
                                 "method": "notifications/initialized"}) + "\n")
    proc.stdin.flush()

    call("tools/call", {"name": "project",
                        "arguments": {"action": "create", "slug": "ledger",
                                      "name": "Ledgerctl"}})

    imported = call("tools/call", {"name": "ingest",
                                   "arguments": {"action": "import_rea_bundle",
                                                 "slug": "ledger",
                                                 "params": {"path": bundle,
                                                            "authority": "shipped-artifact"}}})
    if "error" in imported:
        print("import_rea_bundle error:", json.dumps(imported["error"])[:700])
        return 1
    text = imported["result"].get("content", [{}])[0].get("text", "")
    print("   import:", text.replace("\n", " ")[:300])
    data = json.loads(text)
    # The ids are under report.records. The import had in fact succeeded -
    # created {claim: 1, evidence: 1}, records EVD-000001 and CLM-000001 - and this
    # script reported failure because it looked for them at the top level. Reading a
    # result means reading its actual shape.
    report = data.get("report") or {}
    ids = report.get("records") or []
    if not ids:
        print("   import created nothing:", json.dumps(data)[:500])
        return 1
    created = report.get("created") or {}
    print(f"   created: {created}; relationships: {report.get('relationships')}; "
          f"duplicates: {report.get('duplicates')}")

    first = ids[0] if isinstance(ids[0], str) else json.dumps(ids[0])
    found = json.loads(call("tools/call", {"name": "search",
        "arguments": {"slug": "ledger", "query": first}})
        ["result"]["content"][0]["text"])
    if found.get("count", 0) < 1:
        print("   record not retrievable:", json.dumps(found)[:300])
        return 1
    print(f"   retrieved {first}; {found['count']} result(s)")

    proc.stdin.close()
    proc.wait(timeout=30)
    persisted = [os.path.join(base, name)
                 for base, _d, names in os.walk(workspace) for name in names]
    if not persisted:
        print("   nothing persisted under", workspace)
        return 1
    for path in persisted:
        print(f"   persisted {os.path.relpath(path, workspace)} {os.path.getsize(path)} bytes")
    return 0


if __name__ == "__main__":
    sys.exit(main())
