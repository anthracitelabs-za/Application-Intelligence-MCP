#!/bin/sh
# Provision one acceptance role's workspace from an explicit allowlist.
#
# The previous version copied a hard-coded set and then searched for forbidden
# filenames. A deny-list can only reject what somebody thought to name, so a file nobody
# named passed silently. This version copies exactly what acceptance/isolation-allowlist.json
# permits and then asserts the positive property: everything in the workspace is on the
# allowlist. Anything else is a violation regardless of whether it is on a deny-list.
#
# It also reports whether the role is LAUNCHABLE. A role missing a required file cannot
# be run, and saying "provisioned" would be a lie a maintainer only discovers later.
#
#   provision-role.sh <role> <outdir>
#
# Refuses an existing directory: a stale workspace from a previous role is how withheld
# material leaks into the next run.
set -eu
cd "$(dirname "$0")/.."
repo="$(pwd)"

role="${1:-}"; out="${2:-}"
[ -n "$role" ] && [ -n "$out" ] || { echo "usage: $0 <role> <outdir>" >&2; exit 2; }

allowlist="acceptance/isolation-allowlist.json"
[ -f "$allowlist" ] || { echo "missing $allowlist" >&2; exit 1; }

python3 - "$allowlist" "$role" > "/tmp/provision-plan.$$" <<'PY'
import json, sys
allow = json.load(open(sys.argv[1]))
role = sys.argv[2]
if role not in allow["roles"]:
    raise SystemExit(f"unknown role: {role}")
entry = allow["roles"][role]
for path in entry["files"]:
    print("FILE", path)
for path in entry["directories"]:
    print("DIR", path)
for path in entry["required"]:
    print("REQUIRED", path)
PY
plan="/tmp/provision-plan.$$"
trap 'rm -f "$plan"' EXIT

if [ -e "$out" ]; then
    echo "refusing: $out already exists; remove it deliberately" >&2
    exit 3
fi
mkdir -p "$out"

copied=""
launchable=1
while read -r kind path; do
    case "$kind" in
        DIR)
            mkdir -p "$out/$path"
            ;;
        FILE)
            name="$(basename "$path")"
            if [ -e "$path" ]; then
                cp -a "$path" "$out/$name"
                copied="$copied $name"
            fi
            ;;
        REQUIRED)
            name="$(basename "$path")"
            if [ ! -e "$out/$name" ]; then
                echo "NOT LAUNCHABLE: required file missing: $path" >&2
                launchable=0
            fi
            ;;
    esac
done < "$plan"

# ---- positive check: everything present must be allowlisted -------------------
violations=""
for entry in $(find "$out" -mindepth 1 -maxdepth 1 -exec basename {} \;); do
    case " $(echo "$copied" | tr ' ' '\n' | sed '/^$/d' | tr '\n' ' ') " in
        *" $entry "*) : ;;
        *)
            # Directory entries are allowed only if the allowlist names them.
            if grep -q "^DIR $entry$" "$plan"; then : ; else
                violations="$violations $entry"
            fi
            ;;
    esac
done

if [ -n "$violations" ]; then
    echo "ISOLATION VIOLATION: $role workspace contains non-allowlisted entries:$violations" >&2
    exit 1
fi

# ---- negative checks that name the specific withheld classes ------------------
case "$role" in
  investigation|consumer|reconstruction)
    # consumer_brief.py is allowlisted for the consumer (it is the validator it runs),
    # so it is not in this list. The allowlist is the authority; this is a redundant
    # guard for the files no blind role may ever hold.
    for forbidden in reference-behaviours.txt contracts.py scoring.py evaluator.py \
                     differential.py semantic.py; do
        if [ -e "$out/$forbidden" ]; then
            echo "ISOLATION VIOLATION: $role may not hold $forbidden" >&2
            exit 1
        fi
    done
    ;;
esac

if [ "$launchable" -eq 0 ]; then
    echo "provisioned $role at $out but NOT LAUNCHABLE (see above)" >&2
    exit 4
fi

echo "provisioned $role at $out; allowlist satisfied, withheld material absent"
find "$out" -mindepth 1 -maxdepth 2 | sed "s|^$out/|  |" | sort
