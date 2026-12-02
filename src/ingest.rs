//! The `ingest` tool (P02-11, P03-03, P04-05, P06-02): records discoveries,
//! evidence, specifications, test results and upstream artifacts.

use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::integrations::{ImportReport, rea, unwind};
use crate::model::{Body, EntityBody, EvidenceBody, Record, RecordKind, RelationType};
use crate::project::{Project, Workspace};

/// Ingestion actions. Each is one documented upstream or canonical operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Entity,
    Claim,
    Evidence,
    Inventory,
    Gap,
    Requirement,
    Contract,
    Decision,
    Task,
    Test,
    Result,
    Relate,
    Status,
    Artifact,
    ImportReaBundle,
    ImportUnwindInventory,
    ImportSymbols,
    ImportArtifactInventory,
    RecordDocumentation,
}

impl Action {
    pub fn parse(raw: &str) -> Result<Self> {
        Ok(match raw {
            "entity" => Self::Entity,
            "claim" => Self::Claim,
            "evidence" => Self::Evidence,
            "inventory" => Self::Inventory,
            "gap" => Self::Gap,
            "requirement" => Self::Requirement,
            "contract" => Self::Contract,
            "decision" => Self::Decision,
            "task" => Self::Task,
            "test" => Self::Test,
            "result" => Self::Result,
            "relate" => Self::Relate,
            "status" => Self::Status,
            "artifact" => Self::Artifact,
            "import_rea_bundle" => Self::ImportReaBundle,
            "import_unwind_inventory" => Self::ImportUnwindInventory,
            "import_symbols" => Self::ImportSymbols,
            "import_artifact_inventory" => Self::ImportArtifactInventory,
            "record_documentation" => Self::RecordDocumentation,
            other => {
                return Err(Error::invalid(format!(
                    "unknown ingest action '{other}'; expected one of entity, claim, evidence, \
                     inventory, gap, requirement, contract, decision, task, test, result, relate, \
                     status, artifact, import_rea_bundle, import_unwind_inventory, import_symbols, \
                     import_artifact_inventory, record_documentation"
                )));
            }
        })
    }
}

/// Executes an ingest action. `params` is the action's structured payload.
pub fn run(
    project: &mut Project,
    workspace: &Workspace,
    action: Action,
    params: &Value,
) -> Result<Value> {
    match action {
        Action::Entity => ingest_entity(project, params),
        Action::Claim => ingest_body(project, params, BodyKind::Claim),
        Action::Evidence => ingest_body(project, params, BodyKind::Evidence),
        Action::Inventory => ingest_body(project, params, BodyKind::Inventory),
        Action::Gap => ingest_body(project, params, BodyKind::Gap),
        Action::Requirement => ingest_body(project, params, BodyKind::Requirement),
        Action::Contract => ingest_body(project, params, BodyKind::Contract),
        Action::Decision => ingest_body(project, params, BodyKind::Decision),
        Action::Task => ingest_body(project, params, BodyKind::Task),
        Action::Test => ingest_body(project, params, BodyKind::Test),
        Action::Result => ingest_body(project, params, BodyKind::Result),
        Action::Relate => relate(project, params),
        Action::Status => set_status(project, params),
        Action::Artifact => add_artifact(project, workspace, params),
        Action::ImportReaBundle => import_rea(project, workspace, params),
        Action::ImportUnwindInventory => import_unwind(project, workspace, params),
        Action::ImportSymbols => import_symbols(project, params),
        Action::ImportArtifactInventory => import_artifact_inventory(project, params),
        Action::RecordDocumentation => record_documentation(project, workspace, params),
    }
}

fn require_str(params: &Value, key: &str) -> Result<String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            Error::invalid(format!(
                "'{key}' is required and must be a non-empty string"
            ))
        })
}

