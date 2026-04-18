//! Error types for pruf-corpus

use thiserror::Error;

#[derive(Error, Debug)]
pub enum CorpusError {
    #[error("Generation failed: {0}")]
    GenerationFailed(String),

    #[error("Model unavailable: {0}")]
    ModelUnavailable(String),

    #[error("Invalid skill: {0}")]
    InvalidSkill(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
}

pub type Result<T> = std::result::Result<T, CorpusError>;
