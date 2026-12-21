//! Lexical scoring.
//!
//! - [`prompt_coverage`] / [`skill_overlap`]: how many of a prompt's key words a
//!   skill's name and description use. Used by `why-not`, `improve` and `bench`.
//! - [`keyword_overlap`]: the same key-word measure between two skills' texts.
//!   Used by `doctor` to find pairs of skills that compete for the same
//!   prompts, so `doctor` and `why-not --all` share one measure.
//! - [`semantic_overlap`]: symmetric TF-IDF cosine similarity between two
//!   texts (library API; no CLI command uses it).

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

/// Words that carry no intent in a prompt: pronouns, auxiliaries, filler and
/// politeness. Dropped before measuring how much of a prompt a skill covers.
const PROMPT_FILLER: &[&str] = &[
    "i",
    "me",
    "my",
    "mine",
    "we",
    "us",
    "our",
    "you",
    "your",
    "he",
    "she",
    "they",
    "them",
    "their",
    "its",
    "these",
    "those",
    "there",
    "here",
    "some",
    "any",
    "please",
    "pls",
    "thanks",
    "hey",
    "hi",
    "just",
    "also",
    "really",
    "quick",
    "quickly",
    "help",
    "want",
    "wanna",
    "need",
    "like",
    "let",
    "lets",
    "get",
    "got",
    "go",
    "going",
    "into",
    "onto",
    "about",
    "before",
    "after",
    "over",
    "up",
    "out",
    "so",
    "then",
    "if",
    "when",
    "what",
    "how",
    "why",
    "which",
    "who",
    "whom",
    "not",
    "no",
    "yes",
    "all",
    "am",
    "im",
    "ok",
    "okay",
    "able",
    "something",
    "thing",
    "things",
    "one",
    "via",
    "using",
    "but",
    "than",
    "too",
    "very",
    "now",
];

/// Reduce a lowercase word to a crude stem so inflections match:
/// `changes`/`changed`/`changing` → `chang`, `diffs` → `diff`, `reviews` → `review`.
fn stem(word: &str) -> String {
    let mut w = word.to_string();
    if let Some(base) = w.strip_suffix("ies").filter(|b| b.len() >= 3) {
        w = format!("{base}y");
    } else if let Some(base) = w.strip_suffix("ing").filter(|b| b.len() >= 3) {
        w = base.to_string();
    } else if let Some(base) = w.strip_suffix("ed").filter(|b| b.len() >= 3) {
        w = base.to_string();
    } else if let Some(base) = w.strip_suffix("es").filter(|b| {
        b.len() >= 3 && (b.ends_with(['s', 'x', 'z']) || b.ends_with("ch") || b.ends_with("sh"))
    }) {
        w = base.to_string();
    } else if let Some(base) = w
        .strip_suffix('s')
        .filter(|b| b.len() >= 3 && !b.ends_with('s'))
    {
        w = base.to_string();
    }
    if w.len() > 4 && w.ends_with('e') {
        w.pop();
    }
    w
}

/// The distinctive words of `text`: lowercase, stop words and filler removed,
/// each paired with its stem. Order is kept and duplicates (by stem) dropped.
fn key_terms(text: &str) -> Vec<(String, String)> {
    let stop: HashSet<&str> = STOP_WORDS.iter().chain(PROMPT_FILLER).copied().collect();
    let mut seen = HashSet::new();
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1 && !stop.contains(w))
        .filter_map(|w| {
            let s = stem(w);
            seen.insert(s.clone()).then(|| (w.to_string(), s))
        })
        .collect()
}

/// How much of a prompt a skill's text covers.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, Default)]
pub struct Coverage {
    /// Share of the prompt's key words found in the skill text (0.0 - 1.0).
    pub score: f64,
    /// Prompt words the skill text already uses.
    pub matched: Vec<String>,
    /// Prompt words the skill text doesn't use.
    pub missing: Vec<String>,
}

/// Measure how many of the prompt's key words appear in `skill_text` (the
/// skill's name and description: what an agent reads when choosing a skill).
///
/// Unlike a symmetric similarity, adding words to the skill text never lowers
/// the score, so improving a description never means deleting what it
/// already covers. Words are compared by crude stem, so `changes` matches
/// `changed`. A prompt with no distinctive words scores 0.
pub fn prompt_coverage(skill_text: &str, prompt: &str) -> Coverage {
    let have: HashSet<String> = key_terms(skill_text).into_iter().map(|(_, s)| s).collect();
    let mut coverage = Coverage::default();
    for (word, s) in key_terms(prompt) {
        if have.contains(&s) {
            coverage.matched.push(word);
        } else {
            coverage.missing.push(word);
        }
    }
    let total = coverage.matched.len() + coverage.missing.len();
    if total > 0 {
        coverage.score = coverage.matched.len() as f64 / total as f64;
    }
    coverage
}

