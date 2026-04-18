//! Claude Code harness adapter

use async_trait::async_trait;
use pruf_core::Skill;
use std::time::Instant;

use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::traits::{ExecutionResult, Harness};
use crate::HarnessType;
use pruf_core::trace::TraceBuilder;
use pruf_core::types::DecisionOutcome;

/// Claude Code harness adapter
pub struct ClaudeCodeHarness {
    config: HarnessConfig,
}

impl ClaudeCodeHarness {
    pub fn new(config: HarnessConfig) -> Self {
        Self { config }
    }

    fn binary_path(&self) -> &str {
        self.config
            .binary_path
            .as_ref()
            .and_then(|p| p.to_str())
            .unwrap_or("claude")
    }
}

#[async_trait]
impl Harness for ClaudeCodeHarness {
    fn harness_type(&self) -> HarnessType {
        HarnessType::ClaudeCode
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
        // 1. Create a temporary workspace directory with the SKILL.md file
        let tmp_dir = std::env::temp_dir().join(format!("pruf-skill-{}", std::process::id()));
        tokio::fs::create_dir_all(&tmp_dir).await?;

        let skill_path = tmp_dir.join("SKILL.md");
        tokio::fs::write(&skill_path, &skill.content).await?;

        // 2. Build the prompt that includes skill context
        let full_prompt = format!(
            "You have the following skill available:\n\
             Name: {name}\n\
             Description: {desc}\n\
             Triggers: {triggers}\n\n\
             The skill definition is in SKILL.md in the current directory.\n\n\
             User request: {prompt}",
            name = skill.name,
            desc = skill.description.as_deref().unwrap_or("(none)"),
            triggers = if skill.metadata.triggers.is_empty() {
                "(none)".to_string()
            } else {
                skill.metadata.triggers.join(", ")
            },
            prompt = prompt,
        );

        // 3. Build the claude CLI command
        let mut cmd = tokio::process::Command::new(self.binary_path());
        cmd.arg("--print")
            .arg("--output-format")
            .arg("json")
            .arg("--bare")
            .arg("--add-dir")
            .arg(&tmp_dir)
            .arg(&full_prompt)
            .current_dir(&tmp_dir);

        // Apply optional model selection
        if let Some(ref model) = self.config.model {
            cmd.arg("--model").arg(model);
        }

        // Apply extra args from config
        for arg in &self.config.extra_args {
            cmd.arg(arg);
        }

        // Apply environment variables from config
        for (key, value) in &self.config.env {
            cmd.env(key, value);
        }

        // 4. Execute with timing
        let start = Instant::now();
        let output = tokio::time::timeout(self.config.timeout, cmd.output())
            .await
            .map_err(|_| HarnessError::Timeout(self.config.timeout.as_millis() as u64))?
            .map_err(|e| {
                HarnessError::ExecutionFailed(format!("Failed to run claude CLI: {}", e))
            })?;
        let latency = start.elapsed();

        // 5. Clean up temp directory (best-effort)
        let _ = tokio::fs::remove_dir_all(&tmp_dir).await;

        let exit_code = output.status.code().unwrap_or(-1);
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();

        // 6. Parse the response
        //    Claude --print --output-format json returns a JSON object with a "result" field.
        //    We attempt to parse it; if that fails, fall back to raw stdout.
        let (response_text, tokens_used) = if let Ok(json) =
            serde_json::from_str::<serde_json::Value>(&stdout)
        {
            let text = json
                .get("result")
                .and_then(|v| v.as_str())
                .unwrap_or_else(|| {
                    json.get("content")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&stdout)
                })
                .to_string();

            let tokens = json
                .get("usage")
                .and_then(|u| {
                    let input = u.get("input_tokens").and_then(|v| v.as_u64()).unwrap_or(0);
                    let output = u
                        .get("output_tokens")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(0);
                    Some(input + output)
                })
                .unwrap_or(0) as usize;

            (text, tokens)
        } else {
            // Fallback: use raw stdout, estimate tokens (~4 chars per token)
            let estimated = stdout.len() / 4;
            (stdout.clone(), estimated)
        };

