//! Token counting

use crate::error::Result;

/// Count tokens in text using tiktoken (cl100k_base encoding).
///
/// The encoder is built once and reused. Without the `tiktoken` feature this
/// falls back to [`estimate_tokens`].
#[cfg(feature = "tiktoken")]
pub fn count_tokens(text: &str) -> Result<usize> {
    use crate::error::PrufError;
    use std::sync::OnceLock;

    static BPE: OnceLock<std::result::Result<tiktoken_rs::CoreBPE, String>> = OnceLock::new();
    let bpe = BPE
        .get_or_init(|| tiktoken_rs::cl100k_base().map_err(|e| e.to_string()))
        .as_ref()
        .map_err(|e| PrufError::TokenCount(e.clone()))?;

    Ok(bpe.encode_with_special_tokens(text).len())
}

/// Count tokens in text (estimate; built without the `tiktoken` feature).
#[cfg(not(feature = "tiktoken"))]
pub fn count_tokens(text: &str) -> Result<usize> {
    Ok(estimate_tokens(text))
}

/// Estimate tokens without loading the full encoder (faster but less accurate)
pub fn estimate_tokens(text: &str) -> usize {
    // Rough estimate: ~4 characters per token for English
    // This is a common heuristic used when exact counts aren't needed
    (text.len() as f64 / 4.0).ceil() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_count_tokens() {
        let text = "Hello, world!";
        let count = count_tokens(text).unwrap();
        assert!(count > 0);
        assert!(count < 10); // "Hello, world!" is about 4 tokens
    }

    #[test]
    fn test_estimate_tokens() {
        let text = "Hello, world!";
        let estimate = estimate_tokens(text);
        assert!(estimate > 0);
    }

    #[test]
    fn test_count_tokens_empty_string() {
        let count = count_tokens("").unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn test_count_tokens_single_word() {
        let count = count_tokens("hello").unwrap();
        assert!(count > 0);
        assert!(
            count <= 3,
            "Single word should be a small number of tokens, got {}",
            count
        );
    }

    #[test]
    fn test_count_tokens_long_text_proportional() {
        let short_text = "The quick brown fox.";
        let long_text = short_text.repeat(10);

        let short_count = count_tokens(short_text).unwrap();
        let long_count = count_tokens(&long_text).unwrap();

        // Long text should have roughly 10x the tokens of short text
        assert!(long_count > short_count);
        let ratio = long_count as f64 / short_count as f64;
        assert!(
            ratio > 8.0 && ratio < 12.0,
            "Expected ratio ~10, got {:.1}",
            ratio
        );
    }

    #[test]
    fn test_estimate_tokens_empty_string() {
        let estimate = estimate_tokens("");
        assert_eq!(estimate, 0);
    }

    #[test]
    fn test_estimate_vs_count_consistency() {
        let text = "This is a moderately long piece of text that we will use to check whether the estimate function provides a value in the same ballpark as the actual token count from tiktoken.";

        let count = count_tokens(text).unwrap();
        let estimate = estimate_tokens(text);

        // The estimate (len/4) should be within 3x of the actual count
        assert!(estimate > 0 && count > 0, "Both should be positive");
        let ratio = estimate as f64 / count as f64;
        assert!(
            ratio > 0.3 && ratio < 3.0,
            "Estimate ({}) should be roughly in the same order as count ({}), ratio={:.2}",
            estimate,
            count,
            ratio
        );
    }

    #[test]
    fn test_count_tokens_whitespace_only() {
        let count = count_tokens("   \n\t\n  ").unwrap();
        // Whitespace may produce some tokens, but should be small
        assert!(
            count < 10,
            "Whitespace-only should produce very few tokens, got {}",
            count
        );
    }

    #[test]
    fn test_estimate_tokens_single_char() {
        let estimate = estimate_tokens("a");
        assert_eq!(estimate, 1); // ceil(1/4) = 1
    }
}
