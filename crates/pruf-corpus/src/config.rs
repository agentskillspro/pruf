//! Corpus generation configuration

use serde::{Deserialize, Serialize};

/// Configuration for corpus generation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorpusConfig {
    /// Number of explicit trigger prompts to generate
    pub explicit_count: usize,

    /// Number of implicit trigger prompts to generate
    pub implicit_count: usize,

    /// Number of negative (non-triggering) prompts to generate
    pub negative_count: usize,

    /// Number of edge case prompts to generate
    pub edge_case_count: usize,

    /// Ollama endpoint for generation
    pub ollama_endpoint: String,

    /// Models to use for generation (for diversity)
    pub models: Vec<String>,

    /// Temperature for generation
    pub temperature: f32,
}

impl Default for CorpusConfig {
    fn default() -> Self {
        Self {
            explicit_count: 30,
            implicit_count: 70,
            negative_count: 40,
            edge_case_count: 25,
            ollama_endpoint: "https://api.ollama.ai".to_string(),
            models: vec![
                "llama-3.3-70b".to_string(),
                "qwen-2.5-72b".to_string(),
                "mistral-large".to_string(),
            ],
            temperature: 0.7,
        }
    }
}
