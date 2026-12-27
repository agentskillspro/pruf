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

fn step_tokens(tokens: &serde_json::Value) -> Option<u64> {
    if let Some(total) = tokens["total"].as_u64() {
        return Some(total);
    }

    // Newer OpenCode events contain only the components of TokenUsage.total:
    // https://github.com/anomalyco/opencode/blob/39d1e45910ff4208600bcd1ccac39a104b0ee893/packages/schema/src/token-usage.ts#L6-L18
    let cache = &tokens["cache"];
    Some(
        tokens["input"]
            .as_u64()?
            .saturating_add(tokens["output"].as_u64()?)
            .saturating_add(tokens["reasoning"].as_u64()?)
            .saturating_add(cache["read"].as_u64()?)
            .saturating_add(cache["write"].as_u64()?),
    )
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
        let mut tokens: Option<u64> = None;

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
                        // Each finish-step reports that step's usage, not a running total.
                        // https://github.com/anomalyco/opencode/blob/98325dcdc6a566de6b7ab42cc87af544bed3658d/packages/opencode/src/session/processor.ts#L267-L285
                        if let Some(count) = step_tokens(&v["part"]["tokens"]) {
                            tokens = Some(tokens.unwrap_or(0).saturating_add(count));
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

        let tokens = match tokens {
            Some(count) => usize::try_from(count).unwrap_or(usize::MAX),
            None => text.len() / 4,
        };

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

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(stream: &str) -> (String, usize) {
        OpencodeHarness::new(HarnessConfig::default()).parse_json_output(stream)
    }

    #[test]
    fn joins_text_and_skips_noise() {
        let stream = r#"{"type":"text","part":{"text":"Hello "}}

not JSON
{"type":"step_start"}
{"type":"text","part":{"text":"world"}}
{"type":"step_finish","part":{"tokens":{"total":17}}}"#;
        assert_eq!(parse(stream), ("Hello world".into(), 17));
    }

    #[test]
    fn sums_step_totals() {
        let stream = r#"{"type":"step_finish","part":{"tokens":{"total":12}}}
{"type":"step_finish","part":{"tokens":{"total":7}}}"#;
        assert_eq!(parse(stream).1, 19);
    }

    #[test]
    fn counts_components_when_total_is_missing() {
        let stream = r#"{"type":"text","part":{"text":"done"}}
{"type":"step_finish","part":{"tokens":{"input":3,"output":5,"reasoning":7,"cache":{"read":11,"write":13}}}}"#;
        assert_eq!(parse(stream).1, 39);
    }

    #[test]
    fn explicit_zero_takes_precedence_over_components_and_estimate() {
        let stream = r#"{"type":"text","part":{"text":"done"}}
{"type":"step_finish","part":{"tokens":{"total":0,"input":1,"output":2,"reasoning":0,"cache":{"read":0,"write":0}}}}"#;
        assert_eq!(parse(stream).1, 0);
    }

    #[test]
    fn estimates_from_text_bytes_without_usage() {
        let stream = r#"{"type":"text","part":{"text":"مرحبا"}}"#;
        assert_eq!(parse(stream), ("مرحبا".into(), 2));
    }

    #[test]
    fn incomplete_usage_does_not_replace_an_estimate() {
        let stream = r#"{"type":"text","part":{"text":"done"}}
{"type":"step_finish","part":{"tokens":{"input":3,"output":5}}}"#;
        assert_eq!(parse(stream).1, 1);
    }

    #[test]
    fn falls_back_to_trimmed_output_without_text_events() {
        assert_eq!(parse("  raw output\n"), ("raw output".into(), 2));
    }
}
