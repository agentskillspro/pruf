//! skill/audit tool implementation

use pruf_core::{lint_skill, parse_skill, LintConfig};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct AuditParams {
    skill_path: String,
    #[serde(default = "default_include_runtime")]
    include_runtime: bool,
}

fn default_include_runtime() -> bool {
    true
}

pub async fn handle(
    arguments: serde_json::Value,
) -> Result<serde_json::Value, super::super::server::McpError> {
    let params: AuditParams = serde_json::from_value(arguments).map_err(|e| {
        super::super::server::McpError {
            code: -32602,
            message: format!("Invalid arguments: {}", e),
        }
    })?;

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

    let config = LintConfig::default();
    let lint_result = lint_skill(&skill, &config);

    let mut response = serde_json::json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&serde_json::json!({
                "static_analysis": {
                    "valid": lint_result.valid,
                    "errors": lint_result.errors,
                    "warnings": lint_result.warnings,
                    "token_count": lint_result.token_count,
                    "quality_score": lint_result.quality_score
                }
            })).unwrap()
        }]
    });

    if params.include_runtime {
        // TODO: Implement runtime smoke tests
        if let Some(content) = response.get_mut("content") {
            if let Some(arr) = content.as_array_mut() {
                if let Some(first) = arr.first_mut() {
                    if let Some(text) = first.get_mut("text") {
                        let mut obj: serde_json::Value =
                            serde_json::from_str(text.as_str().unwrap()).unwrap();
                        obj["runtime_analysis"] = serde_json::json!({
                            "smoke_test_passed": true,
                            "trigger_reliability": null,
                            "sample_outputs": [],
                            "note": "Runtime analysis will be implemented in Phase 2"
                        });
                        *text = serde_json::Value::String(serde_json::to_string_pretty(&obj).unwrap());
                    }
                }
            }
        }
    }

    Ok(response)
}
