//! MCP server implementation
//!
//! Requests are read continuously: `tools/call` runs in its own task (at most
//! [`MAX_CONCURRENT_CALLS`] at once) so `ping`, `tools/list` and
//! `notifications/cancelled` are handled while a slow agent run is in
//! progress. Every response goes through a single writer task, one line each.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{Semaphore, mpsc};
use tokio::task::{AbortHandle, JoinSet};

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

/// JSON-RPC code for a tool that ran but failed (reported as `isError`).
const TOOL_ERROR: i32 = -32000;

impl McpError {
    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self {
            code: -32602,
            message: message.into(),
        }
    }

    /// A tool execution failure, returned to the model as an `isError` result.
    pub fn tool(message: impl Into<String>) -> Self {
        Self {
            code: TOOL_ERROR,
            message: message.into(),
        }
    }
}

/// Wrap a JSON value as an MCP text-content tool result.
pub fn text_content<T: Serialize>(value: &T) -> serde_json::Value {
    let text = serde_json::to_string_pretty(value)
        .unwrap_or_else(|e| format!("{{\"error\": \"serialize: {e}\"}}"));
    serde_json::json!({ "content": [{ "type": "text", "text": text }] })
}

/// Tools as advertised. Names must match `^[a-zA-Z0-9_-]+$` for the
/// Anthropic API; the original `skill/...` names are still accepted.
const TOOL_ALIASES: &[(&str, &str)] = &[
    ("skill_audit", "skill/audit"),
    ("skill_trace", "skill/trace"),
    ("skill_diagnose", "skill/diagnose"),
    ("skill_compare", "skill/compare"),
];

/// Tool calls that may run at once; the rest wait their turn.
pub const MAX_CONCURRENT_CALLS: usize = 4;

/// Run the MCP server (stdio transport)
pub async fn run() -> Result<()> {
    serve(tokio::io::stdin(), tokio::io::stdout()).await
}

/// Serve MCP over any line-delimited byte stream. Returns once `input` ends
/// and every running tool call has answered.
pub async fn serve<R, W>(input: R, output: W) -> Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let writer = tokio::spawn(async move {
        let mut output = output;
        while let Some(line) = rx.recv().await {
            output.write_all(line.as_bytes()).await?;
            output.write_all(b"\n").await?;
            output.flush().await?;
        }
        std::io::Result::Ok(())
    });

    // Running tool calls by JSON-RPC id, so a cancellation can abort them.
    let running: Arc<Mutex<HashMap<String, AbortHandle>>> = Arc::default();
    let permits = Arc::new(Semaphore::new(MAX_CONCURRENT_CALLS));
    let mut calls = JoinSet::new();
    let mut lines = BufReader::new(input).lines();

    while let Some(line) = lines.next_line().await? {
        while calls.try_join_next().is_some() {}
        if line.trim().is_empty() {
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
                send(&tx, &error_response);
                continue;
            }
        };

        let Some(id) = request.id.clone() else {
            // Notifications never get a response; a cancellation stops the
            // call it names (its process is killed when the task is dropped).
            if request.method == "notifications/cancelled"
                && let Some(target) = request.params.as_ref().and_then(|p| p.get("requestId"))
                && let Some(call) = running.lock().unwrap().remove(&target.to_string())
            {
                call.abort();
            }
            continue;
        };

        if request.method != "tools/call" {
            send(&tx, &handle_request(request).await);
            continue;
        }

        let key = id.to_string();
        let (tx, permits, running_in_task) = (tx.clone(), permits.clone(), running.clone());
        // Hold the lock across spawn + insert so a fast call can't finish
        // (and remove itself) before it's registered.
        let mut map = running.lock().unwrap();
        let task_key = key.clone();
        let handle = calls.spawn(async move {
            let _permit = permits.acquire_owned().await;
            let response = handle_request(request).await;
            running_in_task.lock().unwrap().remove(&task_key);
            send(&tx, &response);
        });
        map.insert(key, handle);
        drop(map);
    }

    // Input closed: let running calls answer, then flush.
    while calls.join_next().await.is_some() {}
    drop(tx);
    writer.await??;
    Ok(())
}

fn send(tx: &mpsc::UnboundedSender<String>, response: &McpResponse) {
    match serde_json::to_string(response) {
        Ok(line) => {
            let _ = tx.send(line);
        }
        Err(e) => tracing::error!("serialize response: {e}"),
    }
}

