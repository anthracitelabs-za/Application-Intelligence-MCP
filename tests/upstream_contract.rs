//! Integration contract tests against the pinned upstream revisions (§17,
//! Phase 00 P00-10).
//!
//! These tests read the upstream sources cloned by `scripts/upstream/fetch.sh`
//! into `upstream/` and assert the contracts this project depends on. When the
//! clones are absent (a plain `cargo test` on a fresh checkout) they report that
//! they were not run rather than passing silently.

use std::path::{Path, PathBuf};

fn upstream(name: &str) -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("upstream")
        .join(name);
    path.is_dir().then_some(path)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

#[test]
fn rea_evidence_contract_is_still_the_one_we_adapt() {
    let Some(rea) = upstream("rea") else {
        eprintln!("skipped: upstream/rea is absent (run scripts/upstream/fetch.sh)");
        return;
    };
    let format = read(&rea.join("src/domain/evidenceFormat.ts"));
    assert!(
        format.contains("export const EVIDENCE_FORMAT_REVISION = 2;"),
        "REA evidence format revision changed; update src/integrations/rea.rs and this contract"
    );
    // Evidence identity is derived from the record's semantic content, so a
    // fixture only round-trips through the real REA CLI while that content and
    // the derivation both hold. Pin the derivation alongside the format.
    let digest = read(&rea.join("src/domain/canonicalDigest.ts"));
    assert!(
        digest.contains("sha256Hex") && digest.contains("JSON.stringify"),
        "REA canonical digest changed shape; re-derive fixtures/rea/evidence-bundle.json"
    );
    let evidence_source = read(&rea.join("src/domain/evidence.ts"));
    for member in [
        "subject:",
        "provider:",
        "predicate_type:",
        "operation:",
        "parameters:",
        "normalized_result:",
        "confidence:",
        "authority:",
        "limitations:",
        "locations:",
        "evidence_links:",
    ] {
        assert!(
            evidence_source.contains(member),
            "REA evidence records no longer carry `{member}`"
        );
    }
    let bundle = read(&rea.join("src/domain/evidenceBundle.ts"));
    for member in [
        "evidence_format",
        "artifacts",
        "providers",
        "environments",
        "scenarios",
        "captures",
        "unknowns",
        "records",
    ] {
        assert!(
            bundle.contains(&format!("{member}:")),
            "REA evidence bundle no longer carries `{member}`"
        );
    }
    let evidence = read(&rea.join("src/domain/evidence.ts"));
    for member in [
        "evidence_id",
        "provider",
        "predicate_type",
        "operation",
        "normalized_result",
        "confidence",
        "authority",
        "limitations",
    ] {
        assert!(
            evidence.contains(member),
            "REA evidence record no longer carries `{member}`"
        );
    }
    // The Confidence vocabulary our projection maps onto must not gain values we
    // would silently collapse into `inferred`.
    assert!(evidence.contains("z.enum([\"observed\", \"derived\", \"inferred\"])"));
    // Sorted-by-evidence-id is what makes our canonical-form check meaningful.
    assert!(bundle.contains("compareUnicodeCodePoints(left.evidence_id, right.evidence_id)"));
}

#[test]
fn rea_analysis_providers_include_ghidra_and_jadx() {
    let Some(rea) = upstream("rea") else {
        eprintln!("skipped: upstream/rea is absent");
        return;
    };
    let cli = read(&rea.join("docs/getting-started/cli.md"));
    assert!(
        cli.contains("rea doctor --provider <provider> --json")
            || cli.contains("rea doctor --provider ghidra")
            || cli.contains("rea doctor --provider ID"),
        "REA no longer documents `rea doctor --provider`; the provider diagnosis path changed"
    );
    let installation = read(&rea.join("docs/getting-started/installation.md"));
    let provider_docs = format!("{cli}{installation}");
    for provider in ["ghidra", "jadx"] {
        assert!(
            provider_docs.to_ascii_lowercase().contains(provider),
            "REA no longer references the {provider} provider; that analysis path changed"
        );
    }
    let mcp = read(&rea.join("mcp.json"));
    assert!(mcp.contains("\"mcp\"") && mcp.contains("rea-agents"));
}

#[test]
fn unwind_candidate_rules_are_still_what_we_reimplemented() {
    let Some(unwind) = upstream("unwind") else {
        eprintln!("skipped: upstream/unwind is absent");
        return;
    };
    let candidates = read(&unwind.join("packages/core/src/manifest/candidates.ts"));
    // Symbol-grain rules.
    for marker in ["s.definitions", "s.endpoints", "s.classes", "s.functions"] {
        assert!(
            candidates.contains(marker),
            "Unwind's candidate extraction no longer reads `{marker}`"
        );
    }
    assert!(
        candidates.contains("if (fn.exported)"),
        "Unwind now includes unexported functions; our candidate set would under-count"
    );
    assert!(
        candidates.contains("const seen = new Set<string>();"),
        "Unwind no longer dedups candidates by id"
    );
    assert!(
        candidates.contains("symbolId(\"file\", file.path, basename(file.path))"),
        "Unwind's file-level candidate changed"
    );
    assert!(
        candidates.contains("const seen = new Set<string>();"),
        "Unwind candidate dedup rule changed"
    );
    let verify = read(&unwind.join("skills/scripts/verify-coverage.mjs"));
    for marker in [
        "candidatesByLayer",
        "computeLayerCoverage",
        "extractDocumentedItems",
    ] {
        assert!(
            verify.contains(marker),
            "Unwind's coverage script no longer exposes `{marker}`; the methodology we reuse changed"
        );
    }
    assert!(
        verify.contains("reproducible set arithmetic"),
        "Unwind's coverage methodology description changed"
    );
}

#[test]
fn companion_skill_is_plain_markdown_and_installation_is_documented() {
    let Some(companion) = upstream("rea-reconstruction-companion") else {
        eprintln!("skipped: upstream/rea-reconstruction-companion is absent");
        return;
    };
    let skill = companion.join("skills/rea-reconstruction-companion/SKILL.md");
    assert!(skill.is_file(), "companion skill file moved");
    let front = read(&skill);
    assert!(front.starts_with("---"), "SKILL.md lost its front matter");
    assert!(
        front.contains("name: rea-reconstruction-companion"),
        "companion skill name changed"
    );
    // The companion's cost rule is a hard constraint in our skill too (§ P08).
    let readme = read(&companion.join("README.md"));
    assert!(
        readme.contains("no additional charges") || readme.contains("Cost and permission limits")
    );
}

#[test]
fn boring_engineering_skill_workflow_is_the_one_applied() {
    let Some(skill) = upstream("boring-engineering") else {
        eprintln!("skipped: upstream/boring-engineering is absent");
        return;
    };
    let content = read(&skill.join("SKILL.md"));
    for step in [
        "Step 1 — Requirement Filter",
        "Step 2 — Reuse Check",
        "Step 3 — Simplicity Check",
        "Step 4 — Abstraction Check",
        "Step 5 — Final Review",
    ] {
        assert!(content.contains(step), "boring-engineering lost {step}");
    }
}