fn optional_str(params: &Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn record_response(record: &Record, created: bool) -> Value {
    json!({
        "created": created,
        "record": {
            "id": record.id,
            "kind": record.kind,
            "name": record.name,
            "status": record.status,
            "domain": record.domain,
        }
    })
}

fn ingest_entity(project: &mut Project, params: &Value) -> Result<Value> {
    let body: EntityBody = serde_json::from_value(params.clone())
        .map_err(|e| Error::invalid(format!("invalid entity: {e}")))?;
    let name = require_str(params, "name")?;
    let status = optional_str(params, "status");
    let relationships = relationships_from(params)?;
    let (record, created) =
        project
            .store
            .ingest(Body::Entity(body), &name, status.as_deref(), &[])?;
    apply_relationships(&mut project.store, &record.id, &relationships)?;
    Ok(record_response(&record, created))
}

/// Reads the optional `relationships` array: `[{type, target}]`.
fn relationships_from(params: &Value) -> Result<Vec<(RelationType, String)>> {
    let Some(items) = params.get("relationships") else {
        return Ok(Vec::new());
    };
    let items = items
        .as_array()
        .ok_or_else(|| Error::invalid("'relationships' must be an array"))?;
    items
        .iter()
        .map(|item| {
            let relation_type = RelationType::parse(
                item.get("type")
                    .and_then(Value::as_str)
                    .ok_or_else(|| Error::invalid("relationship.type is required"))?,
            )?;
            let target = item
                .get("target")
                .and_then(Value::as_str)
                .ok_or_else(|| Error::invalid("relationship.target is required"))?
                .to_string();
            Ok((relation_type, target))
        })
        .collect()
}

fn apply_relationships(
    store: &mut crate::store::Store,
    source: &str,
    relationships: &[(RelationType, String)],
) -> Result<()> {
    for (relation_type, target) in relationships {
        store.relate(source, *relation_type, target)?;
    }
    Ok(())
}

enum BodyKind {
    Claim,
    Evidence,
    Inventory,
    Gap,
    Requirement,
    Contract,
    Decision,
    Task,
    Test,
    Result,
}

fn ingest_body(project: &mut Project, params: &Value, kind: BodyKind) -> Result<Value> {
    let name = require_str(params, "name")?;
    let status = optional_str(params, "status");
    let body: Body = match kind {
        BodyKind::Claim => {
            Body::Claim(serde_json::from_value(params.clone()).map_err(body_error("claim"))?)
        }
        BodyKind::Evidence => {
            Body::Evidence(serde_json::from_value(params.clone()).map_err(body_error("evidence"))?)
        }
        BodyKind::Inventory => Body::Inventory(
            serde_json::from_value(params.clone()).map_err(body_error("inventory"))?,
        ),
        BodyKind::Gap => {
            Body::Gap(serde_json::from_value(params.clone()).map_err(body_error("gap"))?)
        }
        BodyKind::Requirement => Body::Requirement(
            serde_json::from_value(params.clone()).map_err(body_error("requirement"))?,
        ),
        BodyKind::Contract => {
            Body::Contract(serde_json::from_value(params.clone()).map_err(body_error("contract"))?)
        }
        BodyKind::Decision => {
            Body::Decision(serde_json::from_value(params.clone()).map_err(body_error("decision"))?)
        }
        BodyKind::Task => {
            Body::Task(serde_json::from_value(params.clone()).map_err(body_error("task"))?)
        }
        BodyKind::Test => {
            Body::Test(serde_json::from_value(params.clone()).map_err(body_error("test"))?)
        }
        BodyKind::Result => {
            let result: crate::model::ResultBody =
                serde_json::from_value(params.clone()).map_err(body_error("result"))?;
            // A result carries its outcome as status so tests can gate on either.
            let status = Some(result.outcome.as_str().to_string());
            let body = Body::Result(result);
            let relationships = relationships_from(params)?;
            let (record, created) = project.store.ingest(body, &name, status.as_deref(), &[])?;
            apply_relationships(&mut project.store, &record.id, &relationships)?;
            return Ok(record_response(&record, created));
        }
    };
    let relationships = relationships_from(params)?;
    let (record, created) = project.store.ingest(body, &name, status.as_deref(), &[])?;
    apply_relationships(&mut project.store, &record.id, &relationships)?;
    Ok(record_response(&record, created))
}

fn body_error(kind: &'static str) -> impl Fn(serde_json::Error) -> Error {
    move |e| Error::invalid(format!("invalid {kind} record: {e}"))
}

fn relate(project: &mut Project, params: &Value) -> Result<Value> {
    let source = require_str(params, "source")?;
    let target = require_str(params, "target")?;
    let relation_type = RelationType::parse(&require_str(params, "type")?)?;
    let created = project.store.relate(&source, relation_type, &target)?;
    Ok(json!({
        "created": created,
        "relationship": {"source": source, "type": relation_type, "target": target}
    }))
}

fn set_status(project: &mut Project, params: &Value) -> Result<Value> {
    let id = require_str(params, "id")?;
    let status = require_str(params, "status")?;
    let record = project.store.set_status(&id, &status)?;
    Ok(record_response(&record, false))
}

fn add_artifact(project: &mut Project, workspace: &Workspace, params: &Value) -> Result<Value> {
    let path = workspace.confine(require_str(params, "path")?)?;
    if !path.is_file() {
        return Err(Error::invalid(format!(
            "artifact {} is not a readable file",
            path.display()
        )));
    }
    let original_name = optional_str(params, "name");
    let artifact = project
        .store
        .add_artifact(&path, original_name.as_deref())?;
    let mut response = artifact.public();
    // Register an evidence record for the artifact so hashes are queryable and
    // `validate` can confirm the bytes are still present.
    if let Some(object) = response.as_object_mut() {
        object.insert("evidence_hint".into(), json!(
            "use action=evidence with artifact_hash and source_locator to link observations to this artifact"
        ));
    }
    Ok(response)
}

fn import_rea(project: &mut Project, workspace: &Workspace, params: &Value) -> Result<Value> {
    let path = workspace.confine(require_str(params, "path")?)?;
    let (summary, report) = rea::import_bundle(&mut project.store, &path)?;
    project
        .store
        .set_meta("upstream.rea.last_import", &path.display().to_string())?;
    Ok(json!({"bundle": summary, "report": report}))
}

fn import_unwind(project: &mut Project, workspace: &Workspace, params: &Value) -> Result<Value> {
    let path = workspace.confine(require_str(params, "path")?)?;
    let (coverage, report) = unwind::import_manifest(&mut project.store, &path)?;
    project
        .store
        .set_meta("upstream.unwind.last_import", &path.display().to_string())?;
    Ok(json!({"unwind_candidates": coverage, "report": report}))
}

fn import_symbols(project: &mut Project, params: &Value) -> Result<Value> {
    let symbols = params
        .get("symbols")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::invalid("'symbols' must be an array of symbol objects"))?;
    let mut report = ImportReport::default();
    rea::record_symbols(&mut project.store, symbols, &mut report)?;
    Ok(json!({"report": report}))
}

