//! Error types for pruf-harness

use thiserror::Error;

#[derive(Error, Debug)]
pub enum HarnessError {
    #[error("Unknown harness: {0}")]
    UnknownHarness(String),

    #[error("Harness not available: {0}")]
    NotAvailable(String),

    #[error("Execution failed: {0}")]
    ExecutionFailed(String),

    #[error("Timeout after {0}ms")]
    Timeout(u64),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Configuration error: {0}")]
    Config(String),
}

pub type Result<T> = std::result::Result<T, HarnessError>;
