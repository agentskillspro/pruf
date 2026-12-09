//! Rewrite suggestion engine for improving SKILL.md descriptions and triggers.
//!
//! Analyzes failed prompts (prompts that should have triggered a skill but didn't)
//! and suggests improvements to the skill's description and trigger list.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::types::Skill;

/// Common English stop words to filter out during keyword extraction.
const STOP_WORDS: &[&str] = &[
    "the", "a", "an", "is", "are", "to", "in", "of", "for", "and", "or", "it", "this", "that",
    "with", "on", "at", "by", "from", "as", "be", "was", "were", "been", "have", "has", "had",
    "do", "does", "did", "will", "would", "could", "should", "can", "may", "might", "shall", "i",
    "me", "my", "we", "our", "you", "your", "he", "she", "they", "them", "its", "not", "no", "but",
    "if", "then", "so", "just", "also", "how", "what", "when", "where", "why", "which", "who",
    "all", "each", "every", "some", "any", "few", "more", "most", "other", "into", "over", "after",
    "before", "between", "under", "about", "up", "out", "very", "really", "please", "want", "need",
    "like", "make", "use", "using",
];

/// A suggestion for rewriting a skill's description and triggers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RewriteSuggestion {
    /// The original skill description (or empty string if none).
    pub original_description: String,

    /// The suggested improved description.
    pub suggested_description: String,

    /// Additional trigger words to add to the skill's frontmatter.
    pub added_triggers: Vec<String>,

    /// Human-readable rationale explaining the changes.
    pub rationale: String,
}

/// Tokenize text into lowercase words, filtering stop words and very short tokens.
fn tokenize(text: &str) -> Vec<String> {
    let stop: HashSet<&str> = STOP_WORDS.iter().copied().collect();

    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 2 && !stop.contains(w))
        .map(|w| w.to_string())
        .collect()
}

/// Count occurrences of each token across multiple prompt token lists.
fn token_frequency(prompts_tokens: &[Vec<String>]) -> Vec<(String, usize)> {
    let mut counts = std::collections::HashMap::<String, usize>::new();
    for tokens in prompts_tokens {
        // Count each unique token once per prompt (document frequency).
        let unique: HashSet<&str> = tokens.iter().map(|s| s.as_str()).collect();
        for tok in unique {
            *counts.entry(tok.to_string()).or_insert(0) += 1;
        }
    }
    let mut freq: Vec<(String, usize)> = counts.into_iter().collect();
    freq.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    freq
}

