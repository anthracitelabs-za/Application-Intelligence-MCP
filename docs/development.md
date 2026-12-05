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

The required dependency set is addressed by the SHA-256 of the reviewed Cargo.lock.
Ordinary CI uses read-only repository permissions and verifies the existing
`vendor-deps-<lock digest>` tag against the checkout's Cargo.lock and independent
reviewed vendor.lock.json. A missing tag fails the job. It is not permission to
republish or force-update any branch.

```sh
bash scripts/ci/checkout-vendor.sh
cargo build --locked --offline
```

The shared consumer assembles bounded chunks in a private directory, extracts only
into private staging, rejects any top-level object except vendor/, verifies the
complete crate inventory and archive/content digests, then publishes vendor/ without
replacing existing data. An existing vendor/ is strictly reverified.

For a genuinely new lockfile, a maintainer must prepare the locked registry dependency
set in a separately controlled trusted environment, review and commit the corresponding
vendor.lock.json, and verify the vendored files against it. The maintainer-only
`scripts/ci/publish-vendor.py 0 <reviewed-base-commit>` can create a new immutable tag
using an explicitly provisioned authorized token; it does not update existing refs.
No PR workflow invokes it. Protect dependency tags against deletion or mutation.
The existing vendor-deps branch remains historical and is not merged into application
history. The local offline toolchain bootstrap still requires independent authenticity
review; dependency verification does not establish toolchain authenticity.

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
| `vendor` | read-only materialization and strict verification of reviewed dependency tag |
| `quality` | fmt, clippy (`-D warnings`), unit tests, protocol tests |
| `security` | cargo-audit, cargo-deny, CycloneDX SBOM via Syft |
| `upstream` | pinned upstream clones, contract tests, REA and Unwind verification |
| `release` | on `v*` tags: cross-platform release binaries |

GitHub Actions retains the workflow logs. Dependency publication is separate from
ordinary build and test execution; no build job has publication authority.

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
