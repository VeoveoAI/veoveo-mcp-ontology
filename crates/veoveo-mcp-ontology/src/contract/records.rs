//! Typed read models preserve exact revisions and authored OKF text.
use super::{BundleRoot, RelativePath, RepositoryId, Revision};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use veoveo_hub_sdk::ontology::{Concept, Domain, VocabularyIri};
use veoveo_types::{ResourceUri, Sha384Digest};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BundleSelection {
    pub repository: RepositoryId,
    pub revision: Revision,
    pub root: BundleRoot,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceIdentity {
    pub repository: RepositoryId,
    pub revision: Revision,
    pub path: RelativePath,
}
#[derive(
    Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput,
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceReceipt {
    pub logical: SourceIdentity,
    pub contributor: SourceIdentity,
    #[schemars(with = "String")]
    pub digest: Sha384Digest,
    pub bytes: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TrustTier {
    Unverified,
    MachineConfirmed,
    HumanReviewed,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Unspecified,
    Current,
    Stale,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConceptSummary {
    pub concept: Concept,
    pub path: RelativePath,
    pub kind: String,
    pub status: String,
    pub trust: TrustTier,
    pub freshness: Freshness,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtifactEvidence {
    pub resource: ResourceUri,
    pub media_type: String,
    pub bytes: u64,
}
/// A checked native execution reference. The native owner retains the history
/// and the observation receipt. This projection conveys no authored inference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(
    tag = "kind",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum SimulationEvidence {
    Run {
        run: veoveo_types::TaskId,
        report: ResourceUri,
    },
    Observation {
        origin: veoveo_types::TaskId,
        report: ResourceUri,
        event_type: VocabularyIri,
        entity: String,
        point: String,
        tick: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceReference {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    pub authored_resource: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receipt: Option<SourceReceipt>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<ResourceUri>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<ArtifactEvidence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulation: Option<SimulationEvidence>,
}

#[derive(
    Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput,
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConceptRecord {
    pub summary: ConceptSummary,
    pub selection: BundleSelection,
    pub source: SourceReceipt,
    pub frontmatter: String,
    pub body: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authored_resource: Option<String>,
    pub tags: Vec<String>,
    pub sources: Vec<SourceReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub described_resource: Option<SourceReference>,
    pub warnings: Vec<String>,
}

#[derive(
    Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput,
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BundleView {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub incomplete: bool,
    pub selection: BundleSelection,
    pub domain: VocabularyIri,
    pub scope: VocabularyIri,
    pub concepts: Vec<ConceptSummary>,
}
#[derive(
    Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput,
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CurrentDomain {
    pub domain: Domain,
    pub repository: RepositoryId,
    pub default_branch: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bundle: Option<BundleView>,
}

/// The actual branch consulted for an exact-base preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BranchTip {
    pub branch: String,
    pub revision: Revision,
}
#[derive(
    Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput,
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConceptComparison {
    pub base: BundleSelection,
    pub proposed: BundleSelection,
    pub path: RelativePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_default: Option<BranchTip>,
    /// None only when the exact parent tree established a free path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<ConceptRecord>,
    pub after: ConceptRecord,
}
#[derive(
    Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput,
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PreparedConcept {
    pub base: BundleSelection,
    pub base_tip: BranchTip,
    pub path: RelativePath,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<ConceptRecord>,
    pub file: String,
    #[schemars(with = "String")]
    pub digest: Sha384Digest,
    pub bytes: usize,
    pub trust: TrustTier,
    pub freshness: Freshness,
    pub sources: Vec<SourceReference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub described_resource: Option<SourceReference>,
}
