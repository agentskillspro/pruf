//! Rewrite suggestion engine for improving SKILL.md descriptions and triggers.
//!
//! Analyzes failed prompts (prompts that should have triggered a skill but didn't)
//! and suggests improvements to the skill's description and trigger list.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::error::{PrufError, Result};
use crate::lint::{LintConfig, lint_skill};
use crate::parser::parse_skill;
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

/// Apply `suggestion` to the SKILL.md source in `content`.
///
/// Edits the frontmatter structurally: the `description` value is replaced
/// with a quoted YAML string (whatever style it used before, including
/// folded and block scalars) and `triggers` is rewritten as a block list
/// with the new entries added. The result is re-parsed and must keep the
/// suggested description and triggers and introduce no new lint errors;
/// otherwise this returns an error and nothing should be written.
pub fn apply_suggestion(content: &str, suggestion: &RewriteSuggestion) -> Result<String> {
    let crlf = content.contains("\r\n");
    let text = content.replace("\r\n", "\n");
    let (bom, text) = match text.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest.to_string()),
        None => ("", text),
    };
    let before = parse_skill(&text)?;
    if !before.frontmatter.present {
        return Err(PrufError::Parse(
            "the skill has no YAML frontmatter to update; add one with `name` and `description` first"
                .to_string(),
        ));
    }

    let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
    let close = lines
        .iter()
        .skip(1)
        .position(|l| l.trim_end_matches([' ', '\t']) == "---")
        .map(|i| i + 1)
        .ok_or_else(|| PrufError::YamlParse("Unclosed frontmatter".to_string()))?;

    let change_description = suggestion.suggested_description != suggestion.original_description
        && !suggestion.suggested_description.is_empty();
    if change_description {
        let value = yaml_string(&suggestion.suggested_description);
        let replacement = vec![format!("description: {value}")];
        match key_span(&lines[1..close], "description", false) {
            Some((start, end)) => {
                lines.splice(1 + start..1 + end, replacement);
            }
            None => {
                lines.splice(close..close, replacement);
            }
        }
    }

    let mut triggers = before.metadata.triggers.clone();
    let mut added = false;
    for t in &suggestion.added_triggers {
        if !triggers.iter().any(|e| e.eq_ignore_ascii_case(t)) {
            triggers.push(t.clone());
            added = true;
        }
    }
    if added {
        let close = lines
            .iter()
            .skip(1)
            .position(|l| l.trim_end_matches([' ', '\t']) == "---")
            .map(|i| i + 1)
            .ok_or_else(|| PrufError::YamlParse("Unclosed frontmatter".to_string()))?;
        let mut block = vec!["triggers:".to_string()];
        block.extend(triggers.iter().map(|t| format!("  - {}", yaml_string(t))));
        match key_span(&lines[1..close], "triggers", true) {
            Some((start, end)) => {
                lines.splice(1 + start..1 + end, block);
            }
            None => {
                lines.splice(close..close, block);
            }
        }
    }

    let updated = lines.join("\n");
    let after = parse_skill(&updated).map_err(|e| {
        PrufError::Parse(format!(
            "the updated SKILL.md wouldn't parse ({e}); not applied"
        ))
    })?;
    if change_description
        && after.description.as_deref() != Some(suggestion.suggested_description.trim())
    {
        return Err(PrufError::Parse(
            "the updated description didn't round-trip; not applied".to_string(),
        ));
    }
    if added && after.metadata.triggers != triggers {
        return Err(PrufError::Parse(
            "the updated triggers didn't round-trip; not applied".to_string(),
        ));
    }
    let config = LintConfig::default();
    let old_errors: HashSet<String> = lint_skill(&before, &config)
        .errors
        .into_iter()
        .map(|e| e.code)
        .collect();
    if let Some(e) = lint_skill(&after, &config)
        .errors
        .into_iter()
        .find(|e| !old_errors.contains(&e.code))
    {
        return Err(PrufError::Lint(format!(
            "the change would introduce {} ({}); not applied",
            e.code, e.message
        )));
    }

    let updated = format!("{bom}{updated}");
    Ok(if crlf {
        updated.replace('\n', "\r\n")
    } else {
        updated
    })
}

