//! opencode harness adapter

use async_trait::async_trait;
use pruf_core::Skill;

use crate::HarnessType;
use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::process;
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

        // 3. Build the opencode command: `opencode run --format json`
        let working_dir = self
            .config
            .working_dir
            .clone()
            .unwrap_or_else(|| tmp_dir.path().to_path_buf());

        let mut cmd = tokio::process::Command::new(self.binary_path());
        // No permission bypass: anything that would need approval is refused.
        cmd.arg("run")
            .arg("--format")
            .arg("json")
            .current_dir(&working_dir);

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

        // Set environment variables
        for (key, value) in &self.config.env {
            cmd.env(key, value);
        }

        // 4. Run it, bounded by the timeout; a failed run is an error.
        let run = process::run_checked(cmd, self.config.timeout, "opencode").await?;
        let latency_ms = run.latency_ms;
        let stdout = run.stdout;

        // Parse JSON output
        let (response_text, tokens_used) = self.parse_json_output(&stdout);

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
            "ollama-cloud/gemma3:4b".to_string(),
            "ollama-cloud/gemma3:27b".to_string(),
            "ollama-cloud/qwen3.5:397b".to_string(),
            "ollama-cloud/deepseek-v3.2".to_string(),
            "ollama-cloud/devstral-2:123b".to_string(),
            "ollama-cloud/mistral-large-3:675b".to_string(),
        ])
    }
}
