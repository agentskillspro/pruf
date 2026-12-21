//! Why-not diagnosis and trigger-conflict detection.
//!
//! Shared by the CLI (`pruf why-not`, `pruf doctor`), the WASM playground and
//! the AgentSkillsPro API so every surface gives the same verdict.

use crate::lint::{LintConfig, lint_skill};
use crate::scoring::{Coverage, keyword_overlap, prompt_coverage, skill_overlap, skill_text};
use crate::types::{DiagnoseResult, FailureMode, Skill};

/// Share of the prompt's key words a skill's name and description must use for
/// pruf to call it a match (more than half). A heuristic threshold, not a
/// measured agent behaviour.
pub const OVERLAP_THRESHOLD: f64 = 0.60;

/// Coverage below which the skill clearly doesn't match the prompt.
pub const LOW_OVERLAP_THRESHOLD: f64 = 0.30;

/// Token budget above which agents may deprioritize or skip a skill.
pub const TOKEN_BUDGET_LIMIT: usize = 8000;

/// Default [`keyword_overlap`] of two skills' names and descriptions at or
/// above which `doctor` reports them as competing (`--conflict-threshold`).
///
/// A heuristic. Keyword overlap can't tell skills that compete from skills
/// meant to work together, and on real skills the two kinds overlap: pairs
/// that compete for the same prompts measured 0.39, a model-card writer and
/// its reviewer 0.44. The default leans towards reporting, because a missed
/// collision is the costlier mistake and conflicts never fail `doctor`.
pub const CONFLICT_THRESHOLD: f64 = 0.35;

/// A skill that also matches the prompt being diagnosed.
#[derive(Debug, Clone)]
pub struct Competitor<'a> {
    /// Display label (usually the path).
    pub label: String,
    pub skill: &'a Skill,
}

/// Diagnose why `skill` may not fire for `prompt`.
///
/// Deterministic blockers come first: a skill that fails lint, or one with
/// `disable-model-invocation: true`, is reported as such whatever the
/// overlap. Otherwise the verdict comes from how many of the prompt's key
/// words the skill's name and description use ([`prompt_coverage`]). `others`
/// are the other installed skills; any that cover the prompt at or above
/// [`OVERLAP_THRESHOLD`] are reported as competitors.
pub fn why_not(skill: &Skill, prompt: &str, others: &[Competitor<'_>]) -> DiagnoseResult {
    let description = skill.description.as_deref().unwrap_or("");
    let coverage = prompt_coverage(&skill_text(skill), prompt);
    let overlap = coverage.score;

    let competing_skills: Vec<String> = others
        .iter()
        .filter_map(|c| {
            let score = match_score(c.skill, prompt)?;
            Some(format!("{} (keyword overlap: {score:.2})", c.label))
        })
        .collect();

    let (failure_mode, explanation) = match blocker(skill) {
        Some(found) => found,
        None => classify(skill, &coverage, &competing_skills),
    };
    let suggested_rewrite = match failure_mode {
        FailureMode::InvalidSkill | FailureMode::ModelInvocationDisabled => None,
        _ => Some(suggested_description(description, prompt)),
    };

    DiagnoseResult {
        failure_mode,
        explanation,
        semantic_overlap_score: overlap,
        matched_terms: coverage.matched,
        missing_terms: coverage.missing,
        competing_skills,
        suggested_rewrite,
    }
}

/// The skill's keyword overlap with `prompt` ([`skill_overlap`]) if it is at
/// least [`OVERLAP_THRESHOLD`], the point at which pruf calls it a match. The
/// one test `why-not --all` (competitors) and `doctor` (example prompts) use.
pub fn match_score(skill: &Skill, prompt: &str) -> Option<f64> {
    let score = skill_overlap(skill, prompt);
    (score >= OVERLAP_THRESHOLD).then_some(score)
}

/// Prompts a skill says it is for: its `triggers` and the quoted examples in
/// its description (`Use when asked "can I send this promotion"`).
pub fn example_prompts(skill: &Skill) -> Vec<String> {
    let mut prompts = skill.metadata.triggers.clone();
    let description = skill.description.as_deref().unwrap_or("");
    let normalized = description.replace(['\u{201c}', '\u{201d}'], "\"");
    prompts.extend(
        normalized
            .split('"')
            .skip(1)
            .step_by(2)
            .map(str::trim)
            .filter(|p| p.split_whitespace().count() >= 2)
            .map(str::to_string),
    );
    prompts
}

/// Whether the skill sets `disable-model-invocation: true`.
pub fn model_invocation_disabled(skill: &Skill) -> bool {
    match skill.metadata.custom.get("disable-model-invocation") {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::String(s)) => s.trim().eq_ignore_ascii_case("true"),
        _ => false,
    }
}

