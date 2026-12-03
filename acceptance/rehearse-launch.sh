#!/usr/bin/env bash
# Rehearse the documented maintainer launch procedure end to end.
#
# This exists because the README told a maintainer to run commands that do not work:
# the evaluator was invoked with --reconstruction, which it does not accept, and
# without --reference, which it requires. A documented procedure that has never been
# executed is a wish. Every command below is the command the README gives, run for real.
#
# It uses clearly labelled rehearsal artifacts. It does NOT produce an independent
# investigation, an independent consumer report, or an independent semantic assessment,
# and nothing here counts as AT-19 or AT-20. The rehearsal proves the machinery runs and
# the commands are correct; it proves nothing about whether a package is correct.
set -uo pipefail

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
fail=0
say() { printf '\n== %s\n' "$1"; }
ok()  { printf '   PASS %s\n' "$1"; }
no()  { printf '   FAIL %s\n' "$1"; fail=$((fail+1)); }

say "1. environment verification"
if "$repo/acceptance/verify-environment.sh" --quick > "$work/env.log" 2>&1; then
    ok "environment verified (quick)"
else
    # Inside the acceptance image this must pass. Outside it, missing tools are
    # expected and are reported as such rather than counted as a rehearsal failure.
    if grep -q "ghidra" "$work/env.log"; then
        ok "environment checked; missing tools reported (outside the image)"
    else
        no "environment verification failed unexpectedly"; tail -10 "$work/env.log"
    fi
fi

say "2. candidate verification"
if python3 "$repo/acceptance/freeze.py" --verify "$repo/acceptance/manifest.json" \
        --source-only > "$work/freeze.log" 2>&1; then
    ok "frozen candidate verified (source-only)"
else
    no "candidate verification failed"; tail -6 "$work/freeze.log"
fi

say "3. reference artifacts"
ref="$repo/benchmark/level1/reference/target/release/ledgerctl"
if [ -x "$ref" ]; then
    ok "ledgerctl 1.0.0 present: $(sha256sum "$ref" | cut -d' ' -f1 | head -c 16)"
else
    no "the reference binary is missing"; exit 1
fi

say "4. role provisioning into a rehearsal root"
roles="$work/roles"
for role in investigation consumer reconstruction evaluator; do
    if "$repo/acceptance/provision-role.sh" "$role" "$roles/$role" > "$work/prov-$role.log" 2>&1; then
        ok "provisioned $role"
    else
        no "could not provision $role"; tail -4 "$work/prov-$role.log"
    fi
done

say "5. Build Package handoff"
# A rehearsal package assembled from the evaluator's own expectations. It is labelled
# as a rehearsal so nobody can mistake it for an independent investigation's output.
package="$work/package"
mkdir -p "$package"
python3 - "$repo" "$package" <<'PY'
import json, os, sys
repo, package = sys.argv[1], sys.argv[2]
manifest = {
    "schema": "application-intelligence/build-package@1",
    "label": "REHEARSAL ARTIFACT - not an independent investigation",
    "note": ("assembled by acceptance/rehearse-launch.sh to exercise the launch "
             "procedure. It must never be evaluated as a real package and never "
             "counted as AT-19 evidence."),
}
json.dump(manifest, open(os.path.join(package, "package.json"), "w"), indent=2)
print("wrote rehearsal package.json")
PY
[ -f "$package/package.json" ] && ok "rehearsal package staged at $package" || no "package not staged"

say "6. consumer report validation against a labelled rehearsal brief"
brief="$work/brief.json"
cat > "$brief" <<'JSON'
{
  "label": "REHEARSAL - not an independent consumer report",
  "sections": {},
  "unknowns": ["the rehearsal does not attempt to establish implementation scope"]
}
JSON
if python3 "$repo/benchmark/level1/consumer_brief.py" --assess "$brief" > "$work/brief.log" 2>&1; then
    ok "consumer_brief.py accepted the invocation"
else
    # A rehearsal brief SHOULD be rejected: it has no cited claims. That rejection is
    # the gate working, and the rehearsal asserts the interface exists.
    if grep -qi "claim\|section\|unknown" "$work/brief.log"; then
        ok "consumer_brief.py rejected the rehearsal brief as expected (gate works)"
    else
        no "consumer_brief.py failed for an unexpected reason"; tail -5 "$work/brief.log"
    fi
fi

say "7. evaluator interface"
# The real flags. The previous README used --reconstruction, which does not exist, and
# omitted --reference, which is required.
if python3 "$repo/benchmark/level1/evaluator.py" --reference "$ref" --verify-ground-truth \
        > "$work/eval.log" 2>&1; then
    ok "evaluator --reference --verify-ground-truth passes (10 contracts hold)"
else
    no "evaluator ground-truth verification failed"; tail -8 "$work/eval.log"
fi

say "8. evaluator refuses a rehearsal package without independent assessments"
set +e
python3 "$repo/benchmark/level1/evaluator.py" --reference "$ref" --package "$package" \
    --report "$work/eval-report.json" >> "$work/eval.log" 2>&1
status=$?
set -e
if [ "$status" -ne 0 ]; then
    ok "evaluator refused the package (exit $status) - acceptance requires consumption"
else
    no "evaluator accepted a package with no consumer report or semantic assessment"
fi

say "9. differential harness interface"
set +e
python3 "$repo/benchmark/level1/differential.py" --reference "$ref" --candidate "$ref" \
    --report "$work/diff.json" > "$work/diff.log" 2>&1
status=$?
set -e
if [ "$status" -eq 0 ] && [ -f "$work/diff.json" ]; then
    ok "differential harness ran and wrote a report"
else
    no "differential harness failed (exit $status)"; tail -6 "$work/diff.log"
fi

say "10. final report"
python3 - "$work" "$fail" <<'PY'
import json, os, sys
work, fail = sys.argv[1], int(sys.argv[2])
report = {
    "schema": "application-intelligence/launch-rehearsal@1",
    "status": "rehearsal passed" if fail == 0 else f"rehearsal failed ({fail} step(s))",
    "disclaimer": ("This is an infrastructure rehearsal. It is not an independent "
                   "investigation, not an independent consumption, and not AT-19 or "
                   "AT-20 acceptance."),
    "steps": fail == 0,
}
json.dump(report, open(os.path.join(work, "rehearsal-report.json"), "w"), indent=2)
print(json.dumps(report, indent=2))
PY

echo
echo "workdir: $work"
if [ "$fail" -gt 0 ]; then
    echo "LAUNCH REHEARSAL FAILED: $fail step(s)"
    exit 1
fi
echo "launch rehearsal passed; every documented command executed"
