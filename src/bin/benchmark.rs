//! P11-10: large-investigation performance characterisation.
//!
//! This generates deterministic synthetic investigation graphs and measures the
//! operations whose cost grows with the graph. It needs no proprietary application,
//! which is the point: performance can be characterised independently of whether an
//! authorised benchmark is available.
//!
//! What this is NOT: an acceptance test. A synthetic graph has no ground truth, no
//! behavioural contracts and no hidden rules. It measures our cost curves and
//! nothing else. Real acceptance needs the Level 1 reference application and an
//! independent evaluator — see docs/benchmark.md.
//!
//! Usage:
//!     cargo run --release --bin benchmark -- --records 1000 5000 20000
//!     cargo run --release --bin benchmark -- --records 5000 --json results.json
//!
//! The workload is a pure function of the seed, so two runs on the same machine
//! produce the same graph and the numbers are comparable.

use std::path::PathBuf;
use std::time::Instant;

use application_intelligence_mcp::model::*;
use application_intelligence_mcp::project::Workspace;
use application_intelligence_mcp::project::{Project, ProjectInfo};
use serde_json::json;

/// A deterministic xorshift, so the workload needs no dependency and is reproducible
/// from the seed alone.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next() as usize) % items.len()]
    }
}

fn millis(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

/// Measured quantities for one graph size.
#[derive(Default)]
struct Measurements {
    records: usize,
    relationships: usize,
    ingest_ms: f64,
    traversal_ms: f64,
    search_ms: f64,
    coverage_ms: f64,
    validate_ms: f64,
    revalidate_ms: f64,
    export_ms: f64,
    database_bytes: u64,
    artifact_bytes: u64,
    export_bytes: u64,
}

fn directory_size(path: &std::path::Path) -> u64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            match entry.metadata() {
                Ok(metadata) if metadata.is_dir() => total += directory_size(&entry.path()),
                Ok(metadata) => total += metadata.len(),
                Err(_) => {}
            }
        }
    }
    total
}

/// Builds a project with `records` entities and roughly two relationships each.
fn build(workspace: &Workspace, slug: &str, records: usize, seed: u64) -> (Project, Measurements) {
    let mut measurements = Measurements {
        records,
        ..Default::default()
    };
    let info = ProjectInfo {
        slug: slug.to_string(),
        name: format!("benchmark-{records}"),
        reference_application: "synthetic benchmark".into(),
        platforms: vec!["benchmark".into()],
        reference_build: Some("1.0.0".into()),
        created_at: String::new(),
        updated_at: String::new(),
        authorization: None,
    };
    let mut project = Project::create(workspace, info).expect("project created");
    let mut rng = Rng(seed);

    let capabilities: Vec<&str> = vec![
        "compress", "extract", "encrypt", "rotate", "merge", "split", "convert", "render", "index",
        "search", "export", "import", "sync", "validate", "repair", "estimate",
    ];
    let domains = [
        Domain::Capabilities,
        Domain::Behaviour,
        Domain::Architecture,
        Domain::Implementation,
        Domain::Interfaces,
        Domain::Processing,
    ];

    // Pre-generate the edges so a record can be created with its relationships in
    // one transaction, which is how the real ingest path works (AT-07).
    let mut edges: Vec<Vec<usize>> = vec![Vec::new(); records];
    for (index, slot) in edges.iter_mut().enumerate() {
        for _ in 0..2 {
            let target = (rng.next() as usize) % records;
            if target != index {
                slot.push(target);
            }
        }
    }

    let start = Instant::now();
    let mut ids: Vec<String> = Vec::with_capacity(records);
    for (index, slot) in edges.iter().enumerate() {
        let entity = EntityBody {
            entity_type: "capability".into(),
            domain: *rng.pick(&domains),
            description: Some(format!(
                "synthetic capability {index} performing {}",
                rng.pick(&capabilities)
            )),
            attributes: Some(json!({"ordinal": index})),
            scope: None,
            aliases: Vec::new(),
        };
        // A relationship needs its target to exist, so edges point backwards only.
        let relationships: Vec<(RelationType, String)> = slot
            .iter()
            .filter(|target| **target < index && !ids.is_empty())
            .map(|target| (RelationType::Contains, ids[*target].clone()))
            .collect();
        let (record, _created) = project
            .store
            .ingest_with(
                Body::Entity(entity),
                &format!("capability {index}"),
                None,
                &relationships,
            )
            .expect("entity ingested");
        measurements.relationships += relationships.len();
        ids.push(record.id);
    }
    measurements.ingest_ms = millis(start);
    measurements.database_bytes =
        directory_size(&workspace.project_dir(slug).expect("project dir"));

    let start = Instant::now();
    let mut seen = 0;
    for id in &ids {
        let (outgoing, incoming) = project.store.relationships_of(id).expect("relationships");
        seen += outgoing.len() + incoming.len();
    }
    measurements.traversal_ms = millis(start);
    // Every written edge is visible from at least one of its endpoints.
    assert!(
        seen >= measurements.relationships,
        "traversal saw {seen} edge ends for {} written edges",
        measurements.relationships
    );

    (project, measurements)
}

