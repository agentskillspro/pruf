//! Corpus diversity scoring.
//!
//! Evaluates how well a test corpus covers the space of possible prompts by
//! examining category balance, vocabulary variety, and coverage gaps.

use crate::types::{Corpus, PromptCategory};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Report produced by [`score_diversity`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiversityReport {
    /// Number of prompts in each category.
    pub category_coverage: HashMap<PromptCategory, usize>,

    /// Total number of prompts in the corpus.
    pub total_prompts: usize,

    /// Number of unique terms (lowercased words) across all prompts.
    pub unique_terms: usize,

    /// Overall diversity score in the range `0.0..=1.0`.
    ///
    /// Combines category balance (60 %) and term variety (40 %).
    pub diversity_score: f64,

    /// Human-readable suggestions for improving coverage.
    pub gaps: Vec<String>,
}

/// Score the diversity of a corpus.
///
/// The returned [`DiversityReport`] summarises category coverage, vocabulary
/// breadth, and an aggregate diversity score between 0.0 and 1.0.
pub fn score_diversity(corpus: &Corpus) -> DiversityReport {
    // --- category counts ---------------------------------------------------
    let mut category_coverage: HashMap<PromptCategory, usize> = HashMap::new();
    let mut unique_words: HashSet<String> = HashSet::new();

    for prompt in corpus.all_prompts() {
        *category_coverage.entry(prompt.category).or_insert(0) += 1;

        for word in prompt.text.split_whitespace() {
            let clean: String = word
                .to_lowercase()
                .chars()
                .filter(|c| c.is_alphanumeric())
                .collect();
            if !clean.is_empty() {
                unique_words.insert(clean);
            }
        }
    }

    let total_prompts = corpus.total_count();
    let unique_terms = unique_words.len();

    // --- category balance score (0.0 - 1.0) --------------------------------
    // Perfect balance = each of the 4 categories has 25 % of prompts.
    let all_categories = [
        PromptCategory::Explicit,
        PromptCategory::Implicit,
        PromptCategory::Negative,
        PromptCategory::EdgeCase,
    ];
    let num_categories = all_categories.len() as f64;

    let category_balance = if total_prompts == 0 {
        0.0
    } else {
        let ideal_fraction = 1.0 / num_categories;
        let total = total_prompts as f64;

        // Sum of absolute deviations from the ideal fraction, normalised so
        // that the worst case (all prompts in one category) yields 0.0 and
        // perfect balance yields 1.0.
        let deviation: f64 = all_categories
            .iter()
            .map(|cat| {
                let count = *category_coverage.get(cat).unwrap_or(&0) as f64;
                (count / total - ideal_fraction).abs()
            })
            .sum();

        // Maximum possible deviation: one category has everything, the other
        // three have nothing → deviation = (1 - 0.25) + 3 * 0.25 = 1.5.
        let max_deviation = 2.0 * (1.0 - ideal_fraction);
        1.0 - (deviation / max_deviation).min(1.0)
    };

    // --- term variety score (0.0 - 1.0) ------------------------------------
    // More unique terms per prompt is better.  We use a simple log scale
    // so that the score grows quickly at first and then flattens out.
    let term_variety = if total_prompts == 0 {
        0.0
    } else {
        let ratio = unique_terms as f64 / total_prompts as f64;
        // A ratio of ~5 unique words per prompt is considered "good enough"
        // for full marks.
        (ratio / 5.0).min(1.0)
    };

    // --- composite score ----------------------------------------------------
    let diversity_score = (0.6 * category_balance + 0.4 * term_variety).clamp(0.0, 1.0);

    // --- gap analysis -------------------------------------------------------
    let mut gaps: Vec<String> = Vec::new();

    for cat in &all_categories {
        let count = *category_coverage.get(cat).unwrap_or(&0);
        if count == 0 {
            gaps.push(format!("No {} prompts", cat));
        }
    }

    // Check for thin categories (< 2 prompts when corpus has >= 8 total).
    if total_prompts >= 8 {
        for cat in &all_categories {
            let count = *category_coverage.get(cat).unwrap_or(&0);
            if count > 0 && count < 2 {
                gaps.push(format!("Low {} coverage ({} prompt)", cat, count));
            }
        }
    }

    if total_prompts > 0 && unique_terms < total_prompts {
        gaps.push("Low vocabulary diversity -- many repeated terms".to_string());
    }

    DiversityReport {
        category_coverage,
        total_prompts,
        unique_terms,
        diversity_score,
        gaps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Prompt;

    fn make_prompt(text: &str, category: PromptCategory, should_trigger: bool) -> Prompt {
        Prompt {
            text: text.to_string(),
            category,
            expected_trigger: should_trigger,
            generated_by: "test".to_string(),
            metadata: None,
        }
    }

    #[test]
    fn empty_corpus_scores_zero() {
        let corpus = Corpus {
            skill_name: "empty".to_string(),
            explicit_triggers: vec![],
            implicit_triggers: vec![],
            negative_triggers: vec![],
            edge_cases: vec![],
            boundary_prompts: vec![],
        };

        let report = score_diversity(&corpus);
        assert_eq!(report.total_prompts, 0);
        assert!((report.diversity_score - 0.0).abs() < f64::EPSILON);
        assert_eq!(report.gaps.len(), 4); // one gap per missing category
    }

    #[test]
    fn balanced_corpus_scores_high() {
        let corpus = Corpus {
            skill_name: "balanced".to_string(),
            explicit_triggers: vec![
                make_prompt("use the review skill", PromptCategory::Explicit, true),
                make_prompt("/review my code please", PromptCategory::Explicit, true),
            ],
            implicit_triggers: vec![
                make_prompt(
                    "can you look at this pull request",
                    PromptCategory::Implicit,
                    true,
                ),
                make_prompt("check my code for bugs", PromptCategory::Implicit, true),
            ],
            negative_triggers: vec![
                make_prompt("write a poem about rust", PromptCategory::Negative, false),
                make_prompt("deploy to production", PromptCategory::Negative, false),
            ],
            edge_cases: vec![
                make_prompt("", PromptCategory::EdgeCase, false),
                make_prompt(
                    "review review review review",
                    PromptCategory::EdgeCase,
                    true,
                ),
            ],
            boundary_prompts: vec![],
        };

        let report = score_diversity(&corpus);
        assert_eq!(report.total_prompts, 8);
        assert!(
            report.diversity_score > 0.5,
            "balanced corpus should score > 0.5, got {}",
            report.diversity_score
        );
        assert!(
            report.gaps.is_empty(),
            "balanced corpus should have no gaps, got {:?}",
            report.gaps
        );
    }

    #[test]
    fn single_category_corpus_scores_low() {
        let corpus = Corpus {
            skill_name: "unbalanced".to_string(),
            explicit_triggers: vec![
                make_prompt("use the review skill", PromptCategory::Explicit, true),
                make_prompt("invoke review", PromptCategory::Explicit, true),
                make_prompt("run review", PromptCategory::Explicit, true),
                make_prompt("start review", PromptCategory::Explicit, true),
            ],
            implicit_triggers: vec![],
            negative_triggers: vec![],
            edge_cases: vec![],
            boundary_prompts: vec![],
        };

        let report = score_diversity(&corpus);
        assert_eq!(report.total_prompts, 4);
        assert!(
            report.diversity_score < 0.5,
            "single-category corpus should score < 0.5, got {}",
            report.diversity_score
        );
        assert!(report.gaps.iter().any(|g| g.contains("implicit")));
        assert!(report.gaps.iter().any(|g| g.contains("negative")));
        assert!(report.gaps.iter().any(|g| g.contains("edge_case")));
    }

    #[test]
    fn unique_terms_counted_correctly() {
        let corpus = Corpus {
            skill_name: "terms".to_string(),
            explicit_triggers: vec![
                make_prompt("hello world", PromptCategory::Explicit, true),
                make_prompt("hello rust", PromptCategory::Explicit, true),
            ],
            implicit_triggers: vec![],
            negative_triggers: vec![],
            edge_cases: vec![],
            boundary_prompts: vec![],
        };

        let report = score_diversity(&corpus);
        // "hello", "world", "rust" = 3 unique terms
        assert_eq!(report.unique_terms, 3);
    }
}
