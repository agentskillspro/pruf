//! MCP server command

use anyhow::Result;

pub async fn run(_port: u16) -> Result<()> {
    println!("Starting Pruf MCP server...");
    pruf_mcp::server::run().await
}
