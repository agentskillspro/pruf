//! skill_diagnose tool implementation

use pruf_core::{parse_skill, why_not};
use serde::Deserialize;
use serde_json::json;

use crate::server::McpError;

#[derive(Debug, Deserialize)]
struct DiagnoseParams {
    skill_path: String,
    prompt: String,
}

pub async fn handle(arguments: serde_json::Value) -> Result<serde_json::Value, McpError> {
    let params: DiagnoseParams = serde_json::from_value(arguments)
        .map_err(|e| McpError::invalid_params(format!("Invalid arguments: {e}")))?;

    let content = std::fs::read_to_string(&params.skill_path)
        .map_err(|e| McpError::tool(format!("Failed to read skill file: {e}")))?;
    let skill =
        parse_skill(&content).map_err(|e| McpError::tool(format!("Failed to parse skill: {e}")))?;

    let result = why_not(&skill, &params.prompt, &[]);

    Ok(crate::server::text_content(&json!({
        "skill_name": skill.name,
        "failure_mode": result.failure_mode,
        "overlap_score": (result.semantic_overlap_score * 1000.0).round() / 1000.0,
        "threshold": pruf_core::diagnose::OVERLAP_THRESHOLD,
        "matched_terms": result.matched_terms,
        "missing_terms": result.missing_terms,
        "suggested_rewrite": result.suggested_rewrite,
        "details": result.explanation,
    })))
}
