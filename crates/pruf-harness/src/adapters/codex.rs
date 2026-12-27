//! Codex CLI harness adapter

use async_trait::async_trait;
use pruf_core::Skill;

use crate::HarnessType;
use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::process;
use crate::traits::{ExecutionResult, Harness};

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
                if let Some(text) = v.get("message").and_then(|m| m.as_str()) {
                    response_parts.push(text.to_string());
                } else if let Some(text) = v.get("content").and_then(|c| c.as_str()) {
                    response_parts.push(text.to_string());
                } else if let Some(text) = v.get("response").and_then(|r| r.as_str()) {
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
        let run = process::run_checked(cmd, self.config.timeout, "codex").await?;
        let latency_ms = run.latency_ms;
        let stdout = run.stdout;

        let response_text = Self::parse_response(&stdout);
        let tokens_used = Self::parse_tokens(&stdout);

        // Determine if the skill was triggered by checking if there is
        // meaningful output and the process succeeded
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
            "gpt-4o".to_string(),
            "gpt-4o-mini".to_string(),
            "o1".to_string(),
            "o1-mini".to_string(),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::CodexHarness;

    #[test]
    fn reads_total_tokens_from_usage() {
        let line = r#"{"usage":{"total_tokens":42}}"#;
        assert_eq!(CodexHarness::parse_tokens(line), 42);
    }

    #[test]
    fn takes_the_first_valid_total_across_lines() {
        let output = r#"starting up
{"message":"ready"}
{"usage":{"total_tokens":"unknown"}}
{"usage":{"total_tokens":17}}
{"usage":{"total_tokens":29}}"#;
        assert_eq!(CodexHarness::parse_tokens(output), 17);
    }

    #[test]
    fn a_zero_total_is_a_valid_count() {
        let output = r#"{"usage":{"total_tokens":0}}
{"usage":{"total_tokens":7}}"#;
        assert_eq!(CodexHarness::parse_tokens(output), 0);
    }

    #[test]
    fn returns_zero_without_a_numeric_total() {
        for output in [
            "plain text",
            r#"{"usage":{}}"#,
            r#"{"usage":{"total_tokens":"42"}}"#,
        ] {
            assert_eq!(CodexHarness::parse_tokens(output), 0, "{output}");
        }
    }

    #[test]
    fn extracts_each_response_field() {
        for line in [
            r#"{"message":"hello"}"#,
            r#"{"content":"hello"}"#,
            r#"{"response":"hello"}"#,
        ] {
            assert_eq!(CodexHarness::parse_response(line), "hello", "{line}");
        }
    }

    #[test]
    fn joins_response_lines_in_order_and_skips_unrelated_output() {
        let output = r#"{"message":"first"}
diagnostic text
{"usage":{"total_tokens":12}}
{"content":"second"}
{"response":"third"}"#;
        assert_eq!(CodexHarness::parse_response(output), "first\nsecond\nthird");
    }

    #[test]
    fn trims_plain_text_without_losing_internal_whitespace() {
        let output = "  first line\n  second line \n";
        assert_eq!(
            CodexHarness::parse_response(output),
            "first line\n  second line"
        );
    }
}
