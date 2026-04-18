//! skill/compare tool implementation

use pruf_core::{lint_skill, parse_skill, CompareMetrics, LintConfig, Recommendation, SkillResult};
use pruf_harness::{create_harness, HarnessConfig, HarnessType};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct CompareParams {
    skill_v1_path: String,
    skill_v2_path: String,
    test_prompts: Vec<String>,
}

pub async fn handle(
    arguments: serde_json::Value,
) -> Result<serde_json::Value, super::super::server::McpError> {
    let params: CompareParams = serde_json::from_value(arguments).map_err(|e| {
        super::super::server::McpError {
            code: -32602,
            message: format!("Invalid arguments: {}", e),
        }
    })?;

    // Read and parse both skill files
    let content_v1 = std::fs::read_to_string(&params.skill_v1_path).map_err(|e| {
        super::super::server::McpError {
            code: -32000,
            message: format!("Failed to read skill v1 file: {}", e),
        }
    })?;

    let content_v2 = std::fs::read_to_string(&params.skill_v2_path).map_err(|e| {
        super::super::server::McpError {
            code: -32000,
            message: format!("Failed to read skill v2 file: {}", e),
        }
    })?;

    let skill_v1 = parse_skill(&content_v1).map_err(|e| super::super::server::McpError {
        code: -32000,
        message: format!("Failed to parse skill v1: {}", e),
    })?;

    let skill_v2 = parse_skill(&content_v2).map_err(|e| super::super::server::McpError {
        code: -32000,
        message: format!("Failed to parse skill v2: {}", e),
    })?;

    // Lint both skills for quality scores and token counts
    let config = LintConfig::default();
    let lint_v1 = lint_skill(&skill_v1, &config);
    let lint_v2 = lint_skill(&skill_v2, &config);

    let mut v1_results: Vec<SkillResult> = Vec::new();
    let mut v2_results: Vec<SkillResult> = Vec::new();

    if !params.test_prompts.is_empty() {
        // Run each prompt through the harness for both skill versions
        let harness = create_harness(HarnessType::ClaudeCode, HarnessConfig::default());

        for prompt in &params.test_prompts {
            // Execute v1
            let exec_v1 = harness
                .execute_with_trace(&skill_v1, prompt)
                .await
                .map_err(|e| super::super::server::McpError {
                    code: -32000,
                    message: format!("Failed to execute skill v1: {}", e),
                })?;

            v1_results.push(SkillResult {
                prompt: prompt.clone(),
                triggered: exec_v1.triggered,
                quality_score: lint_v1.quality_score,
                tokens_used: exec_v1.tokens_used,
                latency_ms: exec_v1.latency_ms,
                output: exec_v1.output,
            });

            // Execute v2
            let exec_v2 = harness
                .execute_with_trace(&skill_v2, prompt)
                .await
                .map_err(|e| super::super::server::McpError {
                    code: -32000,
                    message: format!("Failed to execute skill v2: {}", e),
                })?;

            v2_results.push(SkillResult {
                prompt: prompt.clone(),
                triggered: exec_v2.triggered,
                quality_score: lint_v2.quality_score,
                tokens_used: exec_v2.tokens_used,
                latency_ms: exec_v2.latency_ms,
                output: exec_v2.output,
            });
        }
    } else {
        // No prompts: use lint-only results with static data
        v1_results.push(SkillResult {
            prompt: String::new(),
            triggered: false,
            quality_score: lint_v1.quality_score,
            tokens_used: lint_v1.token_count,
            latency_ms: 0,
            output: String::new(),
        });

        v2_results.push(SkillResult {
            prompt: String::new(),
            triggered: false,
            quality_score: lint_v2.quality_score,
            tokens_used: lint_v2.token_count,
            latency_ms: 0,
            output: String::new(),
        });
    }

    // Compute comparison metrics
    let v1_trigger_count = v1_results.iter().filter(|r| r.triggered).count();
    let v2_trigger_count = v2_results.iter().filter(|r| r.triggered).count();
    let total = v1_results.len().max(1) as f64;

    let trigger_rate_v1 = v1_trigger_count as f64 / total;
    let trigger_rate_v2 = v2_trigger_count as f64 / total;

    let avg_tokens_v1: i64 = if v1_results.is_empty() {
        0
    } else {
        v1_results.iter().map(|r| r.tokens_used as i64).sum::<i64>() / v1_results.len() as i64
    };
    let avg_tokens_v2: i64 = if v2_results.is_empty() {
        0
    } else {
        v2_results.iter().map(|r| r.tokens_used as i64).sum::<i64>() / v2_results.len() as i64
    };

    let avg_latency_v1: i64 = if v1_results.is_empty() {
        0
    } else {
        v1_results.iter().map(|r| r.latency_ms as i64).sum::<i64>() / v1_results.len() as i64
    };
    let avg_latency_v2: i64 = if v2_results.is_empty() {
        0
    } else {
        v2_results.iter().map(|r| r.latency_ms as i64).sum::<i64>() / v2_results.len() as i64
    };

    let comparison = CompareMetrics {
        trigger_rate_delta: trigger_rate_v2 - trigger_rate_v1,
        quality_score_delta: lint_v2.quality_score as f64 - lint_v1.quality_score as f64,
        token_cost_delta: avg_tokens_v2 - avg_tokens_v1,
        latency_delta_ms: avg_latency_v2 - avg_latency_v1,
    };

    // Determine recommendation
    let mut v2_wins: i32 = 0;
    let mut v1_wins: i32 = 0;

    if comparison.quality_score_delta > 0.0 {
        v2_wins += 1;
    } else if comparison.quality_score_delta < 0.0 {
        v1_wins += 1;
    }

    if comparison.trigger_rate_delta > 0.0 {
        v2_wins += 1;
    } else if comparison.trigger_rate_delta < 0.0 {
        v1_wins += 1;
    }

    // Lower token cost is better
    if comparison.token_cost_delta < 0 {
        v2_wins += 1;
    } else if comparison.token_cost_delta > 0 {
        v1_wins += 1;
    }

    // Lower latency is better
    if comparison.latency_delta_ms < 0 {
        v2_wins += 1;
    } else if comparison.latency_delta_ms > 0 {
        v1_wins += 1;
    }

    let recommendation = if v2_wins > v1_wins {
        Recommendation::V2
    } else if v1_wins > v2_wins {
        Recommendation::V1
    } else {
        Recommendation::Inconclusive
    };

    let reasoning = match recommendation {
        Recommendation::V2 => format!(
            "V2 is recommended: quality_score_delta={:+.0}, trigger_rate_delta={:+.2}, \
             token_cost_delta={:+}, latency_delta_ms={:+}",
            comparison.quality_score_delta,
            comparison.trigger_rate_delta,
            comparison.token_cost_delta,
            comparison.latency_delta_ms,
        ),
        Recommendation::V1 => format!(
            "V1 is recommended: quality_score_delta={:+.0}, trigger_rate_delta={:+.2}, \
             token_cost_delta={:+}, latency_delta_ms={:+}",
            comparison.quality_score_delta,
            comparison.trigger_rate_delta,
            comparison.token_cost_delta,
            comparison.latency_delta_ms,
        ),
        Recommendation::Inconclusive => format!(
            "No clear winner: quality_score_delta={:+.0}, trigger_rate_delta={:+.2}, \
             token_cost_delta={:+}, latency_delta_ms={:+}",
            comparison.quality_score_delta,
            comparison.trigger_rate_delta,
            comparison.token_cost_delta,
            comparison.latency_delta_ms,
        ),
    };

    let compare_result = pruf_core::CompareResult {
        v1_results,
        v2_results,
        comparison,
        recommendation,
        reasoning,
    };

    Ok(serde_json::json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&compare_result).unwrap()
        }]
    }))
}
