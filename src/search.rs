//! The `search` tool: bounded full-text and identifier retrieval over the
//! project's intelligence.

use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::model::RecordKind;
use crate::project::Project;

/// Default and maximum page sizes keep agent context bounded (§18).
pub const DEFAULT_LIMIT: usize = 20;
pub const MAX_LIMIT: usize = 100;

pub fn run(project: &Project, params: &Value) -> Result<Value> {
    let query = params
        .get("query")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|q| !q.is_empty())
        .ok_or_else(|| Error::invalid("'query' is required"))?;
    let kind = params
        .get("kind")
        .and_then(Value::as_str)
        .map(RecordKind::parse)
        .transpose()?;
    let limit = clamp_limit(params.get("limit").and_then(Value::as_u64));
    let hits = project.store.search(query, kind, limit)?;
    let results: Vec<Value> = hits
        .iter()
        .map(|hit| {
            json!({
                "id": hit.id,
                "kind": hit.kind,
                "name": hit.name,
                "status": hit.status,
                "matched": hit.matched,
                "snippet": hit.snippet,
            })
        })
        .collect();
    Ok(json!({
        "query": query,
        "count": results.len(),
        "limit": limit,
        "results": results,
        "hint": "use inspect action=record with an id to retrieve the full record and its relationships",
    }))
}

pub fn clamp_limit(requested: Option<u64>) -> usize {
    requested
        .map(|value| value.clamp(1, MAX_LIMIT as u64) as usize)
        .unwrap_or(DEFAULT_LIMIT)
}
