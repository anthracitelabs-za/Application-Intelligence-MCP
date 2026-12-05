//! MCP server: the seven tools of §10.1 over `stdio` (§10, P01-02..P01-07).
//!
//! Tool parameters are typed with JSON Schema so a client discovers them; each
//! tool takes one flat request object and returns a structured JSON result.
//! Failures are returned as MCP errors with a stable code and an actionable
//! message, not as prose inside a success payload.

use std::path::PathBuf;

use rmcp::ErrorData as McpError;
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, ServerCapabilities, ServerConfig};
use rmcp::{ServerHandler, tool, tool_handler, tool_router};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{Error, ErrorCode};
use crate::project::{Project, Workspace};

/// Transport-agnostic server. Holds only the workspace root; each call opens the
/// project it needs, so an MCP session cannot leave stale state behind (AT-08).
#[derive(Clone)]
pub struct ApplicationIntelligence {
    workspace_root: PathBuf,
    /// P11-05: the resource budget this process enforces.
    limits: crate::limits::Limits,
    tool_router: ToolRouter<Self>,
    /// Serialises tool execution. SQLite serialises writes anyway, and an agent
    /// expects request order to be the order of effects; dispatching them
    /// concurrently would make a create-then-ingest sequence racy.
    execution: std::sync::Arc<tokio::sync::Mutex<()>>,
    /// AUD-041: set when a call exceeded `max_operation_seconds`. Its result was
    /// discarded, so any write it committed is unknown to the caller; the session
    /// refuses further work rather than building on state nobody can account for.
    abandoned: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

fn defaults() -> String {
    "inspect".into()
}

// ---------------------------------------------------------------------------
// Parameter schemas
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ProjectParams {
    /// One of: create, open, list, inspect, update.
    pub action: String,
    /// Project slug (lowercase letters, digits, hyphens).
    #[serde(default)]
    pub slug: Option<String>,
    /// Human-readable investigation name.
    #[serde(default)]
    pub name: Option<String>,
    /// The reference application being investigated.
    #[serde(default)]
    pub reference_application: Option<String>,
    #[serde(default)]
    pub platforms: Option<Vec<String>>,
    #[serde(default)]
    pub reference_build: Option<String>,
    /// Explicit statement of what the user authorized investigating.
    #[serde(default)]
    pub authorization: Option<String>,
    /// Replace platforms/reference_build/authorization on `action=update`.
    #[serde(default)]
    pub updated_fields: Option<Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct IngestParams {
    /// One of: entity, claim, evidence, inventory, gap, requirement, contract,
    /// decision, task, test, result, relate, status, artifact,
    /// import_rea_bundle, import_unwind_inventory, import_symbols,
    /// import_artifact_inventory, record_documentation.
    pub action: String,
    pub slug: String,
    /// Action payload. See the tool description for required fields per action.
    #[serde(default)]
    pub params: Option<Value>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SearchParams {
    pub slug: String,
    /// Free-text query, or a permanent identifier such as `CAP-000014`.
    pub query: String,
    /// Restrict to one record kind.
    #[serde(default)]
    pub kind: Option<String>,
    /// Maximum results (1-100, default 20).
    #[serde(default)]
    pub limit: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct InspectParams {
    /// One of: record, relationships, evidence, list, catalogue.
    #[serde(default = "defaults")]
    pub action: String,
    pub slug: String,
    /// Record identifier for record/relationships/evidence.
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    /// One of `MAP-01`..`MAP-20`.
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub offset: Option<u64>,
    #[serde(default)]
    pub limit: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GapsParams {
    pub slug: String,
    /// One of: open, unaccounted, blocked, all (default open).
    #[serde(default)]
    pub filter: Option<String>,
    #[serde(default)]
    pub limit: Option<u64>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ValidateParams {
    pub slug: String,
    /// all, gates, integrity or coverage (default all).
    #[serde(default)]
    pub scope: Option<String>,
    /// Verify an exported package at this path (workspace-relative) instead of
    /// the database.
    #[serde(default)]
    pub package_dir: Option<String>,
    /// Optional externally supplied SHA-256 package_digest for authenticated
    /// handoff verification (REV-006).
    #[serde(default)]
    pub expected_digest: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ExportParams {
    pub slug: String,
    /// Destination, workspace-relative; defaults to the project's build-package.
    #[serde(default)]
    pub package_dir: Option<String>,
    /// Export even when gates fail, marking the package as incomplete.
    #[serde(default)]
    pub allow_incomplete: Option<bool>,
}

// ---------------------------------------------------------------------------
// Tool implementations
// ---------------------------------------------------------------------------

#[tool_router]
impl ApplicationIntelligence {
    pub fn new(workspace_root: impl Into<PathBuf>) -> Self {
        Self {
            workspace_root: workspace_root.into(),
            limits: crate::limits::Limits::default(),
            tool_router: Self::tool_router(),
            execution: std::sync::Arc::new(tokio::sync::Mutex::new(())),
            abandoned: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    /// Build a server with an explicit budget. `AI_MCP_LIMITS` is ignored.
    pub fn with_limits(workspace_root: impl Into<PathBuf>, limits: crate::limits::Limits) -> Self {
        let mut server = Self::new(workspace_root);
        server.limits = limits;
        server
    }

    /// Build a server whose budget comes from `AI_MCP_LIMITS`, falling back to the
    /// documented defaults. A malformed value is an error rather than a silent
    /// revert to defaults: a budget that failed to parse is no budget at all.
    pub fn from_environment(workspace_root: impl Into<PathBuf>) -> Result<Self, Error> {
        let limits = crate::limits::Limits::from_env()?;
        Ok(Self::with_limits(workspace_root, limits))
    }

    pub fn limits(&self) -> &crate::limits::Limits {
        &self.limits
    }

    /// P11-05: refuse an oversized call before any tool body runs.
    ///
    /// The check lives here rather than in each tool because a limit that only some
    /// tools honour is not a limit. Nothing has been written when it fires.
    fn enforce_payload_budget(
        &self,
        request: &rmcp::model::CallToolRequestParams,
    ) -> Result<(), Error> {
        let size = serde_json::to_string(&request.arguments)
            .map(|text| text.len())
            .unwrap_or(0);
        self.limits.check_payload(size)
    }

    fn workspace(&self) -> Result<Workspace, Error> {
        Workspace::open(&self.workspace_root)
    }

    fn open(&self, slug: &str) -> Result<Project, Error> {
        let workspace = self.workspace()?;
        Project::open(&workspace, slug)
    }

    #[tool(
        description = "Create, open, list, inspect or update an application investigation. Every other tool takes the returned `slug`. action=inspect reports record counts, import provenance and readiness so a new session can resume without conversation history."
    )]
    async fn project(
        &self,
        Parameters(params): Parameters<ProjectParams>,
    ) -> Result<CallToolResult, McpError> {
        self.execute(|deadline| {
            deadline.check_before_work("before-project")?;
            let workspace = self.workspace()?;
            match params.action.as_str() {
                "create" => {
                    let slug = params.slug.ok_or_else(|| Error::invalid("'slug' is required for action=create"))?;
                    let reference = params
                        .reference_application
                        .clone()
                        .or(params.name.clone())
                        .ok_or_else(|| Error::invalid("'reference_application' is required for action=create"))?;
                    let info = crate::project::ProjectInfo {
                        slug,
                        name: params.name.unwrap_or_else(|| reference.clone()),
                        reference_application: reference,
                        platforms: params.platforms.unwrap_or_default(),
                        reference_build: params.reference_build,
                        created_at: String::new(),
                        updated_at: String::new(),
                        authorization: params.authorization,
                    };
                    let mut project = Project::create(&workspace, info)?;
                    // Record the reference build as project metadata at creation,
                    // not only on update: ingest compares against this key to stamp
                    // each record with the build it was observed against, and
                    // without it a later reference change has nothing to compare.
                    if let Some(build) = project.info.reference_build.clone() {
                        project.store.set_meta("reference_build", &build_name(&build))?;
                    }
                    Ok(json!({
                        "created": true,
                        "project": project.info,
                        "next": "use ingest to record discoveries; see project action=inspect for state",
                    }))
                }
                "open" => {
                    let slug = params.slug.ok_or_else(|| Error::invalid("'slug' is required for action=open"))?;
                    let project = Project::open(&workspace, &slug)?;
                    Ok(json!({
                        "opened": true,
                        "project": project.info,
                        "records": project.store.revision()?,
                    }))
                }
                "list" => {
                    let projects = workspace.projects()?;
                    Ok(json!({"count": projects.len(), "projects": projects}))
                }
                "inspect" => {
                    let slug = params.slug.ok_or_else(|| Error::invalid("'slug' is required for action=inspect"))?;
                    let project = Project::open(&workspace, &slug)?;
                    let mut counts = serde_json::Map::new();
                    for kind in crate::model::RecordKind::ALL {
                        counts.insert(kind.as_str().to_string(), json!(project.store.counts(kind)?));
                    }
                    let validation = crate::validate::validate(&project)?;
                    Ok(json!({
                        "project": project.info,
                        "counts": counts,
                        "readiness": {
                            "ready": validation.ready,
                            "blocking_gates": validation.blocking_gates,
                            "coverage_pct": validation.coverage_pct,
                        },
                        "imports": crate::ingest::last_import(&project)?,
                        // AUD-025: what actually ran, and how. A path says a file
                        // was read; this says whether a tool observed the
                        // application, or whether the bundle was a fixture.
                        "upstream_runs": project.store.upstream_runs()?.iter().map(|run| json!({
                            "tool": run.tool,
                            "kind": run.kind.as_str(),
                            "observes_reference": run.reports_successful_observation(),
                            "tool_version": run.tool_version,
                            "executed_at": run.executed_at,
                            "outcome": run.outcome,
                        })).collect::<Vec<_>>(),
                        "schema_version": project.store.schema_version()?,
                        "next": "call gaps to see what is missing, then continue investigating",
                    }))
                }
                "update" => {
                    let slug = params.slug.ok_or_else(|| Error::invalid("'slug' is required for action=update"))?;
                    let mut project = Project::open(&workspace, &slug)?;
                    if let Some(name) = params.name {
                        project.info.name = name;
                    }
                    if let Some(reference) = params.reference_application {
                        project.info.reference_application = reference;
                    }
                    if let Some(platforms) = params.platforms {
                        project.info.platforms = platforms;
                    }
                    // A new reference build invalidates verdicts taken against the
                    // old one: the reference application may behave differently, so
                    // an earlier pass cannot silently carry over (AT-17).
                    let mut invalidated = 0usize;
                    let mut invalidated_records = 0usize;
                    if let Some(build) = params.reference_build {
                        let normalized = build_name(&build);
                        // REV-012: atomically update reference_build metadata, flag stale
                        // records, and stale verdicts inside one SQLite transaction.
                        let (rec, verd) = project.store.transition_reference_build(&normalized)?;
                        invalidated_records = rec;
                        invalidated = verd;
                        project.info.reference_build = Some(build);
                    }
                    if let Some(authorization) = params.authorization {
                        project.info.authorization = Some(authorization);
                    }
                    if let Some(fields) = params.updated_fields
                        && let Some(object) = fields.as_object() {
                            for (key, value) in object {
                                if let Some(text) = value.as_str() {
                                    project.store.set_meta(&format!("project.{key}"), text)?;
                                }
                            }
                        }
                    project.save_info()?;
                    Ok(json!({
                        "updated": true,
                        "project": project.info,
                        "invalidated_verdicts": invalidated,
                        "invalidated_records": invalidated_records,
                        "revalidation": if invalidated > 0 {
                            "results taken against the previous reference build are now stale; re-execute the affected tests"
                        } else {
                            "no execution verdict depended on the previous reference build"
                        }
                    }))
                }
                other => Err(Error::invalid(format!(
                    "unknown project action '{other}'; expected create, open, list, inspect or update"
                ))),
            }
        })
        .await
    }

    #[tool(
        description = "Record discoveries, evidence, specifications and test results. Actions: entity, claim, evidence, inventory, gap, requirement, contract, decision, task, test, result, relate, status, artifact, import_rea_bundle, import_unwind_inventory, import_symbols, import_artifact_inventory, record_documentation. Re-ingesting an identical item is a no-op that returns created=false. `params` carries the action payload; required keys are documented in docs/mcp-reference.md."
    )]
    async fn ingest(
        &self,
        Parameters(params): Parameters<IngestParams>,
    ) -> Result<CallToolResult, McpError> {
        self.execute(|deadline| {
            deadline.check_before_work("before-ingest")?;
            // Validate the action before touching disk so an unknown action is
            // reported as such even when the project is missing.
            let action = crate::ingest::Action::parse(&params.action)?;
            let workspace = self.workspace()?;
            let mut project = Project::open(&workspace, &params.slug)?;
            let _interrupt_guard = deadline.arm_sqlite_interrupt(&project.store.conn);
            let payload = params.params.unwrap_or_else(|| json!({}));
            crate::ingest::run_with_deadline(
                &mut project,
                &workspace,
                action,
                &payload,
                Some(deadline),
            )
        })
        .await
    }

    #[tool(
        description = "Search application intelligence by full text or permanent identifier. Returns bounded results with identifiers so you can retrieve full records precisely."
    )]
    async fn search(
        &self,
        Parameters(params): Parameters<SearchParams>,
    ) -> Result<CallToolResult, McpError> {
        self.execute(|deadline| {
            deadline.check_before_work("before-search")?;
            let project = self.open(&params.slug)?;
            let _interrupt_guard = deadline.arm_sqlite_interrupt(&project.store.conn);
            crate::search::run(
                &project,
                &json!({"query": params.query, "kind": params.kind, "limit": params.limit}),
            )
        })
        .await
    }

    #[tool(
        description = "Retrieve records, relationships, evidence, listings and the catalogue. action=record returns the full typed body and both relationship directions."
    )]
    async fn inspect(
        &self,
        Parameters(params): Parameters<InspectParams>,
    ) -> Result<CallToolResult, McpError> {
        self.execute(|deadline| {
            deadline.check_before_work("before-inspect")?;
            let project = self.open(&params.slug)?;
            let _interrupt_guard = deadline.arm_sqlite_interrupt(&project.store.conn);
            let action = crate::inspect::Action::parse(&params.action)?;
            crate::inspect::run(
                &project,
                action,
                &json!({
                    "id": params.id,
                    "kind": params.kind,
                    "status": params.status,
                    "domain": params.domain,
                    "offset": params.offset,
                    "limit": params.limit,
                }),
            )
        })
        .await
    }

    #[tool(
        description = "Retrieve missing or insufficient investigation information. Computed deterministically from the database: unaccounted inventory, accounted items without evidence, entities not investigated sufficiently, recorded gaps, incomplete requirements and blocked work. Exclusions and inaccessible items are reported separately."
    )]
    async fn gaps(
        &self,
        Parameters(params): Parameters<GapsParams>,
    ) -> Result<CallToolResult, McpError> {
        self.execute(|deadline| {
            deadline.check_before_work("before-gaps")?;
            let mut project = self.open(&params.slug)?;
            let _interrupt_guard = deadline.arm_sqlite_interrupt(&project.store.conn);
            let filter =
                crate::coverage::GapFilter::parse(params.filter.as_deref().unwrap_or("open"))?;
            crate::coverage::run(&mut project, filter, &json!({"limit": params.limit}))
        })
        .await
    }

    #[tool(
        description = "Check integrity, coverage and reconstruction readiness against gates G01-G08. Recomputed from the database on every call; there is no way to force a pass. Pass package_dir to verify an exported Build Package's checksums instead."
    )]
    async fn validate(
        &self,
        Parameters(params): Parameters<ValidateParams>,
    ) -> Result<CallToolResult, McpError> {
        self.execute(|deadline| {
            deadline.check_before_work("before-validate")?;
            let workspace = self.workspace()?;
            if let Some(package_dir) = params.package_dir {
                let path = workspace.confine(package_dir)?;
                deadline.check("before-verify-package")?;
                return crate::export::verify_package_with_identity(
                    &path,
                    params.expected_digest.as_deref(),
                );
            }
            let project = Project::open(&workspace, &params.slug)?;
            let _interrupt_guard = deadline.arm_sqlite_interrupt(&project.store.conn);
            deadline.check("before-validate")?;
            let report = crate::validate::run(&project, &json!({"scope": params.scope}))?;
            Ok(report)
        })
        .await
    }

    #[tool(
        description = "Generate a validated, portable Build Package (AGENTS.md, manifest.json, MASTER.md, knowledge.jsonl, requirements.jsonl, architecture.md, tasks.jsonl, contracts/, tests/, fixtures/, evidence/, coverage.json, checksums.json). Refuses while gates fail unless allow_incomplete=true."
    )]
    async fn export(
        &self,
        Parameters(params): Parameters<ExportParams>,
    ) -> Result<CallToolResult, McpError> {
        self.execute(|deadline| {
            deadline.check_before_work("before-export")?;
            let workspace = self.workspace()?;
            let project = Project::open(&workspace, &params.slug)?;
            let _interrupt_guard = deadline.arm_sqlite_interrupt(&project.store.conn);
            if let Some(directory) = params.package_dir {
                // Take only the directory relative to the project so the
                // workspace check still applies.
                let path = workspace.confine(directory)?;
                deadline.check("before-export")?;
                let report = crate::export::export(
                    &project,
                    &workspace,
                    &json!({
                        "package_dir": path.display().to_string(),
                        "allow_incomplete": params.allow_incomplete,
                    }),
                )?;
                return Ok(serde_json::to_value(report)?);
            }
            let report = crate::export::export(
                &project,
                &workspace,
                &json!({"allow_incomplete": params.allow_incomplete}),
            )?;
            Ok(json!({
                "package_dir": report.package_dir,
                "package_digest": report.package_digest,
                "files": report.files,
                "total_bytes": report.total_bytes,
                "ready": report.ready,
                // A draft export must say why it is a draft, not just that it is.
                "blocking_gates": report.blocking_gates,
                "coverage_pct": report.coverage_pct,
            }))
        })
        .await
    }
}

