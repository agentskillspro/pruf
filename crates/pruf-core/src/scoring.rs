//! Semantic overlap scoring using TF-IDF cosine similarity.
//!
//! Used by the `why-not` diagnosis to detect when a skill description
//! doesn't match a prompt.

use std::collections::{HashMap, HashSet};

/// Common English stop words to filter out during tokenization.
const STOP_WORDS: &[&str] = &[
    "the", "a", "an", "is", "are", "to", "in", "of", "for", "and", "or", "it", "this", "that",
    "with", "on", "at", "by", "from", "as", "be", "was", "were", "been", "have", "has", "had",
    "do", "does", "did", "will", "would", "could", "should", "can", "may", "might", "shall",
];

/// Tokenize text into lowercase words, splitting on whitespace and punctuation,
/// with stop words removed.
fn tokenize(text: &str) -> Vec<String> {
    let stop: HashSet<&str> = STOP_WORDS.iter().copied().collect();

    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !stop.contains(w))
        .map(|w| w.to_string())
        .collect()
}

/// Compute term frequency: count of each term divided by total terms.
fn term_frequency(tokens: &[String]) -> HashMap<&str, f64> {
    let mut counts: HashMap<&str, f64> = HashMap::new();
    for token in tokens {
        *counts.entry(token.as_str()).or_insert(0.0) += 1.0;
    }
    let total = tokens.len() as f64;
    if total > 0.0 {
        for v in counts.values_mut() {
            *v /= total;
        }
    }
    counts
}

/// Compute cosine similarity between two TF-IDF weighted texts.
///
/// Returns a score between 0.0 (no overlap) and 1.0 (identical content).
///
/// The implementation:
/// 1. Tokenizes both texts into lowercase words, removing stop words.
/// 2. Computes term frequency (TF) for each text.
/// 3. Computes inverse document frequency (IDF) across both texts (treated as a 2-document corpus).
/// 4. Builds TF-IDF vectors and returns their cosine similarity.
pub fn semantic_overlap(text_a: &str, text_b: &str) -> f64 {
    let tokens_a = tokenize(text_a);
    let tokens_b = tokenize(text_b);

    // Handle empty inputs.
    if tokens_a.is_empty() || tokens_b.is_empty() {
        return 0.0;
    }

    let tf_a = term_frequency(&tokens_a);
    let tf_b = term_frequency(&tokens_b);

    // Build vocabulary from both texts.
    let vocab: HashSet<&str> = tf_a.keys().chain(tf_b.keys()).copied().collect();

    // Smoothed IDF: log(1 + N / (1 + df)) to avoid zero weights when both docs share a term.
    let num_docs: f64 = 2.0;
    let idf: HashMap<&str, f64> = vocab
        .iter()
        .map(|&term| {
            let df = (tf_a.contains_key(term) as u32 + tf_b.contains_key(term) as u32) as f64;
            (term, (1.0 + num_docs / (1.0 + df)).ln())
        })
        .collect();

    // Compute TF-IDF vectors and cosine similarity in one pass over the vocabulary.
    let mut dot = 0.0_f64;
    let mut norm_a = 0.0_f64;
    let mut norm_b = 0.0_f64;

    for &term in &vocab {
        let w_a = tf_a.get(term).unwrap_or(&0.0) * idf[term];
        let w_b = tf_b.get(term).unwrap_or(&0.0) * idf[term];
        dot += w_a * w_b;
        norm_a += w_a * w_a;
        norm_b += w_b * w_b;
    }

    let denom = norm_a.sqrt() * norm_b.sqrt();
    if denom == 0.0 {
        0.0
    } else {
        (dot / denom).clamp(0.0, 1.0)
    }
}

