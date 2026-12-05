//! Typed errors shared by the storage, validation and MCP layers.

use serde::Serialize;

/// Machine-readable failure categories. The `code` is part of the MCP error
/// contract, so agents can branch on it without parsing prose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    InvalidInput,
    NotFound,
    Conflict,
    Unauthorized,
    WorkspaceViolation,
    Integrity,
    /// P11-05: a configured resource budget was exceeded. Distinct from
    /// `InvalidInput` because the caller did nothing wrong — the work grew past a
    /// declared bound, and the remedy is a configured limit rather than a correction.
    LimitExceeded,
    Internal,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidInput => "invalid_input",
            Self::NotFound => "not_found",
            Self::Conflict => "conflict",
            Self::Unauthorized => "unauthorized",
            Self::WorkspaceViolation => "workspace_violation",
            Self::Integrity => "integrity",
            Self::LimitExceeded => "limit_exceeded",
            Self::Internal => "internal",
        }
    }
}

/// One actionable, typed failure.
#[derive(Debug, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct Error {
    pub code: ErrorCode,
    pub message: String,
    /// Optional structured detail: offending field, identifier, or hint.
    pub detail: Option<serde_json::Value>,
}

impl Error {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            detail: None,
        }
    }

    pub fn with_detail(mut self, detail: impl Into<serde_json::Value>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidInput, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Conflict, message)
    }

    /// A boundary was crossed: the caller lacks the authority the operation
    /// requires (for example approving a scope exclusion, or writing outside the
    /// workspace).
    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Unauthorized, message)
    }

    pub fn integrity(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Integrity, message)
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::Internal, message)
    }
}

impl From<rusqlite::Error> for Error {
    fn from(value: rusqlite::Error) -> Self {
        let text = value.to_string();
        if matches!(&value, rusqlite::Error::SqliteFailure(error, _) if error.code == rusqlite::ErrorCode::OperationInterrupted)
        {
            return Self::internal(format!("sqlite: {text}"))
                .with_detail(serde_json::json!({"sqlite_interrupted": true}));
        }
        // Map the constraint failures the tool layer must report precisely.
        if text.contains("UNIQUE constraint failed") {
            return Self::conflict(format!("record already exists: {text}"));
        }
        if text.contains("FOREIGN KEY constraint failed") {
            return Self::invalid(format!("referenced record does not exist: {text}"));
        }
        Self::internal(format!("sqlite: {text}"))
    }
}

impl From<serde_json::Error> for Error {
    fn from(value: serde_json::Error) -> Self {
        Self::invalid(format!("invalid JSON: {value}"))
    }
}

impl From<std::io::Error> for Error {
    fn from(value: std::io::Error) -> Self {
        Self::internal(format!("io: {value}"))
    }
}

pub type Result<T> = std::result::Result<T, Error>;
