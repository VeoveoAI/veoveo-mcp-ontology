//! Synthetic typed Artifact owner with mutable row admission. No file bytes
//! or measurement outputs are simulated by this metadata fixture.
use rmcp::{
    ErrorData, RoleServer,
    model::{Implementation, ServerConfig},
    service::RequestContext,
};
use serde_json::json;
use std::sync::{Arc, LazyLock, Mutex};
use veoveo_hub_sdk::{
    docs::ServerDocs,
    hosting::{
        DomainServer, Hosted, ReadCache, ResourceBuilder, RoutePolicy, Routes, hub_identity,
        testing::{self, TestMesh},
    },
    server_contract::{McpServerContract, McpServerSetup},
};
use veoveo_mcp_artifact::contract::{
    ArtifactEntry, ArtifactPermission, ArtifactProvider, ArtifactScope, ReadArtifact,
};
use veoveo_types::{ResourceScheme, ServerSlug};

pub const FIRST: &str = "019a5b30-0000-7000-8000-000000000001";
pub const SECOND: &str = "019a5b30-0000-7000-8000-000000000002";
#[derive(Clone, Copy)]
pub enum Failure {
    Internal,
    Unavailable,
    MissingSize,
}
#[derive(Default)]
pub struct State {
    pub denied: bool,
    pub failure: Option<Failure>,
    pub displaced: bool,
    pub reads: Vec<String>,
    pub delay: std::time::Duration,
}
#[derive(Clone, Default)]
struct Owner {
    state: Arc<Mutex<State>>,
}
struct Contract;
impl McpServerContract for Contract {
    type Server = Owner;
    type Provider = ArtifactProvider;
    type Scope = ArtifactScope;
    fn scheme() -> ResourceScheme {
        ResourceScheme::parse("artifact").unwrap()
    }
    fn scopes() -> &'static [ArtifactScope] {
        <ArtifactScope as veoveo_types::Vocabulary>::ALL
    }
    fn documents() -> &'static ServerDocs {
        static DOCS: LazyLock<ServerDocs> = LazyLock::new(|| {
            ServerDocs::new(ServerSlug::parse("artifact").unwrap())
                .with_doc("agents", "Agents", "# Synthetic Artifact fixture")
                .with_doc("design", "Design", "# Metadata tests only")
        });
        &DOCS
    }
    fn server_config() -> ServerConfig {
        let mut config = ServerConfig::default();
        config.server_info = Implementation::new("artifact", "1");
        config
    }
}
impl DomainServer for Owner {
    type Contract = Contract;
    fn setup() -> &'static McpServerSetup<Contract> {
        static SETUP: LazyLock<McpServerSetup<Contract>> =
            LazyLock::new(|| McpServerSetup::new().unwrap());
        &SETUP
    }
    fn routes() -> &'static Routes<Self> {
        static ROUTES: LazyLock<Routes<Owner>> = LazyLock::new(|| {
            let policy = RoutePolicy::permission(ArtifactPermission::ArtifactsRead).unwrap();
            Routes::builder(policy.clone())
                .template::<ReadArtifact, _, _>(
                    ResourceBuilder::new("Synthetic record")
                        .policy(policy)
                        .cache(ReadCache::NoStore)
                        .reader(read),
                )
                .build()
        });
        &ROUTES
    }
}
async fn read(
    owner: Owner,
    request: ReadArtifact,
    context: RequestContext<RoleServer>,
) -> Result<ArtifactEntry, ErrorData> {
    hub_identity(&context)?;
    let requested = request.artifact.to_string();
    assert!(
        requested == FIRST || requested == SECOND,
        "fixture only serves two IDs"
    );
    let (denied, displaced, delay, failure) = {
        let mut state = owner.state.lock().unwrap();
        state.reads.push(requested.clone());
        (state.denied, state.displaced, state.delay, state.failure)
    };
    if !delay.is_zero() {
        tokio::time::sleep(delay).await;
    }
    if requested == FIRST && denied {
        return Err(ErrorData::invalid_params("Unavailable", None));
    }
    let echoed = if requested == FIRST && displaced {
        SECOND
    } else {
        requested.as_str()
    };
    let mut entry = json!({"artifact":{"artifactId":echoed,"name":"private synthetic title","mediaType":"text/plain","size":12,"owner":"user@example.com","labels":[],"releaseState":"private","state":"available","provenance":{"caller":"user@example.com"},"metadata":{"private":"synthetic"},"createdAt":"2026-11-23T00:00:00Z"},"level":"read"});
    if requested == FIRST {
        match failure {
            Some(Failure::Internal) => {
                return Err(ErrorData::internal_error(
                    "private synthetic Artifact failure",
                    None,
                ));
            }
            Some(Failure::Unavailable) => entry["artifact"]["state"] = json!("uploading"),
            Some(Failure::MissingSize) => {
                entry["artifact"].as_object_mut().unwrap().remove("size");
            }
            None => {}
        }
    }
    Ok(serde_json::from_value(entry).unwrap())
}
pub fn serve(mesh: &mut TestMesh) -> Arc<Mutex<State>> {
    let owner = Owner::default();
    let state = owner.state.clone();
    mesh.register_server(
        ServerSlug::parse("artifact").unwrap(),
        Owner::routes().authorization(),
    );
    mesh.serve(
        testing::for_domain::<Owner>()
            .handler(move || Hosted::new(owner.clone()))
            .build(),
    );
    state
}
