//! Why-not diagnosis and trigger-conflict detection.
//!
//! Shared by the CLI (`pruf why-not`, `pruf doctor`), the WASM playground and
//! the ClaudeSkillsPro API so every surface gives the same verdict.

use crate::scoring::{semantic_overlap, skill_overlap};
use crate::types::{DiagnoseResult, FailureMode, Skill};

/// Overlap at or above which a skill is expected to fire for a prompt.
pub const OVERLAP_THRESHOLD: f64 = 0.60;

/// Overlap below which the description clearly doesn't match the prompt.
pub const LOW_OVERLAP_THRESHOLD: f64 = 0.30;

/// Token budget above which agents may deprioritize or skip a skill.
pub const TOKEN_BUDGET_LIMIT: usize = 8000;

/// Description overlap at or above which two skills compete for the same prompts.
pub const CONFLICT_THRESHOLD: f64 = 0.45;

/// A skill that also matches the prompt being diagnosed.
#[derive(Debug, Clone)]
pub struct Competitor<'a> {
    /// Display label (usually the path).
    pub label: String,
    pub skill: &'a Skill,
}

/// Diagnose why `skill` may not fire for `prompt`.
///
/// `others` are the other installed skills; any whose description overlaps the
/// prompt at or above [`OVERLAP_THRESHOLD`] are reported as competitors.
pub fn why_not(skill: &Skill, prompt: &str, others: &[Competitor<'_>]) -> DiagnoseResult {
    let description = skill.description.as_deref().unwrap_or("");
    let overlap = skill_overlap(description, prompt, &skill.metadata.triggers);

    let competing_skills: Vec<String> = others
        .iter()
        .filter_map(|c| {
            let desc = c.skill.description.as_deref().unwrap_or("");
            let score = skill_overlap(desc, prompt, &c.skill.metadata.triggers);
            (score >= OVERLAP_THRESHOLD).then(|| format!("{} (overlap: {score:.2})", c.label))
        })
        .collect();

    let (failure_mode, explanation) = classify(skill, overlap, &competing_skills);

    DiagnoseResult {
        failure_mode,
        explanation,
        semantic_overlap_score: overlap,
        competing_skills,
        suggested_rewrite: Some(suggested_description(description, prompt)),
    }
}

fn classify(skill: &Skill, overlap: f64, competitors: &[String]) -> (FailureMode, String) {
    if overlap < LOW_OVERLAP_THRESHOLD {
        return (
            FailureMode::DescriptionMismatch,
            format!(
                "Semantic overlap between skill description and prompt is very low ({overlap:.2}). \
                 The skill description does not appear to match the intent of the prompt."
            ),
        );
    }

    if skill.metadata.triggers.is_empty() && overlap < OVERLAP_THRESHOLD {
        return (
            FailureMode::DescriptionMismatch,
            format!(
                "Skill has no triggers defined in its metadata, so the agent relies solely on \
                 description matching (overlap: {overlap:.2}, threshold: {OVERLAP_THRESHOLD:.2})."
            ),
        );
    }

    if skill.token_count > TOKEN_BUDGET_LIMIT {
        return (
            FailureMode::TokenBudgetExceeded,
            format!(
                "Skill uses {} tokens, which exceeds the budget limit of {TOKEN_BUDGET_LIMIT}. \
                 Large skills may be deprioritized or skipped by the agent.",
                skill.token_count
            ),
        );
    }

    if !competitors.is_empty() {
        return (
            FailureMode::TriggerCollision,
            format!(
                "Found {} other skill(s) that also match this prompt: {}. \
                 Another skill may have taken priority.",
                competitors.len(),
                competitors.join(", ")
            ),
        );
    }

    if overlap < OVERLAP_THRESHOLD {
        return (
            FailureMode::DescriptionMismatch,
            format!(
                "Semantic overlap ({overlap:.2}) is below the trigger threshold ({OVERLAP_THRESHOLD:.2}). \
                 The skill description should be rewritten to better match expected prompts."
            ),
        );
    }

    (
        FailureMode::AgentChoseNotTo,
        format!(
            "Semantic overlap ({overlap:.2}) is above threshold ({OVERLAP_THRESHOLD:.2}) and skill \
             appears well-formed. The agent may have chosen not to trigger this skill for \
             contextual reasons."
        ),
    )
}

/// Suggest a description that would also cover `prompt`, assuming the skill
/// is meant to handle it. Returns the description unchanged if it already
/// mentions every key term in the prompt.
pub fn suggested_description(description: &str, prompt: &str) -> String {
    let prompt = prompt.trim().trim_end_matches(['.', '!', '?']);
    let description = description.trim();

    if description.is_empty() {
        return format!("Use for requests like \"{prompt}\".");
    }

    let desc_lower = description.to_lowercase();
    let missing_terms = prompt
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2)
        .any(|w| !desc_lower.contains(&w.to_lowercase()));

    if !missing_terms {
        return description.to_string();
    }

    format!(
        "{}. Also use for requests like \"{prompt}\".",
        description.trim_end_matches('.')
    )
}

