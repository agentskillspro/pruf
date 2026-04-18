//! Why-not diagnosis command
//!
//! Diagnoses why a skill didn't fire for a given prompt by checking:
//! - Semantic overlap between skill description and prompt
//! - Presence of triggers
//! - Token budget
//! - Trigger collisions with other skills (when --all is set)

use anyhow::Result;
use pruf_core::{parse_skill, semantic_overlap, skill_overlap, DiagnoseResult, FailureMode};
use std::path::PathBuf;

/// Default token budget limit for a single skill.
const TOKEN_BUDGET_LIMIT: usize = 8000;

/// Semantic overlap threshold below which we flag a description mismatch.
const OVERLAP_THRESHOLD: f64 = 0.60;

/// Very low overlap threshold indicating a clear mismatch.
const LOW_OVERLAP_THRESHOLD: f64 = 0.30;

pub async fn run(skill_path: PathBuf, prompt: String, all: bool, json: bool) -> Result<()> {
    // 1. Read the SKILL.md file
    let content = std::fs::read_to_string(&skill_path)?;

    // 2. Parse the skill
    let skill = parse_skill(&content)?;

    // 3. Compute semantic overlap (with trigger keyword boosting)
    let description = skill.description.as_deref().unwrap_or("");
    let overlap_score = skill_overlap(description, &prompt, &skill.metadata.triggers);

    // 4. Determine failure mode
    let (failure_mode, details) = diagnose(&skill, &prompt, overlap_score, all, &skill_path)?;

    // 5. Generate suggested rewrite
    let suggested_rewrite = generate_suggested_rewrite(description, &prompt);

    // 6. Find competing skills if --all is set
    let competing_skills = if all {
        find_competing_skills(&skill_path, &prompt)?
    } else {
        vec![]
    };

    // 7. Build DiagnoseResult
    let result = DiagnoseResult {
        failure_mode,
        explanation: details.clone(),
        semantic_overlap_score: overlap_score,
        competing_skills,
        suggested_rewrite: Some(suggested_rewrite.clone()),
    };

    // 8. Output
    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        print_diagnosis(&skill_path, &prompt, &result, &suggested_rewrite);
    }

    Ok(())
}

/// Run diagnosis logic and return the failure mode with a human-readable explanation.
fn diagnose(
    skill: &pruf_core::Skill,
    prompt: &str,
    overlap_score: f64,
    all: bool,
    skill_path: &PathBuf,
) -> Result<(FailureMode, String)> {
    // Check description mismatch first (most common)
    if overlap_score < LOW_OVERLAP_THRESHOLD {
        return Ok((
            FailureMode::DescriptionMismatch,
            format!(
                "Semantic overlap between skill description and prompt is very low ({:.2}). \
                 The skill description does not appear to match the intent of the prompt.",
                overlap_score
            ),
        ));
    }

    // Check for missing triggers
    if skill.metadata.triggers.is_empty() {
        return Ok((
            FailureMode::DescriptionMismatch,
            format!(
                "Skill has no triggers defined in its metadata. Without triggers, the agent \
                 relies solely on description matching (overlap: {:.2}, threshold: {:.2}).",
                overlap_score, OVERLAP_THRESHOLD
            ),
        ));
    }

    // Check token budget
    if skill.token_count > TOKEN_BUDGET_LIMIT {
        return Ok((
            FailureMode::TokenBudgetExceeded,
            format!(
                "Skill uses {} tokens, which exceeds the budget limit of {}. \
                 Large skills may be deprioritized or skipped by the agent.",
                skill.token_count, TOKEN_BUDGET_LIMIT
            ),
        ));
    }

    // Check trigger collision if --all is set
    if all {
        let competitors = find_competing_skills(skill_path, prompt)?;
        if !competitors.is_empty() {
            return Ok((
                FailureMode::TriggerCollision,
                format!(
                    "Found {} other skill(s) with overlapping triggers: {}. \
                     Another skill may have taken priority.",
                    competitors.len(),
                    competitors.join(", ")
                ),
            ));
        }
    }

    // Below threshold but not critically low
    if overlap_score < OVERLAP_THRESHOLD {
        return Ok((
            FailureMode::DescriptionMismatch,
            format!(
                "Semantic overlap ({:.2}) is below the trigger threshold ({:.2}). \
                 The skill description should be rewritten to better match expected prompts.",
                overlap_score, OVERLAP_THRESHOLD
            ),
        ));
    }

    // If we get here, the skill looks like it should trigger -- the agent may have chosen not to
    Ok((
        FailureMode::AgentChoseNotTo,
        format!(
            "Semantic overlap ({:.2}) is above threshold ({:.2}) and skill appears well-formed. \
             The agent may have chosen not to trigger this skill for contextual reasons.",
            overlap_score, OVERLAP_THRESHOLD
        ),
    ))
}

