//! Why-not diagnosis command
//!
//! Diagnoses why a skill didn't fire for a given prompt by checking:
//! - Whether the skill passes lint and allows model invocation
//! - How many of the prompt's key words the skill's name and description use
//! - Token budget
//! - Other installed skills that also match the prompt (when --all is set)

use anstream::println;
use anyhow::{Context, Result};
use pruf_core::diagnose::{LOW_OVERLAP_THRESHOLD, OVERLAP_THRESHOLD};
use pruf_core::{Competitor, DiagnoseResult, FailureMode, Skill, parse_skill, why_not};
use std::path::{Path, PathBuf};

use crate::discover;

pub async fn run(skill_path: PathBuf, prompt: String, all: bool, json: bool) -> Result<()> {
    let skill_path = discover::skill_file(skill_path)?;
    let content = std::fs::read_to_string(&skill_path)
        .with_context(|| format!("couldn't read {}", skill_path.display()))?;
    let skill = parse_skill(&content)
        .with_context(|| format!("couldn't parse {}", skill_path.display()))?;

    let others = if all {
        load_other_skills(&skill_path)?
    } else {
        vec![]
    };
    let competitors: Vec<Competitor<'_>> = others
        .iter()
        .map(|(label, skill)| Competitor {
            label: label.clone(),
            skill,
        })
        .collect();

    let result = why_not(&skill, &prompt, &competitors);

    if json {
        println!("{}", serde_json::to_string_pretty(&result)?);
    } else {
        print_diagnosis(&skill_path, &skill.name, &prompt, &result, all);
    }

    Ok(())
}

/// Every other installed skill (project + ~/.claude/skills).
fn load_other_skills(skill_path: &Path) -> Result<Vec<(String, Skill)>> {
    let cwd = std::env::current_dir()?;
    let home = crate::discover::home_dir();
    let me = skill_path.canonicalize().ok();
    Ok(discover::installed(&cwd, home.as_deref())
        .into_iter()
        .filter(|f| f.path.canonicalize().ok() != me)
        .filter_map(|f| {
            let skill = parse_skill(&std::fs::read_to_string(&f.path).ok()?).ok()?;
            Some((
                discover::display_path(&f.path, &cwd, home.as_deref()),
                skill,
            ))
        })
        .collect())
}

/// Print the diagnosis, verdict first.
fn print_diagnosis(
    skill_path: &Path,
    name: &str,
    prompt: &str,
    result: &DiagnoseResult,
    all: bool,
) {
    let score = result.semantic_overlap_score;
    let (mark, color, verdict) = match result.failure_mode {
        FailureMode::AgentChoseNotTo => ("✓", "\x1b[32m", "matches this prompt"),
        FailureMode::InvalidSkill => (
            "✗",
            "\x1b[31m",
            "fails pruf's checks, so it may not load or match",
        ),
        FailureMode::ModelInvocationDisabled => (
            "✗",
            "\x1b[31m",
            "won't fire on its own: disable-model-invocation is set",
        ),
        FailureMode::TriggerCollision => (
            "!",
            "\x1b[33m",
            "matches, but other skills compete for this prompt",
        ),
        FailureMode::TokenBudgetExceeded => (
            "!",
            "\x1b[33m",
            "matches, but is too large to load reliably",
        ),
        _ if score >= LOW_OVERLAP_THRESHOLD => {
            ("~", "\x1b[33m", "might not fire: the match is weak")
        }
        _ => ("✗", "\x1b[31m", "probably won't fire for this prompt"),
    };

    println!("\n{color}{mark} \x1b[1m{name}\x1b[0m{color} {verdict}\x1b[0m");
    println!("  Prompt:  \x1b[36m\"{prompt}\"\x1b[0m");
    println!("  Skill:   {}", discover::slash(skill_path));

    let overlap_color = if score >= OVERLAP_THRESHOLD {
        "\x1b[32m"
    } else if score >= LOW_OVERLAP_THRESHOLD {
        "\x1b[33m"
    } else {
        "\x1b[31m"
    };
    let total = result.matched_terms.len() + result.missing_terms.len();
    println!(
        "  Overlap: {overlap_color}{score:.2}\x1b[0m (keyword overlap: {} of {total} key words; pruf's match threshold {OVERLAP_THRESHOLD:.2})  \x1b[2m{}\x1b[0m",
        result.matched_terms.len(),
        failure_mode_name(result.failure_mode)
    );
    if !result.missing_terms.is_empty() {
        println!(
            "  Missing: \x1b[33m{}\x1b[0m",
            result.missing_terms.join(", ")
        );
    }

    println!("\n\x1b[1mWhy\x1b[0m\n  {}", result.explanation);

    if !result.competing_skills.is_empty() {
        println!("\n\x1b[1mOther skills that match this prompt\x1b[0m");
        for competitor in &result.competing_skills {
            println!("  - {competitor}");
        }
    }

    if let Some(rewrite) = &result.suggested_rewrite
        && result.failure_mode != FailureMode::AgentChoseNotTo
    {
        println!("\n\x1b[1mIf {name} should handle this prompt, use this description\x1b[0m");
        println!("  \x1b[32m{rewrite}\x1b[0m");
    }

    if !all && score < OVERLAP_THRESHOLD {
        println!(
            "\n\x1b[2mTip: add --all to see which of your other skills matches this prompt.\x1b[0m"
        );
    }
    println!();
}

fn failure_mode_name(mode: FailureMode) -> &'static str {
    match mode {
        FailureMode::DescriptionMismatch => "description_mismatch",
        FailureMode::TriggerCollision => "trigger_collision",
        FailureMode::TokenBudgetExceeded => "token_budget_exceeded",
        FailureMode::AgentChoseNotTo => "agent_chose_not_to",
        FailureMode::SyntaxError => "syntax_error",
        FailureMode::InvalidSkill => "invalid_skill",
        FailureMode::ModelInvocationDisabled => "model_invocation_disabled",
        FailureMode::Unknown => "unknown",
    }
}
