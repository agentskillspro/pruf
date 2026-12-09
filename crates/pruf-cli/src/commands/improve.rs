//! Improve command - auto-improve a SKILL.md by analyzing failed prompts

use anstream::println;
use anyhow::{Context, Result};
use pruf_core::RewriteSuggestion;
use pruf_harness::{HarnessConfig, HarnessType};
use std::path::PathBuf;

/// Default test prompts generated from the skill's description and triggers.
fn generate_default_prompts(skill: &pruf_core::Skill) -> Vec<String> {
    let mut prompts = Vec::new();

    // Use triggers as simple prompts.
    for trigger in &skill.metadata.triggers {
        prompts.push(format!("help me {}", trigger));
        prompts.push(trigger.clone());
    }

    // Use the description as a prompt variant.
    if let Some(ref desc) = skill.description {
        prompts.push(desc.clone());
        // Create a question-style variant.
        prompts.push(format!(
            "how do I {}?",
            desc.to_lowercase().trim_end_matches('.')
        ));
    }

    // Use the skill name.
    prompts.push(format!("I need help with {}", skill.name.to_lowercase()));

    // If we still have very few, add some generic variants.
    if prompts.len() < 3 {
        prompts.push(format!("run {}", skill.name.to_lowercase()));
        prompts.push(format!("execute {}", skill.name.to_lowercase()));
    }

    prompts
}

/// Read test prompts from a file (one per line, ignoring blank lines and comments).
fn read_prompts_file(path: &PathBuf) -> Result<Vec<String>> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read prompts file: {}", path.display()))?;

    Ok(content
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.to_string())
        .collect())
}

/// Apply the rewrite suggestion to the SKILL.md content.
///
/// Updates the description paragraph and adds new triggers to the frontmatter.
fn apply_suggestion(original_content: &str, suggestion: &RewriteSuggestion) -> String {
    let mut result = original_content.to_string();

    // Replace description in the markdown body (first paragraph after H1).
    if !suggestion.original_description.is_empty()
        && suggestion.suggested_description != suggestion.original_description
    {
        // Try to find and replace the original description text.
        if let Some(pos) = result.find(&suggestion.original_description) {
            result = format!(
                "{}{}{}",
                &result[..pos],
                suggestion.suggested_description,
                &result[pos + suggestion.original_description.len()..]
            );
        }
    }

    // Add new triggers to the frontmatter.
    if !suggestion.added_triggers.is_empty() && result.trim().starts_with("---") {
        // Find the closing --- of frontmatter.
        let rest = &result[3..];
        if let Some(end_pos) = rest.find("\n---") {
            let frontmatter = &rest[..end_pos];

            // Check if triggers section already exists.
            if frontmatter.contains("triggers:") {
                // Append new triggers after existing triggers block.
                // Find the last trigger line.
                let fm_lines: Vec<&str> = frontmatter.lines().collect();
                let mut new_fm_lines: Vec<String> = Vec::new();
                let mut in_triggers = false;
                let mut triggers_done = false;

                for line in &fm_lines {
                    new_fm_lines.push(line.to_string());

                    if line.trim().starts_with("triggers:") {
                        in_triggers = true;
                    } else if in_triggers && !triggers_done {
                        // We're in the triggers block; check if this line is a trigger entry.
                        if !line.trim().starts_with("- ") && !line.trim().is_empty() {
                            // End of triggers block; insert new triggers before this line.
                            in_triggers = false;
                            triggers_done = true;
                            let last = new_fm_lines.pop();
                            for trigger in &suggestion.added_triggers {
                                new_fm_lines.push(format!("  - {}", trigger));
                            }
                            new_fm_lines.extend(last);
                        }
                    }
                }

                // If we reached the end while still in triggers, append them.
                if in_triggers && !triggers_done {
                    for trigger in &suggestion.added_triggers {
                        new_fm_lines.push(format!("  - {}", trigger));
                    }
                }

                let new_frontmatter = new_fm_lines.join("\n");
                result = format!("---\n{}{}", new_frontmatter, &result[3 + end_pos..]);
            } else {
                // No triggers section; add one.
                let trigger_yaml: String = suggestion
                    .added_triggers
                    .iter()
                    .map(|t| format!("  - {}", t))
                    .collect::<Vec<_>>()
                    .join("\n");

                result = format!(
                    "---\n{}triggers:\n{}\n{}",
                    if frontmatter.is_empty() {
                        String::new()
                    } else {
                        format!("{}\n", frontmatter)
                    },
                    trigger_yaml,
                    &result[3 + end_pos..]
                );
            }
        }
    }

    result
}

