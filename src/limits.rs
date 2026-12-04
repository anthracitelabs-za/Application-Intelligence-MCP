//! P11-05: configurable resource budgets.
//!
//! Every limit here answers the same question: what should happen when an
//! investigation grows past what this process can hold? The answer is a typed
//! failure that names the limit, its configured value and what was observed — never
//! a silent truncation, a partial transaction, or an out-of-memory kill.
//!
//! The defaults are deliberately generous. A limit that blocks legitimate work is an
//! arbitrary restriction; the purpose is to convert an unbounded resource into a
//! bounded, reported one. Everything is overridable so a large investigation can run
//! with budgets it declares, rather than being told it is too big.
//!
//! Configuration comes from `AI_MCP_LIMITS`, a JSON object of the fields below. Any
//! field may be omitted. A malformed object is a startup error, because a budget
//! that silently failed to parse is the same as no budget at all.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{Error, ErrorCode};

/// The resource budget for one server process.
///
/// Field names are stable: they appear in error details, in `AI_MCP_LIMITS`, and in
/// the documentation, so an operator can map a failure to the setting that caused it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Limits {
    /// Largest single tool-call payload, in bytes of serialised JSON.
    pub max_payload_bytes: usize,
    /// Largest single evidence artifact, in bytes on disk.
    pub max_artifact_bytes: u64,
    /// Total artifact storage per project, in bytes.
    pub max_total_artifact_bytes: u64,
    /// Largest number of records one `ingest` call may create.
    pub max_batch_records: usize,
    /// Largest number of relationships one `ingest` call may create.
    pub max_batch_relationships: usize,
    /// Largest number of results a query may return before it is refused.
    pub max_query_results: usize,
    /// Largest number of bytes a single archive extraction may write.
    pub max_extraction_bytes: u64,
    /// Largest exported package, in bytes.
    pub max_export_bytes: u64,
    /// Wall-clock ceiling for one tool call, in seconds.
    pub max_operation_seconds: u64,
    /// Concurrent tool calls allowed. The server currently serialises execution;
    /// this is the configured ceiling that serialisation enforces.
    pub max_concurrent_operations: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            // 8 MiB is far above any real tool call (the largest legitimate one is a
            // REA evidence bundle) and far below anything that threatens the process.
            max_payload_bytes: 8 * 1_048_576,
            // A single artifact — a decompiled listing, a scan manifest.
            max_artifact_bytes: 64 * 1_048_576,
            // Per project: enough for a deep investigation, bounded so a runaway
            // capture loop cannot fill the disk unreported.
            max_total_artifact_bytes: 1024 * 1_048_576,
            max_batch_records: 5_000,
            max_batch_relationships: 50_000,
            // Generous: a real readiness report over a large graph is thousands of
            // rows, not millions. Refusing is better than truncating.
            max_query_results: 100_000,
            max_extraction_bytes: 512 * 1_048_576,
            max_export_bytes: 2048 * 1_048_576,
            // Ten minutes. Long enough for a large export, short enough that a hung
            // call is reported rather than waited on forever.
            max_operation_seconds: 600,
            max_concurrent_operations: 1,
        }
    }
}

impl Limits {
    /// The values in force when nothing is configured. Documented so an operator can
    /// see what the defaults are without reading this file.
    pub fn documented() -> Self {
        Self::default()
    }

    pub fn max_payload_bytes(&self) -> usize {
        self.max_payload_bytes
    }

    pub fn max_query_results(&self) -> usize {
        self.max_query_results
    }

    pub fn max_artifact_bytes(&self) -> u64 {
        self.max_artifact_bytes
    }

    pub fn with_max_payload_bytes(mut self, value: usize) -> Self {
        self.max_payload_bytes = value;
        self
    }

    pub fn with_max_query_results(mut self, value: usize) -> Self {
        self.max_query_results = value;
        self
    }

    pub fn with_max_artifact_bytes(mut self, value: u64) -> Self {
        self.max_artifact_bytes = value;
        self
    }

    pub fn with_max_export_bytes(mut self, value: u64) -> Self {
        self.max_export_bytes = value;
        self
    }

    pub fn with_max_batch_records(mut self, value: usize) -> Self {
        self.max_batch_records = value;
        self
    }

    pub fn with_max_operation_seconds(mut self, value: u64) -> Self {
        self.max_operation_seconds = value;
        self
    }

