#!/usr/bin/env bash
# Phase 06 acceptance: Unwind's deterministic coverage arithmetic and ours agree
# on the same scan-manifest.json. Runs Unwind's own scanner when the pinned
# revision is available and pnpm is installed; otherwise it verifies the committed
# fixture manifest, which is the part the Rust contract test also pins.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

annotate() {
  echo "$1" >&2
  if [ -n "${GITHUB_ACTIONS:-}" ]; then
    echo "::error title=Unwind verification::$1"
  fi
}
trap 'annotate "Unwind verification failed at line $LINENO"' ERR

fixture="fixtures/unwind/scan-manifest.json"
echo "== verifying committed Unwind fixture"
cargo test --test unwind_parity -- --nocapture

if [ -d upstream/unwind/packages/core ] && command -v pnpm >/dev/null 2>&1; then
  echo "== running the pinned Unwind scanner against the same fixture tree"
  workdir="$(mktemp -d)"
  trap 'rm -rf "$workdir"' EXIT
  cp -r fixtures/unwind/source-tree/. "$workdir/"
  (
    cd upstream/unwind
    pnpm install --frozen-lockfile >/dev/null
    pnpm build >/dev/null
  )
  node upstream/unwind/skills/scripts/scan.mjs "$workdir" >/dev/null
  python3 - "$workdir/docs/unwind/.cache/scan-manifest.json" "$fixture" <<'PY'
import json, sys
produced = json.load(open(sys.argv[1]))
committed = json.load(open(sys.argv[2]))
produced_paths = sorted(f["path"] for f in produced["files"])
committed_paths = sorted(f["path"] for f in committed["files"])
if produced_paths != committed_paths:
    raise SystemExit(
        "Unwind scan of fixtures/unwind/source-tree does not match the committed manifest:\n"
        f"produced: {produced_paths}\ncommitted: {committed_paths}"
    )
print("Unwind scanner agrees with the committed manifest on", len(produced_paths), "files")
PY
else
  echo "Unwind source or pnpm unavailable; fixture parity verified by the Rust test"
fi

echo "Unwind verification passed"
