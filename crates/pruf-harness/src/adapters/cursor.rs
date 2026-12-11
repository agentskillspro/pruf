//! Cursor harness adapter
//!
//! NOTE: Cursor's CLI/headless mode may be limited compared to the full IDE.
//! The `--cli` flag enables command-line operation, but not all features may
//! be available in this mode. Some prompts may require the full GUI to execute
//! properly.

use async_trait::async_trait;
use pruf_core::Skill;

use crate::HarnessType;
use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::process;
use crate::traits::{ExecutionResult, Harness};

/// Cursor harness adapter
pub struct CursorHarness {
    config: HarnessConfig,
}

impl CursorHarness {
    pub fn new(config: HarnessConfig) -> Self {
        Self { config }
    }

    fn binary_path(&self) -> &str {
        self.config
            .binary_path
            .as_ref()
            .and_then(|p| p.to_str())
            .unwrap_or("cursor")
    }

    /// Build the full prompt including skill context
    fn build_prompt(&self, skill: &Skill, prompt: &str) -> String {
        format!(
            "You have the following skill loaded:\n\n---\n{}\n---\n\n{}",
            skill.content, prompt
        )
    }
}

#[async_trait]
impl Harness for CursorHarness {
    fn harness_type(&self) -> HarnessType {
        HarnessType::Cursor
    }

    async fn is_available(&self) -> bool {
        self.version().await.is_ok()
    }

    async fn version(&self) -> Result<String> {
        process::probe_version(self.binary_path()).await
    }

    async fn execute_skill(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult> {
        // 1. Create a temporary directory and write SKILL.md into it
        let tmp_dir = tempfile::tempdir().map_err(|e| {
            HarnessError::ExecutionFailed(format!("Failed to create temp directory: {e}"))
        })?;
        let skill_path = tmp_dir.path().join("SKILL.md");
        std::fs::write(&skill_path, &skill.content)
            .map_err(|e| HarnessError::ExecutionFailed(format!("Failed to write SKILL.md: {e}")))?;

        // 2. Build the full prompt with skill context
        let full_prompt = self.build_prompt(skill, prompt);

        // 3. Build the cursor CLI command
        //    NOTE: Cursor headless/CLI mode may have limited capabilities compared
        //    to the full IDE. The --cli flag enables command-line operation.
        let working_dir = self
            .config
            .working_dir
            .clone()
            .unwrap_or_else(|| tmp_dir.path().to_path_buf());

        let mut cmd = tokio::process::Command::new(self.binary_path());
        cmd.arg("--cli")
            .arg("--prompt")
            .arg(&full_prompt)
            .current_dir(&working_dir);

        // Set model if configured
        if let Some(ref model) = self.config.model {
            cmd.arg("--model").arg(model);
        }

        // Set environment variables
        for (key, value) in &self.config.env {
            cmd.env(key, value);
        }

        // Add extra args
        for arg in &self.config.extra_args {
            cmd.arg(arg);
        }

        // 4. Run it, bounded by the timeout; a failed run is an error.
        let run = process::run_checked(cmd, self.config.timeout, "cursor").await?;
        let latency_ms = run.latency_ms;
        let stdout = run.stdout;

        // Parse response: cursor outputs plain text; use raw stdout
        let response_text = stdout.trim().to_string();
        // Estimate tokens (~4 chars per token)
        let tokens_used = response_text.len() / 4;

        // Determine if the skill was triggered
        let triggered = !response_text.is_empty();

        Ok(ExecutionResult {
            triggered,
            output: response_text,
            tokens_used,
            latency_ms,
            trace: None,
            invoked_skills: Vec::new(),
            failed_invocations: Vec::new(),
        })
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        Ok(vec![
            "claude-sonnet-4".to_string(),
            "gpt-4o".to_string(),
            "cursor-small".to_string(),
        ])
    }
}