/// The text an agent reads when deciding whether to use a skill: its name
/// (hyphens as spaces) and its description.
pub fn skill_text(skill: &crate::types::Skill) -> String {
    format!(
        "{} {}",
        skill.name.replace(['-', '_'], " "),
        skill.description.as_deref().unwrap_or("")
    )
}

/// How well `skill` matches `prompt`: [`prompt_coverage`] of its name and
/// description. This is the score `why-not`, `doctor` and `bench` report.
pub fn skill_overlap(skill: &crate::types::Skill, prompt: &str) -> f64 {
    prompt_coverage(&skill_text(skill), prompt).score
}

/// Keyword overlap between two texts: the share of the shorter text's key
/// words that the other also uses, the larger of [`prompt_coverage`] in each
/// direction. Same key words and stemming as `why-not`, so it measures shared
/// wording, not meaning: two skills meant to work together (one writes a
/// report, the other reviews it) can share as many words as two that compete.
pub fn keyword_overlap(text_a: &str, text_b: &str) -> f64 {
    prompt_coverage(text_a, text_b)
        .score
        .max(prompt_coverage(text_b, text_a).score)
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
    fn stems_match_inflections() {
        assert_eq!(stem("changes"), stem("changed"));
        assert_eq!(stem("changing"), stem("change"));
        assert_eq!(stem("diffs"), "diff");
        assert_eq!(stem("reviews"), "review");
        assert_eq!(stem("merging"), stem("merge"));
        assert_eq!(stem("libraries"), "library");
        assert_eq!(stem("fixes"), "fix");
        assert_eq!(stem("class"), "class");
    }

    #[test]
    fn coverage_counts_prompt_key_words() {
        let c = prompt_coverage(
            "Review pull requests. Use when the user asks to review a diff or changed files.",
            "can you check my changes before I merge?",
        );
        assert_eq!(c.matched, vec!["changes"]);
        assert_eq!(c.missing, vec!["check", "merge"]);
        assert!((c.score - 1.0 / 3.0).abs() < 1e-9);
    }

    #[test]
    fn adding_words_never_lowers_coverage() {
        let prompt = "can you check my changes before I merge?";
        let short = "Review changes";
        let long = "Review changes, pull requests and diffs for bugs, security issues and \
                    style problems with line-by-line feedback";
        assert!(prompt_coverage(long, prompt).score >= prompt_coverage(short, prompt).score);
        let added = format!("{long}. Use when the user asks to check changes before they merge.");
        assert_eq!(prompt_coverage(&added, prompt).score, 1.0);
    }

    #[test]
    fn filler_only_prompt_scores_zero() {
        let c = prompt_coverage("Review code", "can you help me with this please");
        assert_eq!(c.score, 0.0);
        assert!(c.matched.is_empty() && c.missing.is_empty());
    }

    #[test]
    fn name_counts_as_skill_text() {
        let skill =
            crate::parse_skill("---\nname: pdf-tables\ndescription: Extract data.\n---\nbody")
                .unwrap();
        assert_eq!(skill_overlap(&skill, "pdf tables"), 1.0);
    }

    #[test]
    fn keyword_overlap_is_symmetric_and_uses_the_shorter_text() {
        let a = "Write git commit messages from staged changes";
        let b = "Generate git commit messages for staged changes using conventional commits";
        assert_eq!(keyword_overlap(a, b), keyword_overlap(b, a));
        // a's key words: write, git, commit, messages, staged, changes; b uses 5.
        assert!((keyword_overlap(a, b) - 5.0 / 6.0).abs() < 1e-9);
        assert_eq!(
            keyword_overlap("Extract PDF tables", "Convert CSV into charts"),
            0.0
        );
        assert_eq!(keyword_overlap("", "anything"), 0.0);
    }

    #[test]
    fn threshold_helper() {
        let a = "rust programming language";
        let b = "rust programming language";
        assert!(overlap_above_threshold(a, b, 0.9));
        assert!(!overlap_above_threshold(a, "unrelated topic xyz", 0.5));
    }
}
