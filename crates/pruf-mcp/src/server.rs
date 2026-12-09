//! MCP server implementation

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, Write};

use crate::tools;

/// MCP request structure
#[derive(Debug, Deserialize)]
struct McpRequest {
    // Part of the JSON-RPC envelope; deserialized for protocol completeness
    // but not otherwise inspected.
    #[allow(dead_code)]
    jsonrpc: String,
    id: Option<serde_json::Value>,
    method: String,
    params: Option<serde_json::Value>,
}

/// MCP response structure
#[derive(Debug, Serialize)]
struct McpResponse {
    jsonrpc: String,
    id: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<McpError>,
}

/// MCP error structure
#[derive(Debug, Serialize)]
pub struct McpError {
    pub code: i32,
    pub message: String,
}

/// Run the MCP server (stdio transport)
pub async fn run() -> Result<()> {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    for line in stdin.lock().lines() {
        let line = line?;
        if line.is_empty() {
            continue;
        }

        let request: McpRequest = match serde_json::from_str(&line) {
            Ok(req) => req,
            Err(e) => {
                let error_response = McpResponse {
                    jsonrpc: "2.0".to_string(),
                    id: None,
                    result: None,
                    error: Some(McpError {
                        code: -32700,
                        message: format!("Parse error: {}", e),
                    }),
                };
                writeln!(stdout, "{}", serde_json::to_string(&error_response)?)?;
                stdout.flush()?;
                continue;
            }
        };

        let response = handle_request(request).await;
        writeln!(stdout, "{}", serde_json::to_string(&response)?)?;
        stdout.flush()?;
    }

    Ok(())
}

/// Handle an MCP request
async fn handle_request(request: McpRequest) -> McpResponse {
    let result = match request.method.as_str() {
        "initialize" => handle_initialize(),
        "tools/list" => handle_tools_list(),
        "tools/call" => handle_tools_call(request.params).await,
        _ => Err(McpError {
            code: -32601,
            message: format!("Method not found: {}", request.method),
        }),
    };

    match result {
        Ok(value) => McpResponse {
            jsonrpc: "2.0".to_string(),
            id: request.id,
            result: Some(value),
            error: None,
        },
        Err(error) => McpResponse {
            jsonrpc: "2.0".to_string(),
            id: request.id,
            result: None,
            error: Some(error),
        },
    }
}

/// Handle initialize request
fn handle_initialize() -> Result<serde_json::Value, McpError> {
    Ok(serde_json::json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {
            "tools": {}
        },
        "serverInfo": {
            "name": "pruf-mcp",
            "version": env!("CARGO_PKG_VERSION")
        }
    }))
}

/// Handle tools/list request
fn handle_tools_list() -> Result<serde_json::Value, McpError> {
    Ok(serde_json::json!({
        "tools": [
            {
                "name": "skill/audit",
                "description": "Static lint and runtime smoke test a SKILL.md file",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "skill_path": {
                            "type": "string",
                            "description": "Path to the SKILL.md file"
                        },
                        "include_runtime": {
                            "type": "boolean",
                            "description": "Include runtime smoke tests",
                            "default": true
                        }
                    },
                    "required": ["skill_path"]
                }
            },
            {
                "name": "skill/trace",
                "description": "Instrument a skill execution and capture the full decision trace",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "skill_path": {
                            "type": "string",
                            "description": "Path to the SKILL.md file"
                        },
                        "prompt": {
                            "type": "string",
                            "description": "The prompt to trace"
                        },
                        "agent": {
                            "type": "string",
                            "description": "Agent to test on",
                            "enum": ["claude", "cursor", "codex", "opencode", "aider", "droid"]
                        }
                    },
                    "required": ["skill_path", "prompt"]
                }
            },
            {
                "name": "skill/diagnose",
                "description": "Explain why a skill didn't fire",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "skill_path": {
                            "type": "string",
                            "description": "Path to the SKILL.md file"
                        },
                        "prompt": {
                            "type": "string",
                            "description": "The prompt that should have triggered the skill"
                        }
                    },
                    "required": ["skill_path", "prompt"]
                }
            },
            {
                "name": "skill/compare",
                "description": "Benchmark skill v1 against v2",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "skill_v1_path": {
                            "type": "string",
                            "description": "Path to skill v1"
                        },
                        "skill_v2_path": {
                            "type": "string",
                            "description": "Path to skill v2"
                        },
                        "test_prompts": {
                            "type": "array",
                            "items": { "type": "string" },
                            "description": "Prompts to test against both versions"
                        }
                    },
                    "required": ["skill_v1_path", "skill_v2_path", "test_prompts"]
                }
            }
        ]
    }))
}

/// Handle tools/call request
async fn handle_tools_call(
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value, McpError> {
    let params = params.ok_or_else(|| McpError {
        code: -32602,
        message: "Missing params".to_string(),
    })?;

    let tool_name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| McpError {
            code: -32602,
            message: "Missing tool name".to_string(),
        })?;

    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or(serde_json::json!({}));

    match tool_name {
        "skill/audit" => tools::audit::handle(arguments).await,
        "skill/trace" => tools::trace::handle(arguments).await,
        "skill/diagnose" => tools::diagnose::handle(arguments).await,
        "skill/compare" => tools::compare::handle(arguments).await,
        _ => Err(McpError {
            code: -32602,
            message: format!("Unknown tool: {}", tool_name),
        }),
    }
}
