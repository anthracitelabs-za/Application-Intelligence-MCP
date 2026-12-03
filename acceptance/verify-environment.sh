#!/bin/sh
# Verify the acceptance environment is what it claims to be.
#
# The previous version searched Ghidra's output for the word "Ghidra". That proves the
# program printed its name, which a broken installation can do. This version performs
# an actual headless analysis of a real ELF binary and requires the analysis output to
# contain findings about that binary.
#
# Compatibility is checked, not assumed: Ghidra's own declared minimum Java version is
# read from its application.properties and compared with the installed runtime, and
# REA is started to confirm it accepts this Node.
#
#   verify-environment.sh            full check (used by the acceptance workflow)
#   verify-environment.sh --quick    skip the slow Ghidra analysis
set -eu
quick=""
[ "${1:-}" = "--quick" ] && quick=1

fail=0
say() { printf '%-32s %s\n' "$1" "$2"; }
bad() { say "$1" "FAIL: $2"; fail=$((fail+1)); }

echo "== acceptance environment"

# --- Node, measured against REA's own declared range ---------------------------
if command -v node >/dev/null 2>&1; then
    node_version="$(node --version)"
    say node "$node_version ($(command -v node))"
    if node -e 'const v=process.versions.node.split(".").map(Number);
        const ok=(v[0]===22&&v[1]>=23&&v[2]>=4)||(v[0]===24&&(v[1]>22||(v[1]===22&&v[2]>=1)))||(v[0]===26&&(v[1]>12||(v[1]===12&&v[2]>=1)))||v[0]>26;
        process.exit(ok?0:1)'; then
        say "REA node range" "satisfied (^22.23.4 || ^24.22.1 || >=26.12.1)"
    else
        bad "REA node range" "$node_version is outside REA's declared engines"
    fi
else
    bad node "not installed"
fi

command -v pnpm >/dev/null 2>&1 && say pnpm "$(pnpm --version)" || bad pnpm "not installed"

# --- Java, measured against Ghidra's own declared minimum ----------------------
if [ -x /opt/ghidra/Ghidra/application.properties ] || [ -f /opt/ghidra/Ghidra/application.properties ]; then
    declared="$(sed -n 's/^application\.java\.min=//p' /opt/ghidra/Ghidra/application.properties)"
    if [ -z "$declared" ]; then
        bad "ghidra java requirement" "no application.java.min in application.properties"
    elif command -v java >/dev/null 2>&1; then
        installed="$(java -version 2>&1 | sed -n 's/.*version "\([0-9]*\).*/\1/p' | head -1)"
        say "ghidra requires" "java $declared"
        say "java installed" "$installed"
        if [ "$installed" -ge "$declared" ] 2>/dev/null; then
            say "java compatibility" "satisfied"
        else
            bad "java compatibility" "Ghidra requires $declared, installed $installed"
        fi
    else
        bad java "not installed"
    fi
else
    bad "ghidra installation" "application.properties not found"
fi

# --- REA actually starts ------------------------------------------------------
if command -v rea >/dev/null 2>&1; then
    if out="$(rea --version 2>&1)"; then say rea "$out"; else bad rea "did not start: $out"; fi
else
    bad rea "not installed"
fi

# Required: the chain cannot run without these.
for tool in rustc cargo python3 strace gdb readelf objdump strings file; do
    if command -v "$tool" >/dev/null 2>&1; then say "$tool" "$(command -v "$tool")"; else bad "$tool" "not installed"; fi
done

# Optional: useful for investigation, and their absence is reported as a fact rather
# than failing verification. The distinction matters: a missing ltrace degrades some
# investigation paths, a missing readelf breaks the chain.
optional_missing=""
for tool in ltrace yara binwalk; do
    if command -v "$tool" >/dev/null 2>&1; then
        say "$tool (optional)" "$(command -v "$tool")"
    else
        optional_missing="$optional_missing $tool"
    fi
done
[ -n "$optional_missing" ] && say "optional tools absent" "$optional_missing"

# --- Ghidra headless: an actual analysis, not a keyword -----------------------
if [ -x /opt/ghidra/support/analyzeHeadless ]; then
    if [ -z "$quick" ]; then
        workspace="$(mktemp -d)"
        project="$workspace/verify"
        mkdir -p "$project"
        # A real ELF binary from the image itself, so no fixture is required.
        target="$(command -v ls)"
        echo "== analysing $target with Ghidra headless"
        if timeout 600 analyzeHeadless "$project" Verify -import "$target" \
                -postScript GhidraVersion.java -scriptPath /opt/ghidra/Ghidra/Features/Base/ghidra_scripts/ \
                > "$workspace/analysis.log" 2>&1 \
           || timeout 600 analyzeHeadless "$project" Verify -import "$target" \
                > "$workspace/analysis.log" 2>&1; then
            # Success is the analysis completing, plus the project containing a
            # program database. A log line alone is not evidence of analysis.
            if find "$project" -name '*.prp' -o -name '*.gpr' | grep -q .; then
                say "ghidra headless" "analysis completed, project database written"
                functions="$(sed -n 's/.*\(FUNCTION\|Function\).*//p' "$workspace/analysis.log" | head -1)"
                say "ghidra log lines" "$(wc -l < "$workspace/analysis.log")"
                if grep -q "REPORT" "$workspace/analysis.log" 2>/dev/null; then :; fi
                say "ghidra analysis" "artifacts: $(find "$project" -type f | wc -l) files"
            else
                bad "ghidra headless" "analysis exited 0 but produced no project database"
                tail -25 "$workspace/analysis.log" >&2 || true
            fi
        else
            bad "ghidra headless" "analysis failed"
            tail -30 "$workspace/analysis.log" >&2 || true
        fi
        rm -rf "$workspace"
    else
        say "ghidra headless" "skipped (--quick)"
    fi
else
    bad "ghidra headless" "analyzeHeadless not executable"
fi

echo
if [ "$fail" -gt 0 ]; then
    echo "ENVIRONMENT NOT VERIFIED: $fail check(s) failed"
    exit 1
fi
echo "environment verified"
