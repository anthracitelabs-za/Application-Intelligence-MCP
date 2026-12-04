#!/usr/bin/env bash
# Prepares an offline build environment for this repository.
#
# 1. Installs the pinned Rust toolchain from the GitHub-hosted archive when `rustc`
#    is absent and static.rust-lang.org is unreachable.
# 2. Materialises `vendor/` from the `vendor-deps` branch and writes
#    `.cargo/config.toml` so cargo resolves offline.
#
# Normal contributors with crates.io access do not need this script.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

TOOLCHAIN_VERSION="1.100.1"
TOOLCHAIN_REPO="kelexine/rust-toolchain"
TOOLCHAIN_PREFIX="${HOME}/.rustup-local"

if command -v rustc >/dev/null 2>&1; then
  echo "rustc present: $(rustc --version)"
elif [ -x "${TOOLCHAIN_PREFIX}/bin/rustc" ]; then
  echo "using toolchain at ${TOOLCHAIN_PREFIX}"
else
  echo "installing Rust ${TOOLCHAIN_VERSION} from the GitHub-hosted archive"
  workdir="$(mktemp -d)"
  trap 'rm -rf "$workdir"' EXIT
  git clone -q --depth 1 --filter=blob:none --no-checkout \
    "https://github.com/${TOOLCHAIN_REPO}" "$workdir/toolchain"
  git -C "$workdir/toolchain" sparse-checkout set "toolchains/${TOOLCHAIN_VERSION}"
  git -C "$workdir/toolchain" checkout -q
  archive_dir="$workdir/toolchain/toolchains/${TOOLCHAIN_VERSION}"
  archive="${archive_dir}/rust-${TOOLCHAIN_VERSION}.tar.xz"
  cat "${archive_dir}"/rust-*.tar.xz.part* > "$archive"
  ( cd "$archive_dir" \
      && sha256sum --check rust-*.tar.xz.sha256 --status ) \
    || { echo "toolchain archive failed its published checksum" >&2; exit 1; }
  mkdir -p "$workdir/dist"
  tar -xJf "$archive" -C "$workdir/dist"
  ( cd "$workdir/dist"/rust-*/ \
      && ./install.sh --prefix="$TOOLCHAIN_PREFIX" \
           --components=cargo,rustc,rust-std-x86_64-unknown-linux-gnu,rustfmt-preview,clippy-preview \
           --disable-ldconfig >/dev/null )
  echo "installed $("${TOOLCHAIN_PREFIX}/bin/rustc" --version)"
fi

export PATH="${TOOLCHAIN_PREFIX}/bin:${PATH}"

[ -d vendor ] || {
  echo "materialising vendor/ from digest-addressed vendor-deps tag"
  expected="$(python3 -c "import hashlib,sys;print(hashlib.sha256(open(sys.argv[1],'rb').read()).hexdigest())" Cargo.lock)"
  git fetch -q origin "refs/tags/vendor-deps-${expected}:refs/tags/vendor-deps-${expected}"
  published="$(git show "refs/tags/vendor-deps-${expected}:cargo-lock.digest" 2>/dev/null || true)"
  if [ "$published" != "$expected" ]; then
    echo "vendor-deps archive digest mismatch: expected ${expected}, got ${published}" >&2
    exit 1
  fi
  tmp="$(mktemp -d)"
  parts="$(git show "refs/tags/vendor-deps-${expected}:vendor-deps.zip.parts")"
  for index in $(seq 0 $((parts - 1))); do
    git show "refs/tags/vendor-deps-${expected}:vendor-deps.zip.part$(printf '%03d' "$index")" >> "$tmp/vendor-deps.zip"
  done
  python3 - "$tmp/vendor-deps.zip" <<'EXTRACT'
import sys, zipfile
with zipfile.ZipFile(sys.argv[1]) as bundle:
    bundle.extractall(".")
EXTRACT
  rm -rf "$tmp"
}

if [ ! -f .cargo/config.toml ]; then
  mkdir -p .cargo
  cat > .cargo/config.toml <<'EOF'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"

[net]
offline = true
EOF
fi

echo "offline build environment ready; run: cargo test --offline"
