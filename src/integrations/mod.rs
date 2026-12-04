//! Upstream integrations. Each module converts an upstream artifact into
//! canonical records; none of them performs analysis or network access.

pub mod canonical;
pub mod rea;
pub mod unwind;

use serde::Serialize;

use crate::model::Record;

/// Outcome of an import, kept small so agents can see exactly what changed.
#[derive(Debug, Default, Serialize)]
pub struct ImportReport {
    /// Records created or already present, by kind.
    pub created: std::collections::BTreeMap<String, usize>,
    /// Records skipped because an identical record already existed.
    pub duplicates: usize,
    /// Relationships created.
    pub relationships: usize,
    /// Items the importer could not understand, with reasons. Never silently
    /// dropped (FR-19).
    pub warnings: Vec<String>,
    /// Identifiers of the records this import touched, bounded by `limit`.
    pub records: Vec<String>,
}

impl ImportReport {
    pub fn record_created(&mut self, record: &Record) {
        *self
            .created
            .entry(record.kind.as_str().to_string())
            .or_default() += 1;
        self.records.push(record.id.clone());
    }

    pub fn record_duplicate(&mut self) {
        self.duplicates += 1;
    }

    pub fn warn(&mut self, message: impl Into<String>) {
        self.warnings.push(message.into());
    }
}