/// Generate a suggested rewrite for the skill description by incorporating prompt keywords.
fn generate_suggested_rewrite(description: &str, prompt: &str) -> String {
    // Extract meaningful words from the prompt (skip very short words)
    let prompt_keywords: Vec<&str> = prompt
        .split_whitespace()
        .filter(|w| w.len() > 2)
        .collect();

    if description.is_empty() {
        return prompt_keywords.join(", ");
    }

    // Check which prompt keywords are already in the description (case-insensitive)
    let desc_lower = description.to_lowercase();
    let new_keywords: Vec<&str> = prompt_keywords
        .iter()
        .filter(|kw| !desc_lower.contains(&kw.to_lowercase()))
        .copied()
        .collect();

    if new_keywords.is_empty() {
        return description.to_string();
    }

    // Build a suggested rewrite by prepending action words from the prompt
    let base = description.trim_end_matches('.');
    format!("{}, {}", base, new_keywords.join(", "))
}

/// Scan the parent directory for other SKILL.md files and find ones with overlapping triggers.
fn find_competing_skills(skill_path: &PathBuf, prompt: &str) -> Result<Vec<String>> {
    let mut competitors = Vec::new();

    // Determine the search directory: go up from the skill file to find sibling skills
    let search_dir = skill_path
        .parent()
        .and_then(|p| p.parent())
        .unwrap_or_else(|| std::path::Path::new("."));

    if !search_dir.is_dir() {
        return Ok(competitors);
    }

    let canonical_skill = skill_path.canonicalize().ok();

    // Walk the directory looking for SKILL.md files
    for entry in walkdir(search_dir)? {
        // Skip the skill we're diagnosing
        if let Some(ref canonical) = canonical_skill {
            if let Ok(entry_canonical) = entry.canonicalize() {
                if entry_canonical == *canonical {
                    continue;
                }
            }
        }

        if let Ok(content) = std::fs::read_to_string(&entry) {
            if let Ok(other_skill) = parse_skill(&content) {
                let other_desc = other_skill.description.as_deref().unwrap_or("");
                let overlap = semantic_overlap(other_desc, prompt);

                if overlap >= OVERLAP_THRESHOLD {
                    competitors.push(format!(
                        "{} (overlap: {:.2})",
                        entry.display(),
                        overlap
                    ));
                }
            }
        }
    }

    Ok(competitors)
}

/// Recursively find SKILL.md files in a directory.
fn walkdir(path: &std::path::Path) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(_) => return Ok(files),
    };

    for entry in entries {
        let entry = entry?;
        let entry_path = entry.path();

        if entry_path.is_dir() {
            let name = entry_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if !name.starts_with('.') && name != "node_modules" && name != "target" {
                files.extend(walkdir(&entry_path)?);
            }
        } else if entry_path
            .file_name()
            .is_some_and(|n| n == "SKILL.md")
        {
            files.push(entry_path);
        }
    }

    Ok(files)
}

/// Print colored diagnosis output to the terminal.
fn print_diagnosis(
    skill_path: &PathBuf,
    prompt: &str,
    result: &DiagnoseResult,
    suggested_rewrite: &str,
) {
    println!(
        "\n\x1b[1mDiagnosis for {}\x1b[0m",
        skill_path.display()
    );
    println!("Prompt: \x1b[36m\"{}\"\x1b[0m", prompt);

    // Failure mode
    let mode_str = match result.failure_mode {
        FailureMode::DescriptionMismatch => "description_mismatch",
        FailureMode::TriggerCollision => "trigger_collision",
        FailureMode::TokenBudgetExceeded => "token_budget_exceeded",
        FailureMode::AgentChoseNotTo => "agent_chose_not_to",
        FailureMode::SyntaxError => "syntax_error",
        FailureMode::Unknown => "unknown",
    };
    println!(
        "\n\x1b[1mFailure Mode:\x1b[0m \x1b[31m{}\x1b[0m",
        mode_str
    );

    // Semantic overlap with color based on score
    let overlap_color = if result.semantic_overlap_score >= OVERLAP_THRESHOLD {
        "\x1b[32m" // green
    } else if result.semantic_overlap_score >= LOW_OVERLAP_THRESHOLD {
        "\x1b[33m" // yellow
    } else {
        "\x1b[31m" // red
    };
    println!(
        "\x1b[1mSemantic Overlap:\x1b[0m {}{:.2}\x1b[0m (threshold: {:.2})",
        overlap_color, result.semantic_overlap_score, OVERLAP_THRESHOLD
    );

    // Explanation
    println!("\n\x1b[1mDetails:\x1b[0m\n  {}", result.explanation);

    // Suggested rewrite
    println!(
        "\n\x1b[1mSuggested Rewrite:\x1b[0m\n  \x1b[32m\"{}\"\x1b[0m",
        suggested_rewrite
    );

    // Competing skills
    if !result.competing_skills.is_empty() {
        println!("\n\x1b[1mCompeting Skills:\x1b[0m");
        for competitor in &result.competing_skills {
            println!("  - {}", competitor);
        }
    }

    println!();
}
