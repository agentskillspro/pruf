//! aider harness adapter

use async_trait::async_trait;
use pruf_core::Skill;
use std::time::Instant;

use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::traits::{ExecutionResult, Harness};
use crate::HarnessType;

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
        tokio::process::Command::new(self.binary_path())
            .arg("--version")
            .output()
            .await
            .is_ok()
    }

    async fn version(&self) -> Result<String> {
        let output = tokio::process::Command::new(self.binary_path())
            .arg("--version")
            .output()
            .await?;

        if output.status.success() {
            Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
        } else {
            Err(HarnessError::ExecutionFailed(
                "Failed to get version".to_string(),
            ))
        }
    }

    async fn execute_skill(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult> {
        // 1. Create a temporary directory and write SKILL.md into it
        let tmp_dir = tempfile::tempdir().map_err(|e| {
            HarnessError::ExecutionFailed(format!("Failed to create temp directory: {e}"))
        })?;
        let skill_path = tmp_dir.path().join("SKILL.md");
        std::fs::write(&skill_path, &skill.content).map_err(|e| {
            HarnessError::ExecutionFailed(format!("Failed to write SKILL.md: {e}"))
        })?;

        // 2. Build the full prompt with skill context
        let full_prompt = self.build_prompt(skill, prompt);

        // 3. Build the aider command
        //    --message: provide the prompt non-interactively
        //    --yes: auto-confirm prompts
        //    --no-git: disable git integration (we're in a temp dir)
        let working_dir = self
            .config
            .working_dir
            .clone()
            .unwrap_or_else(|| tmp_dir.path().to_path_buf());

        let mut cmd = tokio::process::Command::new(self.binary_path());
        cmd.arg("--message")
            .arg(&full_prompt)
            .arg("--yes")
            .arg("--no-git")
            .current_dir(&working_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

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

        // 4. Execute with timeout
        let start = Instant::now();
        let output = tokio::time::timeout(self.config.timeout, cmd.output())
            .await
            .map_err(|_| HarnessError::Timeout(self.config.timeout.as_millis() as u64))?
            .map_err(|e| {
                HarnessError::ExecutionFailed(format!("Failed to execute aider: {e}"))
            })?;
        let latency_ms = start.elapsed().as_millis() as u64;

        // 5. Process the results
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let exit_code = output.status.code().unwrap_or(-1);

        if !output.status.success() {
            tracing::warn!(
                exit_code,
                stderr = %stderr.trim(),
                "aider process exited with non-zero status"
            );
        }

        // Parse response: aider outputs plain text; use raw stdout
        let response_text = stdout.trim().to_string();
        // Estimate tokens (~4 chars per token)
        let tokens_used = response_text.len() / 4;

        // Determine if the skill was triggered
        let triggered = output.status.success() && !response_text.is_empty();

        Ok(ExecutionResult {
            triggered,
            output: response_text,
            tokens_used,
            latency_ms,
            trace: None,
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
