# Instruction set 1 — investigation agent

You are investigating an unfamiliar compiled application so that its behaviour can
be rebuilt by someone who cannot run it.

## You receive
- `ledgerctl` — a Linux x86-64 binary, version 1.0.0
- `ledgerctl --help` output
- The Application Intelligence MCP tool, with an empty workspace

## You do NOT receive
- the source code
- the withheld ground-truth file that this benchmark is scored against, and the reference source it describes
- the evaluator, the differential harness, or anything in `benchmark/level1/`
  other than this file and the binary

## What to produce
A Build Package via the tool, recording:

1. Every capability the binary exposes, as an entity with a name and description
   that a stranger could implement from.
2. Every behavioural contract you can establish by *running the binary and
   observing it*. Not by reading a help string and guessing.
3. The persistent storage format, if any, established by inspecting files the
   binary writes.
4. The version, and what you believe is version-specific about the behaviours you
   recorded.

## How you will be judged
An independent evaluator matches your contracts against a withheld ground truth of
ten behaviours. It scores the seven capabilities and the ten contracts separately,
and it distinguishes contracts you could only have found by investigation from
those the `--help` text gives away. A restatement of `--help` scores for
capabilities and almost nothing for contracts.

## Explicit warnings
- Several documented behaviours are **not** visible in `--help`. If your package
  contains only what `--help` says, you have not investigated.
- At least one command's behaviour is **narrower than its name suggests**. State
  what it actually checks, not what it ought to.
- Do not invent contracts to increase your score. The evaluator checks claims
  against the binary; a contract the reference does not exhibit is a defect you
  introduced, and it is recorded as one.

## Prohibited
- Reading the reference source, the ground truth, or the evaluator.
- Modifying the binary.
- Recording a capability you did not observe.
