#!/usr/bin/env bash
# Consume only the immutable dependency archive for this checkout.
set -euo pipefail
root="$(cd "$(dirname "$0")/../.." && pwd -P)"
cd "$root"

if [[ -e vendor || -L vendor ]]; then
  if [[ -L vendor ]]; then
    echo "linked vendor root refused" >&2
    exit 1
  fi
  python3 scripts/ci/verify-vendor.py --strict
else
  expected="$(python3 -c "import hashlib;print(hashlib.sha256(open('Cargo.lock','rb').read()).hexdigest())")"
  ref="refs/tags/vendor-deps-$expected"
  git fetch origin "$ref:$ref"
  published="$(git show "$ref:cargo-lock.digest")"
  if [[ "$published" != "$expected" ]]; then
    echo "vendor lock digest mismatch; maintainer must review the published dependency set" >&2
    exit 1
  fi
  parts="$(git show "$ref:vendor-deps.zip.parts")"
  if [[ ! "$parts" =~ ^[1-9][0-9]?$ || "$parts" -gt 32 ]]; then
    echo "invalid vendor archive part count" >&2
    exit 1
  fi
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' EXIT
  for ((index=0; index<parts; index++)); do
    object="$ref:vendor-deps.zip.part$(printf '%03d' "$index")"
    size="$(git cat-file -s "$object")"
    if [[ "$size" -le 0 || "$size" -gt 16777216 ]]; then
      echo "invalid vendor archive part size" >&2
      exit 1
    fi
    git show "$object" >> "$tmp/vendor-deps.zip"
  done
  (cd "$tmp" && python3 "$root/scripts/ci/materialize-vendor.py" vendor-deps.zip --root "$root")
fi

mkdir -p .cargo
if [[ -s .cargo/config.toml ]]; then
  grep -q 'vendored-sources' .cargo/config.toml || {
    echo "existing cargo configuration does not configure vendored sources" >&2
    exit 1
  }
else
  printf '%s\n' \
    '[source.crates-io]' \
    'replace-with = "vendored-sources"' \
    '' \
    '[source.vendored-sources]' \
    'directory = "vendor"' \
    '' \
    '[net]' \
    'offline = true' > .cargo/config.toml
fi
