#!/usr/bin/env python3
"""Drive REA as an MCP server to produce evidence for a real binary.

REA derives evidence identities from record content and validates its own bundle schema,
so a bundle assembled by hand is rejected — correctly, and an earlier version of this
chain was rejected exactly that way. The only honest route is to make the analysis
happen in REA and export what it observed.

Interface discovered by initialising the server and listing tools, not assumed:
`rea mcp` speaks MCP over stdio. The tool names are checked against what is actually
advertised, so an upstream change produces a named failure rather than a timeout.

Usage: rea-evidence.py <binary> <out-bundle.json>
"""
import json
import os
import subprocess
import sys


def main() -> int:
    binary, out = sys.argv[1], sys.argv[2]
    proc = subprocess.Popen(["rea", "mcp"], stdin=subprocess.PIPE,
                            stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    counter = [0]

    def call(method, params=None, timeout_note=""):
        counter[0] += 1
        rid = counter[0]
        proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": rid, "method": method,
                                     "params": params or {}}) + "\n")
        proc.stdin.flush()
        while True:
            line = proc.stdout.readline()
            if not line:
                raise SystemExit(f"REA closed while waiting for {method} {timeout_note}")
            try:
                message = json.loads(line)
            except json.JSONDecodeError:
                continue
            if message.get("id") == rid:
                return message

    init = call("initialize", {"protocolVersion": "2024-11-05", "capabilities": {},
                               "clientInfo": {"name": "acceptance-chain", "version": "1"}})
    if "result" not in init:
        print("initialize failed:", json.dumps(init)[:400])
        return 1
    proc.stdin.write(json.dumps({"jsonrpc": "2.0",
                                 "method": "notifications/initialized"}) + "\n")
    proc.stdin.flush()

    listing = call("tools/list")
    tools = sorted(tool["name"] for tool in listing["result"]["tools"])
    print(f"REA advertises {len(tools)} tools")
    # Print the tools that generate observations for an open binary, so the next run
    # names them instead of requiring a guess. Filtering beats dumping 274 names.
    interesting = [n for n in tools
                   if any(word in n for word in
                          ("inspect", "analyze", "decompile", "symbol", "string",
                           "xref", "function", "import_", "list_", "evidence"))]
    print("observation tools:", ", ".join(interesting[:40]))

    # Print the declared input schema for the operations this chain intends to call.
    # Guessing argument shapes wastes a full CI cycle per guess; the server publishes
    # them, so they are read.
    schemas = {}
    for tool in listing["result"]["tools"]:
        if tool["name"] in ("inspect_binary_hardening", "decompile_all",
                            "inspect_binary_layout"):
            schemas[tool["name"]] = tool.get("inputSchema")
            print(f"schema {tool['name']}: "
                  + json.dumps(tool.get("inputSchema"))[:500])
    required = ["open_binary", "inspect_analysis_view"]
    missing = [name for name in required if name not in tools]
    if missing:
        print(f"REA is missing the tools this chain needs: {missing}")
        print(f"advertised: {tools}")
        return 1

    print("opening the artifact with REA")
    opened = call("tools/call", {"name": "open_binary",
                                 "arguments": {"path": binary}}, timeout_note="(open_binary)")
    if "error" in opened:
        print("open_binary failed:", json.dumps(opened["error"])[:600])
        return 1
    payload = opened["result"].get("content", [{}])[0].get("text", "")
    try:
        opened_data = json.loads(payload)
    except json.JSONDecodeError:
        print("open_binary returned non-JSON:", payload[:400])
        return 1
    # A tool result can carry an error in its body while the JSON-RPC call succeeds.
    # Taking `result` at face value is how a failure reads as data — the message here
    # named the real cause (spawn ps ENOENT) and it was briefly reported as a 0-record
    # success instead.
    if isinstance(opened_data, dict) and "error" in opened_data:
        print("open_binary returned an error payload:",
              json.dumps(opened_data["error"])[:700])
        return 1
    print("REA opened:", json.dumps(opened_data)[:1200])

    # Opening is not analysis. REA's export produced a schema-valid bundle with no
    # records until an operation actually inspected the binary. These are the observation
    # tools the server advertises; each is called and its outcome reported individually,
    # because one failing operation says something specific about this artifact.
    for operation in ("inspect_binary_hardening", "decompile_all", "inspect_binary_layout"):
        if operation not in tools:
            print(f"{operation}: not advertised by this REA release; skipped")
            continue
        print(f"running {operation}")
        # The server told us the arguments did not match its advertised schema, so the
        # arguments are derived from that schema: every required property gets a value,
        # and paths come from the file open_binary already resolved.
        schema = schemas.get(operation) or {}
        arguments = {}
        for name in schema.get("required", []) or []:
            declared = (schema.get("properties") or {}).get(name, {})
            kind = declared.get("type")
            if kind == "string":
                arguments[name] = binary if "path" in name or "file" in name else "ledgerctl"
            elif kind in ("integer", "number"):
                arguments[name] = declared.get("default", 0)
            elif kind == "boolean":
                arguments[name] = True
            elif kind == "array":
                arguments[name] = []
            else:
                arguments[name] = {}
        print(f"  arguments: {json.dumps(arguments)[:200]}")
        result = call("tools/call", {"name": operation, "arguments": arguments},
                      timeout_note=f"({operation})")
        if "error" in result:
            print(f"  {operation} returned a protocol error:",
                  json.dumps(result["error"])[:400])
            continue
        body = result["result"].get("content", [{}])[0].get("text", "")
        parsed = None
        try:
            parsed = json.loads(body)
        except json.JSONDecodeError:
            pass
        if isinstance(parsed, dict) and "error" in parsed:
            print(f"  {operation} failed:", json.dumps(parsed["error"])[:400])
        else:
            print(f"  {operation} ok:", body.replace("\n", " ")[:200])

    # Ask REA to export its evidence bundle if it exposes such a tool; otherwise write
    # the structure it produced, preserving REA's own identities.
    print("checking for an evidence export tool")
    exporters = [name for name in tools if "export" in name and "evidence" in name]
    if exporters:
        print("using exporter:", exporters[0])
        exported = call("tools/call", {"name": exporters[0],
                                       "arguments": {"path": out}}, timeout_note="(export)")
        if "error" in exported:
            print("export failed:", json.dumps(exported["error"])[:600])
            return 1
        # A written file is not evidence. The exporter branch returned 0 whenever the
        # path existed, which reported success for an empty bundle — the same
        # file-existence fallacy fixed elsewhere in this chain.
        if os.path.exists(out):
            try:
                written = json.load(open(out))
            except json.JSONDecodeError:
                print("exporter wrote unparseable JSON")
                return 1
            records = written.get("records") or []
            if records:
                print(f"REA wrote {out} with {len(records)} record(s)")
                return 0
            print(f"exporter wrote {out} but it contains no records; "
                  f"keys: {list(written)}")
            return 1
        print("exporter returned success but wrote nothing")

    bundle = {"evidence_format": 2, "artifacts": [], "captures": [], "environments": [],
              "providers": [], "records": [], "scenarios": [], "unknowns": [],
              "produced_by": "rea open_binary"}
    if isinstance(opened_data, dict):
        for key in bundle:
            if key in opened_data:
                bundle[key] = opened_data[key]
        # open_binary may return the analysis under a different key; take anything that
        # looks like a record list rather than leaving the bundle empty and calling it
        # a success.
        for key in ("records", "evidence", "observations"):
            if not bundle["records"] and isinstance(opened_data.get(key), list):
                bundle["records"] = opened_data[key]
    if not bundle["records"]:
        print("REA returned no records; open_binary result keys:",
              list(opened_data.keys()) if isinstance(opened_data, dict) else type(opened_data))
        return 1
    json.dump(bundle, open(out, "w"), indent=2)
    print("wrote", out, "with", len(bundle["records"]), "record(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
