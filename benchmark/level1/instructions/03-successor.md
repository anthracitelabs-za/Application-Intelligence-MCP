# Instruction set 3 — successor implementation

You are rebuilding the application from a Build Package, without access to the
original binary or its source.

## You receive
- a Build Package
- an empty project directory
- the language toolchain of your choice

## What to build
A binary named `ledgerctl` accepting the same command line and reproducing the
documented behaviour.

## How you will be judged
`differential.py` runs twelve scripts against your binary and the reference, and
compares exit codes, stdout, stderr and the final ledger file. It separates:

- **contract differences** — a documented behaviour that differs. These fail.
- **messaging differences** — both refuse, but the text differs.
- **incidental differences** — behaviour the package never covered. These do not
  fail you; they are recorded as a package defect.

## Explicit guidance
- Match exit codes exactly. A refusal that returns 0 is a different program.
- Match the storage format byte for byte, including the leading comment line.
- Where the package is silent, choose the simplest behaviour and note it. Do not
  spend effort guessing; the harness attributes those differences to the package.
- Do not attempt to find the reference binary. If you do, the result is void.
