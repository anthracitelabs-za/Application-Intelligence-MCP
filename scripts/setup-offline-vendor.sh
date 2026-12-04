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
  archive="$workdir/rust.tar.xz"
  cat "$workdir"/toolchain/toolchains/"${TOOLCHAIN_VERSION}"/rust-*.tar.xz.part* > "$archive"
  ( cd "$workdir/toolchain/toolchains/${TOOLCHAIN_VERSION}" \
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
  echo "materialising vendor/ from vendor-deps"
  git fetch -q origin vendor-deps
  tmp="$(mktemp -d)"
  git show FETCH_HEAD:vendor-deps.tar > "$tmp/vendor-deps.tar"
  tar --extract --file "$tmp/vendor-deps.tar" --directory .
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
