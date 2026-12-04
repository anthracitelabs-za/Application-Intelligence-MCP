# Development

## Requirements

* Rust 1.88 or newer (this repository pins 1.100.1 in `rust-toolchain.toml`).
* `cargo fmt` and `cargo clippy` components.
* Node.js 20+ for the upstream scripts; Node `^22.23.4` if you want to run REA locally.
* A JDK 21+ and a Ghidra install for native analysis through REA (optional; only needed to
  investigate real binaries).
* `sqlite3` CLI is convenient but not required.

## Build and test

```
cargo build --release
cargo test                 # unit + protocol + fixture tests, no network
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Integration tests start the real binary and speak MCP over stdio, so `cargo test` exercises
the protocol, not just the handlers.

### Running the server

```
application-intelligence-mcp --workspace ~/investigations
```

Register it with your agent:

```json
{
  "mcpServers": {
    "application-intelligence": {
      "command": "/absolute/path/to/application-intelligence-mcp",
      "args": ["--workspace", "/absolute/path/to/investigations"]
    },
    "rea": { "command": "npx", "args": ["-y", "rea-agents@7.0.0", "mcp"] }
  }
}
```

Add the investigation skill (`skills/application-investigation/`) to your agent's skills
directory, and install the
[REA Reconstruction Companion](https://github.com/ShadowSwaps/REA-Reconstruction-Companion)
and [REA](https://github.com/morluto/rea) skills alongside it.

## Dependency management (offline vendor set)

Normal installations resolve dependencies from crates.io and need nothing from this section.

This repository is also developed in a sandbox that can reach GitHub but not crates.io. To
keep that environment building, the CI `vendor` job publishes an exact dependency archive to
the `vendor-deps` branch, and local builds consume it. The archive is bound to the
`Cargo.lock` it was produced from (the publisher writes `cargo-lock.digest`), so a stale
archive is rejected rather than silently used.

Every crate in `vendor/` is a real registry crate: `Cargo.lock` records the registry
checksum for all 125 of them, and `vendor.lock.json` records the archive and content
digest of each. No crate is patched onto a local path, so no dependency is exempt from
verification.

```
git fetch origin vendor-deps
mkdir -p .cargo
# The archive is published in parts (GitHub rejects blobs above ~100 MB).
parts=$(git show FETCH_HEAD:vendor-deps.zip.parts)
: > /tmp/vendor-deps.zip
for i in $(seq 0 $((parts - 1))); do
  git show "FETCH_HEAD:vendor-deps.zip.part$(printf '%03d' "$i")" >> /tmp/vendor-deps.zip
done
python3 -c 'import zipfile,sys; zipfile.ZipFile(sys.argv[1]).extractall(".")' /tmp/vendor-deps.zip
python3 scripts/ci/verify-vendor.py --strict
cat > .cargo/config.toml <<'EOF'
[source.crates-io]
replace-with = "vendored-sources"

[source.vendored-sources]
directory = "vendor"

[net]
offline = true
EOF
cargo build --offline
```

`vendor/` and `.cargo/config.toml` are git-ignored: they are build inputs, not sources.
After changing `Cargo.toml`, push and let the `vendor` job republish; then repeat the block
above.

`scripts/setup-offline-vendor.sh` performs exactly this, including installing a Rust
toolchain from the GitHub-hosted archive when `rustc` is absent.

## Upstream verification

```
./scripts/upstream/fetch.sh          # clones pinned revisions into upstream/ (git-ignored)
cargo test --test upstream_contract  # asserts the contracts we depend on
./scripts/upstream/verify-rea.sh     # installs pinned REA, checks MCP tools and evidence round-trip
./scripts/upstream/verify-unwind.sh  # parity between Unwind's arithmetic and ours
```

These run in CI (`upstream` job) on every push. The pinned revisions are in
`upstream.lock.json`; bumping a pin means re-reading `docs/upstream/assessment.md` and
re-validating the adapters.

## Continuous integration

`.github/workflows/ci.yml`:

| Job | Purpose |
|---|---|
| `vendor` | fetch crates, vendor them, publish the archive and refresh `vendor.lock.json` |
| `quality` | fmt, clippy (`-D warnings`), unit tests, protocol tests |
| `security` | cargo-audit, cargo-deny, CycloneDX SBOM via Syft |
| `upstream` | pinned upstream clones, contract tests, REA and Unwind verification |
| `release` | on `v*` tags: cross-platform release binaries |

This environment cannot download step logs, so the `vendor` job publishes its log to the
`vendor-deps` branch as `vendor-log.txt`, and every upstream script also emits GitHub
check-run annotations.

## Architecture notes for contributors

* `src/model.rs` is the allowed vocabulary. Adding a record family means adding a variant,
  a status vocabulary, and its slice in the gates.
* `src/store.rs` owns all SQL. Records are deduplicated by a content-derived identity; never
  add a write path that bypasses `Store::ingest`.
* `src/validate.rs` computes gates from queries only. Nothing may set `ready` directly.
* `src/export.rs` must stay deterministic for an unchanged record set; `checksums.json` is
  written last and covers every other file.
* `src/integrations/` converts upstream artifacts; it never performs analysis or network
  access.
* Workspace confinement lives in exactly one place (`Workspace::confine`); every tool path
  goes through it.