fn import_artifact_inventory(project: &mut Project, params: &Value) -> Result<Value> {
    let nodes = params
        .get("nodes")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::invalid("'nodes' must be an array of artifact node objects"))?;
    let mut report = ImportReport::default();
    rea::import_artifact_inventory(&mut project.store, nodes, &mut report)?;
    Ok(json!({"report": report}))
}

/// Documentation research (Phase 04): records the source document as evidence
/// plus the capability claims derived from it, in one atomic operation.
fn record_documentation(
    project: &mut Project,
    workspace: &Workspace,
    params: &Value,
) -> Result<Value> {
    let url = require_str(params, "source_url")?;
    let title = require_str(params, "title")?;
    let reference_version = optional_str(params, "reference_version");
    let collection_method = require_str(params, "collection_method")?;
    let tool = optional_str(params, "tool");
    let tool_version = optional_str(params, "tool_version");
    let limitations: Vec<String> = params
        .get("limitations")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mut artifact_hash: Option<String> = None;
    if let Some(artifact_path) = optional_str(params, "artifact_path") {
        let path = workspace.confine(artifact_path)?;
        let artifact = project.store.add_artifact(&path, None)?;
        artifact_hash = Some(artifact.sha256);
    }
    let observation = params
        .get("summary")
        .and_then(Value::as_str)
        .unwrap_or(title.as_str())
        .to_string();
    let (evidence, created) = project.store.ingest(
        Body::Evidence(EvidenceBody {
            evidence_id: None,
            source: crate::model::EvidenceSource::Documentation,
            source_locator: url.clone(),
            artifact_hash: artifact_hash.clone(),
            reference_version,
            collection_method,
            tool,
            tool_version,
            observation,
            limitations,
            confidence: crate::model::Confidence::Observed,
            upstream_format: None,
            raw: params.get("raw").cloned(),
        }),
        &title,
        Some("recorded"),
        &[],
    )?;

    let capabilities = params
        .get("capabilities")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut linked = Vec::new();
    for capability in &capabilities {
        let Some(statement) = capability
            .as_str()
            .or_else(|| capability.get("statement").and_then(Value::as_str))
        else {
            continue;
        };
        let domain = capability
            .get("domain")
            .and_then(Value::as_str)
            .and_then(|code| serde_json::from_value(Value::String(code.to_string())).ok());
        let (claim, claim_created) = project.store.ingest(
            Body::Claim(crate::model::ClaimBody {
                statement: statement.to_string(),
                domain,
                subject_refs: vec![],
                falsified_by: Some(format!(
                    "runtime or binary investigation showing the behaviour documented at {url} is absent or different"
                )),
                contradicts: vec![],
            }),
            statement,
            Some("unreconciled"),
            &[],
        )?;
        project
            .store
            .relate(&claim.id, RelationType::SupportedBy, &evidence.id)?;
        linked.push(json!({
            "claim": claim.id,
            "created": claim_created,
        }));
    }
    Ok(json!({
        "evidence": {"id": evidence.id, "created": created},
        "artifact_hash": artifact_hash,
        "claims": linked,
    }))
}

