//! Canonical information model (§8).
//!
//! Twelve logical record families share one storage shape: identity, kind,
//! typed body and status. The bodies below are the authoritative definitions of
//! what an agent may record; anything not represented here cannot be ingested.

use std::fmt;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// The twelve record families of §8.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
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
}

impl RecordKind {
    pub const ALL: [Self; 12] = [
        Self::Entity,
        Self::Claim,
        Self::Evidence,
        Self::Inventory,
        Self::Gap,
        Self::Requirement,
        Self::Contract,
        Self::Decision,
        Self::Task,
        Self::Test,
        Self::Result,
        Self::Obligation,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Entity => "entity",
            Self::Claim => "claim",
            Self::Evidence => "evidence",
            Self::Inventory => "inventory",
            Self::Gap => "gap",
            Self::Requirement => "requirement",
            Self::Contract => "contract",
            Self::Decision => "decision",
            Self::Task => "task",
            Self::Test => "test",
            Self::Result => "result",
            Self::Obligation => "obligation",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.as_str() == raw)
            .ok_or_else(|| {
                Error::invalid(format!(
                    "unknown record kind '{raw}'; expected one of {}",
                    Self::ALL.map(Self::as_str).join(", ")
                ))
            })
    }

    /// Permanent identifier prefix. Entities derive theirs from their type so
    /// `CAP-000042` and `CMP-000014` read the way the specification writes them.
    pub fn prefix(self, entity_type: Option<&str>) -> String {
        match self {
            Self::Entity => {
                // Abbreviate long type names (`capability` -> `CAP`) so entity
                // identifiers stay short and readable; short types keep their
                // own first three letters.
                match entity_type
                    .map(crate::ids::id_fragment)
                    .unwrap_or_default()
                    .as_str()
                {
                    "" => "ENT".to_string(),
                    // Established abbreviations keep the specification's examples.
                    "CAPABILITY" => "CAP".to_string(),
                    "COMPONENT" => "CMP".to_string(),
                    other => other.chars().take(3).collect(),
                }
            }
            Self::Claim => "CLM".into(),
            Self::Evidence => "EVD".into(),
            Self::Inventory => "INV".into(),
            Self::Gap => "GAP".into(),
            Self::Requirement => "REQ".into(),
            Self::Contract => "CTR".into(),
            Self::Decision => "DEC".into(),
            Self::Task => "TSK".into(),
            Self::Test => "TST".into(),
            Self::Result => "RES".into(),
            Self::Obligation => "OBL".into(),
        }
    }
}

impl fmt::Display for RecordKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The twenty mapping domains of §6. They are a coverage checklist; records are
/// tagged with them, never duplicated per domain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum Domain {
    #[serde(rename = "MAP-01")]
    Identity,
    #[serde(rename = "MAP-02")]
    Capabilities,
    #[serde(rename = "MAP-03")]
    Behaviour,
    #[serde(rename = "MAP-04")]
    UserInterface,
    #[serde(rename = "MAP-05")]
    UserExperience,
    #[serde(rename = "MAP-06")]
    Architecture,
    #[serde(rename = "MAP-07")]
    Implementation,
    #[serde(rename = "MAP-08")]
    Dependencies,
    #[serde(rename = "MAP-09")]
    PlatformIntegration,
    #[serde(rename = "MAP-10")]
    Interfaces,
    #[serde(rename = "MAP-11")]
    DataArchitecture,
    #[serde(rename = "MAP-12")]
    Persistence,
    #[serde(rename = "MAP-13")]
    Processing,
    #[serde(rename = "MAP-14")]
    Network,
    #[serde(rename = "MAP-15")]
    Security,
    #[serde(rename = "MAP-16")]
    Configuration,
    #[serde(rename = "MAP-17")]
    Commercial,
    #[serde(rename = "MAP-18")]
    Operational,
    #[serde(rename = "MAP-19")]
    Compatibility,
    #[serde(rename = "MAP-20")]
    Verification,
}

impl Domain {
    pub const ALL: [Self; 20] = [
        Self::Identity,
        Self::Capabilities,
        Self::Behaviour,
        Self::UserInterface,
        Self::UserExperience,
        Self::Architecture,
        Self::Implementation,
        Self::Dependencies,
        Self::PlatformIntegration,
        Self::Interfaces,
        Self::DataArchitecture,
        Self::Persistence,
        Self::Processing,
        Self::Network,
        Self::Security,
        Self::Configuration,
        Self::Commercial,
        Self::Operational,
        Self::Compatibility,
        Self::Verification,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Identity => "MAP-01",
            Self::Capabilities => "MAP-02",
            Self::Behaviour => "MAP-03",
            Self::UserInterface => "MAP-04",
            Self::UserExperience => "MAP-05",
            Self::Architecture => "MAP-06",
            Self::Implementation => "MAP-07",
            Self::Dependencies => "MAP-08",
            Self::PlatformIntegration => "MAP-09",
            Self::Interfaces => "MAP-10",
            Self::DataArchitecture => "MAP-11",
            Self::Persistence => "MAP-12",
            Self::Processing => "MAP-13",
            Self::Network => "MAP-14",
            Self::Security => "MAP-15",
            Self::Configuration => "MAP-16",
            Self::Commercial => "MAP-17",
            Self::Operational => "MAP-18",
            Self::Compatibility => "MAP-19",
            Self::Verification => "MAP-20",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Identity => "application identity",
            Self::Capabilities => "functional capabilities",
            Self::Behaviour => "behaviour",
            Self::UserInterface => "user interface",
            Self::UserExperience => "user experience",
            Self::Architecture => "architecture",
            Self::Implementation => "implementation",
            Self::Dependencies => "dependencies",
            Self::PlatformIntegration => "platform integration",
            Self::Interfaces => "interfaces",
            Self::DataArchitecture => "data architecture",
            Self::Persistence => "persistence",
            Self::Processing => "processing",
            Self::Network => "network and cloud",
            Self::Security => "security and privacy",
            Self::Configuration => "configuration",
            Self::Commercial => "commercial systems",
            Self::Operational => "operational behaviour",
            Self::Compatibility => "compatibility",
            Self::Verification => "verification",
        }
    }
}

