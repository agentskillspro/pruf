//! MCP server command

use anstream::eprintln;
use anyhow::Result;

/// Serve MCP over stdio. Nothing but JSON-RPC may be written to stdout.
pub async fn run(port: Option<u16>) -> Result<()> {
    if port.is_some() {
        eprintln!("pruf: --port is ignored; the MCP server speaks stdio.");
    }
    pruf_mcp::server::run().await
}
