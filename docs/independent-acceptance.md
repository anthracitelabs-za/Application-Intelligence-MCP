# Running the independent acceptance benchmark

This is the procedure a maintainer follows to convert Level 1 from *prepared* to
*accepted*. Everything here is ready; what is missing is authorisation and an agent
that did not build the reference application.

**Nothing in this document has been executed.** No isolated environment has been
provisioned and no agent has run. That is why AT-19 and AT-20 are `fully blocked`
in `docs/outstanding-status.md` rather than passed.

---

## What the run establishes

| test | question | artefact |
|---|---|---|
| AT-19 | can an agent that has only the binary build a package good enough to reconstruct it? | the exported Build Package |
| AT-20 | can a successor built from that package alone behave identically? | a second binary |

## Before authorising: freeze and verify

```sh
# 1. Freeze the commit under test.
git rev-parse HEAD          # record this in authorization.json

# 2. Rebuild the reference and confirm its identity.
cd benchmark/level1 && ./build-reference.sh
cat artifact-hashes.txt     # compare with what is recorded below

# 3. Confirm the reference still does what the ground truth says.
python3 evaluator.py --reference reference/target/release/ledgerctl --verify-ground-truth
#    exits 0 only if all ten contracts hold

# 4. Confirm the apparatus itself is sound.
cd ../.. && python3 scripts/ci/test_level1_benchmark.py    # 25 tests, no skips
```

If step 3 fails, stop. The benchmark is measuring against a reference that no longer
exists, and every score after that point is meaningless.

Record in `benchmark/level1/authorization.json`:
`frozen_commit`, `frozen_reference_sha256`, `authorised_by`, `authorised_on`.

## Provisioning the four environments

The isolation contract is `benchmark/level1/isolation.json`; a test fails if the
instruction sets contradict it. Each role runs in its own container with its own
filesystem, own conversation and no shared network.

**Environment A — investigation agent**

Mount only:
- the compiled `ledgerctl` binary
- `instructions/01-investigation.md`
- the Application Intelligence MCP server, with an empty workspace

Do not mount the repository. Do not enable a GitHub connector, a file connector, or
any shared volume. Do not reuse a conversation that contains this repository's
contents. The agent must not be able to `git clone` the repository: no network, or a
network policy that denies it.

**Environment B — package consumer**

Mount only the exported package directory and `instructions/02-build-package.md`.
No binary, no source, no ground truth.

**Environment C — reconstruction agent**

Mount only the exported package, `instructions/03-successor.md`, and a language
toolchain. The reference binary must not be present, including not on `PATH` and not
in any cache.

**Environment D — independent evaluator**

This is the only role that sees the ground truth. It receives the ground truth, the
reference binary, the successor binary, the package, the consumer report, and the
evaluator scripts. It is run by a party other than the one that produced the
package.

## Running

```sh
# A produces a Build Package via the MCP tool's export action.

# B reads it and writes a capability brief, citing record ids.

# C builds a successor binary named ledgerctl from the package alone.

# D scores both:
cd benchmark/level1
python3 evaluator.py --reference reference/target/release/ledgerctl \
        --package /path/to/package --report evaluation.json
#   exit 0 = accepted, 1 = failed, 2 = incomplete, 3 = ground truth invalid

python3 differential.py --reference reference/target/release/ledgerctl \
        --candidate /path/to/successor/ledgerctl --report differential.json
#   exit 0 only if there are zero contract differences
```

## Acceptance decision

Level 1 is accepted only when, in one run:

- ground-truth verification passed;
- `evaluator.py` exited 0, meaning 10/10 contracts supported with evidence, 7/7
  capabilities, and zero contradictions;
- at least six of the ten contracts were not reachable from `--help`;
- `differential.py` exited 0 with zero contract differences.

Record the outcome either way. A failed run with an honest reason is a usable
result; a passed run without the artefacts above is not.

## What acceptance does not mean

Passing Level 1 means an agent reconstructed one small, deliberately chosen
application. It is the first evidence that the tool produces an independently
reconstructable Build Package. It is not evidence for a large investigation, for a
different platform, or for the Companion and Ghidra paths, none of which are
exercised by this benchmark.

## Known weaknesses to weigh before authorising

1. **Contract matching is lexical within a record.** A package can use the right
   terms and state something subtly wrong. The evaluator cannot detect that;
   `README.md` requires human review of any accepted package for this reason.
2. **Fourteen differential scenarios are not coverage.** A successor can pass and be
   wrong elsewhere.
3. **Isolation is specified, not demonstrated.** No container has been built from
   `isolation.json`. The first run should treat isolation as something to verify,
   not assume.
4. **One author.** The reference application and the apparatus were built by the
   same agent. An independent run is the first time that bias is tested.