pub async fn run(
    skill_path: PathBuf,
    dry_run: bool,
    apply: bool,
    prompts_file: Option<PathBuf>,
    json: bool,
) -> Result<()> {
    let skill_path = crate::discover::skill_file(skill_path)?;
    // 1. Read and parse the SKILL.md file.
    let content = std::fs::read_to_string(&skill_path)
        .with_context(|| format!("Failed to read skill file: {}", skill_path.display()))?;
    let mut skill = pruf_core::parse_skill(&content)
        .with_context(|| format!("Failed to parse skill: {}", skill_path.display()))?;
    // Runtime tests install the skill's directory, not just its text.
    skill.source_path = Some(skill_path.clone());

    if !json {
        println!("Improving: {}", skill.name);
    }

    // 2. Get test prompts.
    let prompts = if let Some(ref path) = prompts_file {
        read_prompts_file(path)?
    } else {
        generate_default_prompts(&skill)
    };

    if prompts.is_empty() {
        anyhow::bail!(
            "No test prompts available. Provide a --prompts file or add triggers/description to the skill."
        );
    }

    if !json {
        println!("Testing with {} prompt(s)...", prompts.len());
    }

    // 3. Run prompts through the harness and collect failures.
    let harness_type = HarnessType::ClaudeCode;
    let config = HarnessConfig::default();
    let harness = pruf_harness::create_harness(harness_type, config);
    crate::commands::warn_if_experimental(harness_type);

    let harness_available = harness.is_available().await;
    let mut failed_prompts: Vec<String> = Vec::new();
    let mut passed_prompts: Vec<String> = Vec::new();

    if harness_available {
        for prompt in &prompts {
            match harness.execute_skill(&skill, prompt).await {
                Ok(result) => {
                    if result.triggered {
                        passed_prompts.push(prompt.clone());
                    } else {
                        failed_prompts.push(prompt.clone());
                    }
                }
                Err(_) => {
                    // Treat execution errors as failures.
                    failed_prompts.push(prompt.clone());
                }
            }
        }
    } else {
        // Harness not available: fall back to semantic overlap scoring.
        if !json {
            println!(
                "Harness '{}' not available. Using semantic overlap scoring instead.",
                harness_type
            );
        }

        let threshold = pruf_core::diagnose::OVERLAP_THRESHOLD;
        for prompt in &prompts {
            let desc_text = skill.description.as_deref().unwrap_or("");
            let score = pruf_core::skill_overlap(desc_text, prompt, &skill.metadata.triggers);
            if score >= threshold {
                passed_prompts.push(prompt.clone());
            } else {
                failed_prompts.push(prompt.clone());
            }
        }
    }

    if !json {
        println!(
            "Results: {}/{} passed, {}/{} failed",
            passed_prompts.len(),
            prompts.len(),
            failed_prompts.len(),
            prompts.len()
        );
    }

    // 4. If everything passed, nothing to improve.
    if failed_prompts.is_empty() {
        if json {
            let output = serde_json::json!({
                "status": "ok",
                "message": "All prompts triggered successfully. No improvement needed.",
                "passed": passed_prompts.len(),
                "failed": 0,
            });
            println!("{}", serde_json::to_string_pretty(&output)?);
        } else {
            println!("\nAll prompts triggered successfully. No improvement needed.");
        }
        return Ok(());
    }

    // 5. Call suggest_rewrite with the failed prompts.
    let failed_refs: Vec<&str> = failed_prompts.iter().map(|s| s.as_str()).collect();
    let suggestion = pruf_core::suggest_rewrite(&skill, &failed_refs);

    // 6. Display results.
    if json {
        print_json(&suggestion, &passed_prompts, &failed_prompts, apply)?;
    } else {
        print_text(&suggestion, &failed_prompts);
    }

    // 7. Apply changes if requested.
    let should_apply = apply && !dry_run;

    if should_apply {
        let new_content = apply_suggestion(&content, &suggestion);
        std::fs::write(&skill_path, &new_content)
            .with_context(|| format!("Failed to write updated skill: {}", skill_path.display()))?;
        if !json {
            println!("\nChanges written to: {}", skill_path.display());
        }
    } else if !json {
        if apply && dry_run {
            println!("\n--apply and --dry-run both set; no changes written.");
        } else {
            println!("\nDry run mode. Use --apply to write changes.");
        }
    }

    Ok(())
}

fn print_json(
    suggestion: &RewriteSuggestion,
    passed: &[String],
    failed: &[String],
    applied: bool,
) -> Result<()> {
    let output = serde_json::json!({
        "status": "improved",
        "passed": passed.len(),
        "failed": failed.len(),
        "failed_prompts": failed,
        "suggestion": {
            "original_description": suggestion.original_description,
            "suggested_description": suggestion.suggested_description,
            "added_triggers": suggestion.added_triggers,
            "rationale": suggestion.rationale,
        },
        "applied": applied,
    });
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(())
}

fn print_text(suggestion: &RewriteSuggestion, failed_prompts: &[String]) {
    println!("\n--- Failed Prompts ---");
    for (i, p) in failed_prompts.iter().enumerate() {
        println!("  {}. \"{}\"", i + 1, p);
    }

    println!("\n--- Suggested Changes ---");

    println!("\n\x1b[1mDescription:\x1b[0m");
    println!(
        "  \x1b[31m- {}\x1b[0m",
        if suggestion.original_description.is_empty() {
            "(none)"
        } else {
            &suggestion.original_description
        }
    );
    println!("  \x1b[32m+ {}\x1b[0m", suggestion.suggested_description);

    if !suggestion.added_triggers.is_empty() {
        println!("\n\x1b[1mNew Triggers:\x1b[0m");
        for trigger in &suggestion.added_triggers {
            println!("  \x1b[32m+ {}\x1b[0m", trigger);
        }
    }

    println!("\n\x1b[1mRationale:\x1b[0m {}", suggestion.rationale);
}
