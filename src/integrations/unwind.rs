//! Unwind integration (§Phase 06, the most important custom integration).
//!
//! Unwind's deterministic core scans a source tree into `scan-manifest.json` and
//! then computes completeness as set arithmetic: `candidates − documented`.
//! That methodology is what we reuse. Its manifest schema is source-shaped, so
//! instead of forking it we:
//!
//! 1. import its candidates into the unified inventory (`ingest
//!    action=import_unwind_inventory`), preserving Unwind's own candidate ids so
//!    the two computations are directly comparable, and
//! 2. implement the same arithmetic against our evidence-backed accounting
//!    (`coverage::compute`), so compiled, runtime and documentation items are
//!    measured exactly like source items.
//!
//! The integration contract test (`tests/unwind_parity.rs`) proves the two
//! computations agree on the same manifest.

use std::path::Path;

use serde_json::Value;

use crate::error::{Error, Result};
use crate::integrations::ImportReport;
use crate::model::{Body, InventoryBody, InventorySource};
use crate::store::Store;

/// A candidate item from an Unwind manifest, in Unwind's own vocabulary.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Candidate {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub file: String,
    pub start_line: u64,
    pub end_line: u64,
}

impl Candidate {
    /// Unwind's normalized identity for the item. `symbolId` in Unwind is
    /// `kind:path:name`, which is exactly what we key on.
    pub fn identity(&self) -> String {
        format!("unwind:{}", self.id)
    }
}

/// Parses `scan-manifest.json` into the candidate set, reproducing Unwind's
/// `fileCandidates` (`packages/core/src/manifest/candidates.ts`) including its
/// dedup-by-id rule and the always-present file-level candidate.
pub fn candidates(manifest: &Value) -> Result<Vec<Candidate>> {
    let files = manifest
        .get("files")
        .and_then(Value::as_array)
        .ok_or_else(|| Error::invalid("Unwind manifest has no files[] array"))?;
    let mut out: Vec<Candidate> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for file in files {
        let path = file
            .get("path")
            .and_then(Value::as_str)
            .ok_or_else(|| Error::invalid("Unwind manifest file without path"))?;
        let size_lines = file.get("sizeLines").and_then(Value::as_u64).unwrap_or(0);
        let symbols = file.get("symbols").cloned().unwrap_or(Value::Null);
        let mut local: Vec<Candidate> = Vec::new();
        if let Some(definitions) = symbols.get("definitions").and_then(Value::as_array) {
            for definition in definitions {
                if let Some(name) = definition.get("name").and_then(Value::as_str) {
                    let kind = definition
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("definition");
                    local.push(candidate(kind, path, name, definition));
                }
            }
        }
        if let Some(endpoints) = symbols.get("endpoints").and_then(Value::as_array) {
            for endpoint in endpoints {
                let method = endpoint.get("method").and_then(Value::as_str).unwrap_or("");
                let route = endpoint.get("path").and_then(Value::as_str).unwrap_or("");
                let name = format!("{method} {route}");
                local.push(candidate("endpoint", path, &name, endpoint));
            }
        }
        if let Some(classes) = symbols.get("classes").and_then(Value::as_array) {
            for class in classes {
                if let Some(name) = class.get("name").and_then(Value::as_str) {
                    local.push(candidate("class", path, name, class));
                }
            }
        }
        if let Some(functions) = symbols.get("functions").and_then(Value::as_array) {
            for function in functions {
                let exported = function
                    .get("exported")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !exported {
                    continue;
                }
                if let Some(name) = function.get("name").and_then(Value::as_str) {
                    local.push(candidate("function", path, name, function));
                }
            }
        }
        let base = path.rsplit('/').next().unwrap_or(path);
        local.push(Candidate {
            id: symbol_id("file", path, base),
            kind: "file".into(),
            name: base.to_string(),
            file: path.to_string(),
            start_line: 1,
            end_line: size_lines,
        });
        for item in local {
            if seen.insert(item.id.clone()) {
                out.push(item);
            }
        }
    }
    Ok(out)
}

fn candidate(kind: &str, path: &str, name: &str, source: &Value) -> Candidate {
    let line_of = |key: &str| source.get(key).and_then(Value::as_u64).unwrap_or(0);
    Candidate {
        id: symbol_id(kind, path, name),
        kind: kind.to_string(),
        name: name.to_string(),
        file: path.to_string(),
        start_line: line_of("startLine"),
        end_line: line_of("endLine"),
    }
}

/// Unwind's `symbolId(kind, path, name)`.
pub fn symbol_id(kind: &str, path: &str, name: &str) -> String {
    format!("{kind}:{path}:{name}")
}

/// Coverage of a candidate set against a set of accounted identity strings.
/// This is Unwind's `manifest − docs` arithmetic, reduced to its essentials.
#[derive(Debug, Clone, serde::Serialize)]
pub struct SetCoverage {
    pub total: usize,
    pub covered: usize,
    pub coverage_pct: u32,
    pub missing: Vec<String>,
}

/// Computes coverage of `candidates` against `documented` identities.
pub fn set_coverage(
    candidates: &[Candidate],
    documented: &std::collections::HashSet<String>,
) -> SetCoverage {
    let mut missing = Vec::new();
    let mut covered = 0;
    for candidate in candidates {
        if documented.contains(&candidate.id) {
            covered += 1;
        } else {
            missing.push(candidate.name.clone());
        }
    }
    let total = candidates.len();
    SetCoverage {
        total,
        covered,
        coverage_pct: crate::coverage::percent(covered, total),
        missing,
    }
}

