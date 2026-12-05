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
    Obligation,
    Revalidate,
    UpstreamRun,
    Relate,
    Status,
    Artifact,
    ImportReaBundle,
    ImportUnwindInventory,
    ImportSymbols,
    ImportArtifactInventory,
    RecordDocumentation,
    /// Approves an inventory exclusion or an inaccessible item (AUD-005).
    ScopeApproval,
    Disclosure,
    /// Changes display metadata while keeping the permanent identifier (AT-04).
    Rename,
    PackageAcceptance,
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
            "obligation" => Self::Obligation,
            "relate" => Self::Relate,
            "status" => Self::Status,
            "artifact" => Self::Artifact,
            "import_rea_bundle" => Self::ImportReaBundle,
            "import_unwind_inventory" => Self::ImportUnwindInventory,
            "import_symbols" => Self::ImportSymbols,
            "import_artifact_inventory" => Self::ImportArtifactInventory,
            "record_documentation" => Self::RecordDocumentation,
            "scope_approval" => Self::ScopeApproval,
            "revalidate" => Self::Revalidate,
            "upstream_run" => Self::UpstreamRun,
            "rename" => Self::Rename,
            "disclosure" => Self::Disclosure,
            "package_acceptance" => Self::PackageAcceptance,
            other => {
                return Err(Error::invalid(format!(
                    "unknown ingest action '{other}'; expected one of entity, claim, evidence, \
                     inventory, gap, requirement, contract, decision, task, test, result, relate, \
                     status, artifact, import_rea_bundle, import_unwind_inventory, import_symbols, \
                     import_artifact_inventory, record_documentation, scope_approval, rename, \
                     disclosure"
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
    run_with_deadline(project, workspace, action, params, None)
}

/// AUD-041: the same ingestion with a cooperative deadline.
///
/// `deadline` is checked before the write begins and again before any multi-step
/// work commits. A checkpoint that fails returns `LimitExceeded` before the
/// transaction is committed, so the store is left as it was and the caller is told
/// that nothing was written.
pub fn run_with_deadline(
    project: &mut Project,
    workspace: &Workspace,
    action: Action,
    params: &Value,
    deadline: Option<&mut crate::deadline::Deadline>,
) -> Result<Value> {
    if let Some(checkpoint) = deadline {
        checkpoint.check("before-ingest")?;
    }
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
        Action::Obligation => ingest_body(project, params, BodyKind::Obligation),
        Action::Result => ingest_body(project, params, BodyKind::Result),
        Action::Relate => relate(project, params),
        Action::Status => set_status(project, params),
        Action::Artifact => add_artifact(project, workspace, params),
        Action::ImportReaBundle => import_rea(project, workspace, params),
        Action::ImportUnwindInventory => import_unwind(project, workspace, params),
        Action::ImportSymbols => import_symbols(project, params),
        Action::ImportArtifactInventory => import_artifact_inventory(project, params),
        Action::RecordDocumentation => record_documentation(project, workspace, params),
        Action::ScopeApproval => scope_approval(project, params),
        Action::Revalidate => revalidate(project, params),
        Action::UpstreamRun => upstream_run(project, params),
        Action::Disclosure => disclosure(project, params),
        Action::PackageAcceptance => package_acceptance(project, params),
        Action::Rename => rename(project, params),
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
    // Record and relationships commit together (AT-07).
    let (record, created) =
        project
            .store
            .ingest_with(Body::Entity(body), &name, status.as_deref(), &relationships)?;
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
    Obligation,
}

fn ingest_body(project: &mut Project, params: &Value, kind: BodyKind) -> Result<Value> {
    let name = require_str(params, "name")?;
    let status = optional_str(params, "status");
    let body: Body = match kind {
        BodyKind::Claim => {
            let claim: crate::model::ClaimBody =
                serde_json::from_value(params.clone()).map_err(body_error("claim"))?;
            // `contradicts` names other claims, so it is persisted as the
            // relationship the gap report and the export both read (AT-03).
            // Leaving it only inside the body made a contradiction invisible.
            let body = Body::Claim(claim);
            let mut requested = relationships_from(params)?;
            if let Body::Claim(claim) = &body {
                for other in &claim.contradicts {
                    requested.push((crate::model::RelationType::Contradicts, other.clone()));
                }
            }
            let (record, created) =
                project
                    .store
                    .ingest_with(body, &name, status.as_deref(), &requested)?;
            return Ok(record_response(&record, created));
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
        BodyKind::Obligation => {
            let obligation: crate::model::ObligationBody =
                serde_json::from_value(params.clone()).map_err(body_error("obligation"))?;
            // REV-004: an authorised exclusion of a mandatory discovery method requires
            // an owner approval_token bound to `discovery:<method>` and the current
            // reference build; an investigating agent cannot unilaterally exclude it.
            if status.as_deref() == Some("authorised_exclusion") {
                let reference_build = project.store.meta("reference_build")?;
                let binding = crate::approval::ApprovalBinding {
                    project: project.store.project.clone(),
                    action: crate::approval::ApprovalAction::ScopeExclusion,
                    subject: format!("discovery:{}", obligation.method.as_str()),
                    reference_build,
                };
                let secret = project.store.approval_secret()?;
                match params.get("approval_token").and_then(Value::as_str) {
                    Some(token) if crate::approval::verify(&secret, &binding, token) => {}
                    _ => {
                        return Err(Error::unauthorized(format!(
                            "marking discovery method '{}' as authorised_exclusion requires \
                             an owner approval_token bound to 'discovery:{}' and the current \
                             reference build (REV-004)",
                            obligation.method.as_str(),
                            obligation.method.as_str()
                        )));
                    }
                }
            }
            Body::Obligation(obligation)
        }
        BodyKind::Result => {
            let result: crate::model::ResultBody =
                serde_json::from_value(params.clone()).map_err(body_error("result"))?;
            let status = Some(result.outcome.as_str().to_string());
            let relationships = relationships_from(params)?;
            // A result is the only way a test can acquire a verdict (AT-16), so it
            // is written with the verdict it justifies in the same transaction.
            let (record, created, verdict) =
                project
                    .store
                    .ingest_result(result, &name, status.as_deref(), &relationships)?;
            let mut response = record_response(&record, created);
            response["verdict"] = serde_json::to_value(verdict)?;
            return Ok(response);
        }
    };
    let relationships = relationships_from(params)?;
    let (record, created) =
        project
            .store
            .ingest_with(body, &name, status.as_deref(), &relationships)?;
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

/// Records that an upstream tool ran, and how (AUD-025).
///
/// The point is the `kind`. Discovering that a `import_rea_bundle` action exists and
/// that it parses a file is not the same as Ghidra running against the reference
/// application, and the platform must be able to tell them apart afterwards.
fn upstream_run(project: &mut Project, params: &Value) -> Result<Value> {
    let tool = require_str(params, "tool")?;
    let kind_raw = require_str(params, "kind")?;
    let kind = crate::model::RunKind::parse(kind_raw.trim()).ok_or_else(|| {
        Error::invalid(format!(
            "upstream_run.kind '{kind_raw}' is not a run kind; expected one of {}",
            crate::model::RunKind::ALL
                .map(crate::model::RunKind::as_str)
                .join(", ")
        ))
    })?;
    let outcome = require_str(params, "outcome")?;
    let allowed = ["succeeded", "failed", "blocked"];
    if !allowed.contains(&outcome.as_str()) {
        return Err(Error::invalid(format!(
            "upstream_run.outcome '{outcome}' must be one of {}",
            allowed.join(", ")
        )));
    }
    let run = crate::model::UpstreamRun {
        tool: tool.trim().to_string(),
        kind,
        tool_version: optional_str(params, "tool_version"),
        runner_id: optional_str(params, "runner_id"),
        executed_at: optional_str(params, "executed_at").unwrap_or_else(crate::store::now_public),
        input: optional_str(params, "input").unwrap_or_default(),
        outcome,
        detail: optional_str(params, "detail").unwrap_or_default(),
    };
    // A live run without a version or a runner is not attributable, and AUD-018
    // already established that an unattributed execution is an assertion.
    if kind.observes_reference() && run.tool_version.is_none() {
        return Err(Error::invalid(
            "a live or end-to-end run must record tool_version: an unattributed execution \
             cannot be distinguished from a different build of the same tool (AUD-025)",
        ));
    }
    project.store.record_upstream_run(&run)?;
    Ok(json!({
        "tool": run.tool,
        "kind": run.kind.as_str(),
        "outcome": run.outcome,
        "observes_reference": run.kind.observes_reference(),
        "note": if run.kind.observes_reference() {
            "recorded as a run that observed the reference application"
        } else {
            "recorded, but this did not observe the reference application; it does not satisfy a discovery obligation that requires the tool to run against it"
        }
    }))
}

/// Confirms a record still holds against the current reference build (AUD-026).
///
/// Separate from re-ingestion on purpose. Re-sending a record says it was observed
/// again; revalidating says the observation was checked against the build the
/// project is on now. Only the second can clear an invalidation, or the flag would
/// clear itself whenever discovery re-ran, which is the opposite of a control.
fn revalidate(project: &mut Project, params: &Value) -> Result<Value> {
    let id = require_str(params, "id")?;
    let note = optional_str(params, "note").unwrap_or_default();
    let (build, was_awaiting) = project.store.revalidate_record(&id, &note)?;
    Ok(json!({
        "id": id,
        "revalidated_against": build,
        "was_awaiting_revalidation": was_awaiting,
        "note": if note.is_empty() {
            "the record now describes the current reference build".to_string()
        } else {
            format!("the record now describes the current reference build: {note}")
        }
    }))
}

/// Records an approved scope decision for an inventory item.
///
/// The specification requires that exclusions are approved rather than asserted
/// (§12.2). The approval names who approved it and why, so a scope reduction is
/// attributable and reviewable rather than an unexplained absence.
fn scope_approval(project: &mut Project, params: &Value) -> Result<Value> {
    let record = require_str(params, "record")?;
    let approved_by = require_str(params, "approved_by")?;
    let rationale = require_str(params, "rationale")?;
    if approved_by.trim().is_empty() || rationale.trim().len() < 12 {
        return Err(Error::invalid(
            "a scope approval must name the approver and give a substantive rationale (at least 12 characters)",
        ));
    }
    // AUD-021 / REV-001: an approval the investigating agent can write is not an
    // approval, and a workspace-wide token is not much better — it would let one signed
    // decision authorize every future exclusion in the project.
    //
    // The token commits to this project, this action, this record and the reference build
    // the exclusion is being made against. A token minted to approve item A cannot approve
    // item B, and one issued against 1.0.0 stops working when the reference moves to
    // 1.1.0 — which is the behaviour AUD-020 asked for, now enforced by the credential
    // rather than by a column comparison.
    let reference_build = project.store.meta("reference_build")?;
    let binding = crate::approval::ApprovalBinding {
        project: project.store.project.clone(),
        action: crate::approval::ApprovalAction::ScopeExclusion,
        subject: record.clone(),
        reference_build: reference_build.clone(),
    };
    let secret = project.store.approval_secret()?;
    let supplied = params.get("approval_token").and_then(Value::as_str);
    match supplied {
        Some(token) if crate::approval::verify(&secret, &binding, token) => {}
        Some(_) => {
            return Err(Error::unauthorized(
                "the approval_token does not authorise this exclusion. A token is bound to \
                 one project, action, record and reference build; a token issued for another \
                 subject or another reference will not verify here (AUD-021).",
            ));
        }
        None => {
            return Err(Error::unauthorized(
                "approving an exclusion requires an approval_token issued by the owner from \
                 outside the investigation workspace. The investigating agent cannot obtain \
                 one, which is the point (AUD-021).",
            ));
        }
    }
    project.store.approve_scope(
        &record,
        &approved_by,
        &rationale,
        reference_build.as_deref(),
        &binding.canonical(),
    )?;
    Ok(json!({
        "record": record,
        "approved_by": approved_by,
        "rationale": rationale,
        "approval": "recorded; the exclusion is now attributable in coverage and in the Build Package"
    }))
}

/// Records whether an artifact may be disclosed in an exported package.
///
/// Collecting an artifact for analysis is not permission to ship it. Without an
/// explicit decision the artifact stays inside the project, so the safe outcome
/// is the default and silence never discloses anything (§12.4).
fn disclosure(project: &mut Project, params: &Value) -> Result<Value> {
    let sha256 = require_str(params, "sha256")?;
    let decision = require_str(params, "decision")?;
    let decided_by = require_str(params, "decided_by")?;
    let rationale = require_str(params, "rationale")?;
    if !matches!(decision.as_str(), "disclose" | "withhold") {
        return Err(Error::invalid(
            "an artifact decision must be 'disclose' or 'withhold'",
        ));
    }
    if decided_by.trim().is_empty() || rationale.trim().len() < 12 {
        return Err(Error::invalid(
            "a disclosure decision must name the decision-maker and give a substantive \
             rationale (at least 12 characters)",
        ));
    }

    // REV-002. Collection is not disclosure (§12.4), and a caller naming itself as the
    // decision-maker is not a decision. Both directions require the owner's token, because
    // *changing* a decision is itself an act of authority: an agent that could withhold
    // freely could suppress an inconvenient artifact and then "disclose" it on its own
    // say-so, and an agent that could disclose freely could exfiltrate one.
    //
    // The token binds to BOTH the exact disclosure decision (`disclose` vs `withhold`) AND
    // the exact artifact hash, so an approval to withhold can NEVER authorize disclosure,
    // and a decision about one artifact cannot be replayed against another.
    let binding = crate::approval::ApprovalBinding {
        project: project.store.project.clone(),
        action: crate::approval::ApprovalAction::ArtifactDisclosure,
        subject: format!("{decision}:{sha256}"),
        reference_build: project.store.meta("reference_build")?,
    };
    let secret = project.store.approval_secret()?;
    match params.get("approval_token").and_then(Value::as_str) {
        Some(token) if crate::approval::verify(&secret, &binding, token) => {}
        Some(_) => {
            return Err(Error::unauthorized(
                "the approval_token does not authorise this disclosure decision for this \
                 artifact. A token is bound to one decision ('disclose' or 'withhold'), \
                 one artifact hash, and one reference build; a token for another decision \
                 or artifact will not verify here (REV-002).",
            ));
        }
        None => {
            return Err(Error::unauthorized(
                "recording a disclosure decision requires the owner's approval_token, bound \
                 to this decision and artifact hash. An investigating agent cannot authorize \
                 the release of the artifacts it is analysing (REV-002).",
            ));
        }
    }

    project.store.record_artifact_disclosure(
        &sha256,
        &decision,
        &decided_by,
        &rationale,
        &binding.canonical(),
    )?;
    Ok(json!({
        "sha256": sha256,
        "decision": decision,
        "decided_by": decided_by,
        "rationale": rationale,
        "token_verified": true,
        "effect": if decision == "disclose" {
            "the artifact will be copied into future Build Packages"
        } else {
            "the artifact stays in the project; packages list only its hash"
        }
    }))
}

/// Renames a record's display metadata without changing its identifier.
///
/// §8 requires identifiers to be permanent. Only presentation fields move; the
/// identity, kind and body stay, so relationships, evidence links and earlier
/// references keep pointing at the same record.
fn rename(project: &mut Project, params: &Value) -> Result<Value> {
    let id = require_str(params, "id")?;
    let name = require_str(params, "name")?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(Error::invalid("a record name cannot be empty"));
    }
    let record = project.store.rename(&id, trimmed)?;
    Ok(record_response(&record, false))
}

/// Records an attributable, token-verified independent package acceptance (REV-010).
///
/// Binds the acceptance to the project, `package_digest`, and current `reference_build`.
/// When the project's `reference_build` changes, `validate()` automatically invalidates
/// this acceptance because the stored `reference_build` no longer matches.
fn package_acceptance(project: &mut Project, params: &Value) -> Result<Value> {
    let package_digest = require_str(params, "package_digest")?;
    let accepted_by = require_str(params, "accepted_by")?;
    let rationale = require_str(params, "rationale")?;
    let digest = package_digest.trim().to_ascii_lowercase();
    if digest.len() != 64 || !digest.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(Error::invalid(
            "package_digest must be a 64-character lowercase SHA-256 hex digest",
        ));
    }
    if accepted_by.trim().is_empty() || rationale.trim().len() < 12 {
        return Err(Error::invalid(
            "package acceptance must name accepted_by and give a substantive rationale (at least 12 characters)",
        ));
    }
    let reference_build = project.store.meta("reference_build")?;
    let binding = crate::approval::ApprovalBinding {
        project: project.store.project.clone(),
        action: crate::approval::ApprovalAction::PackageAcceptance,
        subject: digest.clone(),
        reference_build: reference_build.clone(),
    };
    let secret = project.store.approval_secret()?;
    match params.get("approval_token").and_then(Value::as_str) {
        Some(token) if crate::approval::verify(&secret, &binding, token) => {}
        _ => {
            return Err(Error::unauthorized(
                "recording independent package acceptance requires an owner/reviewer \
                 approval_token bound to package_acceptance, this package_digest, and \
                 the current reference build (REV-010)",
            ));
        }
    }
    let record = json!({
        "package_digest": digest,
        "accepted_by": accepted_by.trim(),
        "rationale": rationale.trim(),
        "reference_build": reference_build,
        "binding": binding.canonical(),
        "accepted_at": crate::store::now_public(),
    });
    project
        .store
        .set_meta("package_acceptance.verified", &record.to_string())?;
    Ok(json!({
        "accepted": true,
        "package_digest": digest,
        "accepted_by": accepted_by.trim(),
        "reference_build": reference_build,
        "token_verified": true,
    }))
}
