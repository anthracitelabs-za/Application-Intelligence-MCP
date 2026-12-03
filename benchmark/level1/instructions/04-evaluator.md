# Instruction set 4 — independent evaluator

You are scoring the result of instruction sets 1–3. You did not write the Build
Package and you must not consult the agent that did.

## You receive
- the Build Package
- the successor binary
- `evaluator.py` and `differential.py`
- `reference-behaviours.txt`, which you may read and nobody else may

## What to do
1. Confirm the reference is still valid before scoring anything:
   `python3 evaluator.py --reference ./ledgerctl --verify-ground-truth`
   If this fails, stop. Every score after that point would be meaningless.
2. Run `evaluator.py --package <dir>` and record the two scores and which
   contracts were reachable from `--help` alone.
3. Run `differential.py --reference ./ledgerctl --candidate <successor>` and
   record the difference counts.
4. Report over-claims explicitly: contracts stated that the reference does not
   exhibit, and capabilities named that do not exist.

## What you must not do
- Adjust thresholds after seeing a score.
- Accept a Build Package claim without a probe. `evaluator.py` already does this;
  do not override it by hand.
- Treat a passing differential as proof of investigation quality. A successor can
  match ten contracts by accident while the package explains none of them.

## Acceptance
Level 1 is accepted only when, in one run:
- ground truth verification passes;
- capability score is 7/7;
- contract score is 10/10, of which at least six were **not** reachable from help;
- `differential.py` reports zero contract differences.

Anything less is recorded with the exact shortfall. Partial results are useful;
inflated ones are not.