/// Import provenance, surfaced by `project action=inspect`.
pub fn last_import(project: &Project) -> Result<Value> {
    Ok(json!({
        "rea": project.store.meta("upstream.rea.last_import")?,
        "unwind": project.store.meta("upstream.unwind.last_import")?,
    }))
}

/// Record kind produced by an ingest action, for tests and documentation.
pub fn kind_for(action: Action) -> Option<RecordKind> {
    Some(match action {
        Action::Entity => RecordKind::Entity,
        Action::Claim | Action::RecordDocumentation => RecordKind::Claim,
        Action::Evidence => RecordKind::Evidence,
        Action::Inventory => RecordKind::Inventory,
        Action::Gap => RecordKind::Gap,
        Action::Requirement => RecordKind::Requirement,
        Action::Contract => RecordKind::Contract,
        Action::Decision => RecordKind::Decision,
        Action::Task => RecordKind::Task,
        Action::Test => RecordKind::Test,
        Action::Result => RecordKind::Result,
        _ => return None,
    })
}

/// Convenience used by tests: ingest a well-formed evidence record.
#[cfg(test)]
pub fn test_evidence(observation: &str) -> Value {
    json!({
        "name": format!("evidence {observation}"),
        "source": "documentation",
        "source_locator": "https://example.test/manual",
        "collection_method": "manual review of official documentation",
        "observation": observation,
        "confidence": "observed",
    })
}

/// A test-only contract: the `Result` body needs its test to exist first.
#[cfg(test)]
pub fn test_result_params(test_id: &str) -> Value {
    json!({
        "name": "result",
        "test": test_id,
        "outcome": "passed",
        "observed": "executed",
        "executed_at": "2026-12-02T00:00:00Z",
    })
}
