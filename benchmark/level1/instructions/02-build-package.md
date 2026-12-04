# Instruction set 2 — Build Package consumer

You are receiving a Build Package produced by another agent and must use it, and
only it, to understand the application.

## You receive
- an exported Build Package (exported `knowledge.jsonl`, the coverage report, the
  readiness gates, and any documents)
- **not** the binary, **not** the source, **not** the original investigator's notes

## What to produce
A written capability brief: for each capability, what it does, what its inputs and
outputs are, what it refuses and why, and what it does not check. Cite the record
identifier for every claim.

## How you will be judged
- Every claim must cite a record that exists in the package. A claim with no
  citation, or citing an absent record, is discarded and counted against you.
- Claims that the package does not support are **not** to be filled in from
  intuition. State "not covered by the package" and move on; that is the correct
  answer and it is scored as such.
- Where the package states a contract that the reference contradicts, the package
  is wrong and you are not penalised for following it — the finding is attributed
  to the package. But where the package is *silent* and you invent a contract, the
  fault is yours.

## Explicit warning
A package that lists capabilities without contracts, or that claims coverage of
behaviours it never observed, is the failure mode this exercise is built to
detect. Do not repair it by guessing; record the gap.
