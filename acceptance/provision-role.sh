#!/bin/sh
# Provision one acceptance role's workspace, enforcing what it may not see.
#
# A JSON document describing isolation is not proof that isolation exists. This
# script builds a real directory tree containing only what the role is allowed, and
# then *verifies* the absence of the withheld material by searching it. A role
# workspace that contains the source, the ground truth or the evaluator is a
# failure, not a warning.
#
#   provision-role.sh investigation <outdir>
#   provision-role.sh consumer      <outdir>
#   provision-role.sh reconstruction <outdir>
#   provision-role.sh evaluator     <outdir>
set -eu
cd "$(dirname "$0")/.."
repo="$(pwd)"

role="${1:-}"; out="${2:-}"
[ -n "$role" ] && [ -n "$out" ] || { echo "usage: $0 <role> <outdir>" >&2; exit 2; }

case "$role" in
    investigation|consumer|reconstruction|evaluator) ;;
    *) echo "unknown role: $role" >&2; exit 2 ;;
esac

# Refuse to overwrite: a stale workspace from a previous role is exactly how
# withheld material leaks into the next run.
if [ -e "$out" ]; then
    echo "refusing: $out already exists; removers must do so deliberately" >&2
    exit 3
fi
mkdir -p "$out"

copy() { cp -a "$1" "$2"; }

# Copy if present, say so if not. A role workspace missing the MCP binary is a real
# gap, but it is not a reason to refuse the entire workspace: the artifact and the
# instructions are what the role needs first, and the binary is a build in progress.
copy_optional() {
    if [ -e "$1" ]; then
        cp -a "$1" "$2"
    else
        echo "note: $1 is not built here; $3 will lack it" >&2
    fi
}

case "$role" in
  investigation)
    # The compiled artifact, the instructions, and the tool. No source, no ground
    # truth, no evaluator, no repository.
    mkdir -p "$out/instructions"
    copy benchmark/level1/reference/target/release/ledgerctl "$out/ledgerctl"
    copy benchmark/level1/instructions/01-investigation.md "$out/instructions/"
    copy benchmark/level1/artifact-hashes.txt "$out/artifact-hashes.txt"
    copy_optional target/release/application-intelligence-mcp \
        "$out/application-intelligence-mcp" "the investigation workspace"
    mkdir -p "$out/workspace"
    ;;
  consumer)
    # Only a package. The caller places it before the run; this creates the frame.
    mkdir -p "$out/instructions" "$out/package"
    copy benchmark/level1/instructions/02-build-package.md "$out/instructions/"
    copy benchmark/level1/consumer_brief.py "$out/consumer_brief.py"
    ;;
  reconstruction)
    mkdir -p "$out/instructions" "$out/package" "$out/project"
    copy benchmark/level1/instructions/03-successor.md "$out/instructions/"
    ;;
  evaluator)
    # The only role that receives the ground truth.
    mkdir -p "$out"
    copy benchmark/level1/reference-behaviours.txt "$out/"
    copy benchmark/level1/contracts.py "$out/"
    copy benchmark/level1/evaluator.py "$out/"
    copy benchmark/level1/reference_check.py "$out/"
    copy benchmark/level1/scoring.py "$out/"
    copy benchmark/level1/semantic.py "$out/"
    copy benchmark/level1/consumer_brief.py "$out/"
    copy benchmark/level1/differential.py "$out/"
    copy benchmark/level1/reference/target/release/ledgerctl "$out/reference-ledgerctl"
    ;;
esac

# ---- enforce the negative space ------------------------------------------------
# These patterns must not occur anywhere in a restricted workspace. Searching the
# built tree is the check; the intent in isolation.json is not.
forbidden=""
case "$role" in
  investigation|consumer|reconstruction)
    forbidden="reference-behaviours contracts.py scoring.py reference_check.py differential.py reference/src reference/Cargo.toml"
    ;;
  evaluator)
    : # the evaluator holds the ground truth by design
    ;;
esac

status=0
for pattern in $forbidden; do
    if find "$out" -name "$pattern" -o -name "$(basename "$pattern")" 2>/dev/null | grep -q .; then
        echo "ISOLATION VIOLATION: $role workspace contains $pattern" >&2
        status=1
    fi
done

# The source tree must not be reachable by path either.
if [ "$role" != "evaluator" ] && [ -e "$out/reference" ]; then
    echo "ISOLATION VIOLATION: $role workspace contains the reference source" >&2
    status=1
fi

if [ "$status" -ne 0 ]; then
    echo "provisioning $role FAILED isolation checks" >&2
    exit 1
fi

echo "provisioned $role at $out; withheld material verified absent"
find "$out" -maxdepth 2 -type f | sed "s|^$out/|  |" | sort
