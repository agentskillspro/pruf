//! skill/compare tool implementation. The numbers and verdict come from
//! `pruf_core::compare`, the same engine as `pruf compare`.

use crate::server::McpError;
use pruf_core::{CompareSide, LintConfig, Skill, SkillResult, compare, lint_skill, parse_skill};
use pruf_harness::{Harness, HarnessConfig, HarnessType, create_harness};
use serde::Deserialize;

/// Each prompt costs two real agent runs; keep one call bounded.
pub const MAX_PROMPTS: usize = 20;

#[derive(Debug, Deserialize)]
struct CompareParams {
    skill_v1_path: String,
    skill_v2_path: String,
    #[serde(default)]
    test_prompts: Vec<String>,
    #[serde(alias = "harness", default = "default_agent")]
    agent: String,
}

fn default_agent() -> String {
    "claude".to_string()
}

fn load(path: &str, which: &str) -> Result<Skill, McpError> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| McpError::tool(format!("Failed to read skill {which} file: {e}")))?;
    let mut skill = parse_skill(&content)
        .map_err(|e| McpError::tool(format!("Failed to parse skill {which}: {e}")))?;
    // Runtime runs install the real skill directory, not a reconstruction.
    skill.source_path = Some(std::path::PathBuf::from(path));
    Ok(skill)
}

pub async fn handle(arguments: serde_json::Value) -> Result<serde_json::Value, McpError> {
    let params: CompareParams = serde_json::from_value(arguments)
        .map_err(|e| McpError::invalid_params(format!("Invalid arguments: {e}")))?;
    let prompts: Vec<String> = params
        .test_prompts
        .iter()
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if prompts.len() > MAX_PROMPTS {
        return Err(McpError::invalid_params(format!(
            "Too many test_prompts ({}); at most {MAX_PROMPTS} per call",
            prompts.len()
        )));
    }

    let skill_v1 = load(&params.skill_v1_path, "v1")?;
    let skill_v2 = load(&params.skill_v2_path, "v2")?;

    let config = LintConfig::default();
    let quality_v1 = lint_skill(&skill_v1, &config).quality_score;
    let quality_v2 = lint_skill(&skill_v2, &config).quality_score;

    let mut v1_results = Vec::new();
    let mut v2_results = Vec::new();
    if !prompts.is_empty() {
        let harness_type: HarnessType = params
            .agent
            .parse()
            .map_err(|_| McpError::invalid_params(format!("Unknown agent: {}", params.agent)))?;
        let harness = create_harness(harness_type, HarnessConfig::default());
        if !harness.is_available().await {
            return Err(McpError::tool(format!(
                "The {} CLI is not available on this machine's PATH.",
                params.agent
            )));
        }
        // A failed run is recorded and left out of the metrics; it never
        // aborts the comparison or counts as "didn't trigger".
        for prompt in &prompts {
            v1_results.push(run_one(harness.as_ref(), &skill_v1, prompt, quality_v1).await);
            v2_results.push(run_one(harness.as_ref(), &skill_v2, prompt, quality_v2).await);
        }
    }

    let result = compare(
        CompareSide {
            quality_score: quality_v1,
            skill_tokens: skill_v1.token_count,
            results: v1_results,
        },
        CompareSide {
            quality_score: quality_v2,
            skill_tokens: skill_v2.token_count,
            results: v2_results,
        },
    );

    Ok(crate::server::text_content(&result))
}

async fn run_one(
    harness: &(dyn Harness + Send + Sync),
    skill: &Skill,
    prompt: &str,
    quality_score: u8,
) -> SkillResult {
    match harness.execute_skill(skill, prompt).await {
        Ok(res) => SkillResult {
            prompt: prompt.to_string(),
            triggered: res.triggered,
            quality_score,
            tokens_used: res.tokens_used,
            latency_ms: res.latency_ms,
            output: res.output,
            error: None,
        },
        Err(e) => SkillResult {
            prompt: prompt.to_string(),
            triggered: false,
            quality_score,
            tokens_used: 0,
            latency_ms: 0,
            output: String::new(),
            error: Some(e.to_string()),
        },
    }
}
