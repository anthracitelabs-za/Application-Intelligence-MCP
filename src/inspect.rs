//! The `inspect` tool: retrieve records, relationships, evidence and the
//! catalogue projection (§10.1).

use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::model::{Record, RecordKind};
use crate::project::Project;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Record,
    Relationships,
    Evidence,
    List,
    Catalogue,
}

impl Action {
    pub fn parse(raw: &str) -> Result<Self> {
        Ok(match raw {
            "record" => Self::Record,
            "relationships" => Self::Relationships,
            "evidence" => Self::Evidence,
            "list" => Self::List,
            "catalogue" => Self::Catalogue,
            other => {
                return Err(Error::invalid(format!(
                    "unknown inspect action '{other}'; expected record, relationships, evidence, \
                     list or catalogue"
                )));
            }
        })
    }
}

pub fn run(project: &Project, action: Action, params: &Value) -> Result<Value> {
    match action {
        Action::Record => record(project, params),
        Action::Relationships => relationships(project, params),
        Action::Evidence => evidence(project, params),
        Action::List => list(project, params),
        Action::Catalogue => catalogue(project, params),
    }
}

fn require_id(params: &Value) -> Result<String> {
    params
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .ok_or_else(|| Error::invalid("'id' is required (a permanent record identifier)"))
}

fn record_view(record: &Record) -> Value {
    json!({
        "id": record.id,
        "kind": record.kind,
        "name": record.name,
        "status": record.status,
        "domain": record.domain,
        "body": crate::store::body_value(&record.body),
        "created_at": record.created_at,
        "updated_at": record.updated_at,
    })
}

fn record(project: &Project, params: &Value) -> Result<Value> {
    let id = require_id(params)?;
    let record = project.store.get(&id)?;
    let (outgoing, incoming) = project.store.relationships_of(&id)?;
    Ok(json!({
        "record": record_view(&record),
        "relationships": {
            "outgoing": outgoing,
            "incoming": incoming,
        }
    }))
}

fn relationships(project: &Project, params: &Value) -> Result<Value> {
    let id = require_id(params)?;
    // Validates existence and returns a clear not_found otherwise.
    let _ = project.store.get(&id)?;
    let (outgoing, incoming) = project.store.relationships_of(&id)?;
    Ok(json!({"id": id, "outgoing": outgoing, "incoming": incoming}))
}

fn evidence(project: &Project, params: &Value) -> Result<Value> {
    let id = require_id(params)?;
    let record = project.store.get(&id)?;
    let body = record
        .body
        .as_evidence()
        .ok_or_else(|| Error::invalid(format!("{id} is a {} record, not evidence", record.kind)))?;
    // Evidence attached to the referenced record, plus evidence reachable
    // through `supported_by`.
    let (outgoing, _) = project.store.relationships_of(&id)?;
    let supporting: Vec<Value> = outgoing
        .iter()
        .filter(|relationship| {
            relationship.relation_type == crate::model::RelationType::SupportedBy
        })
        .map(|relationship| json!({"id": relationship.target, "name": relationship.target_name}))
        .collect();
    Ok(json!({
        "id": record.id,
        "evidence": body,
        "supports": supporting,
    }))
}

fn list(project: &Project, params: &Value) -> Result<Value> {
    let kind = params
        .get("kind")
        .and_then(Value::as_str)
        .map(RecordKind::parse)
        .transpose()?;
    let status = params.get("status").and_then(Value::as_str);
    let domain = params.get("domain").and_then(Value::as_str);
    let offset = params.get("offset").and_then(Value::as_u64).unwrap_or(0) as usize;
    let limit = crate::search::clamp_limit(params.get("limit").and_then(Value::as_u64));
    let (rows, total) = project.store.list(kind, status, domain, offset, limit)?;
    Ok(json!({
        "total": total,
        "offset": offset,
        "limit": limit,
        "records": rows,
        "has_more": offset + rows.len() < total,
    }))
}

/// Hierarchical catalogue: entities grouped by type, then children by
/// `contains`. Produces the shape `MASTER.md` is rendered from.
fn catalogue(project: &Project, params: &Value) -> Result<Value> {
    let domain = params.get("domain").and_then(Value::as_str);
    let limit = crate::search::clamp_limit(params.get("limit").and_then(Value::as_u64));
    let (rows, total) = project
        .store
        .list(Some(RecordKind::Entity), None, domain, 0, limit)?;
    let mut roots = Vec::new();
    for row in &rows {
        let (outgoing, incoming) = project.store.relationships_of(&row.id)?;
        let foreign: Vec<&str> = incoming
            .iter()
            .filter(|relationship| {
                relationship.relation_type == crate::model::RelationType::Contains
            })
            .map(|relationship| relationship.source.as_str())
            .collect();
        roots.push(json!({
            "id": row.id,
            "name": row.name,
            "status": row.status,
            "domain": row.domain,
            "children": outgoing.iter()
                .filter(|relationship| relationship.relation_type == crate::model::RelationType::Contains)
                .map(|relationship| json!({"id": relationship.target, "name": relationship.target_name}))
                .collect::<Vec<_>>(),
            "contained_by": foreign,
        }));
    }
    Ok(json!({
        "total_entities": total,
        "returned": roots.len(),
        "entities": roots,
        "hint": "use inspect action=list with kind=entity and a larger limit, or search, to page the full catalogue",
    }))
}
