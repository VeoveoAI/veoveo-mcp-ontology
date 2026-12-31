//! Shared ontology discovery, scoped search and native resource calls.
use super::{
    BundleRoot, BundleSelection, BundleView, ConceptComparison, ConceptRecord, CurrentDomain,
    OntologyResource, PreparedConcept, RelativePath, RepositoryId, Revision, SourceReceipt,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use veoveo_hub_sdk::{
    calls::ProviderContract,
    knowledge::{KnowledgeQuery, KnowledgeResults},
    ontology::{
        ConceptQuery, ConceptResolution, OntologyDescription, OntologyDomains,
        OntologyRelationships,
    },
};
use veoveo_types::ServerSlug;

pub struct OntologyProvider;
impl ProviderContract for OntologyProvider {
    fn slug() -> ServerSlug {
        crate::server()
    }
}
#[derive(Debug, Clone)]
#[veoveo_hub_sdk::collection_tool(provider=OntologyProvider,collection=OntologyDomains,name="list_domains")]
pub struct ListDomains;
#[derive(Debug, Clone)]
#[veoveo_hub_sdk::collection_resource(provider=OntologyProvider,address_type=OntologyResource,collection=OntologyDomains,
    template="ontology://domains",address=OntologyResource::Domains,filters=veoveo_hub_sdk::definition::NoFilters{},
    parse=|address|matches!(address,OntologyResource::Domains).then_some(Self))]
pub struct ReadDomains;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[veoveo_hub_sdk::tool(provider=OntologyProvider,output=ConceptResolution,name="resolve_concept")]
pub struct ResolveConcept(pub ConceptQuery);
#[derive(Debug, Clone)]
#[veoveo_hub_sdk::collection_tool(provider=OntologyProvider,collection=OntologyRelationships,name="relationships")]
pub struct Relationships;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[veoveo_hub_sdk::tool(provider=OntologyProvider,output=BundleView,name="review_bundle")]
pub struct ReviewBundle(pub BundleSelection);

