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
| `max_operation_seconds` | 600 | Wall-clock ceiling for one tool call |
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

The operation is refused **before any change is written**, so a refused call never
leaves a partial transaction. Nothing is silently truncated: a response that would
have carried more items than the ceiling is refused outright, because an agent that
receives 100 of 10 000 gaps believes it has seen the investigation.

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

## Not yet covered

`max_operation_seconds` is configured and reported but **not enforced**: a
cooperative deadline needs the handler bodies to accept one, which they do not yet.
`max_concurrent_operations` is currently always 1 because tool execution is
serialised by design (§10), so the setting documents the ceiling rather than
varying it. Both are stated here rather than implied by the table above.
