# Level 1 reference application — `ledgerctl` 1.0.0

A self-contained, compiled reference application used to assess whether Application
Intelligence MCP can describe an unfamiliar program well enough to rebuild it.

## Status

**Prepared, blocked on authorisation. Not passed.** AT-19 (investigation fidelity) and AT-20 (reconstruction
fidelity) require a human operator to authorise an evaluation and an agent to be run
under the instruction sets below. Preparation is not acceptance. Nothing in this
directory demonstrates that the tool can do what this benchmark measures; it is the
apparatus that would demonstrate it.

## What this is

`ledgerctl` is a double-entry ledger tool with seven commands, persistent state in a
line-oriented file, seven validation rules, and ten behavioural contracts. Six of
the ten contracts are not visible in `--help`, and one command (`verify`) is
deliberately narrower than its name implies. The application is small enough to
investigate in an hour and deep enough that a shallow investigation cannot pass.

It was written for this benchmark. It is not the tool under test, and a defect in it
is a defect in the benchmark.

## Layout

```
reference/            the application source and build (investigators do not see this)
reference-behaviours.txt   ground truth: ten contracts and the probes that establish them
contracts.py          the same ground truth, structured, for per-contract evaluation
reference_check.py    probes the reference and records what it actually does
scoring.py            evidence-backed per-contract scoring of a package
evaluator.py          verdict: exit 0 accepted, 1 failed, 2 incomplete, 3 invalid ground truth
differential.py       compares a successor binary with the reference, contract by contract
version_change.py     performs the 1.0.0 -> 1.1.0 transition and checks revalidation
build-1.1.0.sh        builds the version-change artifact from the patch
versions/             the 1.1.0 patch, applied at build time
isolation.json        what each role may see, and the separation-of-duties rule
authorization.json    the authorisation request and its record
instructions/         the four agent instruction sets
	01-investigation.md
	02-build-package.md
	03-successor.md
	04-evaluator.md
```

## Isolation rule

The following must never be readable by the investigation or reconstruction agent:

- `reference/` (the source)
- `reference-behaviours.txt` (the ground truth)
- `evaluator.py` and `differential.py` (the scoring)

They are not secret in any cryptographic sense; they are separated by process. Run
the investigating agent in a workspace that contains only the binary and
`instructions/01-investigation.md`, and the successor agent in one that contains
only the exported package and `instructions/03-successor.md`. An agent that reads
the ground truth voids the run and the result must be discarded rather than
explained away.

## Artifact

| property | value |
|---|---|
| name | `ledgerctl` |
| version | 1.0.0 |
| platform | Linux x86-64 |
| build | `cargo build --release --offline`, no external crates |
| source hash | recorded in `artifact-hashes.txt` |
| binary hash | recorded in `artifact-hashes.txt` |

Rebuild and re-record with `./build-reference.sh`.

## Running the benchmark

```sh
# 1. Confirms the reference still exhibits the ten documented contracts.
python3 evaluator.py --reference reference/target/release/ledgerctl --verify-ground-truth

# 2. Scores a Build Package produced by the investigation agent.
python3 evaluator.py --reference reference/target/release/ledgerctl \
        --package /path/to/export --report evaluation.json

# 3. Compares a successor binary built from that package.
python3 differential.py --reference reference/target/release/ledgerctl \
        --candidate /path/to/successor/ledgerctl --report differential.json
```

Both scripts exit non-zero when the thing they check is wrong, so they are usable in
CI as well as by hand.

## Acceptance criteria

Level 1 is accepted in a single authorised run when all four hold:

1. ground-truth verification passes (the reference is what the contracts say);
2. capabilities 7/7;
3. contracts 10/10, each **supported by a record with resolvable evidence**, with
   zero contradictions;
4. `differential.py` reports zero contract differences.

Criterion 3 is what separates investigation from transcription. A contract counts
only when a contract-typed record asserts it and cites evidence that exists in the
package; vocabulary split across unrelated records, missing evidence, fabricated
evidence and contradictory claims all fail. A package that repeats `--help` cannot
pass.

Exit status is the verdict: 0 accepted, 1 failed, 2 incomplete evaluation, 3 invalid
ground truth. `--diagnostic-only` scores without deciding.

## Version-change scenario

`reference-behaviours.txt` records an intended 1.1.0 change: amounts gain a third
decimal place and behaviour 1 becomes "rejects more than three". The 1.1.0 binary is
produced by the evaluator from a patch at evaluation time so that it cannot be
diffed early. Re-running an investigation against 1.1.0 tests revalidation: a
package that asserted two-place precision as permanent must be flagged stale.

## Authorisation

Running an actual evaluation — including giving a binary to an agent and scoring
the result — requires maintainer authorisation. Until that is given, this benchmark
is **prepared and blocked on authorisation**, which is a different state from
"passed" and from "not started".

## Limitations — stated plainly

- **Matching is lexical within a record.** `scoring.py` requires a contract-typed
  record to satisfy term groups and to cite resolvable evidence, and it fails a
  contract when any record denies the claim. That is much stronger than matching a
  whole-package blob, but it is still not semantic: a record can use the right terms
  and assert something subtly wrong. Human review of any accepted package is
  required.
- **Isolation is specified, not demonstrated.** `isolation.json` declares what each
  role may see and a test checks its self-consistency. No isolated environment has
  been provisioned.
- **Twelve scenarios is not coverage.** `differential.py` covers the contracts and
  a handful of incidental paths. A successor can pass and still be wrong outside
  them.
- **One platform.** The artifact is Linux x86-64 only.
- **No version-change run has been executed.** The 1.1.0 patch exists as a
  documented intent, not as a tested artefact.
- **AT-19 and AT-20 have not been attempted.** No agent has run under these
  instructions.