    /// Complete the serialisable form, for `AI_MCP_LIMITS`.
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).expect("limits are serialisable")
    }

    /// Parse `AI_MCP_LIMITS`. Absent or empty means the defaults.
    pub fn from_env() -> Result<Self, Error> {
        match std::env::var("AI_MCP_LIMITS") {
            Ok(text) if !text.trim().is_empty() => Self::from_json_str(&text),
            _ => Ok(Self::default()),
        }
    }

    pub fn from_json_str(text: &str) -> Result<Self, Error> {
        serde_json::from_str(text).map_err(|error| {
            let code = ErrorCode::InvalidInput;
            Error {
                code,
                message: format!(
                    "AI_MCP_LIMITS is not a valid limits object: {error}. Every field is \
                     optional; see docs/resource-limits.md for the accepted keys."
                ),
                detail: None,
            }
        })
    }

    /// Refuse `observed` when it exceeds `limit`.
    ///
    /// The detail is structured so an agent can branch on it without parsing prose:
    /// which limit, what it was set to, and what was actually seen.
    pub fn check(&self, limit_name: &str, limit_value: u64, observed: u64) -> Result<(), Error> {
        if observed <= limit_value {
            return Ok(());
        }
        Err(Error::new(
            ErrorCode::LimitExceeded,
            format!(
                "{limit_name} exceeded: observed {observed}, limit {limit_value}. \
                 The operation was refused before any change was written; raise the \
                 limit in AI_MCP_LIMITS to proceed."
            ),
        )
        .with_detail(serde_json::json!({
            "limit_name": limit_name,
            "limit_value": limit_value,
            "observed": observed,
        })))
    }

    pub fn check_payload(&self, observed: usize) -> Result<(), Error> {
        self.check(
            "max_payload_bytes",
            self.max_payload_bytes as u64,
            observed as u64,
        )
    }

    pub fn check_artifact(&self, observed: u64) -> Result<(), Error> {
        self.check("max_artifact_bytes", self.max_artifact_bytes, observed)
    }

    pub fn check_total_artifacts(&self, observed: u64) -> Result<(), Error> {
        self.check(
            "max_total_artifact_bytes",
            self.max_total_artifact_bytes,
            observed,
        )
    }

    pub fn check_batch_records(&self, observed: usize) -> Result<(), Error> {
        self.check(
            "max_batch_records",
            self.max_batch_records as u64,
            observed as u64,
        )
    }

    pub fn check_batch_relationships(&self, observed: usize) -> Result<(), Error> {
        self.check(
            "max_batch_relationships",
            self.max_batch_relationships as u64,
            observed as u64,
        )
    }

    pub fn check_query_results(&self, observed: usize) -> Result<(), Error> {
        self.check(
            "max_query_results",
            self.max_query_results as u64,
            observed as u64,
        )
    }

    pub fn check_extraction(&self, observed: u64) -> Result<(), Error> {
        self.check("max_extraction_bytes", self.max_extraction_bytes, observed)
    }

    pub fn check_export(&self, observed: u64) -> Result<(), Error> {
        self.check("max_export_bytes", self.max_export_bytes, observed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_serialisable_round_trip() {
        let limits = Limits::default();
        let text = limits.to_json().to_string();
        let parsed = Limits::from_json_str(&text).expect("round trip");
        assert_eq!(parsed, limits);
    }

    #[test]
    fn a_partial_object_keeps_the_other_defaults() {
        let parsed = Limits::from_json_str(r#"{"max_query_results": 7}"#).expect("partial");
        assert_eq!(parsed.max_query_results, 7);
        assert_eq!(
            parsed.max_payload_bytes,
            Limits::default().max_payload_bytes
        );
    }

    #[test]
    fn a_typo_is_a_startup_error_not_a_silent_default() {
        let error = Limits::from_json_str(r#"{"max_query_result": 7}"#).expect_err("unknown key");
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(
            error.message.contains("max_query_result"),
            "{}",
            error.message
        );
    }

    #[test]
    fn exceeding_a_limit_names_it_and_states_the_values() {
        let limits = Limits::default().with_max_query_results(10);
        let error = limits.check_query_results(25).expect_err("over");
        assert_eq!(error.code, ErrorCode::LimitExceeded);
        let detail = error.detail.expect("structured detail");
        assert_eq!(detail["limit_name"], "max_query_results");
        assert_eq!(detail["limit_value"], 10);
        assert_eq!(detail["observed"], 25);
    }

    #[test]
    fn the_boundary_itself_is_allowed() {
        let limits = Limits::default().with_max_query_results(10);
        assert!(
            limits.check_query_results(10).is_ok(),
            "the boundary is allowed"
        );
        assert!(
            limits.check_query_results(11).is_err(),
            "one past it is not"
        );
    }
}