/// The line range `[start, end)` of a top-level `key:` entry and its value
/// in frontmatter `lines`, excluding trailing blank lines. `sequence` also
/// takes unindented `- item` lines, which YAML allows for block lists.
fn key_span(lines: &[String], key: &str, sequence: bool) -> Option<(usize, usize)> {
    let start = lines.iter().position(|l| {
        l.strip_prefix(key)
            .is_some_and(|rest| rest.trim_start_matches([' ', '\t']).starts_with(':'))
    })?;
    let mut end = start + 1;
    let mut last = start + 1;
    while end < lines.len() {
        let l = &lines[end];
        let continues = l.trim().is_empty()
            || l.starts_with([' ', '\t'])
            || (sequence && (l.starts_with("- ") || l.trim_end() == "-"));
        if !continues {
            break;
        }
        end += 1;
        if !l.trim().is_empty() {
            last = end;
        }
    }
    Some((start, last))
}

/// A YAML double-quoted scalar for `s` (JSON strings are valid YAML).
fn yaml_string(s: &str) -> String {
    serde_json::to_string(s.trim()).unwrap_or_else(|_| format!("{s:?}"))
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

    fn suggestion(original: &str, suggested: &str, triggers: &[&str]) -> RewriteSuggestion {
        RewriteSuggestion {
            original_description: original.to_string(),
            suggested_description: suggested.to_string(),
            added_triggers: triggers.iter().map(|s| s.to_string()).collect(),
            rationale: String::new(),
        }
    }

    #[test]
    fn apply_quotes_a_description_with_a_colon() {
        let src = "---\nname: deploy\ndescription: Deploy apps. Use when asked to deploy.\n---\n\n# Deploy\n\nBody.\n";
        let skill = parse_skill(src).unwrap();
        let failed = ["rollback the kubernetes release"];
        let s = suggest_rewrite(&skill, &failed);
        assert!(s.suggested_description.contains("Also supports:"));
        // Spliced in unquoted, this description is invalid YAML.
        assert!(
            parse_skill(&src.replace(
                "Deploy apps. Use when asked to deploy.",
                &s.suggested_description
            ))
            .is_err()
        );
        let out = apply_suggestion(src, &s).unwrap();
        let after = parse_skill(&out).unwrap();
        assert_eq!(
            after.description.as_deref(),
            Some(s.suggested_description.as_str())
        );
        assert!(
            out.ends_with("# Deploy\n\nBody.\n"),
            "body untouched: {out}"
        );
    }

    #[test]
    fn apply_replaces_folded_descriptions_and_inline_triggers() {
        let src = "---\nname: deploy\ndescription: >\n  Deploy apps.\n  Use when asked to deploy.\ntriggers: [deploy, ship]\nlicense: MIT\n---\n# Deploy\n";
        let s = suggestion(
            "Deploy apps. Use when asked to deploy.",
            "Deploy or roll back apps. Use when asked to deploy: prod, staging.",
            &["rollback"],
        );
        let out = apply_suggestion(src, &s).unwrap();
        let after = parse_skill(&out).unwrap();
        assert_eq!(
            after.description.as_deref(),
            Some(s.suggested_description.as_str())
        );
        assert_eq!(after.metadata.triggers, vec!["deploy", "ship", "rollback"]);
        assert_eq!(
            after
                .metadata
                .custom
                .get("license")
                .and_then(|v| v.as_str()),
            Some("MIT")
        );
    }

    #[test]
    fn apply_extends_block_triggers_and_keeps_crlf() {
        let src = "---\r\nname: deploy\r\ndescription: Deploy apps. Use when asked to deploy.\r\ntriggers:\r\n- deploy\r\n---\r\n# Deploy\r\n";
        let s = suggestion(
            "Deploy apps. Use when asked to deploy.",
            "Deploy apps. Use when asked to deploy.",
            &["rollback"],
        );
        let out = apply_suggestion(src, &s).unwrap();
        assert!(!out.replace("\r\n", "").contains('\n'), "line endings kept");
        let after = parse_skill(&out).unwrap();
        assert_eq!(after.metadata.triggers, vec!["deploy", "rollback"]);
    }

    #[test]
    fn apply_refuses_changes_that_add_lint_errors() {
        let src = "---\nname: deploy\ndescription: Deploy apps. Use when asked to deploy.\n---\n# Deploy\n";
        let s = suggestion(
            "Deploy apps. Use when asked to deploy.",
            "<b>Deploy</b>",
            &[],
        );
        let err = apply_suggestion(src, &s).unwrap_err();
        assert!(err.to_string().contains("E007"), "{err}");
    }

    #[test]
    fn apply_refuses_without_frontmatter() {
        let s = suggestion("Body text here.", "Body text here, and more.", &[]);
        assert!(apply_suggestion("# Deploy\n\nBody text here.\n", &s).is_err());
    }
}
