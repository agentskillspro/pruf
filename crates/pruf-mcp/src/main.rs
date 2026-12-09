//! Pruf MCP Server
//!
//! Exposes skill validation tools via the Model Context Protocol.

use anyhow::Result;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("pruf_mcp=info".parse()?))
        .with_writer(std::io::stderr)
        .init();

    tracing::info!("Starting Pruf MCP server...");

    pruf_mcp::server::run().await
}