impl ApplicationIntelligence {
    /// Runs a handler body and converts typed failures into MCP errors that name
    /// the code and, where available, the offending field.
    async fn execute<F>(&self, body: F) -> Result<CallToolResult, McpError>
    where
        F: FnOnce(&mut crate::deadline::Deadline) -> Result<Value, Error>,
    {
        use std::sync::atomic::Ordering;

        let _serialised = self.execution.lock().await;
        if self.abandoned.load(Ordering::SeqCst) {
            return Err(to_mcp_error(Error::new(
                ErrorCode::Internal,
                "this session was left unusable by an operation that exceeded \
                 max_operation_seconds; reconnect to continue",
            )));
        }

        let mut deadline = crate::deadline::Deadline::new(std::time::Duration::from_secs(
            self.limits.max_operation_seconds,
        ));
        let outcome = body(&mut deadline);
        let elapsed = deadline.elapsed();
        let event = deadline.state().aborted();
        let overrun = event.is_some()
            || elapsed >= std::time::Duration::from_secs(self.limits.max_operation_seconds);
        let interrupt_requested = deadline.state().interrupt_requested();
        match outcome {
            Ok(mut value) => {
                // The actual handler result takes precedence over watchdog diagnostics.
                // Response budgets apply even when the operation completed late.
                if let Err(mut error) = self.check_response_size(&value) {
                    if let Some(detail) = error.detail.as_mut() {
                        detail["operation_outcome"] = json!("completed");
                        detail["commit_outcome"] = json!("unknown");
                        detail["cancelled"] = json!(false);
                        detail["rolled_back"] = Value::Null;
                        detail["committed_nothing"] = Value::Null;
                    }
                    error
                        .message
                        .push_str("; handler completed; inspect durable state before retrying");
                    return Err(to_mcp_error(error));
                }
                if overrun && let Some(object) = value.as_object_mut() {
                    object.insert(
                        "deadline_overrun_ms".into(),
                        json!(elapsed.as_millis() as u64),
                    );
                    object.insert("cancelled".into(), json!(false));
                    object.insert("operation_outcome".into(), json!("completed"));
                    object.insert("interrupt_requested".into(), json!(interrupt_requested));
                }
                Ok(self.success(value))
            }
            Err(mut error) => {
                if overrun {
                    let detail = error.detail.get_or_insert_with(|| json!({}));
                    if detail["commit_outcome"] != "not_started" {
                        if detail["sqlite_interrupted"] == true && interrupt_requested {
                            error.code = ErrorCode::LimitExceeded;
                            detail["limit_name"] = json!("max_operation_seconds");
                            detail["limit_value"] = json!(self.limits.max_operation_seconds);
                        }
                        if detail["operation_outcome"].is_null() {
                            detail["operation_outcome"] = json!("error");
                        }
                        detail["commit_outcome"] = json!("unknown");
                        detail["cancelled"] = Value::Null;
                        detail["rolled_back"] = Value::Null;
                        detail["committed_nothing"] = Value::Null;
                        error.message.push_str("; deadline exceeded; reconnect and inspect durable state before retrying");
                        self.abandoned.store(true, Ordering::SeqCst);
                    }
                    detail["deadline_overrun_ms"] = json!(elapsed.as_millis() as u64);
                    detail["interrupt_requested"] = json!(interrupt_requested);
                    if detail["aborted_at"].is_null() {
                        detail["aborted_at"] = json!(deadline.state().aborted_stage());
                    }
                }
                Err(to_mcp_error(error))
            }
        }
    }

