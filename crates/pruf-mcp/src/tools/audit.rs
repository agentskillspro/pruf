//! skill_audit tool implementation

use pruf_core::{LintConfig, lint_skill, load_skill};
use serde::Deserialize;
use serde_json::json;

use crate::server::McpError;

#[derive(Debug, Deserialize)]
struct AuditParams {
    skill_path: String,
    /// No longer supported here: `skill_audit` is static so MCP clients can
    /// run it without approval. Runtime checks are `skill_trace`.
    #[serde(default)]
    include_runtime: bool,
}

pub async fn handle(arguments: serde_json::Value) -> Result<serde_json::Value, McpError> {
    let params: AuditParams = serde_json::from_value(arguments)
        .map_err(|e| McpError::invalid_params(format!("Invalid arguments: {e}")))?;
    if params.include_runtime {
        return Err(McpError::invalid_params(
            "skill_audit only runs static checks; use skill_trace to run the skill through an agent"
                .to_string(),
        ));
    }

    let skill = load_skill(std::path::Path::new(&params.skill_path))
        .map_err(|e| McpError::tool(format!("Failed to load skill: {e}")))?;

    let lint_result = lint_skill(&skill, &LintConfig::default());
    Ok(crate::server::text_content(&json!({
        "static_analysis": {
            "valid": lint_result.valid,
            "errors": lint_result.errors,
            "warnings": lint_result.warnings,
            "token_count": lint_result.token_count,
            "quality_score": lint_result.quality_score
        }
    })))
}
