//! aider harness adapter

use async_trait::async_trait;
use pruf_core::Skill;

use crate::HarnessType;
use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::process;
use crate::traits::{ExecutionResult, Harness};

/// aider harness adapter
pub struct AiderHarness {
    config: HarnessConfig,
}

impl AiderHarness {
    pub fn new(config: HarnessConfig) -> Self {
        Self { config }
    }

    fn binary_path(&self) -> &str {
        self.config
            .binary_path
            .as_ref()
            .and_then(|p| p.to_str())
            .unwrap_or("aider")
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
impl Harness for AiderHarness {
    fn harness_type(&self) -> HarnessType {
        HarnessType::Aider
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

        // 3. Build the aider command
        //    --message: provide the prompt non-interactively
        //    No --yes-always: nothing is auto-approved. With no terminal on
        //    stdin aider can't confirm edits or shell commands, so it can't
        //    make any; it also neither commits nor suggests shell commands.
        let working_dir = self
            .config
            .working_dir
            .clone()
            .unwrap_or_else(|| tmp_dir.path().to_path_buf());

        let mut cmd = tokio::process::Command::new(self.binary_path());
        cmd.arg("--message")
            .arg(&full_prompt)
            .args([
                "--no-git",
                "--no-auto-commits",
                "--no-suggest-shell-commands",
                "--no-detect-urls",
                "--no-check-update",
                "--no-analytics",
            ])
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
        let run = process::run_checked(cmd, self.config.timeout, "aider").await?;
        let latency_ms = run.latency_ms;
        let stdout = run.stdout;

        // Parse response: aider outputs plain text; use raw stdout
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
            "deepseek-v3".to_string(),
        ])
    }
}