/// Reads a manifest from disk.
pub fn read_manifest(path: &Path) -> Result<Value> {
    let raw = std::fs::read_to_string(path).map_err(|e| {
        Error::invalid(format!(
            "cannot read Unwind manifest {}: {e}",
            path.display()
        ))
    })?;
    let value: Value = serde_json::from_str(&raw)?;
    if value.get("files").and_then(Value::as_array).is_none() {
        return Err(Error::invalid(
            "file is not an Unwind scan-manifest.json (no files[] array)",
        ));
    }
    Ok(value)
}

/// Imports manifest candidates as source inventory items.
pub fn import_manifest(store: &mut Store, path: &Path) -> Result<(SetCoverage, ImportReport)> {
    let manifest = read_manifest(path)?;
    let candidates = candidates(&manifest)?;
    let mut report = ImportReport::default();
    for candidate in &candidates {
        let (record, created) = store.ingest(
            Body::Inventory(InventoryBody {
                source: InventorySource::Source,
                identity: candidate.identity(),
                display_name: candidate.name.clone(),
                location: Some(format!(
                    "{}:{}-{}",
                    candidate.file, candidate.start_line, candidate.end_line
                )),
                revision: manifest
                    .get("gitCommitHash")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                note: Some(candidate.kind.clone()),
            }),
            &candidate.name,
            None,
            &[],
        )?;
        if created {
            report.record_created(&record);
        } else {
            report.record_duplicate();
        }
    }
    let documented = std::collections::HashSet::new();
    let coverage = set_coverage(&candidates, &documented);
    Ok((coverage, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest() -> Value {
        serde_json::json!({
            "version": "1.0.0",
            "gitCommitHash": "deadbeef",
            "files": [
                {
                    "path": "src/compress.ts",
                    "sizeLines": 40,
                    // The real scanner emits api / infrastructure / unassigned.
                    // An earlier version of this fixture said "service", which the
                    // upstream never produces, so the test was asserting against a
                    // shape that could not occur.
                    "rebuildLayer": "api",
                    "symbols": {
                        "definitions": [{"name": "jobs", "kind": "table", "startLine": 3, "endLine": 9}],
                        "endpoints": [{"method": "POST", "path": "/compress", "startLine": 20, "endLine": 30}],
                        "classes": [{"name": "Compressor", "startLine": 5, "endLine": 18}],
                        "functions": [
                            {"name": "compress", "startLine": 10, "endLine": 15, "exported": true},
                            {"name": "helper", "startLine": 32, "endLine": 35, "exported": false}
                        ]
                    }
                }
            ]
        })
    }

    #[test]
    fn candidates_match_unwind_rules() {
        let items = candidates(&manifest()).unwrap();
        let names: Vec<&str> = items.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "jobs",
                "POST /compress",
                "Compressor",
                "compress",
                "compress.ts"
            ]
        );
        assert_eq!(items[0].id, "table:src/compress.ts:jobs");
        assert_eq!(items[4].id, "file:src/compress.ts:compress.ts");
    }

    #[test]
    fn file_candidate_always_present_even_without_symbols() {
        let manifest = serde_json::json!({"files":[{"path":"a/b.rs","sizeLines":7,"symbols":{}}]});
        let items = candidates(&manifest).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].end_line, 7);
    }

    #[test]
    fn set_coverage_reports_missing_items() {
        let items = candidates(&manifest()).unwrap();
        let mut documented = std::collections::HashSet::new();
        documented.insert("table:src/compress.ts:jobs".to_string());
        documented.insert("function:src/compress.ts:compress".to_string());
        let coverage = set_coverage(&items, &documented);
        assert_eq!(coverage.total, 5);
        assert_eq!(coverage.covered, 2);
        assert_eq!(coverage.coverage_pct, 40);
        assert!(coverage.missing.contains(&"Compressor".to_string()));
    }

    #[test]
    fn import_is_idempotent_and_preserves_ids() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("scan-manifest.json");
        std::fs::write(&path, manifest().to_string()).unwrap();
        let mut store = Store::open_in_memory("p").unwrap();
        let (coverage, first) = import_manifest(&mut store, &path).unwrap();
        assert_eq!(coverage.total, 5);
        assert_eq!(first.created.get("inventory"), Some(&5));
        let (_, second) = import_manifest(&mut store, &path).unwrap();
        assert_eq!(second.created.values().sum::<usize>(), 0);
        assert_eq!(second.duplicates, 5);
        // Identity survives as Unwind's own candidate id; the stored dedup key
        // is the deterministic hash ingest derives from it.
        let body = Body::Inventory(InventoryBody {
            source: InventorySource::Source,
            identity: "unwind:table:src/compress.ts:jobs".into(),
            display_name: "jobs".into(),
            location: None,
            revision: None,
            note: None,
        });
        let identity = Store::preview_identity(&body, "jobs");
        let found = store
            .find_by_kind_identity(crate::model::RecordKind::Inventory, &identity)
            .unwrap()
            .expect("imported inventory item is addressable by its Unwind identity");
        assert_eq!(found.name, "jobs");
    }

    #[test]
    fn rejects_non_manifest_json() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("x.json");
        std::fs::write(&path, r#"{"hello":1}"#).unwrap();
        assert!(read_manifest(&path).is_err());
    }
}
