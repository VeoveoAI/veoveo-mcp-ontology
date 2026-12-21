#[cfg(feature = "contract")]
pub mod contract;
#[cfg(feature = "contract")]
pub fn server() -> veoveo_types::ServerSlug {
    veoveo_types::ServerSlug::parse("ontology").expect("Ontology server")
}
#[cfg(feature = "server")]
mod bundle;
#[cfg(feature = "server")]
mod content;
#[cfg(feature = "server")]
mod identity;
#[cfg(feature = "server")]
pub mod lore;
#[cfg(feature = "server")]
pub mod mcp;
#[cfg(feature = "server")]
mod okf;
#[cfg(feature = "server")]
pub mod server;

#[cfg(feature = "server")]
mod simulation;
#[cfg(feature = "server")]
mod world;
