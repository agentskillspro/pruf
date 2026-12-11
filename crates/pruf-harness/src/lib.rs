//! # pruf-harness
//!
//! Agent harness adapters for Pruf.
//!
//! This crate provides adapters for executing skills on different AI agent harnesses:
//! - Claude Code (Anthropic's official CLI)
//! - Codex CLI (OpenAI's official CLI)
//! - opencode (Multi-model open source)
//! - Cursor (Popular AI IDE)
//! - aider (Git-focused AI coding)
//! - droid (Android/mobile focused)
//!
//! ## Example
//!
//! ```rust,ignore
//! use pruf_harness::{Harness, HarnessConfig, ClaudeCodeHarness};
//!
//! let harness = ClaudeCodeHarness::new(HarnessConfig::default());
//! let result = harness.execute_skill(&skill, &prompt).await?;
//! ```

pub mod adapters;
pub mod config;
pub mod error;
pub mod install;
pub mod process;
pub mod traits;

pub use config::HarnessConfig;
pub use error::HarnessError;
pub use traits::{ExecutionResult, FailedInvocation, Harness};

// Re-export adapters
pub use adapters::aider::AiderHarness;
pub use adapters::claude_code::ClaudeCodeHarness;
pub use adapters::codex::CodexHarness;
pub use adapters::cursor::CursorHarness;
pub use adapters::droid::DroidHarness;
pub use adapters::opencode::OpencodeHarness;

/// Supported harness types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HarnessType {
    ClaudeCode,
    Codex,
    Opencode,
    Cursor,
    Aider,
    Droid,
}

impl HarnessType {
    /// Whether this adapter observes the agent actually invoking the skill.
    /// The others only observe that the agent produced an answer.
    pub fn measures_invocation(self) -> bool {
        matches!(self, HarnessType::ClaudeCode)
    }
}

impl std::fmt::Display for HarnessType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HarnessType::ClaudeCode => write!(f, "claude-code"),
            HarnessType::Codex => write!(f, "codex"),
            HarnessType::Opencode => write!(f, "opencode"),
            HarnessType::Cursor => write!(f, "cursor"),
            HarnessType::Aider => write!(f, "aider"),
            HarnessType::Droid => write!(f, "droid"),
        }
    }
}

impl std::str::FromStr for HarnessType {
    type Err = HarnessError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "claude" | "claude-code" | "claudecode" => Ok(HarnessType::ClaudeCode),
            "codex" | "codex-cli" => Ok(HarnessType::Codex),
            "opencode" => Ok(HarnessType::Opencode),
            "cursor" => Ok(HarnessType::Cursor),
            "aider" => Ok(HarnessType::Aider),
            "droid" => Ok(HarnessType::Droid),
            _ => Err(HarnessError::UnknownHarness(s.to_string())),
        }
    }
}

/// Create a harness by type
pub fn create_harness(
    harness_type: HarnessType,
    config: HarnessConfig,
) -> Box<dyn Harness + Send + Sync> {
    match harness_type {
        HarnessType::ClaudeCode => Box::new(ClaudeCodeHarness::new(config)),
        HarnessType::Codex => Box::new(CodexHarness::new(config)),
        HarnessType::Opencode => Box::new(OpencodeHarness::new(config)),
        HarnessType::Cursor => Box::new(CursorHarness::new(config)),
        HarnessType::Aider => Box::new(AiderHarness::new(config)),
        HarnessType::Droid => Box::new(DroidHarness::new(config)),
    }
}
