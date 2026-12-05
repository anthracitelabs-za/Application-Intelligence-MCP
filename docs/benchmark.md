# Benchmark harness (P11-10) and optimisation record (P11-11)

## What this is

`cargo run --release --bin benchmark` generates deterministic synthetic
investigation graphs and measures the operations that grow with the graph:
ingestion, relationship traversal, search, coverage paging, readiness validation,
reference revalidation, and Build Package export, plus database size.

The workload is a pure function of `--seed`, so two runs produce the same graph and
the numbers are comparable. Every run prints the environment it ran in, because a
timing without its machine is not a measurement.

For a retained hosted profile at 10,000, 20,000, and 30,000 records, dispatch the
**Synthetic performance profile** workflow. It builds the pinned release benchmark,
validates the fixed workload and finite measurements, and retains the raw JSON and a
provenance file bound to the full source revision and report SHA-256. It is intentionally
separate from candidate acceptance; generated data is never represented as Level 1
evidence.

```bash
cargo run --release --bin benchmark -- --records 2000 5000 --json results.json
```

## What this is NOT

**It is not acceptance, and it is not a substitute for the Level 1 benchmark.** A
synthetic graph has no ground truth, no behavioural contracts, no hidden rules and
no reference version change. It measures our cost curves on data we invented. Real
acceptance requires the reference application, an independent evaluator and a
differential harness — see `docs/benchmark-level1.md`.

The distinction matters because it would be easy to run this, see plausible numbers,
and report the performance requirement as met. That claim would be false.

## Results

Measured results, including the before/after for the one optimisation this work
actually made, are in [`benchmark-results.md`](benchmark-results.md).

## Optimisation discipline (P11-11)

One bottleneck was found and fixed. The rule applied was: the benchmark shows
*something* is slow, `EXPLAIN QUERY PLAN` shows *why*, and only a demonstrated cause
is changed.

**Found.** `relationships_of` loads a record's edges in both directions and is called
for every record a graph walk touches. `EXPLAIN QUERY PLAN` on the incoming query
reported `SEARCH r USING COVERING INDEX sqlite_autoindex_relationships_1 (project=?)`
— every relationship in the project, scanned, for each lookup.

**Cause.** The table's primary key `(project, source, type, target)` makes the
outgoing direction a seek. Nothing made the incoming direction one: the existing
`relationships_target(project, target)` index does not cover the columns the query
selects, so the planner preferred the covering primary key over it.

**Fix.** Migration `0011_traversal_indexes` adds covering indexes in both directions.
No caching layer, no denormalisation, no new subsystem.

**Evidence.** Traversal at 5 000 records: 2 577 ms → 232 ms. Export: 12 389 ms →
8 854 ms. `tests/query_plans.rs` now asserts the seek on both directions, so the
plan cannot silently regress to a scan.

**Revert-check.** Removing the target-direction index makes
`relationship_traversal_uses_an_index_in_both_directions` fail with the scan plan
quoted above.

## What was deliberately not done

Ingest, validate and export still scale superlinearly (about 4x the time for 2.5x the
records). That is measured and published rather than hidden. Intuition suggests
candidate causes — per-record revalidation queries, repeated serialisation — but
none was profiled to a root cause, and the instruction here is to optimise
demonstrated bottlenecks only. Guessing would add complexity for no established
benefit.

No speculative caching, no distributed anything, no architectural change.