fn measure(
    project: &Project,
    workspace: &Workspace,
    mut measurements: Measurements,
    root: &std::path::Path,
) -> Measurements {
    let start = Instant::now();
    let hits = project
        .store
        .search("capability", None, 100)
        .expect("search");
    measurements.search_ms = millis(start);
    assert!(!hits.is_empty());

    let start = Instant::now();
    let page = project
        .store
        .list(Some(RecordKind::Entity), None, None, 0, 100)
        .expect("list");
    measurements.coverage_ms = millis(start);
    assert!(!page.0.is_empty());

    let start = Instant::now();
    let report = application_intelligence_mcp::validate::run(project, &json!({"scope": "all"}))
        .expect("validate");
    measurements.validate_ms = millis(start);
    assert!(report["gates"].is_array());

    let start = Instant::now();
    let pending = project.store.revalidation_pending().expect("revalidation");
    measurements.revalidate_ms = millis(start);
    let _ = pending;
    assert!(measurements.revalidate_ms >= 0.0);

    let start = Instant::now();
    let package = application_intelligence_mcp::export::export(
        project,
        workspace,
        &json!({"allow_incomplete": true}),
    )
    .expect("export");
    measurements.export_ms = millis(start);
    measurements.export_bytes = directory_size(std::path::Path::new(&package.package_dir));
    measurements.artifact_bytes = directory_size(root);

    measurements
}

fn main() {
    let mut sizes = vec![200usize, 1000];
    let mut json_out: Option<PathBuf> = None;
    let mut seed = 0xA17E_C0DE_u64;
    let mut args = std::env::args().skip(1).peekable();
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--records" => {
                sizes.clear();
                while let Some(value) = args.peek().and_then(|v| v.parse::<usize>().ok()) {
                    sizes.push(value);
                    args.next();
                }
            }
            "--seed" => {
                if let Some(value) = args.next().and_then(|v| v.parse().ok()) {
                    seed = value;
                }
            }
            "--json" => json_out = args.next().map(PathBuf::from),
            other => {
                eprintln!("unknown argument '{other}'");
                std::process::exit(2);
            }
        }
    }
    if sizes.is_empty() {
        eprintln!("--records needs at least one size");
        std::process::exit(2);
    }

    let root = std::env::temp_dir().join(format!("ai-mcp-benchmark-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("benchmark workspace");

    println!("environment:");
    println!("  os: {}", std::env::consts::OS);
    println!("  arch: {}", std::env::consts::ARCH);
    println!(
        "  profile: {}",
        if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
    );
    println!("  seed: {seed}");
    println!();
    println!(
        "{:>8} {:>9} {:>10} {:>10} {:>9} {:>9} {:>10} {:>10} {:>10}",
        "records",
        "rels",
        "ingest",
        "traverse",
        "search",
        "coverage",
        "validate",
        "revalidate",
        "export"
    );

    let mut results = Vec::new();
    for size in sizes {
        // Each measurement publishes a build-package/ at its workspace root. Keep
        // scales in separate workspaces: sharing one root makes the second export
        // correctly refuse to replace the first project's package (REV-008).
        let workspace_root = root.join(format!("records-{size}"));
        std::fs::create_dir_all(&workspace_root).expect("size-specific benchmark workspace");
        let workspace = Workspace::open(&workspace_root).expect("workspace");
        let slug = format!("bench-{size}");
        let (project, measurements) = build(&workspace, &slug, size, seed);
        let measurements = measure(&project, &workspace, measurements, &workspace_root);
        println!(
            "{:>8} {:>9} {:>9.0}ms {:>9.0}ms {:>8.0}ms {:>8.0}ms {:>9.0}ms {:>9.0}ms {:>9.0}ms",
            measurements.records,
            measurements.relationships,
            measurements.ingest_ms,
            measurements.traversal_ms,
            measurements.search_ms,
            measurements.coverage_ms,
            measurements.validate_ms,
            measurements.revalidate_ms,
            measurements.export_ms,
        );
        results.push(json!({
            "records": measurements.records,
            "relationships": measurements.relationships,
            "ingest_ms": measurements.ingest_ms,
            "traversal_ms": measurements.traversal_ms,
            "search_ms": measurements.search_ms,
            "coverage_ms": measurements.coverage_ms,
            "validate_ms": measurements.validate_ms,
            "revalidate_ms": measurements.revalidate_ms,
            "export_ms": measurements.export_ms,
            "database_bytes": measurements.database_bytes,
            "artifact_bytes": measurements.artifact_bytes,
            "export_bytes": measurements.export_bytes,
        }));
    }

    let payload = json!({
        "schema": "application-intelligence/benchmark@1",
        "kind": "synthetic characterisation",
        "not_acceptance": "This measures cost curves on a generated graph. It is not an \
                           investigation of a real application and confers no acceptance.",
        "seed": seed,
        "environment": {
            "os": std::env::consts::OS,
            "arch": std::env::consts::ARCH,
            "profile": if cfg!(debug_assertions) { "debug" } else { "release" },
        },
        "results": results,
    });
    if let Some(path) = json_out {
        std::fs::write(&path, serde_json::to_string_pretty(&payload).unwrap())
            .expect("write results");
        println!("\nresults written to {}", path.display());
    }
    let _ = std::fs::remove_dir_all(&root);
}