    fn success(&self, value: Value) -> CallToolResult {
        CallToolResult::success(vec![ContentBlock::text(
            serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".into()),
        )])
        .with_structured(value)
    }

    /// P11-05: the largest number of list entries any one response carries.
    ///
    /// Only the collections that are *not* paged are counted: `gaps`, `validate`
    /// failures, coverage rows. Paged tools declare their own limit and are bounded
    /// by `search::MAX_LIMIT`, so counting them here would refuse a legitimate page.
    fn check_response_size(&self, value: &Value) -> Result<(), Error> {
        let mut largest = ("", 0usize);
        for key in [
            "gaps",
            "failures",
            "coverage_metrics",
            "upstream_runs",
            "records",
            "results",
        ] {
            if let Some(items) = value.get(key).and_then(Value::as_array)
                && items.len() > largest.1
            {
                largest = (key, items.len());
            }
        }
        // `validate` nests its per-gate failures one level down.
        if let Some(gates) = value.get("gates").and_then(Value::as_array) {
            let nested: usize = gates
                .iter()
                .filter_map(|gate| gate.get("failures").and_then(Value::as_array))
                .map(Vec::len)
                .sum();
            if nested > largest.1 {
                largest = ("gate failures", nested);
            }
        }
        self.limits.check_query_results(largest.1)
    }
}

