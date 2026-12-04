# Outstanding work: seven-state classification

Every item that is not complete is classified here in exactly one of the seven
states the pre-acceptance directive requires, with the missing prerequisite named
and the preparation already done. This file is the answer to "what is actually
left, and what is stopping it".

The states, and what they mean in this repository:

| state | meaning |
|---|---|
| implementation incomplete | the code does not do the thing yet |
| implemented but untested | the code exists and nothing checks it |
| regression tested | a test fails if the behaviour is removed |
| operationally verified | the behaviour was observed in a real run, not only a test |
| independently accepted | a party other than the author says it is correct |
| partially blocked | some required part cannot be executed; the rest is done |
| fully blocked | nothing further can be done in this environment |

**No item is independently accepted.** That is not pessimism; it is the definition.
Nothing in this repository has been reviewed by a party other than the agent that
produced it.

---

## Audit register at a glance

46 findings: **43 fixed, 3 partially fixed, 0 independently accepted.**

Verification level, which is separate from status: 40 regression verified, 5
operationally verified (live Unwind, the CI apparatus job, the version-change
transition through the real MCP, clean-runner verification, and the acceptance
environment built and executed in GitHub Actions), 1 not verified (isolation). Generated from
`docs/audit-register.json` by `scripts/ci/audit-summary.py`; the numbers here match
`docs/audit-summary.md`, and a CI check fails if they drift.

---

## 1. Live Unwind execution

**State: operationally verified.**

CI run 47058119894, upstream job 144086759419, step "Unwind coverage parity"
executed `scripts/upstream/verify-unwind.sh` with pnpm installed. The script ran the
pinned scanner at revision 32f1c80 and its comparison printed "Live Unwind scan
agrees with the committed manifest on 3 files", then its single success line. The
script fails closed at every missing prerequisite, so that line is unreachable
without a real scan.

**What this does not establish:** the scan target is a three-file fixture source
tree, and the scan exercises Unwind's inventory and candidate extraction only. No
Build Package has been produced from a live scan. This is scanner-level parity, not
a completed application investigation. AUD-025 is `fixed` on the narrow claim and
its `remaining_limitations` field says so.

## 2. Ghidra analysis of a compiled application

**State: fully blocked here; provisioned, unbuilt.**

**Changed since the last classification:** the environment is no longer accepted as
the ceiling. `acceptance/Containerfile` pins Node 22.23.4, OpenJDK 21, Ghidra 11.3.2
with headless support, pnpm 9.15.9, Rust 1.100.1 and the runtime inspection tools.
`acceptance/verify-environment.sh` checks that the image contains what it claims,
including starting the Ghidra JVM rather than merely finding the binary.

Run against this sandbox it reports seven missing components and exits 1. **No
container runtime exists here, so the image has never been built.** That is the
precise blocker: not the absence of a design, but the absence of podman or docker.
`verify-environment.sh` is what a maintainer runs first, and it will fail loudly
rather than let an acceptance run discover a missing component halfway through.

**Missing prerequisite:** a Ghidra installation (which needs a JRE) and a compiled
target application to analyse. This environment has neither: `java` is not on PATH
and no `ghidraRun` or `analyzeHeadless` exists.

**Preparation already done:** the REA provider contract test asserts Ghidra is still
in REA's provider list, so an upstream change that dropped it fails CI rather than
silently invalidating the assumption. Evidence identity is differentially verified
against REA's own digest vectors. The integration path is exercised through REA in
CI, where the runtime is available.

**Why not partially blocked:** both a runtime and an artifact are absent, and
neither can be obtained here, so no part of the analysis itself can be executed —
only its contract can be checked, which is already done.

## 3. Reconstruction Companion execution

**State: fully blocked.**

**Missing prerequisite:** the Companion is an agent skill intended to run alongside
REA inside an agent host. This environment has no such host, and no REA run to pair
with it.

**Preparation already done:** the skill's shape, name and cost rule are checked by
`tests/upstream_contract.rs`, so drift in the upstream skill is caught. The record
model, gates and Build Package format the Companion would consume are implemented
and tested.

**What would close it:** a Companion run producing requirements and contracts for a
real application, on a host where the skill can execute. The absence of a
demonstrated end-to-end run is recorded in `docs/PROGRESS.md` and not papered over.

## 4. Runtime investigation and multi-source reconciliation

**State: partially blocked.**

**Missing prerequisite:** a running application to observe (the runtime half of
§7), and two or more genuinely independent investigations of the same application to
reconcile.

**Preparation already done:** the 20-domain model, the runtime interfaces, the
source-kind distinction (static versus dynamic) and the readiness gates that refuse
a discovery resting on one method all exist and are tested. Unwind now produces
verified live output, which is one real source; reconciliation arithmetic is tested.

**What is missing:** a second live source over the same application. One source
cannot be reconciled with itself.

## 5. Release-path execution

**State: partially blocked.** See `docs/release-rehearsal.md`.