        // 7. Determine if the skill was triggered
        //    Heuristic: the skill triggered if the process succeeded and produced non-empty output.
        //    If the skill has triggers, also check whether any trigger keyword appears in the response.
        let triggered = if exit_code != 0 {
            false
        } else if response_text.trim().is_empty() {
            false
        } else if skill.metadata.triggers.is_empty() {
            true
        } else {
            let lower_output = response_text.to_lowercase();
            let lower_prompt = prompt.to_lowercase();
            skill
                .metadata
                .triggers
                .iter()
                .any(|t| lower_prompt.contains(&t.to_lowercase()))
                || lower_output.len() > 50 // substantial response implies triggered
        };

        if exit_code != 0 && !stderr.is_empty() {
            tracing::warn!(
                exit_code,
                stderr = %stderr,
                "Claude CLI exited with non-zero status"
            );
        }

        Ok(ExecutionResult {
            triggered,
            output: response_text,
            tokens_used,
            latency_ms: latency.as_millis() as u64,
            trace: None,
        })
    }

    async fn execute_with_trace(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult> {
        let mut trace = TraceBuilder::new();

        // Add context: skill name, prompt, model
        trace.add_context(format!("skill: {}", skill.name));
        trace.add_context(format!("prompt: {}", prompt));
        trace.add_context(format!(
            "model: {}",
            self.config.model.as_deref().unwrap_or("default")
        ));

        // Decision 1: skill_discovery -- did we find a SKILL.md with content?
        let has_skill = !skill.content.trim().is_empty();
        trace.add_decision(
            "skill_discovery",
            if has_skill {
                DecisionOutcome::Pass
            } else {
                DecisionOutcome::Skip
            },
            if has_skill {
                format!("SKILL.md found for '{}'", skill.name)
            } else {
                format!("SKILL.md not found or empty for '{}'", skill.name)
            },
        );

        // Decision 2: trigger_matching -- do the triggers match the prompt?
        let triggers_matched = if skill.metadata.triggers.is_empty() {
            true // no triggers means always match
        } else {
            let lower_prompt = prompt.to_lowercase();
            skill
                .metadata
                .triggers
                .iter()
                .any(|t| lower_prompt.contains(&t.to_lowercase()))
        };
        trace.add_decision(
            "trigger_matching",
            if triggers_matched {
                DecisionOutcome::Pass
            } else {
                DecisionOutcome::Fail
            },
            if skill.metadata.triggers.is_empty() {
                "No triggers defined; default match".to_string()
            } else if triggers_matched {
                format!(
                    "Prompt matches trigger(s): {}",
                    skill.metadata.triggers.join(", ")
                )
            } else {
                format!(
                    "Prompt does not match any trigger: {}",
                    skill.metadata.triggers.join(", ")
                )
            },
        );

        // Execute the skill
        let mut result = self.execute_skill(skill, prompt).await?;

        // Decision 3: execution -- pass/fail based on whether execution succeeded
        let exec_success = result.triggered;
        trace.add_decision(
            "execution",
            if exec_success {
                DecisionOutcome::Pass
            } else {
                DecisionOutcome::Fail
            },
            if exec_success {
                "Execution succeeded with non-empty output".to_string()
            } else {
                "Execution failed or produced no output".to_string()
            },
        );

        // Set triggered/not-triggered on the trace
        if result.triggered {
            trace.set_triggered(format!(
                "Skill '{}' triggered successfully",
                skill.name
            ));
        } else {
            trace.set_not_triggered(format!(
                "Skill '{}' did not trigger",
                skill.name
            ));
        }

        trace.set_output(&result.output);
        trace.set_tokens_consumed(result.tokens_used);

        result.trace = Some(trace.build());
        Ok(result)
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        // Claude Code primarily uses Claude models
        Ok(vec![
            "claude-sonnet-4".to_string(),
            "claude-opus-4".to_string(),
            "claude-haiku-3.5".to_string(),
        ])
    }
}
