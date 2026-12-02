//! REA evidence-bundle import (§7.2, P03-03).
//!
//! REA (npm `rea-agents`) publishes Evidence at format revision 2 as either a
//! bundle `{evidence_format, artifacts[], providers[], environments[],
//! scenarios[], captures[], unknowns[], records[]}` or a standalone record. We
//! accept both, map the typed projection faithfully, keep the complete upstream
//! record verbatim as the evidence `raw` payload, and never re-derive identity:
//! the upstream `evidence_id` is preserved so re-import is idempotent (AT-01).

use std::path::Path;

use serde_json::Value;

use crate::error::{Error, Result};
use crate::integrations::ImportReport;
use crate::model::{
    Body, ClaimBody, Confidence, Domain, EntityBody, EvidenceBody, EvidenceSource, GapBody,
    GapKind, InventoryBody, InventorySource, RecordKind, Scope, Severity,
};
use crate::store::Store;

/// The REA evidence format revision this adapter understands.
pub const SUPPORTED_EVIDENCE_FORMAT: u64 = 2;

/// A structured summary of an imported bundle.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ReaBundleSummary {
    pub evidence_format: u64,
    pub records: usize,
    pub artifacts: Vec<ReaArtifact>,
    pub providers: Vec<ReaProvider>,
    pub unknowns: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ReaArtifact {
    pub sha256: String,
    pub format: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ReaProvider {
    pub id: String,
    pub name: String,
    pub version: Option<String>,
}

/// Reads and validates the top-level shape of an REA bundle or record.
pub fn read_bundle(path: &Path) -> Result<(ReaBundleSummary, Vec<Value>)> {
    let raw = std::fs::read_to_string(path).map_err(|e| {
        Error::invalid(format!(
            "cannot read REA evidence file {}: {e}",
            path.display()
        ))
    })?;
    let value: Value = serde_json::from_str(&raw)?;
    let object = value
        .as_object()
        .ok_or_else(|| Error::invalid("REA evidence file must contain a JSON object"))?;

    let evidence_format = object
        .get("evidence_format")
        .and_then(Value::as_u64)
        .ok_or_else(|| {
            Error::invalid(
                "REA evidence file has no evidence_format; re-export it with `rea evidence-export` \
                 from a current REA release (format 2)",
            )
        })?;
    if evidence_format != SUPPORTED_EVIDENCE_FORMAT {
        return Err(Error::invalid(format!(
            "REA evidence_format {evidence_format} is not supported; this adapter reads format \
             {SUPPORTED_EVIDENCE_FORMAT}. Recreate the observations with the current REA release."
        )));
    }

    let records: Vec<Value> = match object.get("records") {
        Some(Value::Array(records)) => records.clone(),
        Some(_) => return Err(Error::invalid("REA bundle.records must be an array")),
        // A standalone Evidence record is a first-class REA input.
        None if object.contains_key("evidence_id") => vec![value.clone()],
        None => return Err(Error::invalid("REA bundle has no records[] array")),
    };
    for record in &records {
        if record.get("evidence_id").and_then(Value::as_str).is_none() {
            return Err(Error::invalid(
                "every REA evidence record needs an evidence_id",
            ));
        }
    }

    // Bundles list their records sorted by evidence_id; verify rather than trust
    // so a hand-edited bundle is reported instead of silently reordered.
    let ids: Vec<&str> = records
        .iter()
        .filter_map(|r| r.get("evidence_id").and_then(Value::as_str))
        .collect();
    if ids.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err(Error::integrity(
            "REA bundle records are not sorted by evidence_id; the bundle is not in canonical form",
        ));
    }

    let artifacts = object
        .get("artifacts")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let sha256 = item
                        .get("digest")
                        .and_then(|d| d.get("sha256"))
                        .and_then(Value::as_str)?
                        .to_string();
                    let format = item
                        .get("format")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    Some(ReaArtifact { sha256, format })
                })
                .collect()
        })
        .unwrap_or_default();
    let providers = object
        .get("providers")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(ReaProvider {
                        id: item.get("id").and_then(Value::as_str)?.to_string(),
                        name: item.get("name").and_then(Value::as_str)?.to_string(),
                        version: item
                            .get("version")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let unknowns = object
        .get("unknowns")
        .and_then(Value::as_array)
        .map(Vec::len)
        .unwrap_or(0);

    Ok((
        ReaBundleSummary {
            evidence_format,
            records: records.len(),
            artifacts,
            providers,
            unknowns,
        },
        records,
    ))
}

/// Imports a bundle into the store. Returns the summary and an import report.
pub fn import_bundle(store: &mut Store, path: &Path) -> Result<(ReaBundleSummary, ImportReport)> {
    let (summary, records) = read_bundle(path)?;
    let mut report = ImportReport::default();

    for raw_record in &records {
        let evidence_body = map_record(raw_record)?;
        let name = record_name(raw_record, &evidence_body);
        let (record, created) =
            store.ingest(Body::Evidence(evidence_body), &name, Some("recorded"), &[])?;
        if created {
            report.record_created(&record);
        } else {
            report.record_duplicate();
        }

        // Unknowns recorded by REA remain unknowns here: they become open gaps
        // so they are visible in `gaps` rather than lost in a raw payload.
        if let Some(unknown) = raw_record.get("unknown") {
            let description = unknown
                .get("reason")
                .or_else(|| unknown.get("description"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| format!("REA recorded an unresolved unknown in {}", record.id));
            let (gap, created) = store.ingest(
                Body::Gap(GapBody {
                    kind: GapKind::MissingInformation,
                    domain: Some(Domain::Implementation),
                    description,
                    severity: Severity::Medium,
                    resolution_path: Some(
                        "Re-run the observation with a provider that resolves the unknown".into(),
                    ),
                    scope_decision: None,
                }),
                &format!("REA unknown in {}", record.id),
                Some("open"),
                &[],
            )?;
            if created {
                report.record_created(&gap);
            }
            store.relate(&gap.id, crate::model::RelationType::Concerns, &record.id)?;
        }
    }

    // REA artifact manifests are integrity facts, not evidence of behaviour;
    // record them as claims so a later `validate` can check hashes.
    for artifact in &summary.artifacts {
        let (claim, created) = store.ingest(
            Body::Claim(ClaimBody {
                statement: format!(
                    "REA observed an input artifact with SHA-256 {}",
                    artifact.sha256
                ),
                domain: Some(Domain::Identity),
                subject_refs: vec![],
                falsified_by: Some(
                    "a differing hash for the same artifact path in the same reference build"
                        .into(),
                ),
                contradicts: vec![],
            }),
            &format!(
                "REA artifact {}",
                &artifact.sha256[..12.min(artifact.sha256.len())]
            ),
            Some("supported"),
            &[&artifact.sha256],
        )?;
        if created {
            report.record_created(&claim);
        }
    }

    // Capture and scenario manifests are inventory facts: each one is an
    // independently discovered item that must be accounted for (§12.1).
    import_inventory_manifests(store, path, &mut report)?;
    Ok((summary, report))
}

/// REA bundle sections that name items requiring investigation.
fn import_inventory_manifests(
    store: &mut Store,
    path: &Path,
    report: &mut ImportReport,
) -> Result<()> {
    let raw = std::fs::read_to_string(path)?;
    let value: Value = serde_json::from_str(&raw)?;
    let Some(object) = value.as_object() else {
        return Ok(());
    };
    for section in ["scenarios", "captures"] {
        let Some(items) = object.get(section).and_then(Value::as_array) else {
            continue;
        };
        for item in items {
            let Some(evidence_id) = item.get("evidence_id").and_then(Value::as_str) else {
                report.warn(format!("REA {section} entry without evidence_id ignored"));
                continue;
            };
            let label = item
                .get("operation")
                .or_else(|| item.get("predicate_type"))
                .and_then(Value::as_str)
                .unwrap_or(section);
            let (record, created) = store.ingest(
                Body::Inventory(InventoryBody {
                    source: InventorySource::Binary,
                    identity: format!("rea:{section}:{evidence_id}"),
                    display_name: format!("REA {section} {label}"),
                    location: Some(format!("rea evidence {evidence_id}")),
                    revision: None,
                    note: Some(item.to_string()),
                }),
                &format!("REA {section} {label}"),
                Some("accounted"),
                &[],
            )?;
            if created {
                report.record_created(&record);
            } else {
                report.record_duplicate();
            }
        }
    }
    Ok(())
}

fn record_name(raw: &Value, body: &EvidenceBody) -> String {
    let operation = raw
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("observation");
    let provider = raw
        .get("provider")
        .and_then(|p| p.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("provider");
    if body.observation.len() > 80 {
        format!("{provider}: {operation}")
    } else {
        format!("{provider}: {operation} — {}", body.observation)
    }
}

/// Maps one REA record to the canonical evidence projection.
pub fn map_record(raw: &Value) -> Result<EvidenceBody> {
    let evidence_id = raw
        .get("evidence_id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::invalid("REA evidence record has no evidence_id"))?;
    let authority = raw
        .get("authority")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let provider = raw.get("provider").cloned().unwrap_or(Value::Null);
    let tool = provider
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_string);
    let tool_version = provider
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_string);
    let confidence = match raw.get("confidence").and_then(Value::as_str) {
        Some("observed") => Confidence::Observed,
        Some("derived") => Confidence::Derived,
        Some("inferred") => Confidence::Inferred,
        // An absent or unknown confidence must not become "observed".
        _ => Confidence::Inferred,
    };
    let source = map_source(raw, authority);
    let subject = raw.get("subject").cloned().unwrap_or(Value::Null);
    let source_locator = subject
        .get("local_path")
        .and_then(Value::as_str)
        .or_else(|| subject.get("name").and_then(Value::as_str))
        .map(str::to_string)
        .or_else(|| {
            raw.get("caller_input_path")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .unwrap_or_else(|| match source {
            EvidenceSource::Runtime => "runtime observation (no local path)".to_string(),
            _ => format!("subject of {evidence_id}"),
        });
    let artifact_hash = subject
        .get("identity")
        .and_then(|identity| identity.get("sha256"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let observation = summarize_observation(raw);
    let limitations = raw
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
    let operation = raw
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("observation");
    let predicate = raw
        .get("predicate_type")
        .and_then(Value::as_str)
        .unwrap_or("evidence");

    Ok(EvidenceBody {
        evidence_id: Some(evidence_id.to_string()),
        source,
        source_locator,
        artifact_hash,
        reference_version: raw
            .get("analysis_profile")
            .and_then(|p| p.get("id"))
            .and_then(Value::as_str)
            .map(str::to_string),
        collection_method: format!("REA {predicate} / {operation} (authority: {authority})"),
        tool,
        tool_version,
        observation,
        limitations,
        confidence,
        upstream_format: Some(format!(
            "rea-evidence-format-{}",
            raw.get("evidence_format")
                .and_then(Value::as_u64)
                .unwrap_or(SUPPORTED_EVIDENCE_FORMAT)
        )),
        raw: Some(raw.clone()),
    })
}

fn map_source(raw: &Value, authority: &str) -> EvidenceSource {
    // `authority` is REA's trustworthy vocabulary; fall back to the predicate.
    match authority {
        "shipped-artifact" => EvidenceSource::Binary,
        "source-code" => EvidenceSource::SourceCode,
        "documentation" => EvidenceSource::Documentation,
        "controlled-replay" | "live-process" => EvidenceSource::Runtime,
        "package-metadata" => EvidenceSource::Package,
        _ => match raw.get("predicate_type").and_then(Value::as_str) {
            Some(predicate) if predicate.contains("documentation") => EvidenceSource::Documentation,
            Some(predicate) if predicate.contains("source") => EvidenceSource::SourceCode,
            Some(predicate) if predicate.contains("artifact") => EvidenceSource::Binary,
            _ => EvidenceSource::Other,
        },
    }
}

/// Produces a short, faithful observation string. The full payload stays in
/// `raw`, so nothing is lost by summarising here.
fn summarize_observation(raw: &Value) -> String {
    if let Some(summary) = raw.get("summary").and_then(Value::as_str) {
        return truncate(summary, 400);
    }
    let operation = raw
        .get("operation")
        .and_then(Value::as_str)
        .unwrap_or("observation");
    let normalized = raw.get("normalized_result").cloned().unwrap_or(Value::Null);
    match &normalized {
        Value::Object(map) => {
            // Prefer an explicit human-readable field when the provider has one.
            for key in ["summary", "description", "observation", "text"] {
                if let Some(text) = map.get(key).and_then(Value::as_str) {
                    return truncate(&format!("{operation}: {text}"), 400);
                }
            }
            let keys: Vec<&str> = map.keys().map(String::as_str).take(8).collect();
            truncate(
                &format!(
                    "{operation}: normalized_result with fields {}",
                    keys.join(", ")
                ),
                400,
            )
        }
        Value::Array(items) => truncate(&format!("{operation}: {} items", items.len()), 400),
        other => truncate(&format!("{operation}: {other}"), 400),
    }
}

fn truncate(text: &str, max: usize) -> String {
    let cleaned = text.replace('\u{0}', "");
    if cleaned.chars().count() <= max {
        cleaned
    } else {
        let cut: String = cleaned.chars().take(max).collect();
        format!("{cut}…")
    }
}

/// A built-in, well-known fixture used to prove the adapter against the real
/// upstream contract in tests and in `ingest action=import_rea_bundle` smoke runs.
pub fn fixture_bundle() -> Value {
    serde_json::json!({
        "evidence_format": 2,
        "artifacts": [
            {
                "digest": {"sha256": "ab".repeat(32)},
                "format": "elf",
                "architecture": null,
            }
        ],
        "providers": [{"id": "ghidra", "name": "Ghidra", "version": "11.4.2"}],
        "environments": [],
        "scenarios": [],
        "captures": [],
        "unknowns": [],
        "records": [
            {
                "evidence_format": 2,
                // Semantic identity: sha256 of the canonical semantic content, as REA
                // computes it. fixtures/rea/evidence-bundle.json carries the same
                // record and is accepted by the real `rea evidence-import`.
                "evidence_id": "ev_8b7e0bda39f7f5f8c0098971e66f21808693be6b901808d821cc8b5c786e4b2e",
                "subject": {
                    "identity": {
                        "kind": "file",
                        "sha256": "ab".repeat(32),
                        "selection": null,
                        "format": "elf",
                    },
                    "name": "compress",
                    "local_path": "/authorized/bin/compress"
                },
                "provider": {"id": "ghidra", "name": "Ghidra", "version": "11.4.2"},
                "analysis_profile": null,
                "predicate_type": "rea.analysis",
                "operation": "decompile",
                "parameters": {"address": "0x1000"},
                "raw_result": null,
                "normalized_result": {"decompiled": "int main(void) { return 0; }"},
                "confidence": "observed",
                "authority": "shipped-artifact",
                "environment": null,
                "limitations": ["packed sections were not unpacked"],
                "relationship_coverage": null,
                "locations": [{"kind": "address", "address": "0x1000"}],
                "evidence_links": []
            }
        ]
    })
}

/// Convenience for tests and fixtures: writes the fixture bundle to `path`.
pub fn write_fixture_bundle(path: &Path) -> Result<()> {
    let text = serde_json::to_string_pretty(&fixture_bundle())?;
    crate::store::write_atomic(path, text.as_bytes())
}

/// Records that a native inventory (from REA's artifact graph) was imported
/// (P03-04): each node becomes an inventory item so it must be accounted for.
pub fn import_artifact_inventory(
    store: &mut Store,
    nodes: &[Value],
    report: &mut ImportReport,
) -> Result<usize> {
    let mut imported = 0;
    for node in nodes {
        let identity = node
            .get("artifact_id")
            .or_else(|| node.get("id"))
            .and_then(Value::as_str);
        let Some(identity) = identity else {
            report.warn("artifact node without artifact_id ignored");
            continue;
        };
        let display_name = node
            .get("path")
            .or_else(|| node.get("name"))
            .and_then(Value::as_str)
            .unwrap_or(identity);
        let (record, created) = store.ingest(
            Body::Inventory(InventoryBody {
                source: InventorySource::Binary,
                identity: format!("rea:artifact:{identity}"),
                display_name: display_name.to_string(),
                location: node.get("path").and_then(Value::as_str).map(str::to_string),
                revision: None,
                note: None,
            }),
            display_name,
            None,
            &[],
        )?;
        if created {
            report.record_created(&record);
            imported += 1;
        } else {
            report.record_duplicate();
        }
    }
    Ok(imported)
}

/// Inventory item for REA functions/symbols (P03-05): each symbol must be
/// accounted for, and is recorded as an entity when its kind is known.
pub fn record_symbols(
    store: &mut Store,
    symbols: &[Value],
    report: &mut ImportReport,
) -> Result<usize> {
    let mut count = 0;
    for symbol in symbols {
        let Some(name) = symbol.get("name").and_then(Value::as_str) else {
            report.warn("symbol without name ignored");
            continue;
        };
        let address = symbol.get("address").and_then(Value::as_str);
        let (entity, created) = store.ingest(
            Body::Entity(EntityBody {
                entity_type: "symbol".into(),
                domain: Domain::Implementation,
                description: symbol
                    .get("signature")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                attributes: Some(symbol.clone()),
                scope: Some(Scope {
                    platform: None,
                    reference_build: None,
                    module: symbol
                        .get("module")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                }),
                aliases: address.map(|a| vec![a.to_string()]).unwrap_or_default(),
            }),
            name,
            None,
            &[],
        )?;
        if created {
            report.record_created(&entity);
            count += 1;
        }
    }
    Ok(count)
}

/// Kind guard used by callers that hand us a record kind name.
pub fn is_evidence_kind(kind: RecordKind) -> bool {
    matches!(kind, RecordKind::Evidence)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_bundle_is_valid_rea_format() {
        let (summary, records) = {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("bundle.json");
            write_fixture_bundle(&path).unwrap();
            read_bundle(&path).unwrap()
        };
        assert_eq!(summary.evidence_format, 2);
        assert_eq!(records.len(), 1);
        assert_eq!(summary.providers[0].name, "Ghidra");
    }

    #[test]
    fn mapping_preserves_evidence_identity_and_confidence() {
        let record = &fixture_bundle()["records"][0];
        let body = map_record(record).unwrap();
        assert_eq!(
            body.evidence_id.as_deref(),
            Some("ev_8b7e0bda39f7f5f8c0098971e66f21808693be6b901808d821cc8b5c786e4b2e")
        );
        assert_eq!(body.confidence, Confidence::Observed);
        assert_eq!(body.source, EvidenceSource::Binary);
        assert_eq!(body.tool.as_deref(), Some("Ghidra"));
        assert!(body.raw.is_some(), "raw payload must be preserved");
    }

    #[test]
    fn missing_confidence_is_not_promoted_to_observed() {
        let mut record = fixture_bundle()["records"][0].clone();
        record.as_object_mut().unwrap().remove("confidence");
        let body = map_record(&record).unwrap();
        assert_eq!(body.confidence, Confidence::Inferred);
    }

    #[test]
    fn unsupported_format_is_rejected_with_guidance() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.json");
        std::fs::write(&path, r#"{"evidence_format":1,"records":[]}"#).unwrap();
        let error = read_bundle(&path).unwrap_err();
        assert!(error.message.contains("not supported"));
    }

    #[test]
    fn import_is_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bundle.json");
        write_fixture_bundle(&path).unwrap();
        let mut store = Store::open_in_memory("p").unwrap();
        let (_, first) = import_bundle(&mut store, &path).unwrap();
        let (_, second) = import_bundle(&mut store, &path).unwrap();
        assert_eq!(first.created.get("evidence"), Some(&1), "first: {first:?}");
        assert_eq!(
            second.created.values().sum::<usize>(),
            0,
            "second import must create nothing: {second:?}"
        );
    }
}