/// Handle an MCP request
async fn handle_request(request: McpRequest) -> McpResponse {
    let result = match request.method.as_str() {
        "initialize" => handle_initialize(&request.params),
        "ping" => Ok(serde_json::json!({})),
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

/// MCP protocol versions this server speaks, newest first. Tool annotations
/// (read-only hints that let clients skip approval) arrived in 2025-03-26.
const PROTOCOL_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

/// Handle initialize request: answer with the client's protocol version when
/// we speak it, otherwise our newest.
fn handle_initialize(params: &Option<serde_json::Value>) -> Result<serde_json::Value, McpError> {
    let requested = params
        .as_ref()
        .and_then(|p| p.get("protocolVersion"))
        .and_then(|v| v.as_str());
    let version = requested
        .filter(|v| PROTOCOL_VERSIONS.contains(v))
        .unwrap_or(PROTOCOL_VERSIONS[0]);
    Ok(serde_json::json!({
        "protocolVersion": version,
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
                "name": "skill_audit",
                "title": "Lint a skill",
                "description": "Lint a SKILL.md (offline, read-only): errors and warnings with codes, quality score 0-100, token count. Valid means it passes the Agent Skills spec checks; fix errors first.",
                "annotations": {
                    "title": "Lint a skill",
                    "readOnlyHint": true,
                    "destructiveHint": false,
                    "idempotentHint": true,
                    "openWorldHint": false
                },
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "skill_path": {
                            "type": "string",
                            "description": "Path to the SKILL.md file (relative to where the server started, or absolute)"
                        }
                    },
                    "required": ["skill_path"]
                }
            },
            {
                "name": "skill_trace",
                "title": "Run a skill through an agent",
                "description": "Run the skill and prompt through a real agent CLI (Claude Code by default) in a scratch project and report whether it loaded and invoked the skill. Slow, uses the agent's account, and sends the skill and prompt to its model provider.",
                "annotations": {
                    "title": "Run a skill through an agent",
                    "readOnlyHint": false,
                    "destructiveHint": false,
                    "idempotentHint": false,
                    "openWorldHint": true
                },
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
                "name": "skill_diagnose",
                "title": "Why a skill didn't fire",
                "annotations": {
                    "title": "Why a skill didn't fire",
                    "readOnlyHint": true,
                    "destructiveHint": false,
                    "idempotentHint": true,
                    "openWorldHint": false
                },
                "description": "Explain why a skill didn't fire for a prompt (offline). Returns the prompt words its name and description are missing (missing_terms) and a suggested description that keeps the current one; add the missing words rather than deleting what the skill covers",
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
                "name": "skill_compare",
                "title": "Compare two skill versions",
                "annotations": {
                    "title": "Compare two skill versions",
                    "readOnlyHint": false,
                    "destructiveHint": false,
                    "idempotentHint": false,
                    "openWorldHint": true
                },
                "description": "Compare skill v1 with v2: lint quality and size, plus trigger rate, tokens and latency over real agent runs when test_prompts are given (two runs per prompt). Same numbers and verdict as `pruf compare`; rates are fractions 0-1.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "skill_v1_path": {
                            "type": "string",
                            "description": "Path to skill v1's SKILL.md"
                        },
                        "skill_v2_path": {
                            "type": "string",
                            "description": "Path to skill v2's SKILL.md"
                        },
                        "test_prompts": {
                            "type": "array",
                            "items": { "type": "string" },
                            "maxItems": tools::compare::MAX_PROMPTS,
                            "description": "Prompts both versions should fire on. Omit for a static (lint-only) comparison."
                        },
                        "agent": {
                            "type": "string",
                            "description": "Agent to run the prompts on",
                            "enum": ["claude", "cursor", "codex", "opencode", "aider", "droid"],
                            "default": "claude"
                        }
                    },
                    "required": ["skill_v1_path", "skill_v2_path"]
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

    let tool_name = TOOL_ALIASES
        .iter()
        .find(|(_, old)| *old == tool_name)
        .map_or(tool_name, |(new, _)| *new);

    let result = match tool_name {
        "skill_audit" => tools::audit::handle(arguments).await,
        "skill_trace" => tools::trace::handle(arguments).await,
        "skill_diagnose" => tools::diagnose::handle(arguments).await,
        "skill_compare" => tools::compare::handle(arguments).await,
        _ => {
            return Err(McpError::invalid_params(format!(
                "Unknown tool: {tool_name}"
            )));
        }
    };

    // Tool failures go back to the model as content, not protocol errors.
    match result {
        Err(e) if e.code == TOOL_ERROR => Ok(serde_json::json!({
            "content": [{ "type": "text", "text": e.message }],
            "isError": true
        })),
        other => other,
    }
}
