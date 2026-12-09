//! Integration tests for the rewrite suggestion engine (`pruf_core::rewrite`).

use pruf_core::suggest_rewrite;
use pruf_core::types::{Skill, SkillMetadata};

/// Helper: build a [`Skill`] with the given description, triggers, and optional content.
fn make_skill(description: &str, triggers: &[&str], content: Option<&str>) -> Skill {
    let desc = if description.is_empty() {
        None
    } else {
        Some(description.to_string())
    };

    let body = content
        .map(|c| c.to_string())
        .unwrap_or_else(|| format!("# Test Skill\n\n{}", description));

    Skill {
        name: "Test Skill".to_string(),
        description: desc,
        author: None,
        version: None,
        content: body,
        metadata: SkillMetadata {
            triggers: triggers.iter().map(|s| s.to_string()).collect(),
            ..Default::default()
        },
        token_count: 10,
        frontmatter: Default::default(),
        source_path: None,
    }
}

// ---------------------------------------------------------------------------
// Test: failed prompts produce non-empty suggestions
// ---------------------------------------------------------------------------

#[test]
fn failed_prompts_yield_non_empty_suggestions() {
    let skill = make_skill(
        "Manage cloud infrastructure",
        &["infrastructure", "cloud"],
        None,
    );

    let failed = vec![
        "provision a new kubernetes cluster",
        "scale the kubernetes deployment to 5 replicas",
        "check kubernetes pod health",
    ];

    let result = suggest_rewrite(&skill, &failed);

    assert!(
        !result.suggested_description.is_empty(),
        "suggested description must not be empty"
    );
    assert_ne!(
        result.suggested_description, result.original_description,
        "suggestion should differ from original when there are failed prompts"
    );
}

// ---------------------------------------------------------------------------
// Test: suggested description includes keywords from failed prompts
// ---------------------------------------------------------------------------

#[test]
fn suggested_description_includes_keywords_from_failed_prompts() {
    let skill = make_skill("Send emails to users", &["email", "send"], None);

    let failed = vec![
        "send a newsletter notification",
        "broadcast newsletter to subscribers",
        "deliver newsletter digest",
    ];

    let result = suggest_rewrite(&skill, &failed);

    // "newsletter" appears in all three failed prompts and is missing from
    // the original description, so it should be suggested.
    assert!(
        result.suggested_description.contains("newsletter"),
        "Expected 'newsletter' in suggested description, got: {}",
        result.suggested_description
    );
}

// ---------------------------------------------------------------------------
// Test: new trigger suggestions are relevant to failed prompts
// ---------------------------------------------------------------------------

#[test]
fn trigger_suggestions_are_relevant() {
    let skill = make_skill("Run database migrations", &["migrate", "database"], None);

    let failed = vec![
        "rollback the latest schema change",
        "revert the schema rollback",
        "undo schema rollback immediately",
    ];

    let result = suggest_rewrite(&skill, &failed);

    // "rollback" and/or "schema" should be among the trigger suggestions
    // because they appear frequently in the failed prompts.
    let has_relevant = result
        .added_triggers
        .iter()
        .any(|t| t == "rollback" || t == "schema");

    assert!(
        has_relevant,
        "Expected 'rollback' or 'schema' in trigger suggestions, got: {:?}",
        result.added_triggers
    );
}

// ---------------------------------------------------------------------------
// Test: no failed prompts → empty / minimal suggestions
// ---------------------------------------------------------------------------

#[test]
fn no_failed_prompts_returns_minimal_suggestions() {
    let skill = make_skill("Lint source code", &["lint", "check"], None);

    let result = suggest_rewrite(&skill, &[]);

    assert_eq!(
        result.suggested_description, result.original_description,
        "with no failed prompts the description should remain unchanged"
    );
    assert!(
        result.added_triggers.is_empty(),
        "with no failed prompts there should be no added triggers"
    );
}

// ---------------------------------------------------------------------------
// Test: original description is preserved in the suggestion
// ---------------------------------------------------------------------------

#[test]
fn original_description_is_preserved_in_suggestion() {
    let original = "Deploy containers to production clusters";
    let skill = make_skill(original, &["deploy"], None);

    let failed = vec![
        "deploy a canary release",
        "blue-green deployment for the api",
    ];

    let result = suggest_rewrite(&skill, &failed);

    assert_eq!(
        result.original_description, original,
        "original_description field must match the input"
    );

    // The suggested description should still contain the original text.
    assert!(
        result
            .suggested_description
            .contains("Deploy containers to production clusters"),
        "suggested description should preserve the original text, got: {}",
        result.suggested_description
    );
}

// ---------------------------------------------------------------------------
// Test: rationale mentions the number of failed prompts analysed
// ---------------------------------------------------------------------------

#[test]
fn rationale_mentions_prompt_count() {
    let skill = make_skill("Manage secrets", &["secrets"], None);
    let failed = vec!["rotate api keys", "refresh tokens"];

    let result = suggest_rewrite(&skill, &failed);

    assert!(
        result.rationale.contains("2 failed prompt"),
        "rationale should mention the number of prompts analysed, got: {}",
        result.rationale
    );
}
