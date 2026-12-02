#!/usr/bin/env bash
# Clones the pinned upstream revisions recorded in upstream.lock.json into
# `upstream/` (git-ignored). Used by CI and by contributors who want to reproduce
# the upstream compatibility baseline.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"
mkdir -p upstream

revision_of() {
  python3 - "$1" <<'PY'
import json, sys
lock = json.load(open("upstream.lock.json"))
for component in lock["components"]:
    if component["name"] == sys.argv[1]:
        print(component["repository"], component["revision"])
        break
PY
}

fetch() {
  local name="$1"
  read -r repository revision <<<"$(revision_of "$name")"
  local target="upstream/$name"
  if [ -d "$target/.git" ]; then
    echo "== $name: reusing existing clone"
  else
    rm -rf "$target"
    git init -q "$target"
    git -C "$target" remote add origin "$repository"
  fi
  if ! git -C "$target" cat-file -e "$revision^{commit}" 2>/dev/null; then
    # Some hosts refuse fetching an unadvertised SHA; fall back to a shallow
    # fetch of every branch head, then verify the pinned revision is present.
    git -C "$target" fetch -q --depth 1 origin "$revision" 2>/dev/null \
      || git -C "$target" fetch -q --depth 1 origin '+refs/heads/*:refs/remotes/origin/*'
    if ! git -C "$target" cat-file -e "$revision^{commit}" 2>/dev/null; then
      echo "could not fetch pinned revision $revision of $name" >&2
      exit 1
    fi
  fi
  git -C "$target" -c advice.detachedHead=false checkout -q "$revision"
  echo "$name $(git -C "$target" rev-parse HEAD)"
}

fetch rea
fetch unwind
fetch rea-reconstruction-companion
fetch boring-engineering
