//! Current native read admission.
use veoveo_hub_sdk::registration::{Access, PermissionDefinition, Risk};
use veoveo_types::{PermissionName, Vocabulary};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Vocabulary)]
#[vocabulary(scope)]
pub enum OntologyScope {
    #[vocabulary(rename = "ontology")]
    Ontology,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Vocabulary)]
pub enum OntologyPermission {
    #[vocabulary(rename = "ontology.concepts.read")]
    ConceptsRead,
}
impl OntologyPermission {
    pub fn name(self) -> PermissionName {
        PermissionName::parse(self.as_str()).expect("Ontology permission")
    }
}
impl PermissionDefinition for OntologyPermission {
    fn resource(self) -> &'static str {
        "ontology.concept"
    }
    fn access(self) -> Access {
        Access::Read
    }
    fn risks(self) -> &'static [Risk] {
        &[]
    }
}