/// Maps internal error codes onto MCP error codes.
/// The project metadata string used to compare a verdict's reference build.
///
/// `ProjectInfo.reference_build` is free-form display text ("12.1 (20240101)"),
/// while the ingestable build is whatever the caller declared. Comparison is on
/// the trimmed string on purpose: inventing a normalisation would silently treat
/// "1.0" and "1.0.0" as the same build when they may not be.
fn build_name(build: &str) -> String {
    build.trim().to_string()
}

pub fn to_mcp_error(error: Error) -> McpError {
    let mut data = serde_json::Map::new();
    data.insert("code".into(), json!(error.code.as_str()));
    data.insert("message".into(), json!(error.message));
    if let Some(detail) = error.detail {
        data.insert("detail".into(), detail);
    }
    let mcp_code = match error.code {
        ErrorCode::InvalidInput | ErrorCode::NotFound | ErrorCode::Conflict => {
            rmcp::model::ErrorCode::INVALID_PARAMS
        }
        ErrorCode::Unauthorized | ErrorCode::WorkspaceViolation => {
            rmcp::model::ErrorCode::INVALID_REQUEST
        }
        // A budget being exceeded is a request the caller can retry differently, so
        // it is reported as invalid params rather than as an internal fault.
        ErrorCode::LimitExceeded => rmcp::model::ErrorCode::INVALID_PARAMS,
        ErrorCode::Integrity | ErrorCode::Internal => rmcp::model::ErrorCode::INTERNAL_ERROR,
    };
    McpError::new(
        mcp_code,
        data["message"].as_str().unwrap_or("error").to_string(),
        Some(Value::Object(data)),
    )
}

