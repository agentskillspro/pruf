//! skill/trace tool implementation

use pruf_core::parse_skill;
use pruf_harness::{create_harness, HarnessConfig, HarnessType};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct TraceParams {
    skill_path: String,
    prompt: String,
    #[serde(alias = "harness", default = "default_agent")]
    agent: String,
}

fn default_agent() -> String {
    "claude-code".to_string()
}

pub async fn handle(
    arguments: serde_json::Value,
) -> Result<serde_json::Value, super::super::server::McpError> {
    let params: TraceParams = serde_json::from_value(arguments).map_err(|e| {
        super::super::server::McpError {
            code: -32602,
            message: format!("Invalid arguments: {}", e),
        }
    })?;

    // Read and parse the SKILL.md file
    let content = std::fs::read_to_string(&params.skill_path).map_err(|e| {
        super::super::server::McpError {
            code: -32000,
            message: format!("Failed to read skill file: {}", e),
        }
    })?;

    let skill = parse_skill(&content).map_err(|e| super::super::server::McpError {
        code: -32000,
        message: format!("Failed to parse skill: {}", e),
    })?;

    let skill_name = skill.name.clone();

    // Parse the harness type from the agent parameter
    let harness_type: HarnessType =
        params
            .agent
            .parse()
            .map_err(|_| super::super::server::McpError {
                code: -32602,
                message: format!("Unknown agent/harness type: {}", params.agent),
            })?;

    // Create a harness and execute with tracing
    let harness = create_harness(harness_type, HarnessConfig::default());

    let result = harness
        .execute_with_trace(&skill, &params.prompt)
        .await
        .map_err(|e| super::super::server::McpError {
            code: -32000,
            message: format!("Execution failed: {}", e),
        })?;

    // Build the decisions array from the trace if available
    let decisions: serde_json::Value = match &result.trace {
        Some(trace) => serde_json::to_value(&trace.decision_trace).unwrap_or(serde_json::json!([])),
        None => serde_json::json!([]),
    };

    let tokens_used: serde_json::Value = if result.tokens_used > 0 {
        serde_json::json!(result.tokens_used)
    } else {
        serde_json::Value::Null
    };

    Ok(serde_json::json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&serde_json::json!({
                "skill_name": skill_name,
                "triggered": result.triggered,
                "output": result.output,
                "latency_ms": result.latency_ms,
                "tokens_used": tokens_used,
                "decisions": decisions,
            })).unwrap()
        }]
    }))
}