/// Relationship vocabulary of §8.3. Deliberately closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RelationType {
    Contains,
    ImplementedBy,
    DependsOn,
    Invokes,
    Consumes,
    Produces,
    ReadsFrom,
    WritesTo,
    Triggers,
    TransitionsTo,
    RestrictedBy,
    SupportedBy,
    DerivedFrom,
    VerifiedBy,
    /// Added after real investigations needed to order work and to link test
    /// results to the test they executed (§8.3 allows evidence-driven growth).
    Precedes,
    /// Links a result to the test it observed.
    Executes,
    /// Links a gap to the record whose investigation produced it.
    Concerns,
    /// Two claims that cannot both hold (§7.4, AT-03). Both survive; the link is
    /// what makes the disagreement reviewable instead of silent.
    Contradicts,
}

impl RelationType {
    pub const ALL: [Self; 18] = [
        Self::Contains,
        Self::ImplementedBy,
        Self::DependsOn,
        Self::Invokes,
        Self::Consumes,
        Self::Produces,
        Self::ReadsFrom,
        Self::WritesTo,
        Self::Triggers,
        Self::TransitionsTo,
        Self::RestrictedBy,
        Self::SupportedBy,
        Self::DerivedFrom,
        Self::VerifiedBy,
        Self::Precedes,
        Self::Executes,
        Self::Concerns,
        Self::Contradicts,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Contains => "contains",
            Self::ImplementedBy => "implemented_by",
            Self::DependsOn => "depends_on",
            Self::Contradicts => "contradicts",
            Self::Invokes => "invokes",
            Self::Consumes => "consumes",
            Self::Produces => "produces",
            Self::ReadsFrom => "reads_from",
            Self::WritesTo => "writes_to",
            Self::Triggers => "triggers",
            Self::TransitionsTo => "transitions_to",
            Self::RestrictedBy => "restricted_by",
            Self::SupportedBy => "supported_by",
            Self::DerivedFrom => "derived_from",
            Self::VerifiedBy => "verified_by",
            Self::Precedes => "precedes",
            Self::Executes => "executes",
            Self::Concerns => "concerns",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|relation| relation.as_str() == raw)
            .ok_or_else(|| {
                Error::invalid(format!(
                    "unknown relationship type '{raw}'; expected one of {}",
                    Self::ALL.map(Self::as_str).join(", ")
                ))
            })
    }
}

impl fmt::Display for RelationType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Which authority an observation comes from (§7.4). The source constrains what
/// conclusion is permitted, so it is recorded, not inferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceSource {
    Documentation,
    Binary,
    SourceCode,
    Runtime,
    Dependency,
    Interface,
    Package,
    Test,
    Other,
}

impl EvidenceSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Documentation => "documentation",
            Self::Binary => "binary",
            Self::SourceCode => "source_code",
            Self::Runtime => "runtime",
            Self::Dependency => "dependency",
            Self::Interface => "interface",
            Self::Package => "package",
            Self::Test => "test",
            Self::Other => "other",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        [
            Self::Documentation,
            Self::Binary,
            Self::SourceCode,
            Self::Runtime,
            Self::Dependency,
            Self::Interface,
            Self::Package,
            Self::Test,
            Self::Other,
        ]
        .into_iter()
        .find(|source| source.as_str() == raw)
        .ok_or_else(|| Error::invalid(format!("unknown evidence source '{raw}'")))
    }
}

/// Evidence confidence (§8.2, §7.4): never silently upgraded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    Observed,
    Derived,
    Inferred,
}

impl Confidence {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Observed => "observed",
            Self::Derived => "derived",
            Self::Inferred => "inferred",
        }
    }
}

/// A discovery method the specification requires the investigation to account
/// for (§7, AUD-004/022).
///
/// The eight inventory sources say where an item came from. They do not say which
/// *methods* were attempted, and two of the specification's nine methods — Ghidra
/// static analysis and controlled behavioural testing — produce no inventory
/// source of their own. Recording obligations as their own family is what lets the
/// gate ask "was this attempted" rather than inferring it from item counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveryMethod {
    /// §7.1: official manuals, release notes, support and developer documentation.
    Documentation,
    /// §7.2: authorized application artifacts, components and dependencies.
    Package,
    /// §7.2: REA, Ghidra and JADX static analysis of native and DEX binaries.
    StaticAnalysis,
    /// §7.1/§7.2: source analysis through Unwind and Tree-sitter.
    SourceAnalysis,
    /// §7.3: runtime exploration through platform automation.
    RuntimeExploration,
    /// §7.3: controlled behavioural testing (Maestro and equivalent).
    ControlledTesting,
    /// §7.1: technical research on dependencies, standards and options.
    TechnicalResearch,
    /// §7.4: reconciling findings across sources rather than accepting one.
    EvidenceReconciliation,
    /// Dependency and interface inventory as its own method.
    DependencyAnalysis,
}

