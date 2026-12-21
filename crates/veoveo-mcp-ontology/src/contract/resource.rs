//! Native routes preserve the repository, root, revision and terminal path.
use super::{BundleRoot, BundleSelection, RelativePath, RepositoryId, Revision};
use std::borrow::Cow;
use veoveo_types::{
    ResourceFieldCodec, ResourceProfile, ResourceProfileSpec, ResourceRouteError,
    ResourceTailCodec, TaskId, Vocabulary,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid ontology resource address")]
pub struct AddressError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Vocabulary)]
pub enum OntologyDocument {
    Agents,
    Design,
}

#[veoveo_types::resource_address(routes(OntologyAddresses),schema=derived,wire,parse=borrowed,display)]
pub enum OntologyResource {
    #[resource(template = "ontology://docs")]
    Docs,
    #[resource(template = "ontology://docs/{doc_id}")]
    Document(#[resource(variable="doc_id",codec=Field)] OntologyDocument),
    #[resource(template = "ontology://contract")]
    Contract,
    #[resource(template = "ontology://domains")]
    Domains,
    #[resource(template = "ontology://domains/{repository}/{root_key}")]
    Domain {
        #[resource(codec=Field)]
        repository: RepositoryId,
        #[resource(variable="root_key",codec=Root)]
        root: BundleRoot,
    },
    #[resource(template = "ontology://domains/{repository}/revisions/{revision}/{root_key}")]
    Bundle {
        #[resource(codec=Field)]
        repository: RepositoryId,
        #[resource(codec=Field)]
        revision: Revision,
        #[resource(variable="root_key",codec=Root)]
        root: BundleRoot,
    },
    #[resource(template = "ontology://concepts/{repository}/{revision}/{root_key}/{+path}")]
    Concept {
        #[resource(codec=Field)]
        repository: RepositoryId,
        #[resource(codec=Field)]
        revision: Revision,
        #[resource(variable="root_key",codec=Root)]
        root: BundleRoot,
        #[resource(tail,codec=Tail)]
        path: RelativePath,
    },
    #[resource(
        template = "ontology://descriptions/concepts/{repository}/{revision}/{root_key}/{+path}"
    )]
    Description {
        #[resource(codec=Field)]
        repository: RepositoryId,
        #[resource(codec=Field)]
        revision: Revision,
        #[resource(variable="root_key",codec=Root)]
        root: BundleRoot,
        #[resource(tail,codec=Tail)]
        path: RelativePath,
    },
    #[resource(template = "ontology://worlds/{run}")]
    World(#[resource(variable="run",codec=Field)] TaskId),
    #[resource(template = "ontology://descriptions/worlds/{run}")]
    WorldDescription(#[resource(variable="run",codec=Field)] TaskId),
    #[resource(template = "ontology://sources/{repository}/{revision}/{root_key}/{+path}")]
    Source {
        #[resource(codec=Field)]
        repository: RepositoryId,
        #[resource(codec=Field)]
        revision: Revision,
        #[resource(variable="root_key",codec=Root)]
        root: BundleRoot,
        #[resource(tail,codec=Tail)]
        path: RelativePath,
    },
}
impl OntologyResource {
    pub fn bundle(selection: &BundleSelection) -> Self {
        Self::Bundle {
            repository: selection.repository.clone(),
            revision: selection.revision.clone(),
            root: selection.root.clone(),
        }
    }
    pub fn concept(selection: &BundleSelection, path: RelativePath) -> Self {
        Self::Concept {
            repository: selection.repository.clone(),
            revision: selection.revision.clone(),
            root: selection.root.clone(),
            path,
        }
    }
    pub fn description(selection: &BundleSelection, path: RelativePath) -> Self {
        Self::Description {
            repository: selection.repository.clone(),
            revision: selection.revision.clone(),
            root: selection.root.clone(),
            path,
        }
    }
    pub fn source(selection: &BundleSelection, path: RelativePath) -> Self {
        Self::Source {
            repository: selection.repository.clone(),
            revision: selection.revision.clone(),
            root: selection.root.clone(),
            path,
        }
    }
}
struct Field;
impl ResourceFieldCodec<OntologyDocument> for Field {
    type Error = AddressError;
    fn parse(value: &str) -> Result<OntologyDocument, Self::Error> {
        value.parse().map_err(|_| AddressError)
    }
    fn text(value: &OntologyDocument) -> Cow<'_, str> {
        value.as_str().into()
    }
}
impl ResourceFieldCodec<RepositoryId> for Field {
    type Error = AddressError;
    fn parse(value: &str) -> Result<RepositoryId, Self::Error> {
        RepositoryId::parse(value).map_err(|_| AddressError)
    }
    fn text(value: &RepositoryId) -> Cow<'_, str> {
        value.as_str().into()
    }
}
impl ResourceFieldCodec<Revision> for Field {
    type Error = AddressError;
    fn parse(value: &str) -> Result<Revision, Self::Error> {
        Revision::parse(value).map_err(|_| AddressError)
    }
    fn text(value: &Revision) -> Cow<'_, str> {
        value.as_str().into()
    }
}
impl ResourceFieldCodec<TaskId> for Field {
    type Error = AddressError;
    fn parse(value: &str) -> Result<TaskId, Self::Error> {
        let task = TaskId::parse(value).map_err(|_| AddressError)?;
        if task.to_string() != value {
            return Err(AddressError);
        }
        Ok(task)
    }
    fn text(value: &TaskId) -> Cow<'_, str> {
        Cow::Owned(value.to_string())
    }
}
struct Root;
impl ResourceFieldCodec<BundleRoot> for Root {
    type Error = AddressError;
    fn parse(value: &str) -> Result<BundleRoot, Self::Error> {
        BundleRoot::from_key(value).map_err(|_| AddressError)
    }
    fn text(value: &BundleRoot) -> Cow<'_, str> {
        Cow::Owned(value.key())
    }
}
struct Tail;
impl ResourceTailCodec<RelativePath> for Tail {
    type Error = AddressError;
    fn parse(segments: &[Cow<'_, str>]) -> Result<RelativePath, Self::Error> {
        if segments
            .iter()
            .any(|segment| !super::ids::valid_segment(segment))
        {
            return Err(AddressError);
        }
        RelativePath::parse(segments.join("/")).map_err(|_| AddressError)
    }
    fn segments(value: &RelativePath) -> Vec<Cow<'_, str>> {
        value.as_str().split('/').map(Cow::Borrowed).collect()
    }
}
#[doc(hidden)]
pub struct OntologyAddresses;
impl ResourceProfile for OntologyAddresses {
    type Error = AddressError;
    const PROFILE: ResourceProfileSpec<Self::Error> = ResourceProfileSpec {
        route_error: |_, _: ResourceRouteError| AddressError,
    };
}
