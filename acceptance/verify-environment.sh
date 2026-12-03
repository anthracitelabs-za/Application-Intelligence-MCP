#!/bin/sh
# Verify the acceptance environment actually contains what it claims.
#
# A Containerfile is a declaration. This script is the check: it fails when a
# component is missing rather than letting the acceptance run discover it later.
#
#   verify-environment.sh          full check, including Ghidra headless startup
#   verify-environment.sh --quick  everything except the slow Ghidra/JVM startup
set -eu
quick=""
[ "${1:-}" = "--quick" ] && quick=1

fail=0
report() { printf '%-34s %s\n' "$1" "$2"; }
need() { if command -v "$1" >/dev/null 2>&1; then report "$2" "ok ($("$1" --version 2>&1 | head -1))"; else report "$2" "MISSING"; fail=$((fail+1)); fi; }

echo "== acceptance environment"
need node "node"
if node -e 'const v=process.versions.node.split(".").map(Number);const ok=(v[0]===22&&v[1]>=23)||(v[0]===24&&v[1]>=22)||v[0]>=26;process.exit(ok?0:1)' 2>/dev/null; then
    report "REA node requirement" "ok (satisfies ^22.23.4)"
else
    report "REA node requirement" "UNSATISFIED"
    fail=$((fail+1))
fi
need pnpm "pnpm"
need java "java"
need rustc "rustc"
need cargo "cargo"
need python3 "python3"
need cargo "cargo"

if [ -x /opt/ghidra/support/analyzeHeadless ]; then
    report "ghidra headless" "ok (/opt/ghidra)"
    if [ -z "$quick" ]; then
        # Starting the JVM is the only way to know Ghidra works, not merely exists.
        if timeout 120 analyzeHeadless 2>&1 | grep -qi ghidra; then
            report "ghidra startup" "ok"
        else
            report "ghidra startup" "FAILED TO START"
            fail=$((fail+1))
        fi
    fi
else
    report "ghidra headless" "MISSING"
    fail=$((fail+1))
fi

# Runtime inspection tools the investigation instructions call for.
for tool in strace ltrace gdb readelf objdump strings file; do
    if command -v "$tool" >/dev/null 2>&1; then report "$tool" "ok"; else report "$tool" "MISSING"; fail=$((fail+1)); fi
done

echo
if [ "$fail" -gt 0 ]; then
    echo "ENVIRONMENT INCOMPLETE: $fail required component(s) missing"
    exit 1
fi
echo "environment verified"