impl DiscoveryMethod {
    pub const ALL: [Self; 9] = [
        Self::Documentation,
        Self::Package,
        Self::StaticAnalysis,
        Self::SourceAnalysis,
        Self::RuntimeExploration,
        Self::ControlledTesting,
        Self::TechnicalResearch,
        Self::EvidenceReconciliation,
        Self::DependencyAnalysis,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Documentation => "documentation",
            Self::Package => "package",
            Self::StaticAnalysis => "static_analysis",
            Self::SourceAnalysis => "source_analysis",
            Self::RuntimeExploration => "runtime_exploration",
            Self::ControlledTesting => "controlled_testing",
            Self::TechnicalResearch => "technical_research",
            Self::EvidenceReconciliation => "evidence_reconciliation",
            Self::DependencyAnalysis => "dependency_analysis",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.as_str() == raw)
    }

    /// The upstream tool that must actually run for this method to be completed,
    /// when the method depends on one (AUD-025).
    ///
    /// Documentation research and evidence reconciliation need no tool. Static
    /// analysis needs Ghidra, REA or JADX; source analysis needs Unwind; runtime
    /// exploration and controlled testing need the automation stack. Marking any of
    /// those completed without a run that reached the application is the claim this
    /// returns the tool name for.
    pub fn requires_tool(self) -> Option<&'static str> {
        match self {
            Self::StaticAnalysis => Some("ghidra"),
            Self::SourceAnalysis => Some("unwind"),
            Self::RuntimeExploration => Some("companion"),
            Self::ControlledTesting => Some("maestro"),
            _ => None,
        }
    }

    /// The spec section that establishes the obligation, so a failure can point at
    /// the requirement rather than at a rule someone invented.
    pub fn spec_reference(self) -> &'static str {
        match self {
            Self::Documentation | Self::TechnicalResearch => "§7.1",
            Self::Package | Self::StaticAnalysis => "§7.2",
            Self::SourceAnalysis => "§7.1/§7.2",
            Self::RuntimeExploration | Self::ControlledTesting => "§7.3",
            Self::EvidenceReconciliation => "§7.4",
            Self::DependencyAnalysis => "§7.2",
        }
    }
}

/// The state of one discovery obligation.
///
/// The six states are the ones the directive names. `AuthorisedExclusion` is
/// distinct from `NotApplicable` on purpose: the first is a scope decision the
/// owner made, the second is a claim that the method cannot apply to this
/// application, and conflating them would let an agent declare its own scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObligationState {
    Pending,
    InProgress,
    Completed,
    Blocked,
    AuthorisedExclusion,
    NotApplicable,
}

impl ObligationState {
    pub const ALL: [Self; 6] = [
        Self::Pending,
        Self::InProgress,
        Self::Completed,
        Self::Blocked,
        Self::AuthorisedExclusion,
        Self::NotApplicable,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::InProgress => "in_progress",
            Self::Completed => "completed",
            Self::Blocked => "blocked",
            Self::AuthorisedExclusion => "authorised_exclusion",
            Self::NotApplicable => "not_applicable",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }
}

/// How an upstream tool's output came to exist (AUD-025).
///
/// These are not degrees of the same thing. A contract test proves the adapter
/// parses a bundle; a live run proves the tool observed the reference application.
/// Reporting them under one heading is how "the Ghidra integration works" comes to
/// mean "the Ghidra parser works".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    /// The tool ran against the reference application, now.
    Live,
    /// A previously recorded run, replayed from its output.
    Recorded,
    /// The adapter was exercised against a known bundle; nothing was observed.
    ContractTest,
    /// A bundle checked into the repository, of unknown provenance.
    Fixture,
    /// Two implementations compared against each other.
    Differential,
    /// An end-to-end exercise through the whole path.
    E2e,
}

impl RunKind {
    pub const ALL: [Self; 6] = [
        Self::Live,
        Self::Recorded,
        Self::ContractTest,
        Self::Fixture,
        Self::Differential,
        Self::E2e,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Recorded => "recorded",
            Self::ContractTest => "contract_test",
            Self::Fixture => "fixture",
            Self::Differential => "differential",
            Self::E2e => "e2e",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == raw)
    }

    /// Whether this kind observed the reference application.
    ///
    /// Only a live run and an end-to-end run against the application do. A fixture
    /// or a contract test says the software works, not that the application was
    /// examined — the distinction AUD-025 exists to preserve.
    pub fn observes_reference(self) -> bool {
        matches!(self, Self::Live | Self::E2e)
    }
}

/// One recorded upstream execution.
#[derive(Debug, Clone)]
pub struct UpstreamRun {
    pub tool: String,
    pub kind: RunKind,
    pub tool_version: Option<String>,
    pub runner_id: Option<String>,
    pub executed_at: String,
    pub input: String,
    pub outcome: String,
    pub detail: String,
}