/// Choose a review target without changing the serving composition.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[veoveo_hub_sdk::tool(provider=OntologyProvider,output=ReviewPage,name="browse_review")]
pub struct BrowseReview {
    pub target: ReviewTargetPage,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReviewTargetPage {
    Repositories {
        #[serde(default)]
        offset: u32,
    },
    Revisions {
        repository: RepositoryId,
        #[serde(default)]
        cursor: Option<String>,
    },
    Folders {
        selection: BundleSelection,
        #[serde(default)]
        offset: u32,
    },
    Index {
        selection: BundleSelection,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput)]
#[serde(deny_unknown_fields)]
pub struct ReviewPage {
    pub page: ReviewEntries,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReviewEntries {
    Repositories {
        items: Vec<ReviewRepository>,
        next: Option<u32>,
    },
    Revisions {
        repository: RepositoryId,
        items: Vec<ReviewRevision>,
        next: Option<String>,
    },
    Folders {
        selection: BundleSelection,
        items: Vec<BundleRoot>,
        next: Option<u32>,
    },
    Index {
        selection: BundleSelection,
        title: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewRepository {
    pub repository: RepositoryId,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReviewRevision {
    pub revision: Revision,
    pub branch: String,
    pub message: String,
    pub at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[veoveo_hub_sdk::tool(provider=OntologyProvider,output=DomainSearchResults,name="search_domain")]
pub struct SearchDomain {
    pub selection: BundleSelection,
    pub query: KnowledgeQuery,
    /// Require the selected revision to remain current and rank stable definitions only.
    #[serde(default)]
    pub current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput)]
#[serde(rename_all = "camelCase")]
pub struct DomainSearchResults {
    #[serde(flatten)]
    pub results: KnowledgeResults,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub incomplete: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[veoveo_hub_sdk::tool(provider=OntologyProvider,output=ConceptComparison,name="compare_concept")]
pub struct CompareConcept {
    pub base: BundleSelection,
    pub proposed_revision: Revision,
    pub path: RelativePath,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum BaseBranch {
    PublisherCurrent,
    WorkingBranch { branch: String },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DraftChange {
    Create,
    Amend,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ReviewTarget {
    pub selection: BundleSelection,
    pub path: RelativePath,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DraftSource {
    #[serde(default)]
    pub id: Option<String>,
    pub resource: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[veoveo_hub_sdk::tool(provider=OntologyProvider,output=PreparedConcept,name="prepare_concept")]
pub struct PrepareConcept {
    pub base: BundleSelection,
    pub branch: BaseBranch,
    pub path: RelativePath,
    pub change: DraftChange,
    pub kind: String,
    pub title: String,
    pub description: Option<String>,
    pub body: String,
    /// Append cited sources or update their order using stable IDs. An existing
    /// ID cannot be reassigned to a different resource.
    pub sources: Vec<DraftSource>,
    pub target: Option<ReviewTarget>,
}

#[derive(Debug, Clone)]
#[veoveo_hub_sdk::resource_read(provider=OntologyProvider,address_type=OntologyResource,content=CurrentDomain,
    template="ontology://domains/{repository}/{root_key}",address=OntologyResource::Domain{repository:self.repository.clone(),root:self.root.clone()},
    parse=|address|match address{OntologyResource::Domain{repository,root}=>Some(Self{repository:repository.clone(),root:root.clone()}),_=>None})]
pub struct ReadDomain {
    pub root: BundleRoot,
    pub repository: RepositoryId,
}
#[derive(Debug, Clone)]
#[veoveo_hub_sdk::resource_read(provider=OntologyProvider,address_type=OntologyResource,content=BundleView,
    template="ontology://domains/{repository}/revisions/{revision}/{root_key}",address=OntologyResource::bundle(&self.selection),
    parse=|address|match address{OntologyResource::Bundle{repository,revision,root}=>Some(Self{selection:BundleSelection{repository:repository.clone(),revision:revision.clone(),root:root.clone()}}),_=>None})]
pub struct ReadBundle {
    pub selection: BundleSelection,
}

#[derive(Debug, Clone)]
#[veoveo_hub_sdk::resource_read(provider=OntologyProvider,address_type=OntologyResource,content=ConceptRecord,
    template="ontology://concepts/{repository}/{revision}/{root_key}/{+path}",address=OntologyResource::concept(&self.selection,self.path.clone()),
    parse=|address|match address{OntologyResource::Concept{repository,revision,root,path}=>Some(Self{selection:BundleSelection{repository:repository.clone(),revision:revision.clone(),root:root.clone()},path:path.clone()}),_=>None})]
pub struct ReadConcept {
    pub selection: BundleSelection,
    pub path: RelativePath,
}
#[derive(Debug, Clone)]
#[veoveo_hub_sdk::resource_read(provider=OntologyProvider,address_type=OntologyResource,content=OntologyDescription,
    template="ontology://descriptions/concepts/{repository}/{revision}/{root_key}/{+path}",address=OntologyResource::description(&self.selection,self.path.clone()),
    parse=|address|match address{OntologyResource::Description{repository,revision,root,path}=>Some(Self{selection:BundleSelection{repository:repository.clone(),revision:revision.clone(),root:root.clone()},path:path.clone()}),_=>None})]
pub struct ReadDescription {
    pub selection: BundleSelection,
    pub path: RelativePath,
}
#[derive(Debug, Clone)]
#[veoveo_hub_sdk::resource_read(provider=OntologyProvider,address_type=OntologyResource,content=SourceReceipt,
    template="ontology://sources/{repository}/{revision}/{root_key}/{+path}",address=OntologyResource::source(&self.selection,self.path.clone()),
    parse=|address|match address{OntologyResource::Source{repository,revision,root,path}=>Some(Self{selection:BundleSelection{repository:repository.clone(),revision:revision.clone(),root:root.clone()},path:path.clone()}),_=>None})]
pub struct ReadSource {
    pub selection: BundleSelection,
    pub path: RelativePath,
}
