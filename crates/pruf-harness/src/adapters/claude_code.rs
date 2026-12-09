//! Claude Code harness adapter
//!
//! Measures whether Claude Code really invokes a skill: the skill is installed
//! into a throwaway project's `.claude/skills/`, Claude Code runs the prompt
//! with only the `Skill` tool available (so nothing can touch your machine),
//! and the `stream-json` output tells us whether the skill was loaded and
//! whether Claude chose it.

use async_trait::async_trait;
use pruf_core::Skill;
use std::process::Stdio;
use std::time::Instant;

use crate::HarnessType;
use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::traits::{ExecutionResult, Harness};
use pruf_core::trace::TraceBuilder;
use pruf_core::types::DecisionOutcome;

/// Environment variable overriding the `claude` binary (used by tests).
pub const BINARY_ENV: &str = "PRUF_CLAUDE_BIN";

/// Claude Code harness adapter
pub struct ClaudeCodeHarness {
    config: HarnessConfig,
}

/// What a Claude Code run revealed about the skill.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct StreamOutcome {
    /// Whether Claude Code loaded the skill at startup (`None` if unknown).
    pub loaded: Option<bool>,
    /// Skills Claude invoked, in order.
    pub invoked: Vec<String>,
    /// Final response text.
    pub text: String,
    pub tokens: usize,
    pub is_error: bool,
}

impl StreamOutcome {
    pub fn fired(&self, skill_name: &str) -> bool {
        self.invoked.iter().any(|s| same_skill(s, skill_name))
    }
}

/// Plugin skills are namespaced (`plugin:skill`).
fn same_skill(invoked: &str, name: &str) -> bool {
    invoked == name || invoked.rsplit(':').next() == Some(name)
}

/// Parse `claude -p --output-format stream-json --verbose` output.
pub fn parse_stream(stdout: &str, skill_name: &str) -> StreamOutcome {
    let mut out = StreamOutcome::default();
    for line in stdout.lines() {
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        match event["type"].as_str() {
            Some("system") if event["subtype"] == "init" => {
                if let Some(skills) = event["skills"].as_array() {
                    out.loaded = Some(
                        skills
                            .iter()
                            .filter_map(|s| s.as_str())
                            .any(|s| same_skill(s, skill_name)),
                    );
                }
            }
            Some("assistant") => {
                for block in event["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] == "tool_use"
                        && block["name"] == "Skill"
                        && let Some(s) = block["input"]["skill"].as_str()
                    {
                        out.invoked.push(s.to_string());
                    }
                }
            }
            Some("result") => {
                out.text = event["result"].as_str().unwrap_or_default().to_string();
                out.is_error = event["is_error"].as_bool().unwrap_or(false);
                let usage = &event["usage"];
                out.tokens = ["input_tokens", "output_tokens"]
                    .iter()
                    .map(|k| usage[*k].as_u64().unwrap_or(0) as usize)
                    .sum();
            }
            _ => {}
        }
    }
    out
}

/// Rebuild a SKILL.md Claude Code will load (the parsed body has no frontmatter).
fn skill_file(skill: &Skill) -> String {
    let description = skill
        .description
        .as_deref()
        .unwrap_or_default()
        .replace('\n', " ");
    format!(
        "---\nname: {}\ndescription: {}\n---\n\n{}\n",
        skill.name,
        serde_json::to_string(&description).unwrap_or_default(),
        skill.content
    )
}

/// A directory name Claude Code accepts for the skill.
fn skill_dir_name(name: &str) -> String {
    let s: String = name
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let s = s.trim_matches('-').to_string();
    if s.is_empty() { "skill".into() } else { s }
}

impl ClaudeCodeHarness {
    pub fn new(config: HarnessConfig) -> Self {
        Self { config }
    }

    /// The binary to run. Relative paths are made absolute because the agent
    /// runs from inside a scratch directory.
    fn binary_path(&self) -> String {
        let configured = self
            .config
            .binary_path
            .clone()
            .or_else(|| std::env::var_os(BINARY_ENV).map(Into::into));
        match configured {
            Some(p) if p.components().count() > 1 && p.is_relative() => std::path::absolute(&p)
                .unwrap_or(p)
                .to_string_lossy()
                .into_owned(),
            Some(p) => p.to_string_lossy().into_owned(),
            None => "claude".to_string(),
        }
    }