impl UpstreamRun {
    /// A reported successful observation, not independently authenticated execution.
    pub fn reports_successful_observation(&self) -> bool {
        self.kind.observes_reference()
            && self.outcome == "succeeded"
            && self
                .tool_version
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
            && self
                .runner_id
                .as_deref()
                .is_some_and(|value| !value.trim().is_empty())
    }
}

/// What the database holds for one discovery obligation.
#[derive(Debug, Clone)]
pub struct RecordedObligation {
    pub id: String,
    pub state: String,
    pub rationale: String,
}

fn default_status_for(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::Entity => "uninvestigated",
        RecordKind::Claim => "unreconciled",
        RecordKind::Evidence => "recorded",
        RecordKind::Inventory => "unaccounted",
        RecordKind::Gap => "open",
        RecordKind::Requirement => "draft",
        RecordKind::Contract => "draft",
        RecordKind::Decision => "proposed",
        RecordKind::Task => "todo",
        RecordKind::Test => "defined",
        RecordKind::Result => "not_run",
        RecordKind::Obligation => "pending",
    }
}

/// Status vocabulary per record family. Closed sets keep reporting honest.
pub fn status_allowed(kind: RecordKind, status: &str) -> bool {
    let allowed: &[&str] = match kind {
        RecordKind::Entity => &["uninvestigated", "partial", "sufficient", "blocked"],
        RecordKind::Claim => &["unreconciled", "supported", "contradicted", "uncertain"],
        RecordKind::Evidence => &["recorded", "superseded"],
        RecordKind::Inventory => &[
            "unaccounted",
            "in_progress",
            "accounted",
            "excluded",
            "inaccessible",
        ],
        RecordKind::Gap => &["open", "resolved", "accepted", "blocked"],
        RecordKind::Requirement => &["draft", "specified", "verified"],
        RecordKind::Contract => &["draft", "approved"],
        RecordKind::Decision => &["proposed", "approved", "rejected"],
        RecordKind::Task => &["todo", "in_progress", "done", "blocked"],
        RecordKind::Test => &["defined", "passed", "failed", "not_run"],
        RecordKind::Result => &["passed", "failed", "blocked", "not_run"],
        RecordKind::Obligation => &[
            "pending",
            "in_progress",
            "completed",
            "blocked",
            "authorised_exclusion",
            "not_applicable",
        ],
    };
    allowed.contains(&status)
}

// ---------------------------------------------------------------------------
// Bodies. One struct per record family; these are the ingestible vocabulary.
// ---------------------------------------------------------------------------