#[tool_handler]
impl ServerHandler for ApplicationIntelligence {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Application Intelligence MCP. Local-first investigation of a reference application: \
                 project → ingest → search/inspect → gaps → validate → export. \
                 Coverage and readiness are computed from the database; they cannot be asserted.",
        )
    }

    /// P11-05: refuse an oversized call before any tool body runs, then delegate.
    ///
    /// `#[tool_handler]` generates this method; writing it explicitly replaces the
    /// generated body, so the router call below is the delegation that would
    /// otherwise have happened.
    async fn call_tool(
        &self,
        request: rmcp::model::CallToolRequestParams,
        context: rmcp::service::RequestContext<rmcp::service::RoleServer>,
    ) -> Result<rmcp::model::CallToolResponse, McpError> {
        self.enforce_payload_budget(&request)
            .map_err(to_mcp_error)?;
        let call = rmcp::handler::server::tool::ToolCallContext::new(self, request, context);
        self.tool_router.call(call).await
    }
}

/// Structured result helper: keeps the JSON payload both as text (for clients
/// that only read text content) and as `structuredContent` (for typed clients).
trait WithStructured {
    fn with_structured(self, value: Value) -> Self;
}

impl WithStructured for CallToolResult {
    fn with_structured(mut self, value: Value) -> Self {
        self.structured_content = Some(value);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_router_exposes_exactly_seven_tools() {
        let server = ApplicationIntelligence::new("/tmp/workspace");
        let names: Vec<String> = server
            .tool_router
            .list_all()
            .into_iter()
            .map(|tool| tool.name.to_string())
            .collect();
        assert_eq!(
            names,
            vec![
                "export", "gaps", "ingest", "inspect", "project", "search", "validate"
            ]
        );
    }

    #[test]
    fn error_codes_map_to_mcp_codes() {
        let error = to_mcp_error(Error::not_found("missing"));
        assert_eq!(error.code, rmcp::model::ErrorCode::INVALID_PARAMS);
        let data = error.data.unwrap();
        assert_eq!(data["code"], "not_found");
    }

    #[tokio::test]
    async fn checkpoint_after_committed_work_does_not_claim_rollback() {
        let limits = crate::limits::Limits::default().with_max_operation_seconds(0);
        let server = ApplicationIntelligence::with_limits("/tmp/workspace", limits);
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE writes (id INTEGER);")
            .unwrap();
        let error = server
            .execute(|deadline| {
                conn.execute("INSERT INTO writes VALUES (1)", [])?;
                std::thread::sleep(std::time::Duration::from_millis(1));
                deadline.check("before-next-batch")?;
                Ok(json!({"done": true}))
            })
            .await
            .expect_err("deadline checkpoint must stop subsequent work");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM writes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1, "earlier write has already committed");
        let detail = &error.data.unwrap()["detail"];
        assert!(detail["rolled_back"].is_null(), "{detail}");
        assert!(detail["committed_nothing"].is_null(), "{detail}");
        assert_eq!(detail["commit_outcome"], "unknown", "{detail}");
    }

