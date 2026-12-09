//! skill_audit tool implementation

use pruf_core::{LintConfig, Skill, lint_skill, parse_skill};
use pruf_harness::{HarnessConfig, HarnessType};
use serde::Deserialize;
use serde_json::json;

use crate::server::McpError;

#[derive(Debug, Deserialize)]
struct AuditParams {
    skill_path: String,
    /// Also run the skill once through a real agent CLI.
    #[serde(default)]
    include_runtime: bool,
    /// Agent for the runtime check (default: claude).
    #[serde(default)]
    agent: Option<String>,
}

pub async fn handle(arguments: serde_json::Value) -> Result<serde_json::Value, McpError> {
    let params: AuditParams = serde_json::from_value(arguments)
        .map_err(|e| McpError::invalid_params(format!("Invalid arguments: {e}")))?;

    let content = std::fs::read_to_string(&params.skill_path)
        .map_err(|e| McpError::tool(format!("Failed to read skill file: {e}")))?;
    let skill =
        parse_skill(&content).map_err(|e| McpError::tool(format!("Failed to parse skill: {e}")))?;

    let lint_result = lint_skill(&skill, &LintConfig::default());
    let mut report = json!({
        "static_analysis": {
            "valid": lint_result.valid,
            "errors": lint_result.errors,
            "warnings": lint_result.warnings,
            "token_count": lint_result.token_count,
            "quality_score": lint_result.quality_score
        }
    });

    if params.include_runtime {
        let agent = params.agent.as_deref().unwrap_or("claude");
        report["runtime_analysis"] =
            runtime_analysis(&skill, agent, HarnessConfig::default()).await?;
    }

    Ok(crate::server::text_content(&report))
}

/// Run the skill once through `agent` using its first trigger (or its name) as
/// the prompt. Reports `"skipped"` when the agent CLI isn't installed.
pub async fn runtime_analysis(
    skill: &Skill,
    agent: &str,
    config: HarnessConfig,
) -> Result<serde_json::Value, McpError> {
    let harness_type: HarnessType = agent
        .parse()
        .map_err(|_| McpError::invalid_params(format!("Unknown agent: {agent}")))?;
    let harness = pruf_harness::create_harness(harness_type, config);

    if !harness.is_available().await {
        return Ok(json!({
            "status": "skipped",
            "agent": agent,
            "reason": format!("{agent} CLI not found on PATH"),
        }));
    }

    let prompt = skill
        .metadata
        .triggers
        .first()
        .cloned()
        .unwrap_or_else(|| format!("Use the {} skill", skill.name));

    Ok(match harness.execute_skill(skill, &prompt).await {
        Ok(r) => json!({
            "status": "ran",
            "agent": agent,
            "prompt": prompt,
            "triggered": r.triggered,
            "latency_ms": r.latency_ms,
            "tokens_used": r.tokens_used,
        }),
        Err(e) => json!({
            "status": "error",
            "agent": agent,
            "prompt": prompt,
            "error": e.to_string(),
        }),
    })
}
