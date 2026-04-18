//! Error types for pruf-core

use thiserror::Error;

/// Main error type for pruf-core operations
#[derive(Error, Debug)]
pub enum PrufError {
    #[error("Parse error: {0}")]
    Parse(String),

    #[error("Lint error: {0}")]
    Lint(String),

    #[error("Invalid YAML frontmatter: {0}")]
    YamlParse(String),

    #[error("Missing required field: {0}")]
    MissingField(String),

    #[error("Token count error: {0}")]
    TokenCount(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Trace error: {0}")]
    Trace(String),
}

pub type Result<T> = std::result::Result<T, PrufError>;
