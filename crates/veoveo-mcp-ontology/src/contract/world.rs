//! Read projection of a retained, verified Core composition. The authored
//! declaration format and composition semantics remain owned by Core.
use super::{OntologyProvider, OntologyResource, SourceReceipt};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use veoveo_hub_sdk::ontology::{NativeRevision, OntologyDescription, VocabularyIri};
use veoveo_ontology::{
    CapabilityId, EntityId, FactId, InstanceId, LocalName, RelationshipId, ScopeId, TypeId,
};
use veoveo_types::{ResourceUri, Sha384Digest, TaskId};

#[derive(Debug, Clone)]
#[veoveo_hub_sdk::resource_read(provider=OntologyProvider,address_type=OntologyResource,content=RetainedWorld,
    template="ontology://worlds/{run}",address=OntologyResource::World(self.run),
    parse=|address|match address{OntologyResource::World(run)=>Some(Self{run:*run}),_=>None})]
pub struct ReadWorld {
    pub run: TaskId,
}

#[derive(Debug, Clone)]
#[veoveo_hub_sdk::resource_read(provider=OntologyProvider,address_type=OntologyResource,content=OntologyDescription,
    template="ontology://descriptions/worlds/{run}",address=OntologyResource::WorldDescription(self.run),
    parse=|address|match address{OntologyResource::WorldDescription(run)=>Some(Self{run:*run}),_=>None})]
pub struct ReadWorldDescription {
    pub run: TaskId,
}

#[derive(
    Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput,
)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RetainedWorld {
    pub run: TaskId,
    pub resource: ResourceUri,
    pub evidence: ResourceUri,
    pub report: ResourceUri,
    pub domain: VocabularyIri,
    pub revision: NativeRevision,
    #[schemars(with = "String")]
    pub root: ScopeId,
    pub event_type: VocabularyIri,
    #[schemars(with = "String")]
    pub definition: Sha384Digest,
    /// The interpretation digest recorded by the native owner at admission.
    #[schemars(with = "String")]
    pub interpretation: Sha384Digest,
    pub scopes: Vec<WorldScope>,
    pub classes: Vec<WorldClass>,
    pub entities: Vec<WorldEntity>,
    pub instances: Vec<WorldInstance>,
    pub relationships: Vec<WorldRelationship>,
    pub facts: Vec<WorldFact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldScope {
    #[schemars(with = "String")]
    pub scope: ScopeId,
    pub source: SourceReceipt,
    #[schemars(with = "Vec<String>")]
    pub imports: Vec<ScopeId>,
    #[schemars(with = "Vec<String>")]
    pub requirements: Vec<CapabilityId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldClass {
    #[schemars(with = "String")]
    pub id: TypeId,
    #[schemars(with = "String")]
    pub scope: ScopeId,
    #[schemars(with = "String")]
    pub label: LocalName,
    #[schemars(with = "Vec<String>")]
    pub parents: Vec<TypeId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldEntity {
    #[schemars(with = "String")]
    pub id: EntityId,
    #[schemars(with = "String")]
    pub scope: ScopeId,
    #[schemars(with = "String")]
    pub label: LocalName,
    #[schemars(with = "Vec<String>")]
    pub types: Vec<TypeId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldInstance {
    #[schemars(with = "String")]
    pub id: InstanceId,
    #[schemars(with = "String")]
    pub scope: ScopeId,
    #[schemars(with = "String")]
    pub label: LocalName,
    #[schemars(with = "String")]
    pub entity: EntityId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorldRoleKind {
    Entity,
    Instance,
    Either,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldRole {
    #[schemars(with = "String")]
    pub name: LocalName,
    pub kind: WorldRoleKind,
    #[schemars(with = "String")]
    pub target: TypeId,
    pub min: u32,
    pub max: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldRelationship {
    #[schemars(with = "String")]
    pub id: RelationshipId,
    #[schemars(with = "String")]
    pub scope: ScopeId,
    #[schemars(with = "String")]
    pub label: LocalName,
    pub roles: Vec<WorldRole>,
    #[schemars(with = "Vec<Vec<String>>")]
    pub keys: Vec<Vec<LocalName>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum WorldParticipant {
    Entity {
        #[schemars(with = "String")]
        id: EntityId,
    },
    Instance {
        #[schemars(with = "String")]
        id: InstanceId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldAssignment {
    #[schemars(with = "String")]
    pub role: LocalName,
    pub participants: Vec<WorldParticipant>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorldFact {
    #[schemars(with = "String")]
    pub id: FactId,
    #[schemars(with = "String")]
    pub scope: ScopeId,
    #[schemars(with = "String")]
    pub relationship: RelationshipId,
    pub assignments: Vec<WorldAssignment>,
}