    async fn run(&self, skill: &Skill, prompt: &str) -> Result<(StreamOutcome, u64)> {
        let workspace = tempfile::tempdir()?;
        for s in std::iter::once(skill).chain(&self.config.competitors) {
            let dir = workspace
                .path()
                .join(".claude/skills")
                .join(skill_dir_name(&s.name));
            tokio::fs::create_dir_all(&dir).await?;
            tokio::fs::write(dir.join("SKILL.md"), skill_file(s)).await?;
        }

        let mut cmd = tokio::process::Command::new(self.binary_path());
        cmd.args([
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--setting-sources",
            "project",
            "--tools",
            "Skill",
            "--no-session-persistence",
        ])
        .current_dir(workspace.path())
        .stdin(Stdio::null())
        .kill_on_drop(true);
        if let Some(ref model) = self.config.model {
            cmd.arg("--model").arg(model);
        }
        cmd.args(&self.config.extra_args);
        cmd.envs(&self.config.env);
        cmd.arg(prompt);

        let start = Instant::now();
        let output = tokio::time::timeout(self.config.timeout, cmd.output())
            .await
            .map_err(|_| HarnessError::Timeout(self.config.timeout.as_millis() as u64))?
            .map_err(|e| HarnessError::ExecutionFailed(format!("Failed to run claude CLI: {e}")))?;
        let latency = start.elapsed().as_millis() as u64;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let outcome = parse_stream(&stdout, &skill.name);
        if !output.status.success() && outcome.text.is_empty() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(HarnessError::ExecutionFailed(format!(
                "claude exited with {}: {}",
                output.status,
                stderr.lines().last().unwrap_or("no output")
            )));
        }
        Ok((outcome, latency))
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
            .stdin(Stdio::null())
            .output()
            .await
            .is_ok_and(|o| o.status.success())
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
        let (outcome, latency_ms) = self.run(skill, prompt).await?;
        Ok(ExecutionResult {
            triggered: outcome.fired(&skill.name),
            output: outcome.text,
            tokens_used: outcome.tokens,
            latency_ms,
            trace: None,
            invoked_skills: outcome.invoked,
        })
    }

    async fn execute_with_trace(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult> {
        let mut trace = TraceBuilder::new();
        trace.add_context(format!("skill: {}", skill.name));
        trace.add_context(format!("prompt: {prompt}"));
        trace.add_context(format!(
            "model: {}",
            self.config.model.as_deref().unwrap_or("default")
        ));

        let (outcome, latency_ms) = self.run(skill, prompt).await?;
        let fired = outcome.fired(&skill.name);

        trace.add_decision(
            "skill_loaded",
            match outcome.loaded {
                Some(true) => DecisionOutcome::Pass,
                Some(false) => DecisionOutcome::Fail,
                None => DecisionOutcome::Skip,
            },
            match outcome.loaded {
                Some(true) => format!("Claude Code loaded '{}' at startup", skill.name),
                Some(false) => format!(
                    "Claude Code did not load '{}': check its frontmatter with `pruf check`",
                    skill.name
                ),
                None => "Claude Code did not report which skills it loaded".to_string(),
            },
        );

        let others: Vec<&String> = outcome
            .invoked
            .iter()
            .filter(|s| !same_skill(s, &skill.name))
            .collect();
        trace.add_decision(
            "skill_chosen",
            if fired {
                DecisionOutcome::Pass
            } else {
                DecisionOutcome::Fail
            },
            if fired {
                format!("Claude invoked '{}' for this prompt", skill.name)
            } else if !others.is_empty() {
                format!(
                    "Claude invoked another skill instead: {}",
                    others
                        .iter()
                        .map(|s| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            } else {
                "Claude answered without invoking any skill".to_string()
            },
        );

        if fired {
            trace.set_triggered(format!("Claude invoked '{}'", skill.name));
        } else {
            trace.set_not_triggered(format!("Claude did not invoke '{}'", skill.name));
        }
        for other in others {
            trace.add_downstream_skill(other.clone());
        }
        trace.set_output(&outcome.text);
        trace.set_tokens_consumed(outcome.tokens);

        Ok(ExecutionResult {
            triggered: fired,
            output: outcome.text,
            tokens_used: outcome.tokens,
            latency_ms,
            trace: Some(trace.build()),
            invoked_skills: outcome.invoked,
        })
    }

    async fn list_models(&self) -> Result<Vec<String>> {
        // Claude Code accepts model aliases that track the latest versions.
        Ok(vec!["sonnet".into(), "opus".into(), "haiku".into()])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &str = r#"{"type":"system","subtype":"init","tools":["Skill"],"skills":["code-review","debug"]}
{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Skill","input":{"skill":"code-review"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","content":"Launching skill: code-review"}]}}
{"type":"assistant","message":{"content":[{"type":"text","text":"Reviewing."}]}}
{"type":"result","subtype":"success","is_error":false,"result":"Reviewing.","usage":{"input_tokens":10,"output_tokens":5}}"#;

    #[test]
    fn detects_skill_invocation() {
        let o = parse_stream(STREAM, "code-review");
        assert_eq!(o.loaded, Some(true));
        assert!(o.fired("code-review"));
        assert_eq!(o.text, "Reviewing.");
        assert_eq!(o.tokens, 15);
    }

    #[test]
    fn other_skill_is_not_a_fire() {
        let o = parse_stream(STREAM, "debug");
        assert_eq!(o.loaded, Some(true));
        assert!(!o.fired("debug"));
    }

    #[test]
    fn unloaded_skill_reported() {
        let o = parse_stream(STREAM, "missing");
        assert_eq!(o.loaded, Some(false));
    }

    #[test]
    fn plugin_namespaced_skill_matches() {
        assert!(same_skill("my-plugin:code-review", "code-review"));
        assert!(!same_skill("code-review-2", "code-review"));
    }

    #[test]
    fn skill_file_round_trips_through_parser() {
        let skill =
            pruf_core::parse_skill("---\nname: x\ndescription: \"Quote: yes\"\n---\n# X\nBody\n")
                .unwrap();
        let again = pruf_core::parse_skill(&skill_file(&skill)).unwrap();
        assert_eq!(again.name, "x");
        assert_eq!(again.description.as_deref(), Some("Quote: yes"));
    }
}
