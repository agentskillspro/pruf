//! opencode harness adapter

use async_trait::async_trait;
use pruf_core::Skill;
use std::time::Instant;

use crate::HarnessType;
use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::traits::{ExecutionResult, Harness};

/// opencode harness adapter
pub struct OpencodeHarness {
    config: HarnessConfig,
}

impl OpencodeHarness {
    pub fn new(config: HarnessConfig) -> Self {
        Self { config }
    }

    fn binary_path(&self) -> &str {
        self.config
            .binary_path
            .as_ref()
            .and_then(|p| p.to_str())
            .unwrap_or("opencode")
    }

    /// Build the full prompt including skill context
    fn build_prompt(&self, skill: &Skill, prompt: &str) -> String {
        format!(
            "You have the following skill loaded:\n\n---\n{}\n---\n\n{}",
            skill.content, prompt
        )
    }

    /// Parse JSON output from opencode to extract response text.
    /// opencode --format json emits newline-delimited JSON events with types:
    /// - "text" events contain the assistant's response in part.text
    /// - "step_finish" events contain token usage in part.tokens
    fn parse_json_output(&self, stdout: &str) -> (String, usize) {
        let mut response_parts = Vec::new();
        let mut tokens = 0usize;

        for line in stdout.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                let event_type = v.get("type").and_then(|t| t.as_str()).unwrap_or("");

                match event_type {
                    "text" => {
                        // Extract text from part.text
                        if let Some(text) = v
                            .get("part")
                            .and_then(|p| p.get("text"))
                            .and_then(|t| t.as_str())
                        {
                            response_parts.push(text.to_string());
                        }
                    }
                    "step_finish" => {
                        // Extract token usage from part.tokens.total
                        if let Some(total) = v
                            .get("part")
                            .and_then(|p| p.get("tokens"))
                            .and_then(|t| t.get("total"))
                            .and_then(|t| t.as_u64())
                        {
                            tokens = total as usize;
                        }
                    }
                    _ => {}
                }
            }
        }

        let text = if response_parts.is_empty() {
            stdout.trim().to_string()
        } else {
            response_parts.join("")
        };

        if tokens == 0 {
            tokens = text.len() / 4;
        }

        (text, tokens)
    }
}

#[async_trait]
impl Harness for OpencodeHarness {
    fn harness_type(&self) -> HarnessType {
        HarnessType::Opencode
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
        std::fs::write(&skill_path, &skill.content)
            .map_err(|e| HarnessError::ExecutionFailed(format!("Failed to write SKILL.md: {e}")))?;

        // 2. Build the full prompt with skill context
        let full_prompt = self.build_prompt(skill, prompt);

        // 3. Build the opencode command: `opencode run --format json --dangerously-skip-permissions`
        let working_dir = self
            .config
            .working_dir
            .clone()
            .unwrap_or_else(|| tmp_dir.path().to_path_buf());

        let mut cmd = tokio::process::Command::new(self.binary_path());
        cmd.arg("run")
            .arg("--format")
            .arg("json")
            .arg("--dangerously-skip-permissions")
            .arg("--dir")
            .arg(&working_dir);

        // Set model if configured (format: provider/model)
        if let Some(ref model) = self.config.model {
            cmd.arg("--model").arg(model);
        }

        // Add extra args before the prompt
        for arg in &self.config.extra_args {
            cmd.arg(arg);
        }

        // Prompt goes last as positional argument
        cmd.arg(&full_prompt);

        // Set stdio
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());

        // Set environment variables
        for (key, value) in &self.config.env {
            cmd.env(key, value);
        }

        // 4. Execute with timeout
        let start = Instant::now();
        let output = tokio::time::timeout(self.config.timeout, cmd.output())
            .await
            .map_err(|_| HarnessError::Timeout(self.config.timeout.as_millis() as u64))?
            .map_err(|e| {
                HarnessError::ExecutionFailed(format!("Failed to execute opencode: {e}"))
            })?;
        let latency_ms = start.elapsed().as_millis() as u64;

        // 5. Process the results
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success() {
            tracing::warn!(
                exit_code = output.status.code().unwrap_or(-1),
                stderr = %stderr.trim(),
                "opencode process exited with non-zero status"
            );
        }

        // Parse JSON output
        let (response_text, tokens_used) = self.parse_json_output(&stdout);

        // Determine if the skill was triggered
        let triggered = output.status.success() && !response_text.is_empty();

        Ok(ExecutionResult {
            triggered,
            output: response_text,
            tokens_used,
            latency_ms,
            trace: None,
            invoked_skills: Vec::new(),
        })
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        Ok(vec![
            "ollama-cloud/gemma3:4b".to_string(),
            "ollama-cloud/gemma3:27b".to_string(),
            "ollama-cloud/qwen3.5:397b".to_string(),
            "ollama-cloud/deepseek-v3.2".to_string(),
            "ollama-cloud/devstral-2:123b".to_string(),
            "ollama-cloud/mistral-large-3:675b".to_string(),
        ])
    }
}
