//! Harness trait definition

use async_trait::async_trait;
use pruf_core::{Skill, TraceResult};

use crate::HarnessType;
use crate::error::Result;

/// Result of executing a skill on a harness.
///
/// Only produced when the agent ran to completion: an agent that errored,
/// timed out or produced output pruf couldn't read is an `Err` instead.
#[derive(Debug, Clone, Default)]
pub struct ExecutionResult {
    /// Whether the skill was triggered
    pub triggered: bool,

    /// The output produced
    pub output: String,

    /// Tokens consumed
    pub tokens_used: usize,

    /// Execution latency in milliseconds
    pub latency_ms: u64,

    /// Full trace (if tracing was enabled)
    pub trace: Option<TraceResult>,

    /// Skills the agent invoked successfully, in order (empty if the adapter
    /// can't tell).
    pub invoked_skills: Vec<String>,

    /// Skill invocations the agent attempted that failed (denied, unknown
    /// skill, or the skill failed to load). These don't count as triggers.
    pub failed_invocations: Vec<FailedInvocation>,
}

/// A skill invocation the agent attempted but that didn't succeed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedInvocation {
    pub skill: String,
    pub error: String,
}

/// Trait for agent harness adapters
#[async_trait]
pub trait Harness {
    /// Get the harness type
    fn harness_type(&self) -> HarnessType;

    /// Check if the harness is available (binary exists, etc.)
    async fn is_available(&self) -> bool;

    /// Get the version of the harness
    async fn version(&self) -> Result<String>;

    /// Execute a skill with the given prompt
    async fn execute_skill(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult>;

    /// Execute a skill with tracing enabled
    async fn execute_with_trace(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult> {
        // Default implementation: execute without trace
        self.execute_skill(skill, prompt).await
    }

    /// List available models (if harness supports multiple models)
    async fn list_models(&self) -> Result<Vec<String>> {
        Ok(vec![])
    }
}
