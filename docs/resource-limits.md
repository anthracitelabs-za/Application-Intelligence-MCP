# Resource limits (P11-05)

Every budget below is configurable through the `AI_MCP_LIMITS` environment variable,
a JSON object. Any field may be omitted; omitted fields use the documented default.
An unknown key or malformed value is a **startup error**, not a silent fall back to
defaults — a budget that failed to parse is the same as no budget at all.

The purpose of a limit is to turn an unbounded resource into a bounded, reported one.
None of these exists to declare an investigation "too big".

## Defaults

| Setting | Default | What it bounds |
|---|---:|---|
| `max_payload_bytes` | 8 MiB | One tool call's serialised arguments |
| `max_artifact_bytes` | 64 MiB | One evidence artifact on disk |
| `max_total_artifact_bytes` | 1 GiB | All artifacts in one project |
| `max_batch_records` | 5 000 | Records one `ingest` call may create |
| `max_batch_relationships` | 50 000 | Relationships one `ingest` call may create |
| `max_query_results` | 100 000 | Entries in one unpaged response |
| `max_extraction_bytes` | 512 MiB | Bytes one archive extraction may write |
| `max_export_bytes` | 2 GiB | Size of one exported package |
| `max_operation_seconds` | 600 | Cooperative time budget for one tool call |
| `max_concurrent_operations` | 1 | Concurrent tool calls |

## Setting them

```bash
AI_MCP_LIMITS='{"max_payload_bytes": 33554432, "max_query_results": 500000}' \
  application-intelligence-mcp --workspace /path/to/workspace
```

A large investigation is run by declaring the budget it needs, not by removing the
limits.

## What happens when a limit is hit

The call fails with the MCP error code `limit_exceeded` and structured detail:

```json
{
  "code": "limit_exceeded",
  "detail": {
    "limit_name": "max_query_results",
    "limit_value": 10,
    "observed": 16
  }
}
```

Payload limits reject before dispatch. Response limits apply even after successful
work; an oversized response does not mean that a transaction was rolled back.
No oversized response is silently truncated. Inspect durable state before retrying
a completed mutation whose response was refused.

## Paging is not truncation

`search`, `inspect action=list`, `inspect action=catalogue` and `gaps` return a
declared page and report `limit` and `has_more`. They stay well under
`max_query_results` by design, and a small page is not a refused call. The limit
applies to the collections that are *not* paged: `validate`'s gate failures and
coverage rows.

## Found while implementing this

Writing the enforcements exposed an unrelated defect: entity identity ignored the
name entirely when no description was supplied, so `Compress PDF` and `Split PDF`
deduplicated into one record. That silently discards investigation scope and makes
every measurement over the graph wrong. Identity now falls back to the name when
there is no description, and AT-04 still holds because a rename carries its
substance in the description. See
`two_differently_named_capabilities_are_not_the_same_capability`.

## The operation deadline

The deadline is cooperative, not a hard wall-clock guarantee. Before requested
work starts, an explicit pre-work checkpoint can establish that nothing was
committed. Later checkpoints cannot establish rollback from their names.
Selected SQLite connections have a watchdog requesting interruption at expiry;
an interrupt request alone proves neither cancellation nor rollback.

| Field | Meaning |
|---|---|
| `operation_outcome` | completed, stopped_at_checkpoint, or error |
| `commit_outcome` | not_started at an explicit pre-work refusal, otherwise unknown when not proven |
| `cancelled` | true for pre-work refusal, false for completion, null if unknown |
| `rolled_back` | false for pre-work refusal, null when unproven |
| `committed_nothing` | true for pre-work refusal, null when unproven |
| `aborted_at` | observed deadline event, not proof of rollback |
| `interrupt_requested` | whether the SQLite watchdog requested interruption |

Late successful handlers return their real result with deadline diagnostics, subject
to the same response limits. Unknown deadline-error outcomes prevent further calls
on that session; reconnect and inspect durable state before retrying.

Hard cancellation of filesystem operations, complete mutation/publication tracking,
compound-operation rollback, and cumulative resource enforcement remain outstanding.
The watchdog cannot guarantee that every SQL statement will be interrupted.

### Covered by tests

`a_deadline_checkpoint_aborts_before_the_write_commits` (and the write is confirmed
absent), `a_deadline_abort_reports_where_it_stopped`,
`a_generous_deadline_does_not_abort_a_normal_call`,
`committed_data_survives_a_later_abort`. The first fails if the checkpoint is
removed from the ingest path, which was verified by removing it.

`max_concurrent_operations` is currently always 1 because tool execution is
serialised by design (§10), so the setting documents the ceiling rather than
varying it. Raising it would require the concurrency work §10 rules out, and no
measurement has yet justified that.
