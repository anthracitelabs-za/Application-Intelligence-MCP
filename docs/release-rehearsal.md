# Release-path verification

The release job only runs on a tag (`if: startsWith(github.ref, 'refs/tags/v')`), so
it was skipped on every push. Its packaging, SBOM generation, archive handling and
signing prerequisites were therefore tested as workflow *definitions* and never
executed. A definition that has never run is a hypothesis, not evidence.

`scripts/release/rehearse.sh` executes every step that can run on the host without a
tag, a secret or a registry.

## What was executed

Host: `x86_64-unknown-linux-gnu`, rustc 1.100.1, 2026-12-03.

| step | result |
|---|---|
| locked, offline release build (`--release --locked --offline`) | built, 6,733,552 bytes |
| binary sha256 | `3112d1220d0c2c504381585531a84186fe591c0c83d4d3d9da3639c768592c7e` |
| packaging (README, LICENSE, upstream.lock.json, binary) | `application-intelligence-mcp-x86_64-unknown-linux-gnu.tar.gz`, 3,019,934 bytes |
| archive integrity | `gzip -t` and `tar tzf` both pass |
| archive contents | all 4 expected entries present |
| SBOM | CycloneDX 1.5, 126 components, 56,497 bytes |
| packaged binary runs | responds to MCP `initialize` with the expected server info |
| signing prerequisite | `COSIGN_PRIVATE_KEY` absent → the documented fail-closed path; nothing published |

The extracted binary was started and answered a real `initialize` request, so the
archive is not merely structurally valid: its contents execute.

## What could not be executed, and why

| item | blocker | what is already prepared |
|---|---|---|
| musl and aarch64 Linux builds | `rustup` is not installed in this environment, so targets cannot be added. The binary toolchain is a direct rustc install. | The build commands are in `ci.yml`; the rehearsal accepts `--target` and will build any installed triple. |
| macOS and Windows builds | no such host exists here, and cross-compiling to them from Linux is not supported by the release workflow's own design (AUD-028 chose native runners for exactly this reason). | Per-target matrix with correct `os:` values. |
| signing | `cosign` is not installed and no key is configured. This is the fail-closed path working as designed, not a failure of the rehearsal. | Keyless OIDC path in the workflow; the rehearsal reports the prerequisite honestly rather than simulating a signature. |
| provenance attestation | `actions/attest-build-provenance` needs GitHub's OIDC token, which exists only inside a workflow run. | The step is defined and its subject path is checked. |
| upload / release creation | Would publish, which is not authorised. | `gh release` invocation is in the workflow. The rehearsal exits non-zero if asked to publish. |

## Classification

Release-path execution is **partially operationally verified**:

- host-target compilation, packaging, archive integrity, content verification, SBOM
  generation and the fail-closed signing check have been **executed**;
- cross-platform builds, signing, attestation and upload are **blocked on
  environment**, with the exact prerequisite named above and the workflow steps
  already written and reviewed.

This is not release acceptance. Nothing was published, and the release job itself
has still never run in CI.