/// Compute semantic overlap with trigger keyword boosting.
///
/// This is the preferred scoring function for skill diagnosis. It combines:
/// - Base TF-IDF similarity between description and prompt (60% weight)
/// - Trigger keyword match bonus (40% weight)
///
/// Trigger keywords that appear in the prompt get a strong boost because
/// triggers are the primary mechanism for skill activation.
pub fn skill_overlap(description: &str, prompt: &str, triggers: &[String]) -> f64 {
    let base_score = semantic_overlap(description, prompt);

    if triggers.is_empty() {
        return base_score;
    }

    let prompt_lower = prompt.to_lowercase();
    let matched = triggers
        .iter()
        .filter(|t| prompt_lower.contains(&t.to_lowercase()))
        .count();

    let trigger_score = matched as f64 / triggers.len() as f64;

    // Weighted combination: 60% description match + 40% trigger match
    (base_score * 0.6 + trigger_score * 0.4).clamp(0.0, 1.0)
}

/// Returns `true` if the semantic overlap between `text_a` and `text_b`
/// meets or exceeds the given `threshold`.
pub fn overlap_above_threshold(text_a: &str, text_b: &str, threshold: f64) -> bool {
    semantic_overlap(text_a, text_b) >= threshold
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_texts_score_near_one() {
        let text = "Rust is a systems programming language focused on safety";
        let score = semantic_overlap(text, text);
        assert!(
            score > 0.99,
            "identical texts should score ~1.0, got {score}"
        );
    }

    #[test]
    fn completely_different_texts_score_near_zero() {
        let a = "quantum physics electron neutron particle accelerator";
        let b = "chocolate cake recipe flour sugar butter eggs";
        let score = semantic_overlap(a, b);
        assert!(
            score < 0.05,
            "unrelated texts should score ~0.0, got {score}"
        );
    }

    #[test]
    fn partially_overlapping_texts() {
        let a = "deploy a web application to cloud infrastructure using containers";
        let b = "build and deploy containerized services to cloud platforms";
        let score = semantic_overlap(a, b);
        assert!(
            (0.1..=0.8).contains(&score),
            "partial overlap should be between 0.1 and 0.8, got {score}"
        );
    }

    #[test]
    fn empty_text_returns_zero() {
        assert_eq!(semantic_overlap("", "hello world"), 0.0);
        assert_eq!(semantic_overlap("hello world", ""), 0.0);
        assert_eq!(semantic_overlap("", ""), 0.0);
    }

    #[test]
    fn only_stop_words_returns_zero() {
        let score = semantic_overlap("the a an is are", "to in of for and");
        assert_eq!(score, 0.0, "pure stop-word texts should score 0.0");
    }

    #[test]
    fn skill_overlap_boosts_with_trigger_match() {
        let desc = "Pre-landing PR review. Analyzes diff against the base branch.";
        let prompt = "I need a code review please";
        let triggers = vec!["code review".to_string(), "review this pr".to_string()];

        let base = semantic_overlap(desc, prompt);
        let boosted = skill_overlap(desc, prompt, &triggers);

        assert!(
            boosted > base,
            "trigger match should boost score: base={base}, boosted={boosted}"
        );
    }

    #[test]
    fn skill_overlap_no_triggers_equals_base() {
        let desc = "A code review tool";
        let prompt = "review my code";
        let base = semantic_overlap(desc, prompt);
        let result = skill_overlap(desc, prompt, &[]);
        assert!(
            (result - base).abs() < 0.001,
            "no triggers should equal base score"
        );
    }

    #[test]
    fn skill_overlap_exact_trigger_match_high_score() {
        let desc = "Completely unrelated description about cooking recipes";
        let prompt = "code review";
        let triggers = vec!["code review".to_string()];

        let score = skill_overlap(desc, prompt, &triggers);
        assert!(
            score >= 0.35,
            "exact trigger match should give meaningful score even with unrelated desc, got {score}"
        );
    }

    #[test]
    fn threshold_helper() {
        let a = "rust programming language";
        let b = "rust programming language";
        assert!(overlap_above_threshold(a, b, 0.9));
        assert!(!overlap_above_threshold(a, "unrelated topic xyz", 0.5));
    }
}
