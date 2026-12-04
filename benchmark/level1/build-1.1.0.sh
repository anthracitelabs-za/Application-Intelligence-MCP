#!/bin/sh
# Builds ledgerctl 1.1.0 from the 1.0.0 source plus the documented patch, and
# records its identity. Kept out of Git's build products; run on demand.
#
#   ./build-1.1.0.sh                build and record identity
#   ./build-1.1.0.sh --build-only   build, leave artifact-hashes.txt alone
#
# --build-only exists for CI, for the same reason as build-reference.sh: the recorded
# hash is a digest from the machine that produced it, and a runner on another toolchain
# host would rewrite a tracked file and dirty the tree.
set -eu
cd "$(dirname "$0")"
export PATH="${HOME}/.rustup-local/bin:${PATH}"
build_only=""
[ "${1:-}" = "--build-only" ] && build_only=1

out="versions/1.1.0"
# Remove build products, not the directory. `rm -rf "$out"` also deleted the tracked
# artifact-hashes.txt, so a --build-only run left a deleted tracked file and dirtied
# the tree — the same failure it was added to prevent.
rm -rf "$out/target" "$out/src"
mkdir -p "$out/src"
cp reference/Cargo.toml "$out/Cargo.toml"
python3 - "$out" <<'PY'
import re, sys
path = sys.argv[1] + "/Cargo.toml"
text = open(path).read().replace('version = "1.0.0"', 'version = "1.1.0"', 1)
open(path, "w").write(text)
PY
python3 versions/1.1.0.patch.py reference/src/main.rs "$out/src/main.rs"
cargo build --release --offline --manifest-path "$out/Cargo.toml" >/dev/null
[ -n "$build_only" ] && exit 0
{
    echo "# ledgerctl 1.1.0 artifact hashes"
    echo "source_sha256  $(sha256sum "$out/src/main.rs" | cut -d' ' -f1)"
    echo "binary_sha256  $(sha256sum "$out/target/release/ledgerctl" | cut -d' ' -f1)"
    echo "differs_from_1.0.0 $(sha256sum "$out/src/main.rs" | cut -d' ' -f1 | grep -qv "$(sha256sum reference/src/main.rs | cut -d' ' -f1)" && echo yes || echo NO)"
} > "$out/artifact-hashes.txt"
cat "$out/artifact-hashes.txt"
