# Crates rebuilt from upstream source releases

Six crates are patched onto local paths in `Cargo.toml` (`[patch.crates-io]`)
rather than vendored as registry archives. They are the ones listed in the table
below, at the versions this repository builds.

## Why

`cargo audit` reports **RUSTSEC-2026-0459 / CVE-2026-119375**: SQLite before
3.54.0 can return uninitialized page-cache memory when a database file is opened
beside a sibling `-wal` file with a different page size. `libsqlite3-sys` bundles
SQLite when built with its `bundled` feature, which `rusqlite`'s `bundled`
feature enables, so every project database was exposed while this project shipped
`libsqlite3-sys` 0.35.0 (SQLite 3.53.x).

The fix is `rusqlite` 0.41.1 with `libsqlite3-sys` 0.39.0, which bundles SQLite
**3.54.0**. The authoring environment cannot reach crates.io, so the crates were
taken from the upstream source releases instead:

| Directory | Source | Version |
|---|---|---|
| `crates/rusqlite-0.41.1` | `github.com/rusqlite/rusqlite` tag `v0.41.1` | 0.41.1 |
| `crates/rusqlite-0.41.1/libsqlite3-sys` | same release (bundles SQLite 3.54.0) | 0.39.0 |
| `crates/hashlink-0.12.2` | `github.com/djc/hashlink` tag `v0.12.2` | 0.12.2 |
| `crates/foldhash-0.2.0` | `github.com/orlp/foldhash` tag `v0.2.0` | 0.2.0 |
| `crates/sqlite-wasm-rs-0.6.3` | `github.com/Spxg/sqlite-wasm-rs` tag `0.6.3` | 0.6.3 |
| `crates/sqlite-wasm-rs-0.6.3/crates/rsqlite-vfs` | same release | 0.2.0 |

`sqlite-wasm-rs` and `rsqlite-vfs` are only used for `wasm32-unknown-unknown`
builds, but they are mandatory dependencies of `rusqlite`, so they must resolve.

## What changed in the contributed sources

Only packaging metadata that references the repository workspace, which does not
exist in a path dependency:

* `rusqlite`, `sqlite-wasm-rs`, `rsqlite-vfs`: `*.workspace = true` fields
  replaced with literal values, and the `[lints] workspace = true` inheritance
  replaced with the concrete lint list (or removed).
* `libsqlite3-sys`: `[lints] workspace = true` removed.

No Rust source, no bundled SQLite source, and no feature definition was modified.

## Verification

* `Cargo.lock` records these crates as path dependencies, with no registry
  source and therefore no archive checksum. There is no placeholder digest to
  forget: `scripts/ci/lock-digests.py --check` fails the build if a zero checksum
  ever appears in `Cargo.lock`.
* `scripts/ci/verify-vendor.py --strict` verifies every real vendored archive and
  confirms that the patched crates are the ones `Cargo.toml` declares, so a patch
  cannot be removed or added silently.
* `cargo audit` is expected to be clean: the advisory's affected range is
  `libsqlite3-sys` `< 0.39.0` and this tree is 0.39.0.

To move back to registry archives once crates.io is reachable, replace the
`[patch.crates-io]` block with ordinary version requirements and run
`cargo vendor`; the vendoring job publishes the result and fills in
`vendor.lock.json`.
