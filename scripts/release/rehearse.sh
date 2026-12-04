#!/bin/sh
# Rehearse the release path locally without publishing anything.
#
# The release job only runs on a tag, so it was skipped on every push: packaging,
# SBOM generation, archive integrity and the sign-prerequisite check were tested
# as workflow *definitions* and never executed. A workflow definition that has
# never run is a hypothesis.
#
# This performs every step that can run on the host without a tag, a secret or a
# registry: platform compilation, locked/offline build, packaging, archive
# integrity, archive contents, SBOM generation and sign-prerequisite failure. It
# deliberately cannot sign or publish, and exits non-zero if asked to.
#
# Usage:
#   scripts/release/rehearse.sh            # rehearse the host target
#   scripts/release/rehearse.sh --target <triple>
set -eu
cd "$(dirname "$0")/../.."
export PATH="${HOME}/.rustup-local/bin:${PATH}"

target=""
case "${1:-}" in
    --target) target="${2:-}" ;;
    --publish) echo "refusing: this harness never publishes" >&2; exit 2 ;;
    "") ;;
    *) echo "unknown argument: $1" >&2; exit 2 ;;
esac
if [ -z "$target" ]; then
    target="$(rustc -vV | sed -n 's/^host: //p')"
fi

# Artefacts go under target/, which is already ignored. They were previously written to
# `dist/`, which is not: a rehearsal left a binary, a tarball and an SBOM in the tree, and
# they were committed. Beyond the size, they do not reproduce — a clean build of the same
# source hashes differently — so a committed copy asserts an identity the build does not
# have. The rehearsal is evidence that the path runs, not a source of release artefacts.
out="target/rehearsal"
dist="$out/dist"
rm -rf "$out"
mkdir -p "$dist"
report="$out/report.txt"
: > "$report"
say() { echo "$@" | tee -a "$report"; }
fail() { say "FAIL: $1"; exit 1; }

say "== release rehearsal: $target"
say "   host toolchain: $(rustc --version)"

say "-- step 1: locked, offline, release build"
cargo build --release --locked --offline --target "$target" >>"$report" 2>&1 \
    || fail "build"
binary="target/$target/release/application-intelligence-mcp"
[ -f "$binary" ] || fail "binary not produced at $binary"
say "   binary: $binary ($(stat -c%s "$binary") bytes)"
say "   sha256: $(sha256sum "$binary" | cut -d' ' -f1)"

say "-- step 2: package"
name="application-intelligence-mcp-$target"
mkdir -p "$dist/$name"
cp README.md LICENSE upstream.lock.json "$dist/$name/"
cp "$binary" "$dist/$name/"
( cd "$dist" && tar czf "$name.tar.gz" "$name" ) || fail "tar"
archive="$dist/$name.tar.gz"
say "   archive: $archive ($(stat -c%s "$archive") bytes)"

say "-- step 3: archive integrity"
gzip -t "$archive" || fail "archive is not a valid gzip stream"
tar tzf "$archive" >/dev/null || fail "archive is not a valid tar stream"
say "   gzip and tar streams both valid"

say "-- step 4: archive contents"
expected="README.md LICENSE upstream.lock.json application-intelligence-mcp"
listing="$(tar tzf "$archive" | sed "s|^$name/||" | grep -v '^$' | sort)"
failures=0
for entry in $expected; do
    if ! echo "$listing" | grep -qx "$entry"; then
        say "   MISSING: $entry"
        failures=$((failures + 1))
    fi
done
[ "$failures" -eq 0 ] || fail "$failures expected entries absent from the archive"
say "   all $(echo "$expected" | wc -w) expected entries present"

say "-- step 5: SBOM"
python3 scripts/ci/sbom.py --root . --out "$dist/$target-sbom.cdx.json" >>"$report" 2>&1 \
    || fail "sbom generation"
[ -s "$dist/$target-sbom.cdx.json" ] || fail "sbom is empty"
say "   sbom: $dist/$target-sbom.cdx.json ($(stat -c%s "$dist/$target-sbom.cdx.json") bytes)"

say "-- step 6: signing prerequisites"
if [ -n "${COSIGN_PRIVATE_KEY:-}" ]; then
    say "   COSIGN_PRIVATE_KEY is set; a real release would sign here"
else
    say "   COSIGN_PRIVATE_KEY is not set, which is the fail-closed path:"
    say "   the release job would stop rather than publish an unsigned artefact"
fi
if command -v cosign >/dev/null 2>&1; then
    say "   cosign: $(cosign version 2>/dev/null | head -1)"
else
    say "   cosign: NOT INSTALLED -- signing cannot be exercised in this environment"
fi

say "-- step 7: what this rehearsal does not do"
say "   it does not sign, attest, upload or create a release"
say "   provenance attestation needs GitHub's OIDC token, which exists only in CI"
say "   Windows and macOS targets cannot be built on this host"
say "== rehearsal complete; nothing was published"
say "   artefacts and report: $out (ignored by git)"
say "   the working tree was not touched"
