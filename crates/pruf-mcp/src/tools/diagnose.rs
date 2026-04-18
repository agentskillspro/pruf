//! skill/diagnose tool implementation

use pruf_core::{parse_skill, semantic_overlap, FailureMode};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct DiagnoseParams {
    skill_path: String,
    prompt: String,
}

/// Default token budget used when diagnosing token-budget issues.
const TOKEN_BUDGET: usize = 10_000;

pub async fn handle(
    arguments: serde_json::Value,
) -> Result<serde_json::Value, super::super::server::McpError> {
    let params: DiagnoseParams = serde_json::from_value(arguments).map_err(|e| {
        super::super::server::McpError {
            code: -32602,
            message: format!("Invalid arguments: {}", e),
        }
    })?;

    // Read the skill file
    let content = std::fs::read_to_string(&params.skill_path).map_err(|e| {
        super::super::server::McpError {
            code: -32000,
            message: format!("Failed to read skill file: {}", e),
        }
    })?;

    // Parse the skill
    let skill = parse_skill(&content).map_err(|e| super::super::server::McpError {
        code: -32000,
        message: format!("Failed to parse skill: {}", e),
    })?;

    // Compute semantic overlap between skill description and prompt
    let description_text = skill.description.as_deref().unwrap_or("");
    let overlap_score = semantic_overlap(description_text, &params.prompt);

    // Determine failure mode
    let (failure_mode, details) = if overlap_score < 0.3 {
        (
            FailureMode::DescriptionMismatch,
            format!(
                "Semantic overlap between skill description and prompt is {:.2}, below the 0.3 threshold. \
                 The skill description does not sufficiently match the prompt.",
                overlap_score
            ),
        )
    } else if skill.metadata.triggers.is_empty() {
        (
            FailureMode::AgentChoseNotTo,
            "The skill has no triggers defined. Without explicit triggers, \
             the agent has no keywords to match against the prompt."
                .to_string(),
        )
    } else if skill.token_count > TOKEN_BUDGET {
        (
            FailureMode::TokenBudgetExceeded,
            format!(
                "Skill uses {} tokens, exceeding the {} token budget.",
                skill.token_count, TOKEN_BUDGET
            ),
        )
    } else {
        // Check if any trigger words appear in the prompt
        let prompt_lower = params.prompt.to_lowercase();
        let matching_triggers: Vec<&str> = skill
            .metadata
            .triggers
            .iter()
            .filter(|t| prompt_lower.contains(&t.to_lowercase()))
            .map(|t| t.as_str())
            .collect();

        if matching_triggers.is_empty() {
            (
                FailureMode::TriggerCollision,
                format!(
                    "None of the skill's triggers ({}) were found in the prompt. \
                     The prompt may be activating a different skill instead.",
                    skill.metadata.triggers.join(", ")
                ),
            )
        } else {
            (
                FailureMode::Unknown,
                format!(
                    "Triggers [{}] matched, overlap score is {:.2}, and token count ({}) is within budget. \
                     The root cause is unclear; consider checking agent-specific behaviour.",
                    matching_triggers.join(", "),
                    overlap_score,
                    skill.token_count
                ),
            )
        }
    };

    // Build a suggested rewrite by combining prompt key terms with the existing description
    let suggested_rewrite = build_suggested_rewrite(description_text, &params.prompt);

    // Serialise the failure_mode using serde to get the snake_case string
    let failure_mode_str = serde_json::to_value(&failure_mode)
        .unwrap_or(serde_json::Value::String("unknown".to_string()));

    Ok(serde_json::json!({
        "content": [{
            "type": "text",
            "text": serde_json::to_string_pretty(&serde_json::json!({
                "skill_name": skill.name,
                "failure_mode": failure_mode_str,
                "overlap_score": (overlap_score * 1000.0).round() / 1000.0,
                "suggested_rewrite": suggested_rewrite,
                "details": details
            })).unwrap()
        }]
    }))
}

/// Build a suggested rewrite by extracting key terms from the prompt that are
/// missing from the current description and appending them.
fn build_suggested_rewrite(description: &str, prompt: &str) -> String {
    use std::collections::HashSet;

    let stop_words: HashSet<&str> = [
        "the", "a", "an", "is", "are", "to", "in", "of", "for", "and", "or", "it", "this",
        "that", "with", "on", "at", "by", "from", "as", "be", "was", "were", "been", "have",
        "has", "had", "do", "does", "did", "will", "would", "could", "should", "can", "may",
        "might", "shall", "i", "my", "me", "we", "our", "you", "your",
    ]
    .iter()
    .copied()
    .collect();

    let desc_words: HashSet<String> = description
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.to_string())
        .collect();

    // Extract key terms from the prompt that are not already in the description
    let prompt_terms: Vec<String> = prompt
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !stop_words.contains(w) && !desc_words.contains(*w))
        .map(|w| w.to_string())
        .collect::<Vec<_>>();

    // Deduplicate while preserving order
    let mut seen = HashSet::new();
    let unique_terms: Vec<&str> = prompt_terms
        .iter()
        .filter(|t| seen.insert(t.as_str()))
        .map(|t| t.as_str())
        .collect();

    if description.is_empty() {
        if unique_terms.is_empty() {
            return "Add a description that captures the skill's purpose.".to_string();
        }
        return format!(
            "Add a description covering: {}",
            unique_terms.join(", ")
        );
    }

    if unique_terms.is_empty() {
        return description.to_string();
    }

    format!(
        "{}. Also covers: {}",
        description.trim_end_matches('.'),
        unique_terms.join(", ")
    )
}
