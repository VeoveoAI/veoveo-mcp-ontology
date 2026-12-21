//! The server's checked contract: slug, scheme, scope, documents, skills, the fixed
//! resources it lists and the templates it declares.
use std::sync::LazyLock;

use rmcp::model::{ServerCapabilities, ServerConfig};
use veoveo_hub_sdk::{
    docs::ServerDocs,
    server_contract::{McpServerContract, McpServerSetup},
    skills::ServerSkills,
};
use veoveo_types::ResourceScheme;

use crate::contract::{OntologyProvider, OntologyScope};

/// The crate documents embedded at build time and served under `ontology://docs`,
/// `ontology://docs/{doc_id}`, `ontology://contract` and the admin document routes.
pub(crate) static SERVER_DOCS: LazyLock<ServerDocs> =
    LazyLock::new(|| veoveo_hub_sdk::server_docs!("ontology"));

/// The skills under `skills/`, embedded at build time by `build.rs` and served at
/// `skill://ontology/…`.
pub(crate) static SERVER_SKILLS: LazyLock<ServerSkills> =
    LazyLock::new(|| veoveo_hub_sdk::server_skills!("ontology"));

pub struct OntologyContract;

pub(crate) static SERVER_SETUP: LazyLock<McpServerSetup<OntologyContract>> =
    LazyLock::new(|| McpServerSetup::new().expect("the ontology's MCP contract setup"));

impl McpServerContract for OntologyContract {
    type Scope = OntologyScope;
    type Server = super::OntologyMcp;
    type Provider = OntologyProvider;

    fn scheme() -> ResourceScheme {
        ResourceScheme::parse("ontology").expect("declared ontology scheme")
    }
    fn scopes() -> &'static [OntologyScope] {
        <OntologyScope as veoveo_types::Vocabulary>::ALL
    }
    fn documents() -> &'static ServerDocs {
        &SERVER_DOCS
    }
    fn skills() -> &'static ServerSkills {
        &SERVER_SKILLS
    }
    fn server_config() -> ServerConfig {
        server_config()
    }
}

fn server_config() -> ServerConfig {
    let mut capabilities = ServerCapabilities::builder()
        .enable_tools()
        .enable_resources()
        .enable_completions()
        .build();
    if let Some(registration) = super::declarations::REGISTRATION.get() {
        veoveo_hub_sdk::registration::mcp::advertise(
            &mut capabilities,
            registration,
            &super::requirements::AUTHORIZATION,
        );
    }
    let mut info = ServerConfig::default();
    info.capabilities = capabilities;
    info.server_info = rmcp::model::Implementation::new("ontology", env!("CARGO_PKG_VERSION"));
    info.instructions = Some(INSTRUCTIONS.to_owned());
    info
}

/// What the server is and which skill says how to use it. A server's instructions say no
/// more: its guidance is in its skills.
const INSTRUCTIONS: &str = "Reads publisher-owned definitions, exact review revisions and retained world interpretations as the caller. Its skill says \
     how: skill://ontology/review-domains/SKILL.md.";

#[cfg(test)]
mod tests {
    #[test]
    fn the_instructions_name_every_skill_the_server_serves() {
        let skills = &*super::SERVER_SKILLS;
        assert_eq!(skills.skills().len(), 1);
        for skill in skills.skills() {
            assert!(super::INSTRUCTIONS.contains(&skill.uri), "{}", skill.uri);
        }
    }

    #[test]
    fn the_setup_declares_the_native_resources_and_templates() {
        let setup = &*super::SERVER_SETUP;
        for uri in [
            "ontology://docs",
            "ontology://contract",
            "ontology://domains",
        ] {
            assert!(
                setup
                    .resources()
                    .iter()
                    .any(|resource| resource.descriptor().uri == uri),
                "{uri}"
            );
        }
        for template in [
            "ontology://domains{?limit,cursor}",
            "ontology://domains/{repository}/{root_key}",
            "ontology://domains/{repository}/revisions/{revision}/{root_key}",
            "ontology://concepts/{repository}/{revision}/{root_key}/{+path}",
            "ontology://descriptions/concepts/{repository}/{revision}/{root_key}/{+path}",
            "ontology://sources/{repository}/{revision}/{root_key}/{+path}",
            "ontology://worlds/{run}",
            "ontology://descriptions/worlds/{run}",
        ] {
            assert!(
                setup
                    .resource_templates()
                    .iter()
                    .any(|resource| resource.template().as_str() == template),
                "{template}"
            );
        }
    }
}
