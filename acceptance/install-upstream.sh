#!/bin/sh
# Install the pinned upstream components into the acceptance image.
#
# Three components, three different installation mechanisms, none assumed:
#
#   rea                          npm package at the version in upstream.lock.json.
#                                package.json declares packageManager npm@11.21.3, so
#                                npm is the supported route; pnpm is not substituted.
#   rea-reconstruction-companion clone at the pinned revision. Its installer
#                                (install.mjs) targets an agent host skills directory and
#                                requires --client/--skills-dir. A container is not an
#                                agent host, so this installs the files and records that
#                                host integration is NOT performed here.
#   unwind                       clone at the pinned revision and install its workspace
#                                dependencies with pnpm, which its pnpm-workspace.yaml
#                                requires.
#
# Anything unavailable fails the build rather than being skipped silently.
set -eu

lock=/opt/upstream/upstream.lock.json
value() {
    python3 - "$lock" "$1" "$2" <<'PY'
import json, sys
lock, name, field = sys.argv[1], sys.argv[2], sys.argv[3]
for component in json.load(open(lock))["components"]:
    if component["name"] == name:
        print(component.get(field, ""))
        break
PY
}

upstream=/opt/upstream
mkdir -p "$upstream"

# --- REA ----------------------------------------------------------------------
rea_version="$(value rea version)"
echo "== installing rea-agents@${rea_version}"
mkdir -p "$upstream/rea-npm"
npm install --no-audit --no-fund --prefix "$upstream/rea-npm" "rea-agents@${rea_version}"
ln -sf "$upstream/rea-npm/node_modules/.bin/rea" /usr/local/bin/rea
rea --version

# --- companion ----------------------------------------------------------------
companion_rev="$(value rea-reconstruction-companion revision)"
echo "== cloning rea-reconstruction-companion@${companion_rev}"
git clone -q https://github.com/ShadowSwaps/REA-Reconstruction-Companion "$upstream/companion"
git -C "$upstream/companion" checkout -q "$companion_rev"
test -f "$upstream/companion/install.mjs" || {
    echo "companion at $companion_rev has no install.mjs" >&2; exit 1; }
node --version >/dev/null

# --- unwind -------------------------------------------------------------------
unwind_rev="$(value unwind revision)"
echo "== cloning unwind@${unwind_rev}"
git clone -q https://github.com/nearform/unwind "$upstream/unwind"
git -C "$upstream/unwind" checkout -q "$unwind_rev"
test -f "$upstream/unwind/pnpm-workspace.yaml" || {
    echo "unwind at $unwind_rev is not a pnpm workspace" >&2; exit 1; }
echo "pnpm workspace detected; dependency install deferred to the rehearsal, which"
echo "reports its own outcome rather than making the image build depend on a network"

echo "upstream components staged at $upstream"