/// Entity types observed in real investigations. Free-form beyond these is
/// rejected so the catalogue stays queryable.
pub const ENTITY_TYPES: &[&str] = &[
    "application",
    "capability",
    "component",
    "module",
    "service",
    "screen",
    "control",
    "dialog",
    "menu",
    "gesture",
    "workflow",
    "data_model",
    "data_field",
    "table",
    "file_format",
    "interface",
    "api",
    "event",
    "algorithm",
    "pipeline",
    "library",
    "sdk",
    "runtime",
    "native_api",
    "hardware_interface",
    "storage",
    "cache",
    "setting",
    "feature_flag",
    "permission",
    "subscription",
    "entitlement",
    "platform",
    "build",
    "environment",
    "function",
    "symbol",
    "execution_path",
    "state",
    "constraint",
    "error",
    "test_fixture",
];

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct EntityBody {
    /// One of `ENTITY_TYPES`.
    #[serde(rename = "type")]
    pub entity_type: String,
    /// One of the twenty domains (`MAP-01`..`MAP-20`); required, so coverage is
    /// never blind to where a record sits.
    pub domain: Domain,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Short, queryable facts (for example `{"signature": "void edit(Text)"}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attributes: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Scope {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_build: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
}

impl EntityBody {
    pub fn validate(&self) -> Result<()> {
        if !ENTITY_TYPES.contains(&self.entity_type.as_str()) {
            return Err(Error::invalid(format!(
                "unknown entity type '{}'; expected one of {}",
                self.entity_type,
                ENTITY_TYPES.join(", ")
            )));
        }
        if let Some(attributes) = &self.attributes
            && !attributes.is_object()
        {
            return Err(Error::invalid("entity.attributes must be an object"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ClaimBody {
    /// What is asserted, in one sentence.
    pub statement: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<Domain>,
    /// Identifiers of the records this claim is about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subject_refs: Vec<String>,
    /// Anything that would make the claim false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub falsified_by: Option<String>,
    /// Set when another claim contradicts this one (§7.4, AT-03).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contradicts: Vec<String>,
}

impl ClaimBody {
    pub fn validate(&self) -> Result<()> {
        if self.statement.trim().is_empty() {
            return Err(Error::invalid("claim.statement must not be empty"));
        }
        Ok(())
    }
}

/// The typed projection of an evidence record (§8.2). `raw` keeps the complete
/// upstream payload so re-import is lossless and auditable.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct EvidenceBody {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_id: Option<String>,
    pub source: EvidenceSource,
    pub source_locator: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_version: Option<String>,
    pub collection_method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_version: Option<String>,
    pub observation: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limitations: Vec<String>,
    pub confidence: Confidence,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<serde_json::Value>,
}

impl EvidenceBody {
    pub fn validate(&self) -> Result<()> {
        if self.source_locator.trim().is_empty() {
            return Err(Error::invalid("evidence.source_locator must not be empty"));
        }
        if self.observation.trim().is_empty() {
            return Err(Error::invalid("evidence.observation must not be empty"));
        }
        if self.collection_method.trim().is_empty() {
            return Err(Error::invalid(
                "evidence.collection_method must describe how the observation was obtained",
            ));
        }
        if let Some(hash) = &self.artifact_hash {
            let valid = hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit());
            if !valid {
                return Err(Error::invalid(
                    "evidence.artifact_hash must be a 64-character lowercase SHA-256 hex digest",
                ));
            }
        }
        // AUD-027: existence is not validity, and a digest is not authenticity.
        //
        // A hash proves the bytes were not altered after they were hashed. It says
        // nothing about where they came from, so `artifact_hash` cannot stand in for
        // "this observation is traceable to the reference application". Each source
        // is asked for the locator that can actually be followed, and for binary and
        // package evidence that means the artifact the project must hold.
        match self.source {
            EvidenceSource::Binary | EvidenceSource::Package => {
                if self.artifact_hash.is_none() {
                    return Err(Error::invalid(format!(
                        "evidence from the {} must record artifact_hash: an observation at an \
                         address is not checkable unless the artifact behind it is identified \
                         (AUD-027)",
                        self.source.as_str()
                    )));
                }
            }
            EvidenceSource::Documentation => {
                // A documentation locator must be resolvable by shape: a URL or a
                // named document. A bare phrase is a memory, not a citation.
                let locator = self.source_locator.trim();
                let looks_like_url =
                    locator.starts_with("http://") || locator.starts_with("https://");
                let looks_like_document =
                    locator.contains('.') || locator.contains('/') || locator.contains(':');
                if !looks_like_url && !looks_like_document {
                    return Err(Error::invalid(
                        "documentation evidence needs a locator that can be followed back — a URL, \
                         file path or named section — not a description of where it might be \
                         (AUD-027)",
                    ));
                }
            }
            _ => {}
        }
        // A claim that is only "inferred" or "assumed" must say what it is unsure
        // of; uncertainty the record does not state is uncertainty the successor
        // will inherit as fact (§7.4, AUD-027).
        if matches!(self.confidence, Confidence::Inferred) && self.limitations.is_empty() {
            return Err(Error::invalid(format!(
                "{} evidence must record at least one limitation: the uncertainty is part of the \
                 finding, and dropping it turns an inference into a fact (AUD-027)",
                self.confidence.as_str()
            )));
        }
        Ok(())
    }
}

/// Inventory provenance sources (§12.1). `unwind` items additionally carry the
/// scan-manifest location in `note`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum InventorySource {
    Documentation,
    Binary,
    Package,
    Runtime,
    Dependency,
    Interface,
    Source,
    Other,
}

impl InventorySource {
    pub const ALL: [Self; 8] = [
        Self::Documentation,
        Self::Binary,
        Self::Package,
        Self::Runtime,
        Self::Dependency,
        Self::Interface,
        Self::Source,
        Self::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Documentation => "documentation",
            Self::Binary => "binary",
            Self::Package => "package",
            Self::Runtime => "runtime",
            Self::Dependency => "dependency",
            Self::Interface => "interface",
            Self::Source => "source",
            Self::Other => "other",
        }
    }

    pub fn parse(raw: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|source| source.as_str() == raw)
            .ok_or_else(|| {
                Error::invalid(format!(
                    "unknown inventory source '{raw}'; expected one of {}",
                    Self::ALL.map(Self::as_str).join(", ")
                ))
            })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct InventoryBody {
    pub source: InventorySource,
    /// Source-scoped identity, for example `unwind:function:src/a.ts:foo` or a
    /// package path. Re-ingesting the same identity is a no-op, not a duplicate.
    pub identity: String,
    /// Optional: defaults to the record `name` supplied alongside the item.
    #[serde(default)]
    pub display_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl InventoryBody {
    pub fn validate(&self) -> Result<()> {
        if self.identity.trim().is_empty() {
            return Err(Error::invalid("inventory.identity must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum GapKind {
    MissingInformation,
    Contradiction,
    Coverage,
    Blocker,
    Revalidation,
}

impl GapKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::MissingInformation => "missing_information",
            Self::Contradiction => "contradiction",
            Self::Coverage => "coverage",
            Self::Blocker => "blocker",
            Self::Revalidation => "revalidation",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Low,
    Medium,
    High,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct GapBody {
    pub kind: GapKind,
    /// The domain the gap sits in, when it is domain-specific.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<Domain>,
    pub description: String,
    pub severity: Severity,
    /// How the gap can be closed, in concrete terms.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolution_path: Option<String>,
    /// Required when an agent proposes to leave coverage incomplete: an
    /// approved scope decision, never a unilateral exclusion (§12.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_decision: Option<String>,
}

impl GapBody {
    pub fn validate(&self) -> Result<()> {
        if self.description.trim().is_empty() {
            return Err(Error::invalid("gap.description must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RequirementBody {
    /// Contract categories the successor needs for this requirement (AUD-024).
    ///
    /// Optional. When present, G05 requires a contract of *each* named category:
    /// a requirement whose behaviour has an interface and a state transition is not
    /// satisfied by whichever one the investigator found easiest to write.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contract_categories: Vec<String>,
    /// What the successor must do, stated so it can be implemented without the
    /// reference application at hand (§13, FR-14).
    pub statement: String,
    /// Mandatory requirements gate export; optional ones are reported.
    pub mandatory: bool,
    /// Observable acceptance criteria (§12.3 G06).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptance_criteria: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub domain: Option<Domain>,
    /// Reference-application behaviour that must be preserved verbatim, as
    /// opposed to successor engineering choices (§13, §21).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub behaviour_to_preserve: Option<String>,
    /// Successor implementation freedom, explicitly not inherited from the
    /// reference application.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor_freedom: Option<String>,
}

impl RequirementBody {
    pub fn validate(&self) -> Result<()> {
        if self.statement.trim().is_empty() {
            return Err(Error::invalid("requirement.statement must not be empty"));
        }
        if self.mandatory && self.acceptance_criteria.is_empty() {
            return Err(Error::invalid(
                "a mandatory requirement needs at least one observable acceptance criterion (gate G06)",
            ));
        }
        // A declared category that is not one of the contract types would silently
        // never be satisfied, which is the failure mode this field exists to prevent.
        for category in &self.contract_categories {
            let known = [
                "behavioural",
                "interface",
                "data",
                "state_transition",
                "persistence",
                "error_handling",
                "performance",
                "security",
            ];
            if !known.contains(&category.as_str()) {
                return Err(Error::invalid(format!(
                    "requirement.contract_categories '{category}' is not a contract category; \
                     expected one of {}",
                    known.join(", ")
                )));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContractType {
    Behavioural,
    Interface,
    Data,
    /// What moves from one state to another, and under what conditions (§13).
    StateTransition,
    /// What survives a restart, and what happens when it does not (§13).
    Persistence,
    /// What the application does when the input is wrong (§13).
    ErrorHandling,
    Performance,
    Security,
}

impl ContractType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Behavioural => "behavioural",
            Self::Interface => "interface",
            Self::Data => "data",
            Self::StateTransition => "state_transition",
            Self::Persistence => "persistence",
            Self::ErrorHandling => "error_handling",
            Self::Performance => "performance",
            Self::Security => "security",
        }
    }
}

/// A contract serialised in an established format (§13: do not invent
/// proprietary equivalents).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContractFormat {
    Gherkin,
    Openapi,
    Asyncapi,
    JsonSchema,
    Markdown,
}

impl ContractFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Gherkin => "gherkin",
            Self::Openapi => "openapi",
            Self::Asyncapi => "asyncapi",
            Self::JsonSchema => "json_schema",
            Self::Markdown => "markdown",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Gherkin => "feature",
            Self::Openapi | Self::Asyncapi | Self::JsonSchema => "json",
            Self::Markdown => "md",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ContractBody {
    pub contract_type: ContractType,
    pub format: ContractFormat,
    /// The contract itself in `format`. Stored verbatim and exported unchanged.
    pub content: String,
}

impl ContractBody {
    pub fn validate(&self) -> Result<()> {
        if self.content.trim().is_empty() {
            return Err(Error::invalid("contract.content must not be empty"));
        }
        if matches!(
            self.format,
            ContractFormat::Openapi | ContractFormat::Asyncapi | ContractFormat::JsonSchema
        ) {
            let parsed: serde_json::Value = serde_json::from_str(&self.content)
                .map_err(|e| Error::invalid(format!("contract content is not valid JSON ({e})")))?;
            if !parsed.is_object() {
                return Err(Error::invalid("JSON contract content must be an object"));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DecisionBody {
    pub title: String,
    /// The chosen option and why (§21 records the same shape for architecture).
    pub decision: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consequences: Option<String>,
}

impl DecisionBody {
    pub fn validate(&self) -> Result<()> {
        if self.decision.trim().is_empty() {
            return Err(Error::invalid("decision.decision must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TaskBody {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Definition of done for the task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub done_when: Option<String>,
    /// Tasks that must be complete first. Exported as a topologically sorted list
    /// (§13), so a receiving agent can work through it in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
}

impl TaskBody {
    pub fn validate(&self) -> Result<()> {
        if self.title.trim().is_empty() {
            return Err(Error::invalid("task.title must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TestKind {
    Acceptance,
    Differential,
    Unit,
    Integration,
    Visual,
    Performance,
    Manual,
}

impl TestKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Acceptance => "acceptance",
            Self::Differential => "differential",
            Self::Unit => "unit",
            Self::Integration => "integration",
            Self::Visual => "visual",
            Self::Performance => "performance",
            Self::Manual => "manual",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct TestBody {
    pub kind: TestKind,
    /// How to execute the test, including fixtures and inputs.
    pub procedure: String,
    pub expected: String,
    /// How a pass or fail is decided.
    pub oracle: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixture: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<String>,
}

impl TestBody {
    pub fn validate(&self) -> Result<()> {
        if self.procedure.trim().is_empty() {
            return Err(Error::invalid("test.procedure must not be empty"));
        }
        if self.expected.trim().is_empty() {
            return Err(Error::invalid("test.expected must not be empty"));
        }
        if self.oracle.trim().is_empty() {
            return Err(Error::invalid("test.oracle must not be empty"));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ResultBody {
    /// The test this result observed. Verified to exist and to be a `test`.
    pub test: String,
    pub outcome: Outcome,
    /// What was actually observed; a `passed` outcome requires it (AT-16).
    pub observed: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executed_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifact_hashes: Vec<String>,
    /// The reference build the run was taken against. When it differs from the
    /// project's current reference build the resulting verdict is stale (AT-17).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_build: Option<String>,
    /// The successor build the run was taken against, for parity runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub successor_build: Option<String>,
    /// The runner that executed the procedure, as an identifier the investigator
    /// can point at again: a script path, a CI job name, an agent identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_id: Option<String>,
    /// The environment the run took place in: OS, device, emulator, container.
    /// A differential result that does not say where it ran cannot be reproduced.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// The revision of the test procedure that was executed. A procedure edited
    /// after it passed describes a different test, so the verdict is tied to the
    /// revision rather than to the test alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_revision: Option<String>,
    /// Set when the platform itself invalidated an earlier verdict.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub staleness: Option<String>,
}

/// The verdict that currently governs a test, derived from execution results.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Verdict {
    pub outcome: String,
    pub result_id: String,
    pub executed_at: Option<String>,
    pub reference_build: Option<String>,
    /// The successor build this result was executed against, when the agent named
    /// one. Readiness needs it to tell one program's evidence from a mixture.
    pub successor_build: Option<String>,
    /// What executed the procedure, where, and against which revision of it
    /// (AUD-018). Carried on the verdict so an independent reviewer can see the
    /// attribution without going back to the result record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_revision: Option<String>,
    pub observed: String,
    pub stale: bool,
}

impl Verdict {
    pub fn passed(&self) -> bool {
        self.outcome == "passed" && !self.stale
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Passed,
    Failed,
    Blocked,
    NotRun,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::Blocked => "blocked",
            Self::NotRun => "not_run",
        }
    }
}

impl ResultBody {
    pub fn validate(&self) -> Result<()> {
        if self.observed.trim().is_empty() {
            return Err(Error::invalid(
                "result.observed must record what was actually executed and observed (AT-16)",
            ));
        }
        if self.outcome == Outcome::Passed && self.executed_at.is_none() {
            return Err(Error::invalid(
                "a passed result must record executed_at; unexecuted tests cannot be marked passed (AT-16)",
            ));
        }
        // A pass is only meaningful against a known build: without it the verdict
        // cannot be invalidated when the reference application changes (AT-17).
        if self.outcome == Outcome::Passed
            && self
                .reference_build
                .as_deref()
                .unwrap_or("")
                .trim()
                .is_empty()
        {
            return Err(Error::invalid(
                "a passed result must record reference_build so the verdict can be \
                 revalidated when the reference application changes (AT-17)",
            ));
        }
        // AUD-018: a pass that does not say what ran it, where, or against which
        // revision of the procedure is an assertion, not an execution record. The
        // same rule as executed_at, extended to the rest of the provenance the
        // evidence model already asks of every observation (§8.2).
        if self.outcome == Outcome::Passed {
            let missing: Vec<&str> = [
                ("runner_id", self.runner_id.as_deref()),
                ("environment", self.environment.as_deref()),
                ("test_revision", self.test_revision.as_deref()),
            ]
            .into_iter()
            .filter(|(_, value)| value.unwrap_or("").trim().is_empty())
            .map(|(name, _)| name)
            .collect();
            if !missing.is_empty() {
                return Err(Error::invalid(format!(
                    "a passed result must record {}: a verdict that cannot be attributed \
                     cannot be reproduced or independently checked (AUD-018)",
                    missing.join(", ")
                )));
            }
        }
        for hash in &self.artifact_hashes {
            if hash.len() != 64 || !hash.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(Error::invalid(format!(
                    "artifact hash '{hash}' is not a SHA-256 hex digest"
                )));
            }
        }
        Ok(())
    }
}

/// One discovery obligation and what it established (AUD-004/022).
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ObligationBody {
    pub method: String,
    /// Why this method does or does not apply to this application. Kept for every
    /// state, because "not applicable" without a reason is an assertion.
    #[serde(default)]
    pub rationale: String,
    /// What the method established, or what stopped it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limitation: Option<String>,
    /// For a `blocked` obligation, the gap that records the blocker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_by: Option<String>,
}

impl ObligationBody {
    pub fn validate(&self) -> Result<()> {
        let method = DiscoveryMethod::parse(&self.method).ok_or_else(|| {
            Error::invalid(format!(
                "obligation.method '{}' is not a discovery method; expected one of {}",
                self.method,
                DiscoveryMethod::ALL.map(DiscoveryMethod::as_str).join(", ")
            ))
        })?;
        let _ = method;
        if self.rationale.trim().is_empty() {
            return Err(Error::invalid(format!(
                "obligation.rationale is required: {} asks the investigation to account for \
                 this method, and 'because' is part of accounting for it",
                method.spec_reference()
            )));
        }
        Ok(())
    }
}

/// A typed body, one variant per record family.
///
/// Tagged by `record_kind` — deliberately not `kind`, which `TestBody` already
/// uses for the test's own kind. The tag is removed before storage (the `kind`
/// column is authoritative) and re-inserted on load, so stored payloads and
/// exports carry no duplicated tag while deserialisation stays unambiguous:
/// several families legitimately share field names.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "record_kind", rename_all = "snake_case")]
pub enum Body {
    Entity(EntityBody),
    Claim(ClaimBody),
    Evidence(EvidenceBody),
    Inventory(InventoryBody),
    Gap(GapBody),
    Requirement(RequirementBody),
    Contract(ContractBody),
    Decision(DecisionBody),
    Task(TaskBody),
    Test(TestBody),
    Result(ResultBody),
    Obligation(ObligationBody),
}

impl Body {
    pub fn kind(&self) -> RecordKind {
        match self {
            Self::Entity(_) => RecordKind::Entity,
            Self::Claim(_) => RecordKind::Claim,
            Self::Evidence(_) => RecordKind::Evidence,
            Self::Inventory(_) => RecordKind::Inventory,
            Self::Gap(_) => RecordKind::Gap,
            Self::Requirement(_) => RecordKind::Requirement,
            Self::Contract(_) => RecordKind::Contract,
            Self::Decision(_) => RecordKind::Decision,
            Self::Task(_) => RecordKind::Task,
            Self::Test(_) => RecordKind::Test,
            Self::Result(_) => RecordKind::Result,
            Self::Obligation(_) => RecordKind::Obligation,
        }
    }

    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Entity(body) => body.validate(),
            Self::Claim(body) => body.validate(),
            Self::Evidence(body) => body.validate(),
            Self::Inventory(body) => body.validate(),
            Self::Gap(body) => body.validate(),
            Self::Requirement(body) => body.validate(),
            Self::Contract(body) => body.validate(),
            Self::Decision(body) => body.validate(),
            Self::Task(body) => body.validate(),
            Self::Test(body) => body.validate(),
            Self::Result(body) => body.validate(),
            Self::Obligation(body) => body.validate(),
        }
    }

    /// Domain tag used for coverage reporting.
    pub fn domain(&self) -> Option<Domain> {
        match self {
            Self::Entity(body) => Some(body.domain),
            Self::Claim(body) => body.domain,
            Self::Gap(body) => body.domain,
            Self::Requirement(body) => body.domain,
            _ => None,
        }
    }

    /// The evidence projection, when this body is evidence.
    pub fn as_evidence(&self) -> Option<&EvidenceBody> {
        match self {
            Self::Evidence(body) => Some(body),
            _ => None,
        }
    }

    pub fn as_inventory(&self) -> Option<&InventoryBody> {
        match self {
            Self::Inventory(body) => Some(body),
            _ => None,
        }
    }

    pub fn as_result(&self) -> Option<&ResultBody> {
        match self {
            Self::Result(body) => Some(body),
            _ => None,
        }
    }
}

/// A stored record.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub project: String,
    pub kind: RecordKind,
    pub name: String,
    pub status: String,
    #[serde(default)]
    pub domain: Option<Domain>,
    pub body: Body,
    pub created_at: String,
    pub updated_at: String,
}

impl Record {
    pub fn summary(&self) -> RecordSummary {
        RecordSummary {
            id: self.id.clone(),
            kind: self.kind,
            name: self.name.clone(),
            status: self.status.clone(),
            domain: self.domain,
        }
    }
}

/// Compact row used by search and listings; keeps responses bounded.
#[derive(Debug, Clone, Serialize)]
pub struct RecordSummary {
    pub id: String,
    pub kind: RecordKind,
    pub name: String,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub domain: Option<Domain>,
}

/// A stored relationship.
#[derive(Debug, Clone, Serialize)]
pub struct Relationship {
    pub source: String,
    #[serde(rename = "type")]
    pub relation_type: RelationType,
    pub target: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_kind: Option<RecordKind>,
}

/// Default status for a kind, used by ingest when the caller omits it.
pub fn default_status(kind: RecordKind) -> &'static str {
    default_status_for(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_vocabularies_are_closed() {
        assert!(status_allowed(RecordKind::Gap, "open"));
        assert!(!status_allowed(RecordKind::Gap, "done"));
        assert!(status_allowed(RecordKind::Requirement, "verified"));
        assert!(!status_allowed(RecordKind::Test, "passed_ish"));
    }

    #[test]
    fn mandatory_requirement_needs_acceptance_criteria() {
        let body = RequirementBody {
            statement: "Open PDF files".into(),
            mandatory: true,
            acceptance_criteria: vec![],
            domain: None,
            behaviour_to_preserve: None,
            successor_freedom: None,
            contract_categories: Vec::new(),
        };
        assert!(body.validate().is_err());
    }

    #[test]
    fn passed_result_needs_execution_evidence() {
        let body = ResultBody {
            test: "TST-000001".into(),
            outcome: Outcome::Passed,
            observed: "opened sample.pdf".into(),
            executed_at: None,
            tool_version: None,
            artifact_hashes: vec![],
            reference_build: Some("1.0.0".into()),
            successor_build: None,
            runner_id: None,
            environment: None,
            test_revision: None,
            staleness: None,
        };
        assert!(body.validate().is_err());
    }

    #[test]
    fn entity_prefix_is_derived_from_type() {
        assert_eq!(RecordKind::Entity.prefix(Some("capability")), "CAP");
        assert_eq!(RecordKind::Entity.prefix(Some("component")), "CMP");
        assert_eq!(RecordKind::Entity.prefix(None), "ENT");
    }

    #[test]
    fn domains_round_trip_through_serde() {
        let json = serde_json::to_value(Domain::UserInterface).unwrap();
        assert_eq!(json, serde_json::json!("MAP-04"));
        let parsed: Domain = serde_json::from_value(json).unwrap();
        assert_eq!(parsed, Domain::UserInterface);
    }
}
