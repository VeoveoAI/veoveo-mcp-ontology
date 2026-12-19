#[tokio::main]
async fn main() -> anyhow::Result<()> {
    veoveo_mcp_ontology::server::run().await
}
