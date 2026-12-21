//! A standalone, read-only Factory provider. A process serves one MCP identity.
mod skills;

use crate::lore::Hub;
use anyhow::{Result, ensure};
use rmcp::model::{Implementation, ServerCapabilities, ServerConfig};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{LazyLock, OnceLock},
};
use veoveo_hub_sdk::{
    DeploymentId, PublicDeployment,
    calls::{ProviderContract, ResourceRead},
    docs::ServerDocs,
    hosting::{
        ClientContext, DomainServer, ReadCache, ResourceBuilder, RoutePolicy, Routes, hub_identity,
    },
    registration::{RegistrationDeclaration, ServerEndpoint, ServerVersion},
    server_contract::{McpServerContract, McpServerSetup},
};
use veoveo_types::{ResourceAddress, ResourceScheme, ResourceUri, ServerSlug};

struct Publication {
    slug: ServerSlug,
    scheme: ResourceScheme,
    roots: Vec<Root>,
    linked: bool,
}

static PUBLICATION: OnceLock<Publication> = OnceLock::new();
static REGISTRATION: OnceLock<RegistrationDeclaration> = OnceLock::new();

fn publication() -> &'static Publication {
    PUBLICATION
        .get()
        .expect("content provider initialized before registration")
}

const ROOTS: [Root; 3] = [Root("knowledge"), Root("scenarios"), Root("skills")];

fn directories(checkout: &Path) -> Result<Vec<Root>> {
    let mut roots = Vec::new();
    for root in ROOTS {
        match checkout.join(root.0).symlink_metadata() {
            Ok(meta) => {
                ensure!(meta.is_dir(), "{} must be a directory", root.0);
                roots.push(root);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    ensure!(!roots.is_empty(), "no content directories to publish");
    Ok(roots)
}

pub(crate) fn initialize(
    slug: ServerSlug,
    deployment: &PublicDeployment,
    id: DeploymentId,
    checkout: &Path,
    linked: bool,
) -> Result<RegistrationDeclaration> {
    let scheme = ResourceScheme::parse(slug.as_str())?;
    ensure!(slug.as_str() != "veoveo", "reserved content provider name");
    let endpoint = deployment.server(slug.as_str())?;
    PUBLICATION
        .set(Publication {
            slug: slug.clone(),
            scheme: scheme.clone(),
            roots: directories(checkout)?,
            linked,
        })
        .map_err(|_| anyhow::anyhow!("content provider initialized twice"))?;
    Content::routes().authorization().check(&slug, &scheme)?;
    let declaration = RegistrationDeclaration {
        deployment: id,
        slug,
        uri_scheme: scheme,
        version: ServerVersion::new(env!("CARGO_PKG_VERSION"))?,
        endpoint: ServerEndpoint::new(url::Url::parse(&format!("{}/mcp", endpoint.public_url()))?)?,
        surfaces: Content::routes().surfaces(),
    };
    REGISTRATION
        .set(declaration.clone())
        .map_err(|_| anyhow::anyhow!("content provider registered twice"))?;
    Content::setup();
    Ok(declaration)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Root(&'static str);

#[derive(Debug, thiserror::Error)]
#[error("invalid content address")]
struct InvalidAddress;

impl ResourceAddress for Root {
    type Error = InvalidAddress;
    fn parse(uri: &ResourceUri) -> Result<Self, Self::Error> {
        publication()
            .roots
            .iter()
            .copied()
            .find(|root| root.to_uri().is_ok_and(|found| &found == uri))
            .ok_or(InvalidAddress)
    }
    fn to_uri(&self) -> Result<ResourceUri, Self::Error> {
        ResourceUri::new(format!(
            "{}://content/{}",
            publication().scheme.as_str(),
            self.0
        ))
        .map_err(|_| InvalidAddress)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, veoveo_hub_sdk::SingleOutput)]
struct Declaration {
    root: String,
}

impl ResourceRead for Root {
    type Provider = Provider;
    type Address = Self;
    type Content = Declaration;
    fn address(&self) -> Self {
        *self
    }
}

pub(crate) struct Provider;
impl ProviderContract for Provider {
    fn slug() -> ServerSlug {
        publication().slug.clone()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, veoveo_types::Vocabulary)]
#[vocabulary(scope)]
pub(crate) enum ContentScope {
    #[vocabulary(rename = "content:read")]
    Read,
}

pub(crate) struct Contract;
impl McpServerContract for Contract {
    type Provider = Provider;
    type Server = Content;
    type Scope = ContentScope;
    fn scheme() -> ResourceScheme {
        publication().scheme.clone()
    }
    fn scopes() -> &'static [ContentScope] {
        &[ContentScope::Read]
    }
    fn documents() -> &'static ServerDocs {
        static DOCS: LazyLock<ServerDocs> = LazyLock::new(|| {
            let guide = "Explore the selected provider through Hub. Read skills using the addresses in its current listing.";
            ServerDocs::new(Provider::slug())
                .with_doc("agents", "Agents", guide)
                .with_doc("design", "Design", include_str!("DESIGN.md"))
        });
        &DOCS
    }
    fn server_config() -> ServerConfig {
        let mut info = ServerConfig::default();
        info.server_info =
            Implementation::new(publication().slug.as_str(), env!("CARGO_PKG_VERSION"));
        info.capabilities = ServerCapabilities::builder().enable_resources().build();
        if let Some(registration) = REGISTRATION.get() {
            veoveo_hub_sdk::registration::mcp::advertise(
                &mut info.capabilities,
                registration,
                &Content::routes().authorization(),
            );
        }
        info
    }
}

#[derive(Clone)]
pub(crate) struct Content(pub Hub);

impl DomainServer for Content {
    type Contract = Contract;
    fn setup() -> &'static McpServerSetup<Contract> {
        static SETUP: LazyLock<McpServerSetup<Contract>> =
            LazyLock::new(|| McpServerSetup::new().expect("content MCP setup"));
        &SETUP
    }
    fn routes() -> &'static Routes<Self> {
        static ROUTES: LazyLock<Routes<Content>> = LazyLock::new(|| {
            let mut routes = Routes::<Content>::builder(RoutePolicy::Authenticated).calls_hub();
            for &root in &publication().roots {
                routes = routes.singleton(
                    root,
                    ResourceBuilder::new("Published directory")
                        .reader(|_: Content, read: Root, _| async move {
                            Ok(Declaration {
                                root: read.0.to_owned(),
                            })
                        })
                        .policy(RoutePolicy::Authenticated)
                        .cache(ReadCache::NoStore),
                );
            }
            if publication().linked || publication().roots.contains(&Root("skills")) {
                routes = routes.scoped_skills(
                    RoutePolicy::Authenticated,
                    |domain, context| async move {
                        hub_identity(&context)?;
                        let reader = domain.0.reader(context.client()?);
                        Ok(skills::load(&reader, None)
                            .await?
                            .iter()
                            .map(|skill| skill.manifest())
                            .collect())
                    },
                    |domain, address, context| async move {
                        hub_identity(&context)?;
                        let reader = domain.0.reader(context.client()?);
                        Ok(skills::load(&reader, Some(&address)).await?.pop())
                    },
                );
            }
            routes.build()
        });
        &ROUTES
    }
}

#[cfg(test)]
mod tests;