/// Analyze failed prompts against a skill and suggest description/trigger improvements.
///
/// `failed_prompts` should contain prompts that were expected to trigger the skill
/// but did not. The function extracts keywords from these prompts that are missing
/// from the skill's description and trigger list, then suggests additions.
pub fn suggest_rewrite(skill: &Skill, failed_prompts: &[&str]) -> RewriteSuggestion {
    let original_description = skill.description.clone().unwrap_or_default();

    if failed_prompts.is_empty() {
        return RewriteSuggestion {
            original_description: original_description.clone(),
            suggested_description: original_description,
            added_triggers: vec![],
            rationale: "No failed prompts provided; nothing to improve.".to_string(),
        };
    }

    // Tokenize the existing description and triggers.
    let desc_tokens: HashSet<String> = tokenize(&original_description).into_iter().collect();
    let existing_triggers: HashSet<String> = skill
        .metadata
        .triggers
        .iter()
        .map(|t| t.to_lowercase())
        .collect();
    let all_existing: HashSet<String> = desc_tokens
        .iter()
        .chain(existing_triggers.iter())
        .cloned()
        .collect();

    // Also tokenize the full skill content for broader coverage.
    let content_tokens: HashSet<String> = tokenize(&skill.content).into_iter().collect();

    // Tokenize each failed prompt.
    let prompt_token_lists: Vec<Vec<String>> = failed_prompts.iter().map(|p| tokenize(p)).collect();

    // Find keywords that appear across multiple failed prompts but are missing
    // from the description.
    let freq = token_frequency(&prompt_token_lists);
    let num_prompts = failed_prompts.len();

    // Keywords missing from description (candidates for description enhancement).
    let mut missing_from_desc: Vec<(String, usize)> = freq
        .iter()
        .filter(|(tok, _)| !all_existing.contains(tok))
        .cloned()
        .collect();

    // Prioritize keywords that appear in more prompts.
    missing_from_desc.sort_by_key(|b| std::cmp::Reverse(b.1));

    // Keywords that are also missing from the full content are especially important
    // as trigger candidates.
    let trigger_candidates: Vec<String> = missing_from_desc
        .iter()
        .filter(|(tok, count)| {
            // Must appear in at least ~30% of failed prompts (or at least 1 if few prompts).
            let threshold = std::cmp::max(1, num_prompts * 3 / 10);
            *count >= threshold && !content_tokens.contains(tok)
        })
        .take(5)
        .map(|(tok, _)| tok.clone())
        .collect();

    // Keywords to add to the description: top missing keywords that appear frequently.
    let desc_additions: Vec<String> = missing_from_desc
        .iter()
        .filter(|(_, count)| {
            let threshold = std::cmp::max(1, num_prompts * 2 / 10);
            *count >= threshold
        })
        .take(8)
        .map(|(tok, _)| tok.clone())
        .collect();

    // Build the suggested description by appending a clause with missing keywords.
    let suggested_description = if desc_additions.is_empty() {
        original_description.clone()
    } else if original_description.is_empty() {
        format!("Handles tasks related to: {}.", desc_additions.join(", "))
    } else {
        // Remove trailing period if present, append the new keywords.
        let base = original_description.trim_end_matches('.');
        format!("{}. Also supports: {}.", base, desc_additions.join(", "))
    };

    // Build the list of added triggers (exclude any that already exist).
    let added_triggers: Vec<String> = trigger_candidates
        .into_iter()
        .filter(|t| !existing_triggers.contains(t))
        .collect();

    // Build rationale.
    let mut rationale_parts = Vec::new();

    if !desc_additions.is_empty() {
        rationale_parts.push(format!(
            "The following keywords appeared in failed prompts but were missing from the skill description: {}.",
            desc_additions.join(", ")
        ));
    }

    if !added_triggers.is_empty() {
        rationale_parts.push(format!(
            "Suggested new triggers: {}. These keywords appeared frequently in failed prompts and are absent from the skill content.",
            added_triggers.join(", ")
        ));
    }

    if rationale_parts.is_empty() {
        rationale_parts.push(
            "The skill description already covers the keywords from the failed prompts. Consider restructuring the description for clarity.".to_string(),
        );
    }

    rationale_parts.push(format!(
        "Analyzed {} failed prompt(s).",
        failed_prompts.len()
    ));

    RewriteSuggestion {
        original_description,
        suggested_description,
        added_triggers,
        rationale: rationale_parts.join(" "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Skill, SkillMetadata};

    fn make_skill(description: &str, triggers: &[&str]) -> Skill {
        Skill {
            name: "Test Skill".to_string(),
            description: if description.is_empty() {
                None
            } else {
                Some(description.to_string())
            },
            author: None,
            version: None,
            content: format!("# Test Skill\n\n{}", description),
            metadata: SkillMetadata {
                triggers: triggers.iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            token_count: 10,
            frontmatter: Default::default(),
            source_path: None,
        }
    }

    #[test]
    fn no_failed_prompts_returns_original() {
        let skill = make_skill("Deploy applications to cloud", &["deploy"]);
        let result = suggest_rewrite(&skill, &[]);
        assert_eq!(result.suggested_description, result.original_description);
        assert!(result.added_triggers.is_empty());
    }

    #[test]
    fn missing_keywords_are_suggested() {
        let skill = make_skill("Deploy applications to cloud", &["deploy"]);
        let failed = vec![
            "rollback the kubernetes deployment",
            "undo the kubernetes release",
        ];
        let result = suggest_rewrite(&skill, &failed);
        assert!(result.suggested_description.contains("kubernetes"));
        assert_ne!(result.suggested_description, result.original_description);
    }

    #[test]
    fn triggers_suggested_for_missing_content_keywords() {
        let skill = make_skill("Run database migrations", &["migrate"]);
        let failed = vec![
            "rollback the database schema",
            "revert database rollback",
            "undo schema rollback",
        ];
        let result = suggest_rewrite(&skill, &failed);
        assert!(
            result.added_triggers.contains(&"rollback".to_string()),
            "Expected 'rollback' in triggers, got: {:?}",
            result.added_triggers
        );
    }

    #[test]
    fn empty_description_gets_populated() {
        let skill = make_skill("", &[]);
        let failed = vec!["compile rust project", "build rust binary"];
        let result = suggest_rewrite(&skill, &failed);
        assert!(!result.suggested_description.is_empty());
        assert!(
            result
                .suggested_description
                .starts_with("Handles tasks related to:")
        );
    }

    #[test]
    fn rationale_mentions_analysis() {
        let skill = make_skill("Test runner", &["test"]);
        let failed = vec!["run integration tests"];
        let result = suggest_rewrite(&skill, &failed);
        assert!(result.rationale.contains("1 failed prompt"));
    }
}