**Executed:** host-target locked/offline release build, packaging, archive integrity
(`gzip -t`, `tar tzf`), archive contents, SBOM generation (CycloneDX 1.5, 126
components), and the packaged binary answering a real MCP `initialize`. The
fail-closed signing path was observed.

**Missing prerequisite for the rest:** `rustup` is absent, so musl and aarch64 Linux
targets cannot be added; no macOS or Windows host exists; `cosign` is not installed;
and provenance attestation needs GitHub's OIDC token, which exists only inside a
workflow run.

**Now guarded in CI:** a `release-rehearsal` job runs this on every push, so
packaging cannot break silently between tags.

## 6. Platform-specific compilation, signing and provenance

**State: fully blocked for signing and provenance; partially blocked for platforms.**

**Missing prerequisites, named exactly:** a code-signing key (`COSIGN_PRIVATE_KEY`
is unset), the `cosign` binary, GitHub OIDC (unavailable outside a workflow run),
and native macOS/Windows runners.

**Preparation already done:** the release matrix now names the correct `os:` per
target (AUD-028), signing fails closed rather than publishing unsigned, the Windows
`.zip` artefact is no longer dropped by a `*.tar.gz`-only upload glob, and every
claim in the release pipeline has a workflow-definition test
(`scripts/ci/test_release_workflow.py`).

**Explicitly:** workflow-definition tests are not release execution. Only the host
rehearsal above counts as execution.

## 7. Independent acceptance of AT-19 and AT-20

**State: fully blocked, and blocked on purpose.**

**Changed since the last classification:** isolation is no longer only declared.
`acceptance/provision-role.sh` builds a real workspace per role and searches it for
withheld material, failing provisioning on a hit — verified by planting
`contracts.py` in an investigation workspace. Five tests build every workspace and
assert both presence and absence, so a leak breaks CI rather than being noticed by
review. Provisioning refuses an existing directory, because a stale workspace is how
one role's material reaches the next.

This closes the *filesystem* half. Network, connector and conversation-context
isolation remain unenforced: they need the container, which cannot be built here. A
filesystem check cannot establish that an agent had no other channel, and this file
does not claim that it does.

**The AT-19 question has also changed.** AT-19 is now gated on two things that did
not previously exist: a consumer report conforming to `consumer_brief.py`, where
every factual claim cites a package record, and a recorded semantic assessment
across six criteria with a named non-producing assessor. Both are mandatory
acceptance criteria. The consequence is that a package which previously scored
"accepted" on lexical grounds now fails, which is the gate working.

**Missing prerequisite:** maintainer authorisation to run the benchmark, plus an
agent that did not write the reference application. The separation-of-duties rule in
`benchmark/level1/isolation.json` forbids the author from serving as the blind
investigator, because it knows the contracts by construction.

**Preparation already done, and it is substantial:** the reference application, the
withheld ground truth (prose and structured), an evidence-backed evaluator with exit
semantics, a differential harness covering all ten contracts, four agent instruction
sets, an isolation manifest, a 25-test mandatory apparatus suite now run by a
required CI job, and a version-change transition driver.

**What this preparation does not do:** it does not accept anything. AT-19 and AT-20
remain `prepared — blocked on authorisation`. The full launch procedure and the
authorisation manifest are in `docs/independent-acceptance.md`.

---

## Summary

| item | state |
|---|---|
| live Unwind execution | operationally verified |
| Ghidra application analysis | fully blocked (no container runtime to build the image) |
| Companion execution | fully blocked |
| runtime investigation and reconciliation | partially blocked |
| release-path execution | partially blocked |
| platform compilation | partially blocked |
| signing and provenance | fully blocked |
| role isolation, filesystem | regression tested |
| role isolation, network and context | fully blocked (needs the container; a filesystem check cannot rule out another channel) |
| acceptance candidate manifest | regression tested |
| AT-19 / AT-20 | fully blocked, prepared and gated |
| every audit finding | 0 independently accepted |

## The environment is now built and executed

`acceptance/Containerfile` is no longer a declaration. The
`acceptance-environment` workflow builds it on a GitHub-hosted runner, and the
`Build the acceptance image` job passes end to end:

| component | verified how |
|---|---|
| Debian base | pulled, identity recorded in the run inputs |
| OpenJDK 25 | installed from pinned Temurin, SHA-256 enforced |
| Ghidra 12.2 | published asset SHA-256 enforced; **headless analysis of a real ELF wrote a program database** |
| Java compatibility | Ghidra's own `application.java.min=25` read and compared with the runtime |
| Node 24.22.1 | published `SHASUMS256.txt` compared |
| pnpm 9.15.9 | corepack shim invoked by path, `pnpm --version` succeeds |
| REA 7.0.0 | starts, reports its version, **discovers `/opt/ghidra` by its own rule** |
| Unwind, Companion | cloned at pinned revisions; host integration explicitly not performed |
| Rust 1.100.1 | installed; MCP builds inside the image |

Optional tools `ltrace`, `yara` and `binwalk` are not in bookworm and are reported
absent by name rather than assumed.

## What the chain has and has not demonstrated

Executed, in the image, with real tools:

- compiled artifact built from source (sha256 recorded)
- Ghidra headless analysis producing program databases
- REA starting and discovering Ghidra
- the MCP building, accepting a bundle through `import_rea_bundle`, and returning a real
  import report
- the MCP refusing a path outside its workspace with `workspace_violation`

**The chain completed.** Run `47108536351` on `94550d7`: both jobs green.

The path that had to be found rather than assumed:

1. Ghidra headless analyses the compiled `ledgerctl`.
2. REA starts, discovers `/opt/ghidra` by its own rule, and `open_binary` resolves the
   artifact — real ELF, x86_64, sha256 matching the build.
3. Opening is not analysis. `inspect_binary_hardening` is called with arguments derived
   from its **advertised input schema**, and produces one observation.
4. REA's `export_evidence_bundle` emits a schema-valid bundle: 1 record, 1 artifact,
   provider `rea-binary-hardening`.
5. The MCP imports it through `import_rea_bundle` and reports
   `created {claim: 1, evidence: 1}`, records `EVD-000001` and `CLM-000001`.

Four defects surfaced here that only real execution could expose: a missing `procps`
(REA checks process ownership with `ps` before spawning anything), a `workspace_violation`
because the bundle sat outside the server's root, an error payload inside a successful
tool result, and a result read from the wrong nesting level — the import had worked while
the check reported failure.

None of this is independent investigation. It is an infrastructure rehearsal, and the
chain script prints that sentence in its own output.

None of this is independent investigation. It is an infrastructure rehearsal by the
development agent, and `acceptance/run-chain.sh` says so in its own output.

## Platform builds

`platform-rehearsal` builds the release matrix on the runners that can produce each
target, without publishing:

| target | result |
|---|---|
| x86_64-unknown-linux-gnu | builds, binary starts |
| x86_64-unknown-linux-musl | builds; inspected, not executed (runner cannot run it) |
| aarch64-unknown-linux-gnu | builds with the cross linker |
| x86_64-pc-windows-msvc | builds, binary starts |
| aarch64-apple-darwin | **runner unavailable on this repository** |
| x86_64-apple-darwin | **runner unavailable on this repository** |

The macOS jobs queue indefinitely and are cancelled. That is runner availability, not a
build defect, and it is recorded in the workflow rather than worked around — removing
those rows would convert "not available here" into "not attempted". Deferred by
instruction.

Windows needed three fixes to get there, all landed: `sha256sum` does not exist on a
Windows runner, a heredoc-written `config.toml` can carry CRLF that cargo rejects, and
`Cargo.lock` was being checked out with CRLF so its content-addressed vendor tag never
matched. The last one is pinned with `.gitattributes`.


## Distribution and handoff

`acceptance/distribute.py` builds the five role bundles in three passes: compose with both
the permitted and the withheld contents declared; seal every file with a digest checked
against the frozen manifest; prove by extracting into an empty directory and running the
commands each bundle's own README gives. Pass 3 does not know the repository exists.

Run `47172563817` built and proved all five, and the evaluator ran from its extracted copy:

| bundle | bytes | sha256 |
|---|---|---|
| `maintainer-control.zip` | 22,214 | `fb992f828a6e9ca3...` |
| `investigation-agent.zip` | 3,244,912 | `c0ef3a3baa14ee00...` |
| `package-consumer.zip` | 9,903 | `c7e4a5eadf1991bc...` |
| `reconstruction-agent.zip` | 10,607 | `f97f95824a73698e...` |
| `independent-evaluator.zip` | 450,956 | `973d25a3d8b3e276...` |

Two blockers were cleared to get there, and both were defects in the verifier rather than
the product:

**A digest that could not travel.** The manifest pinned binaries built on a host that
reproduced neither the executed artifacts nor each other: the pinned image builds
`9cb73a05`/`4e47c8af`, the verified chain executed those, and the manifest recorded
`c433b305`/`fc7b6ff5` from somewhere else. Build-output digests are now recorded by the
host that produced the executable that actually runs. Rebuilding on a second machine is not
the standard; the executable that ran is.

**A differential that was right and was read as wrong.** 1.1.0 changes contract B1 by
design. The harness reported the pair as differing, which is the correct result, and the
step treated exit 1 as a defect. The step now asserts the difference, and fails if the pair
is reported equivalent.

`docs/independent-execution-guide.md` is the maintainer's launch instruction: artifact
locations, which environment to start, what each role receives, what must stay
inaccessible, and the exact host controls. It is in the frozen set.

Independent execution itself remains blocked on an agent host, and nothing here is AT-19
or AT-20 acceptance.

## What is still blocked

Network, connector and conversation-context isolation. The filesystem allowlist is real
and checked, but a filesystem check cannot rule out another channel, and no agent host
exists here to test against. Independent agent execution remains blocked on a host the
maintainer supplies; the handoff is generated by `acceptance/handoff.py` and documented in
`acceptance/README.md`.

Release signing and provenance remain blocked: no signing key, no `cosign`, and OIDC
tokens exist only inside a workflow run.