/// Reasons the skill can't fire that don't depend on the prompt.
fn blocker(skill: &Skill) -> Option<(FailureMode, String)> {
    let lint = lint_skill(skill, &LintConfig::default());
    if !lint.valid {
        let errors: Vec<String> = lint
            .errors
            .iter()
            .map(|e| format!("{} {}", e.code, e.message))
            .collect();
        return Some((
            FailureMode::InvalidSkill,
            format!(
                "The skill fails pruf's checks ({}), so agents may not load it or match prompts \
                 to it. Fix these first.",
                errors.join("; ")
            ),
        ));
    }
    if model_invocation_disabled(skill) {
        return Some((
            FailureMode::ModelInvocationDisabled,
            "The frontmatter sets `disable-model-invocation: true`, so Claude never loads this \
             skill on its own; it only runs when the user invokes it by name (e.g. /name). \
             Remove that line if it should fire automatically."
                .to_string(),
        ));
    }
    None
}

fn classify(skill: &Skill, coverage: &Coverage, competitors: &[String]) -> (FailureMode, String) {
    let overlap = coverage.score;
    if coverage.matched.is_empty() && coverage.missing.is_empty() {
        return (
            FailureMode::DescriptionMismatch,
            "The prompt has no distinctive words (only filler like \"can you\" or \"please\"), \
             so there's nothing to match. Try the words a user would really type."
                .to_string(),
        );
    }

    if overlap < OVERLAP_THRESHOLD {
        return (
            FailureMode::DescriptionMismatch,
            mismatch_explanation(coverage),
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

    (
        FailureMode::AgentChoseNotTo,
        format!(
            "The name and description use {} ({overlap:.2}; pruf's \
             match threshold {OVERLAP_THRESHOLD:.2}) and pruf found no static reason it wouldn't \
             load. This is a word-level heuristic: if it still didn't fire, the agent chose not \
             to use it. Run it against your agent (pruf trace) to see what really happens.",
            count_of(coverage)
        ),
    )
}

/// "2 of the prompt's 3 key words", for explanations.
fn count_of(c: &Coverage) -> String {
    let total = c.matched.len() + c.missing.len();
    let noun = if total == 1 { "key word" } else { "key words" };
    format!("{} of the prompt's {total} {noun}", c.matched.len())
}

/// Why the description doesn't cover the prompt, and what to add.
fn mismatch_explanation(c: &Coverage) -> String {
    let missing = c.missing.join(", ");
    let have = if c.matched.is_empty() {
        "none of the prompt's key words".to_string()
    } else {
        format!("{} ({})", count_of(c), c.matched.join(", "))
    };
    format!(
        "The name and description use {have}; missing: {missing}. If this skill should handle \
         the prompt, add those words to what the description already says (for example in a \
         \"Use when ...\" clause). Don't remove what it covers: that doesn't raise the score."
    )
}

/// Suggest a description that would also cover `prompt`, assuming the skill
/// is meant to handle it: the current description, unchanged, plus the
/// prompt. Returns the description as is if it already uses every key word.
pub fn suggested_description(description: &str, prompt: &str) -> String {
    let prompt = prompt.trim().trim_end_matches(['.', '!', '?']);
    let description = description.trim();

    if description.is_empty() {
        return format!("Use for requests like \"{prompt}\".");
    }

    if prompt_coverage(description, prompt).missing.is_empty() {
        return description.to_string();
    }

    format!(
        "{}. Also use for requests like \"{prompt}\".",
        description.trim_end_matches('.')
    )
}

/// Two installed skills that may steal each other's prompts.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Conflict {
    /// Index into the input slice.
    pub a: usize,
    /// Index into the input slice.
    pub b: usize,
    /// [`keyword_overlap`] of the two skills' names and descriptions.
    pub overlap: f64,
    /// An example prompt of either skill that both match ([`match_score`]),
    /// so `why-not <skill> "<prompt>" --all` reports the other one too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
}

/// Find pairs of skills that compete for the same prompts, strongest first:
/// pairs whose names and descriptions have a [`keyword_overlap`] at or above
/// `threshold`, and pairs that both match one of either skill's
/// [`example_prompts`] (whatever their overlap), the same test
/// `why-not --all` applies to a prompt.
pub fn find_conflicts(skills: &[&Skill], threshold: f64) -> Vec<Conflict> {
    let texts: Vec<String> = skills.iter().map(|s| skill_text(s)).collect();
    let examples: Vec<Vec<String>> = skills.iter().map(|s| example_prompts(s)).collect();
    let mut conflicts = Vec::new();
    for a in 0..skills.len() {
        for b in (a + 1)..skills.len() {
            let overlap = keyword_overlap(&texts[a], &texts[b]);
            let prompt = examples[a]
                .iter()
                .chain(&examples[b])
                .find(|p| {
                    match_score(skills[a], p).is_some() && match_score(skills[b], p).is_some()
                })
                .cloned();
            if overlap >= threshold || prompt.is_some() {
                conflicts.push(Conflict {
                    a,
                    b,
                    overlap,
                    prompt,
                });
            }
        }
    }
    conflicts.sort_by(|x, y| {
        (y.prompt.is_some(), y.overlap)
            .partial_cmp(&(x.prompt.is_some(), x.overlap))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    conflicts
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

    /// The why-not loop an agent runs (diagnose, edit, re-run) must never reward
    /// deleting what a description covers. A Codex run against the old cosine
    /// score stripped "bugs, security issues and style problems" to raise it.
    #[test]
    fn trimming_a_description_never_raises_the_score() {
        let prompt = "can you check my changes before I merge?";
        let full = skill(
            "code-review",
            "Review pull requests for bugs, security issues and style problems, with \
             line-by-line feedback. Use when the user asks to review a PR, a diff or changed files.",
        );
        let trimmed = skill("code-review", "Review changes.");
        let full_score = why_not(&full, prompt, &[]).semantic_overlap_score;
        let trimmed_score = why_not(&trimmed, prompt, &[]).semantic_overlap_score;
        assert!(
            trimmed_score <= full_score,
            "{trimmed_score} > {full_score}"
        );
    }

    #[test]
    fn mismatch_names_the_missing_words() {
        let r = why_not(
            &skill("code-review", "Review a diff or changed files."),
            "can you check my changes before I merge?",
            &[],
        );
        assert_eq!(r.failure_mode, FailureMode::DescriptionMismatch);
        assert_eq!(r.missing_terms, vec!["check", "merge"]);
        assert_eq!(r.matched_terms, vec!["changes"]);
        assert!(
            r.explanation.contains("missing: check, merge"),
            "{}",
            r.explanation
        );
    }

    #[test]
    fn suggested_rewrite_keeps_the_description_and_clears_the_threshold() {
        let description = "Review pull requests for bugs. Use when the user asks to review a PR.";
        let prompt = "can you check my changes before I merge?";
        let r = why_not(&skill("code-review", description), prompt, &[]);
        let rewrite = r.suggested_rewrite.expect("a rewrite");
        assert!(
            rewrite.starts_with(description.trim_end_matches('.')),
            "{rewrite}"
        );
        let after = why_not(&skill("code-review", &rewrite), prompt, &[]);
        assert!(after.semantic_overlap_score >= OVERLAP_THRESHOLD);
        assert_eq!(after.failure_mode, FailureMode::AgentChoseNotTo);
    }

    #[test]
    fn filler_only_prompt_is_explained() {
        let r = why_not(
            &skill("code-review", "Review code."),
            "can you help me please",
            &[],
        );
        assert_eq!(r.failure_mode, FailureMode::DescriptionMismatch);
        assert!(
            r.explanation.contains("no distinctive words"),
            "{}",
            r.explanation
        );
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
    fn disabled_model_invocation_is_reported_whatever_the_overlap() {
        let s = parse_skill(
            "---\nname: deploy\ndescription: Deploy the app to production. Use when asked to deploy.\n\
             disable-model-invocation: true\n---\n\n# Deploy\n\nBody.\n",
        )
        .unwrap();
        let r = why_not(&s, "deploy the app to production", &[]);
        assert_eq!(r.failure_mode, FailureMode::ModelInvocationDisabled);
        assert!(r.semantic_overlap_score >= OVERLAP_THRESHOLD);
        assert!(r.suggested_rewrite.is_none());
        assert_eq!(
            serde_json::to_value(r.failure_mode).unwrap(),
            "model_invocation_disabled"
        );
    }

    #[test]
    fn lint_invalid_skill_never_reports_a_match() {
        let s = parse_skill(
            "---\nname: INVALID NAME\ndescription: Review pull requests for bugs. Use when asked to review.\n---\n\nBody.\n",
        )
        .unwrap();
        let r = why_not(&s, "review pull requests for bugs", &[]);
        assert_eq!(r.failure_mode, FailureMode::InvalidSkill);
        assert!(r.explanation.contains("E006"), "{}", r.explanation);
        assert_eq!(
            serde_json::to_value(r.failure_mode).unwrap(),
            "invalid_skill"
        );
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

    /// doctor and why-not --all agree: a prompt both skills advertise and
    /// match is reported by both, whatever the descriptions' overlap.
    #[test]
    fn doctor_reports_what_why_not_all_reports_for_an_example_prompt() {
        let a = skill(
            "promo-check",
            "Check a financial promotion before it is sent. Use when asked \"can I send this crypto promotion\".",
        );
        let b = skill(
            "crypto-rules",
            "Explain MiCA rules for crypto firms that send a promotion, onboard clients or hold assets.",
        );
        let prompt = "can I send this crypto promotion";
        let others = [Competitor {
            label: "crypto-rules".into(),
            skill: &b,
        }];
        assert_eq!(why_not(&a, prompt, &others).competing_skills.len(), 1);

        let found = find_conflicts(&[&a, &b], 0.99);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].prompt.as_deref(), Some(prompt));
        assert!(found[0].overlap < 0.99);
    }

    #[test]
    fn example_prompts_come_from_triggers_and_quotes() {
        let s = parse_skill(
            "---\nname: x\ndescription: Use when asked \"is this offer allowed\" or \u{201c}may we resell\u{201d}, not \"x\".\ntriggers:\n  - check an offer\n---\n\nBody.\n",
        )
        .unwrap();
        assert_eq!(
            example_prompts(&s),
            vec!["check an offer", "is this offer allowed", "may we resell"]
        );
    }

    #[test]
    fn conflict_threshold_is_respected() {
        let a = skill("a", "Write git commit messages from staged changes");
        let b = skill("b", "Generate git commit messages for staged changes");
        let overlap = find_conflicts(&[&a, &b], 0.0)[0].overlap;
        assert_eq!(find_conflicts(&[&a, &b], overlap).len(), 1);
        assert!(find_conflicts(&[&a, &b], overlap + 0.01).is_empty());
    }

    #[test]
    fn no_conflicts_for_distinct_skills() {
        let a = skill("a", "Extract tables from PDF documents");
        let c = skill("c", "Convert CSV spreadsheets into charts");
        assert!(find_conflicts(&[&a, &c], CONFLICT_THRESHOLD).is_empty());
    }
}