/// Two installed skills whose descriptions overlap enough to steal each other's prompts.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Conflict {
    /// Index into the input slice.
    pub a: usize,
    /// Index into the input slice.
    pub b: usize,
    pub overlap: f64,
}

/// Find pairs of skills whose descriptions overlap at or above `threshold`,
/// strongest first.
pub fn find_conflicts(skills: &[&Skill], threshold: f64) -> Vec<Conflict> {
    let texts: Vec<String> = skills.iter().map(|s| trigger_text(s)).collect();
    let mut conflicts = Vec::new();
    for a in 0..skills.len() {
        for b in (a + 1)..skills.len() {
            let overlap = semantic_overlap(&texts[a], &texts[b]);
            if overlap >= threshold {
                conflicts.push(Conflict { a, b, overlap });
            }
        }
    }
    conflicts.sort_by(|x, y| y.overlap.total_cmp(&x.overlap));
    conflicts
}

/// The text an agent sees when deciding whether to load a skill.
fn trigger_text(skill: &Skill) -> String {
    let mut text = skill.description.clone().unwrap_or_default();
    for t in &skill.metadata.triggers {
        text.push(' ');
        text.push_str(t);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_skill;

    fn skill(name: &str, description: &str) -> Skill {
        parse_skill(&format!(
            "---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n\nBody.\n"
        ))
        .unwrap()
    }

    #[test]
    fn mismatch_when_prompt_unrelated() {
        let s = skill("pdf", "Extract tables and text from PDF documents");
        let r = why_not(&s, "deploy my kubernetes cluster", &[]);
        assert_eq!(r.failure_mode, FailureMode::DescriptionMismatch);
        assert!(r.semantic_overlap_score < LOW_OVERLAP_THRESHOLD);
    }

    #[test]
    fn competitor_reported_as_collision() {
        let s = skill(
            "review",
            "Review pull requests for bugs and style issues in code review",
        );
        let other = skill(
            "review2",
            "Review pull requests for bugs and style issues in code review",
        );
        let others = [Competitor {
            label: "review2".into(),
            skill: &other,
        }];
        let r = why_not(&s, "review pull requests for bugs", &others);
        assert_eq!(r.competing_skills.len(), 1);
    }

    #[test]
    fn suggested_description_appends_missing_terms() {
        let out = suggested_description("Format code.", "lint my python files");
        assert_eq!(
            out,
            "Format code. Also use for requests like \"lint my python files\"."
        );
        assert_eq!(
            suggested_description("Lint python files", "lint python files"),
            "Lint python files"
        );
    }

    #[test]
    fn conflicts_found_and_sorted() {
        let a = skill("a", "Write git commit messages from staged changes");
        let b = skill("b", "Generate git commit messages for staged changes");
        let c = skill("c", "Convert CSV spreadsheets into charts");
        let found = find_conflicts(&[&a, &b, &c], CONFLICT_THRESHOLD);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].a, found[0].b), (0, 1));
    }

    #[test]
    fn no_conflicts_for_distinct_skills() {
        let a = skill("a", "Extract tables from PDF documents");
        let c = skill("c", "Convert CSV spreadsheets into charts");
        assert!(find_conflicts(&[&a, &c], CONFLICT_THRESHOLD).is_empty());
    }
}
