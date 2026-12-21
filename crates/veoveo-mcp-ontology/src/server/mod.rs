//! The hosted process: register with the Hub, then serve MCP until SIGTERM or Ctrl-C. Process stop
//! preserves native resume credentials. The server has no tables and starts no Task.
mod config;
mod registration;

use std::net::SocketAddr;

use anyhow::{Context, Result};
use clap::Parser;
use veoveo_hub_sdk::{
    PublicDeployment, TelemetryGuard,
    hosting::{DomainServer, Hosted, HostedServer, ServerCalls},
    init_server_telemetry,
    registration::{ClientMetadata, client::Registration, statement::ServerKeyPair},
};

use crate::{
    lore::Hub,
    mcp::{self, OntologyMcp},
};

use config::Args;

pub async fn run() -> Result<()> {
    veoveo_hub_sdk::tls::install().context("installing the Veoveo TLS profile")?;
    let _ = dotenvy::dotenv();
    let args = Args::parse();
    let deployment = args.public_deployment()?;
    let declaration = if let Some(slug) = args.content_server.clone() {
        let linked = std::env::var_os("VEOVEO_LINKED_REVISION").is_some();
        let path = if linked { "/sandbox/link" } else { "." };
        crate::content::initialize(
            slug,
            &deployment,
            args.deployment_id,
            std::path::Path::new(path),
            linked,
        )?
    } else {
        let declaration = mcp::registration(&deployment, args.deployment_id)?;
        mcp::REGISTRATION
            .set(declaration.clone())
            .map_err(|_| anyhow::anyhow!("the registration was declared twice"))?;
        mcp::force_setup();
        declaration
    };
    if args.describe_registration {
        let metadata = registration::prepare(&args, declaration)?;
        serde_json::to_writer_pretty(std::io::stdout().lock(), &metadata)?;
        println!();
        return Ok(());
    }
    let _telemetry: TelemetryGuard =
        init_server_telemetry("veoveo-mcp-ontology", "info,veoveo_mcp_ontology=debug")?;
    let registration::Registered {
        client,
        registration,
        metadata,
        key,
        http,
    } = registration::register(&args, declaration).await?;
    // Process stop preserves saved native registration; explicit retirement and the
    // Hub's existing orphan grace remain separate.
    let issued = registration.clone();
    let mut served = None;
    let maintained = client
        .maintain(registration, async {
            served = Some(serve(&args, &deployment, &issued, &metadata, &key, http).await);
        })
        .await;
    if let Err(error) = maintained {
        tracing::warn!(%error, "registration lifecycle failed");
    }
    served.context("the registration ended before serving finished")?
}

/// Serve until SIGTERM or Ctrl-C.
async fn serve(
    args: &Args,
    deployment: &PublicDeployment,
    registration: &Registration,
    metadata: &ClientMetadata,
    key: &ServerKeyPair,
    http: reqwest::Client,
) -> Result<()> {
    let calls = ServerCalls::discover(registration, metadata, key, http.clone())
        .await
        .context("discovering the Hub's token endpoint")?;
    let hub = Hub::new(
        args.hub_issuer
            .as_ref()
            .context("serving requires a Hub issuer")?,
    )?;
    if args.content_server.is_some() {
        host(
            crate::content::Content(hub),
            args,
            deployment,
            registration,
            http,
            calls,
        )
        .await
    } else {
        let domain = OntologyMcp::new(hub).context("assembling the App's document")?;
        host(domain, args, deployment, registration, http, calls).await
    }
}

async fn host<D: DomainServer>(
    domain: D,
    args: &Args,
    deployment: &PublicDeployment,
    registration: &Registration,
    http: reqwest::Client,
    calls: ServerCalls,
) -> Result<()> {
    let hosted = HostedServer::for_domain::<D>()
        .deployment(deployment, args.allow_loopback_hosts)?
        .allowed_hosts(args.allowed_hosts.iter().cloned())
        .internal_trust(registration.access_tokens(), http)?
        .handler(move || Hosted::new(domain.clone()))
        .calls(calls)
        .build();
    hosted
        .serve(SocketAddr::from(([0, 0, 0, 0], args.port)))
        .await
}
