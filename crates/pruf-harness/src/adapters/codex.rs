//! Codex CLI harness adapter

use async_trait::async_trait;
use pruf_core::Skill;
use std::time::Instant;

use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::traits::{ExecutionResult, Harness};
use crate::HarnessType;

/// Codex CLI harness adapter
pub struct CodexHarness {
    config: HarnessConfig,
}

impl CodexHarness {
    pub fn new(config: HarnessConfig) -> Self {
        Self { config }
    }

    fn binary_path(&self) -> &str {
        self.config
            .binary_path
            .as_ref()
            .and_then(|p| p.to_str())
            .unwrap_or("codex")
    }

    /// Build the full prompt including skill context
    fn build_prompt(&self, skill: &Skill, prompt: &str) -> String {
        format!(
            "You have the following skill loaded:\n\n---\n{}\n---\n\n{}",
            skill.content, prompt
        )
    }

    /// Parse tokens_used from Codex JSON output if available
    fn parse_tokens(output: &str) -> usize {
        // Codex --json output may contain token usage info.
        // Try to extract from each JSON line.
        for line in output.lines() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                // Look for usage.total_tokens or similar fields
                if let Some(tokens) = v
                    .get("usage")
                    .and_then(|u| u.get("total_tokens"))
                    .and_then(|t| t.as_u64())
                {
                    return tokens as usize;
                }
            }
        }
        0
    }

    /// Extract the agent's response text from Codex JSON output
    fn parse_response(output: &str) -> String {
        let mut response_parts: Vec<String> = Vec::new();

        for line in output.lines() {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                // Codex --json emits events; look for message content
                if let Some(text) = v
                    .get("message")
                    .and_then(|m| m.as_str())
                {
                    response_parts.push(text.to_string());
                } else if let Some(text) = v
                    .get("content")
                    .and_then(|c| c.as_str())
                {
                    response_parts.push(text.to_string());
                } else if let Some(text) = v
                    .get("response")
                    .and_then(|r| r.as_str())
                {
                    response_parts.push(text.to_string());
                }
            }
        }

        if response_parts.is_empty() {
            // Fall back to raw output if no JSON structure matched
            output.trim().to_string()
        } else {
            response_parts.join("\n")
        }
    }
}

#[async_trait]
impl Harness for CodexHarness {
    fn harness_type(&self) -> HarnessType {
        HarnessType::Codex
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

        // 3. Build the codex command
        let working_dir = self
            .config
            .working_dir
            .clone()
            .unwrap_or_else(|| tmp_dir.path().to_path_buf());

        let mut cmd = tokio::process::Command::new(self.binary_path());
        cmd.arg("--quiet")
            .arg("--json")
            .arg(&full_prompt)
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
                HarnessError::ExecutionFailed(format!("Failed to execute codex: {e}"))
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
                "Codex process exited with non-zero status"
            );
        }

        let response_text = Self::parse_response(&stdout);
        let tokens_used = Self::parse_tokens(&stdout);

        // Determine if the skill was triggered by checking if there is
        // meaningful output and the process succeeded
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
            "gpt-4o".to_string(),
            "gpt-4o-mini".to_string(),
            "o1".to_string(),
            "o1-mini".to_string(),
        ])
    }
}
