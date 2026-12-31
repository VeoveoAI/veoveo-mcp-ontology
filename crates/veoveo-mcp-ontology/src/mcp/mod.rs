//! The Ontology provider's typed routes. All semantic reads use the same
//! request-local authorized bundle closure.
mod app_document;
mod declarations;
mod discovery;
mod reading;
mod requirements;
mod review;
mod setup;

use crate::{
    bundle,
    contract::*,
    identity,
    lore::{Hub, Reader},
};
pub use declarations::{REGISTRATION, registration};
pub use requirements::AUTHORIZATION;
use rmcp::{ErrorData as McpError, RoleServer, service::RequestContext};
pub use setup::OntologyContract;
use std::sync::LazyLock;
use veoveo_hub_sdk::{
    apps::{AppHtml, AppUri, UiVisibility},
    calls::ToolCall,
    definition::CollectionTool,
    hosting::{
        AppBuilder, ClientContext, DomainServer, ReadCache, ResourceBuilder, RoutePolicy, Routes,
        hub_identity,
    },
    ontology::{ShapePath, ShapeProperty, ontology_shape},
    server_contract::McpServerSetup,
};

#[derive(Clone)]
pub struct OntologyMcp {
    hub: Hub,
    app: AppHtml,
}
impl OntologyMcp {
    pub fn new(hub: Hub) -> std::io::Result<Self> {
        Ok(Self {
            hub,
            app: app_document::document()?,
        })
    }
    fn reader(&self, context: &RequestContext<RoleServer>) -> Result<Reader, McpError> {
        hub_identity(context)?;
        Ok(self.hub.reader(context.client()?))
    }
}
fn policy() -> RoutePolicy {
    RoutePolicy::permission(OntologyPermission::ConceptsRead).expect("Ontology permission")
}
fn app() -> AppUri {
    AppUri::parse("ui://ontology/review").expect("Ontology App URI")
}
pub fn force_setup() {
    LazyLock::force(&setup::SERVER_SETUP);
}

static ROUTES: LazyLock<Routes<OntologyMcp>> = LazyLock::new(|| {
    Routes::builder(policy())
        .calls_hub()
        .uses(veoveo_mcp_repo::contract::RepoPermission::FilesRead.name())
        .uses(veoveo_mcp_embedding::contract::EmbeddingPermission::EmbeddingsCreate.name())
        .uses(veoveo_mcp_artifact::contract::ArtifactPermission::ArtifactsRead.name())
        .uses(veoveo_mcp_sim::api::SimPermission::RunsRead.name())
        .knowledge(policy(), reading::Knowledge)
        .collection::<ListDomains, _, _>(
            "List caller-readable current ontology publishers.",
            policy(),
            reading::domains_tool,
        )
        .collection_resource::<ReadDomains, _, _>(
            Some(ReadDomains),
            ResourceBuilder::new("Readable domains")
                .reader(reading::domains_resource)
                .policy(policy())
                .cache(ReadCache::NoStore),
        )
        .template::<ReadDomain, _, _>(
            ResourceBuilder::new("Current domain")
                .reader(reading::domain)
                .policy(policy())
                .cache(ReadCache::NoStore),
        )
        .template::<ReadBundle, _, _>(
            ResourceBuilder::new("Exact domain revision")
                .reader(reading::bundle)
                .policy(policy())
                .cache(ReadCache::NoStore),
        )
        .template::<ReadConcept, _, _>(
            ResourceBuilder::new("Versioned concept")
                .knowledge(bundle::collection())
                .reader(reading::concept)
                .policy(policy())
                .cache(ReadCache::NoStore),
        )
        .ontology_shaped::<ReadConcept, ReadDescription, _, _>(
            ontology_shape(
                identity::skos(),
                vec![
                    ShapeProperty::new(
                        ShapePath::direct(identity::references()),
                        identity::entity(),
                    ),
                    ShapeProperty::new(
                        ShapePath::direct(identity::derives_from()),
                        identity::entity(),
                    ),
                    ShapeProperty::new(
                        ShapePath::direct(identity::replaced_by()),
                        identity::skos(),
                    ),
                ],
            )
            .expect("Ontology concept shape"),
            ResourceBuilder::new("Concept description")
                .reader(reading::description)
                .policy(policy())
                .cache(ReadCache::NoStore),
        )
        .template::<ReadWorld, _, _>(
            ResourceBuilder::new("Retained world interpretation")
                .reader(reading::retained_world)
                .policy(policy())
                .cache(ReadCache::NoStore),
        )
        .ontology_shaped::<ReadWorld, ReadWorldDescription, _, _>(
            ontology_shape(
                identity::entity(),
                vec![ShapeProperty::new(
                    ShapePath::direct(identity::derives_from()),
                    identity::entity(),
                )],
            )
            .expect("Retained world shape"),
            ResourceBuilder::new("Retained world description")
                .reader(reading::world_description)
                .policy(policy())
                .cache(ReadCache::NoStore),
        )
        .template::<ReadSource, _, _>(
            ResourceBuilder::new("Pinned source receipt")
                .reader(reading::source)
                .policy(policy())
                .cache(ReadCache::NoStore),
        )
        .tool::<BrowseReview, _, _>(
            "Browse readable repositories, pushes and exact folders for explicit review. This never selects a current domain.",
            policy(),
            discovery::browse,
        )
        .tool::<ReviewBundle, _, _>(
            "Open one exact repository revision and bundle root for review.",
            policy(),
            reading::review_bundle,
        )
        .tool::<ResolveConcept, _, _>(
            "Resolve an exact qualified term or label in the selected domain and revision.",
            policy(),
            reading::resolve,
        )
        .collection::<Relationships, _, _>(
            "Read authorized directed statements from a selected concept or source.",
            policy(),
            reading::relationships,
        )
        .tool::<SearchDomain, _, _>(
            "Rank the permitted concepts of one exact bundle revision.",
            policy(),
            reading::search_domain,
        )
        .tool::<CompareConcept, _, _>(
            "Compare one path at two exact readable revisions.",
            policy(),
            review::compare,
        )
        .tool::<PrepareConcept, _, _>(
            "Prepare a reviewable OKF draft against the checked branch tip without writing.",
            policy(),
            review::prepare,
        )
        .ontology_concept::<ResolveConcept, ListDomains>()
        .ontology_relationships::<Relationships>()
        .app(
            AppBuilder::new(app(), "review")
                .title("Ontology")
                .description("Discover sources, explore definitions and follow their relationships and evidence.")
                .policy(policy())
                .reader(|domain: OntologyMcp, _| async move { Ok(domain.app) }),
        )
        .app_tools(
            &app(),
            &[
                ListDomains::TOOL,
                BrowseReview::TOOL,
                veoveo_hub_sdk::knowledge::TOOL,
                ResolveConcept::TOOL,
                Relationships::TOOL,
                SearchDomain::TOOL,
                ReviewBundle::TOOL,
                CompareConcept::TOOL,
            ],
            &[UiVisibility::Model, UiVisibility::App],
        )
        .build()
});
impl DomainServer for OntologyMcp {
    type Contract = OntologyContract;
    fn setup() -> &'static McpServerSetup<OntologyContract> {
        &setup::SERVER_SETUP
    }
    fn routes() -> &'static Routes<Self> {
        &ROUTES
    }
}