    #[tokio::test]
    async fn watchdog_request_does_not_turn_completed_write_into_rollback() {
        let limits = crate::limits::Limits::default().with_max_operation_seconds(0);
        let server = ApplicationIntelligence::with_limits("/tmp/workspace", limits);
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch("CREATE TABLE writes (id INTEGER);")
            .unwrap();
        let response = server
            .execute(|deadline| {
                conn.execute("INSERT INTO writes VALUES (1)", [])?;
                let guard = deadline.arm_sqlite_interrupt(&conn);
                // Wait for the watchdog event, not a guessed SQL statement duration.
                let until = std::time::Instant::now() + std::time::Duration::from_secs(2);
                while deadline.state().aborted().is_none() {
                    assert!(std::time::Instant::now() < until, "watchdog did not fire");
                    std::thread::yield_now();
                }
                drop(guard);
                Ok(json!({"committed": true}))
            })
            .await
            .expect("an interrupt request after commit must not erase a successful result");
        let value = response.structured_content.unwrap();
        assert_eq!(value["committed"], true);
        assert_eq!(value["cancelled"], false);
        assert_eq!(value["operation_outcome"], "completed");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM writes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
    }

    #[tokio::test]
    async fn late_completion_still_enforces_response_budget() {
        let limits = crate::limits::Limits::default()
            .with_max_operation_seconds(0)
            .with_max_query_results(1);
        let server = ApplicationIntelligence::with_limits("/tmp/workspace", limits);
        let error = server
            .execute(|_| {
                std::thread::sleep(std::time::Duration::from_millis(1));
                Ok(json!({"records": [1, 2]}))
            })
            .await
            .expect_err("late completion must not bypass response budget");
        let data = error.data.unwrap();
        assert_eq!(data["code"], "limit_exceeded");
        assert_eq!(data["detail"]["limit_name"], "max_query_results");
        assert_eq!(data["detail"]["operation_outcome"], "completed");
        assert!(data["detail"]["committed_nothing"].is_null());
    }
}
