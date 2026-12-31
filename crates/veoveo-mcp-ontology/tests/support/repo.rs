//! Repo fixture for the delegated picker. The caller can lose access mid-flow.
use super::{P, revision};
use rmcp::model::{Implementation, ServerConfig};
use serde_json::json;
use std::sync::{
    Arc, LazyLock,
    atomic::{AtomicBool, Ordering},
};
use veoveo_hub_sdk::{
    docs::ServerDocs,
    hosting::{
        DomainServer, Hosted, RoutePolicy, Routes, ToolError, hub_identity,
        testing::{self, TestMesh},
    },
    server_contract::{McpServerContract, McpServerSetup},
};
use veoveo_mcp_repo::contract::{
    ActivityRequest, ListFilesRequest, RepoPermission, RepoProvider, RepoScope,
};
use veoveo_types::{ResourceScheme, ServerSlug};

#[derive(Clone, Default)]
struct Owner(Arc<AtomicBool>);
struct Contract;
impl McpServerContract for Contract {
    type Server = Owner;
    type Scope = RepoScope;
    type Provider = RepoProvider;
    fn scheme() -> ResourceScheme {
        ResourceScheme::parse("repo").unwrap()
    }
    fn scopes() -> &'static [RepoScope] {
        RepoScope::ALL
    }
    fn documents() -> &'static ServerDocs {
        static DOCS: LazyLock<ServerDocs> = LazyLock::new(|| {
            ServerDocs::new(ServerSlug::parse("repo").unwrap())
                .with_doc("agents", "Agents", "# Repo")
                .with_doc("design", "Design", "# Review fixture")
        });
        &DOCS
    }
    fn server_config() -> ServerConfig {
        let mut config = ServerConfig::default();
        config.server_info = Implementation::new("repo", "1");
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
            let policy = RoutePolicy::permission(RepoPermission::FilesRead).unwrap();
            Routes::<Owner>::builder(policy.clone())
            .tool::<ListFilesRequest,_,_>("Repositories",policy.clone(),|owner,request,ctx|async move{
                hub_identity(&ctx)?;
                assert_eq!(request,ListFilesRequest::default());
                let mut rows=vec![];
                if !owner.0.load(Ordering::SeqCst){rows.push(json!({"id":P,"name":"Warehouse · example"}));}
                Ok(serde_json::from_value(json!({"repositories":rows})).unwrap())
            })
            .tool::<ActivityRequest,_,_>("Pushes",policy,|owner,request,ctx|async move{
                hub_identity(&ctx)?;
                if owner.0.load(Ordering::SeqCst){return Err(ToolError::Rejected("unavailable".into()));}
                assert!(request.branch.is_none());
                assert_eq!(request.repository.unwrap().as_str(),P);
                Ok(serde_json::from_value(json!({"pushes":[{"repository":P,"repositoryName":"Warehouse","branch":"night-shift","revision":revision(),"number":1,"message":"Review delivery\nPrivate detail","at":1234,"by":{"name":"Do not copy","yours":false}}]})).unwrap())
            }).build()
        });
        &ROUTES
    }
}
pub fn serve(mesh: &mut TestMesh) -> Arc<AtomicBool> {
    let owner = Owner::default();
    let denied = owner.0.clone();
    mesh.register_server(
        ServerSlug::parse("repo").unwrap(),
        Owner::routes().authorization(),
    );
    mesh.serve(
        testing::for_domain::<Owner>()
            .handler(move || Hosted::new(owner.clone()))
            .build(),
    );
    denied
}
