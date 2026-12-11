//! Claude Code harness adapter
//!
//! Measures whether Claude Code really invokes a skill: the skill is installed
//! into a throwaway project's `.claude/skills/`, Claude Code runs the prompt
//! with only the `Skill` tool and no MCP servers (so nothing can touch your
//! machine), and the `stream-json` output tells us whether the skill was
//! loaded and whether Claude invoked it successfully.

use async_trait::async_trait;
use pruf_core::Skill;
use std::time::Instant;

use crate::HarnessType;
use crate::config::HarnessConfig;
use crate::error::{HarnessError, Result};
use crate::traits::{ExecutionResult, FailedInvocation, Harness};
use crate::{install, process};
use pruf_core::trace::TraceBuilder;
use pruf_core::types::DecisionOutcome;

/// Environment variable overriding the `claude` binary (used by tests).
pub const BINARY_ENV: &str = "PRUF_CLAUDE_BIN";

/// Flags that confine the run: project settings only (the scratch project
/// has none), only the `Skill` tool, and no MCP servers, not even ones the
/// user configured.
pub const ISOLATION_ARGS: &[&str] = &[
    "--setting-sources",
    "project",
    "--strict-mcp-config",
    "--tools",
    "Skill",
    "--no-session-persistence",
];

/// Claude Code harness adapter
pub struct ClaudeCodeHarness {
    config: HarnessConfig,
}

/// What a Claude Code run revealed about the skill.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct StreamOutcome {
    /// Whether Claude Code loaded the skill at startup (`None` if unknown).
    pub loaded: Option<bool>,
    /// Skills Claude invoked successfully, in order.
    pub invoked: Vec<String>,
    /// Skill calls whose tool result was an error, or that never got one.
    pub failed: Vec<FailedInvocation>,
    /// Final response text.
    pub text: String,
    pub tokens: usize,
    /// Whether the run ended with a `result` event.
    pub finished: bool,
    pub is_error: bool,
    /// The `result` event's subtype (`success`, `error_during_execution`, ...).
    pub subtype: String,
    /// Non-empty lines that weren't JSON.
    pub unparsed_lines: usize,
}

impl StreamOutcome {
    pub fn fired(&self, skill_name: &str) -> bool {
        self.invoked.iter().any(|s| same_skill(s, skill_name))
    }

    /// Why this run can't be trusted as an observation, if it can't.
    pub fn error(&self) -> Option<String> {
        if !self.finished {
            let junk = match self.unparsed_lines {
                0 => String::new(),
                n => format!(" ({n} lines of unexpected output)"),
            };
            return Some(format!(
                "claude ended without a result{junk}; is this a supported Claude Code version?"
            ));
        }
        if self.is_error || (!self.subtype.is_empty() && self.subtype != "success") {
            let detail = match self.text.trim() {
                "" => self.subtype.as_str(),
                text => text,
            };
            return Some(format!("claude reported an error: {detail}"));
        }
        None
    }
}

/// Plugin skills are namespaced (`plugin:skill`).
fn same_skill(invoked: &str, name: &str) -> bool {
    invoked == name || invoked.rsplit(':').next() == Some(name)
}

/// The text of a `tool_result` block (a string or a list of text blocks).
fn tool_result_text(block: &serde_json::Value) -> String {
    match &block["content"] {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Parse `claude -p --output-format stream-json --verbose` output.
///
/// A `Skill` call only counts as an invocation once its `tool_result` comes
/// back without an error; denied or failed calls go to `failed`.
pub fn parse_stream(stdout: &str, skill_name: &str) -> StreamOutcome {
    let mut out = StreamOutcome::default();
    // (tool_use id, skill) for calls still waiting on their result.
    let mut pending: Vec<(String, String)> = Vec::new();
    for line in stdout.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(event) = serde_json::from_str::<serde_json::Value>(line) else {
            out.unparsed_lines += 1;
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
                        let id = block["id"].as_str().unwrap_or_default().to_string();
                        pending.push((id, s.to_string()));
                    }
                }
            }
            Some("user") => {
                for block in event["message"]["content"].as_array().into_iter().flatten() {
                    if block["type"] != "tool_result" {
                        continue;
                    }
                    let id = block["tool_use_id"].as_str().unwrap_or_default();
                    let Some(i) = pending.iter().position(|(p, _)| p == id) else {
                        continue;
                    };
                    let (_, skill) = pending.remove(i);
                    if block["is_error"].as_bool().unwrap_or(false) {
                        out.failed.push(FailedInvocation {
                            skill,
                            error: tool_result_text(block),
                        });
                    } else {
                        out.invoked.push(skill);
                    }
                }
            }
            Some("result") => {
                out.finished = true;
                out.text = event["result"].as_str().unwrap_or_default().to_string();
                out.is_error = event["is_error"].as_bool().unwrap_or(false);
                out.subtype = event["subtype"].as_str().unwrap_or_default().to_string();
                let usage = &event["usage"];
                out.tokens = ["input_tokens", "output_tokens"]
                    .iter()
                    .map(|k| usage[*k].as_u64().unwrap_or(0) as usize)
                    .sum();
            }
            _ => {}
        }
    }
    out.failed
        .extend(pending.into_iter().map(|(_, skill)| FailedInvocation {
            skill,
            error: "the Skill tool never returned a result".into(),
        }));
    out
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

    /// Run the prompt. Returns the outcome, the name Claude Code knows the
    /// skill by, and the latency.
    async fn run(&self, skill: &Skill, prompt: &str) -> Result<(StreamOutcome, String, u64)> {
        let workspace = tempfile::tempdir()?;
        let name = install::install_all(
            &workspace.path().join(".claude/skills"),
            skill,
            &self.config.competitors,
        )?;

        let mut cmd = tokio::process::Command::new(self.binary_path());
        cmd.args(["-p", "--output-format", "stream-json", "--verbose"])
            .args(ISOLATION_ARGS)
            .current_dir(workspace.path());
        if let Some(ref model) = self.config.model {
            cmd.arg("--model").arg(model);
        }
        cmd.args(&self.config.extra_args);
        cmd.envs(&self.config.env);
        // `--` so a prompt starting with `-` isn't read as a flag.
        cmd.arg("--").arg(prompt);

        let start = Instant::now();
        let output = process::run(cmd, self.config.timeout, "claude").await?;
        let latency = start.elapsed().as_millis() as u64;

        let outcome = parse_stream(&String::from_utf8_lossy(&output.stdout), &name);
        if !output.status.success() {
            return Err(match outcome.error() {
                Some(e) if outcome.finished => {
                    HarnessError::ExecutionFailed(format!("{e} (exit {})", output.status))
                }
                _ => process::exit_error("claude", &output),
            });
        }
        if let Some(e) = outcome.error() {
            return Err(HarnessError::ExecutionFailed(e));
        }
        Ok((outcome, name, latency))
    }
}

#[async_trait]
impl Harness for ClaudeCodeHarness {
    fn harness_type(&self) -> HarnessType {
        HarnessType::ClaudeCode
    }

    async fn is_available(&self) -> bool {
        self.version().await.is_ok()
    }

    async fn version(&self) -> Result<String> {
        process::probe_version(&self.binary_path()).await
    }

    async fn execute_skill(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult> {
        let (outcome, name, latency_ms) = self.run(skill, prompt).await?;
        Ok(ExecutionResult {
            triggered: outcome.fired(&name),
            output: outcome.text,
            tokens_used: outcome.tokens,
            latency_ms,
            trace: None,
            invoked_skills: outcome.invoked,
            failed_invocations: outcome.failed,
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

        let (outcome, name, latency_ms) = self.run(skill, prompt).await?;
        let fired = outcome.fired(&name);
        let failed = outcome.failed.iter().find(|f| same_skill(&f.skill, &name));

        trace.add_decision(
            "skill_loaded",
            match outcome.loaded {
                Some(true) => DecisionOutcome::Pass,
                Some(false) => DecisionOutcome::Fail,
                None => DecisionOutcome::Skip,
            },
            match outcome.loaded {
                Some(true) => format!("Claude Code loaded '{name}' at startup"),
                Some(false) => format!(
                    "Claude Code did not load '{name}': check its frontmatter with `pruf check`"
                ),
                None => "Claude Code did not report which skills it loaded".to_string(),
            },
        );

        let others: Vec<&String> = outcome
            .invoked
            .iter()
            .filter(|s| !same_skill(s, &name))
            .collect();
        trace.add_decision(
            "skill_chosen",
            if fired {
                DecisionOutcome::Pass
            } else {
                DecisionOutcome::Fail
            },
            if fired {
                format!("Claude invoked '{name}' for this prompt")
            } else if let Some(f) = failed {
                format!(
                    "Claude tried to invoke '{name}' but the Skill tool failed: {}",
                    f.error
                )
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
            trace.set_triggered(format!("Claude invoked '{name}'"));
        } else {
            trace.set_not_triggered(format!("Claude did not invoke '{name}'"));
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
            failed_invocations: outcome.failed,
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
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Skill","input":{"skill":"code-review"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","content":"Launching skill: code-review"}]}}
{"type":"assistant","message":{"content":[{"type":"text","text":"Reviewing."}]}}
{"type":"result","subtype":"success","is_error":false,"result":"Reviewing.","usage":{"input_tokens":10,"output_tokens":5}}"#;

    #[test]
    fn detects_skill_invocation() {
        let o = parse_stream(STREAM, "code-review");
        assert_eq!(o.loaded, Some(true));
        assert!(o.fired("code-review"));
        assert_eq!(o.text, "Reviewing.");
        assert_eq!(o.tokens, 15);
        assert_eq!(o.error(), None);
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
    fn failed_tool_result_is_not_a_fire() {
        let stream = r#"{"type":"system","subtype":"init","skills":["code-review"]}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Skill","input":{"skill":"code-review"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"toolu_1","is_error":true,"content":[{"type":"text","text":"Permission to use Skill has been denied."}]}]}}
{"type":"result","subtype":"success","is_error":false,"result":"I can't.","usage":{}}"#;
        let o = parse_stream(stream, "code-review");
        assert!(!o.fired("code-review"));
        assert_eq!(o.failed.len(), 1);
        assert!(o.failed[0].error.contains("denied"));
        assert_eq!(
            o.error(),
            None,
            "a denied call is an observation, not a run error"
        );
    }

    #[test]
    fn tool_use_without_result_is_not_a_fire() {
        let stream = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Skill","input":{"skill":"code-review"}}]}}
{"type":"result","subtype":"success","is_error":false,"result":"","usage":{}}"#;
        let o = parse_stream(stream, "code-review");
        assert!(!o.fired("code-review"));
        assert_eq!(o.failed[0].skill, "code-review");
    }

    #[test]
    fn error_result_is_a_run_error() {
        let stream = r#"{"type":"result","subtype":"success","is_error":true,"result":"Invalid API key · Please run /login","usage":{}}"#;
        let e = parse_stream(stream, "x").error().unwrap();
        assert!(e.contains("Invalid API key"), "{e}");

        let stream =
            r#"{"type":"result","subtype":"error_during_execution","is_error":false,"usage":{}}"#;
        let e = parse_stream(stream, "x").error().unwrap();
        assert!(e.contains("error_during_execution"), "{e}");
    }

    #[test]
    fn missing_result_is_a_run_error() {
        let o = parse_stream(
            "not json\n{\"type\":\"system\",\"subtype\":\"init\"}\n",
            "x",
        );
        assert_eq!(o.unparsed_lines, 1);
        let e = o.error().unwrap();
        assert!(e.contains("without a result"), "{e}");
        assert!(parse_stream("", "x").error().is_some());
    }
}

#[cfg(all(test, unix))]
mod run_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    /// The fake `claude` the CLI's integration tests use.
    fn fake_claude() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../pruf-cli/tests/fake-agent/claude")
    }

    fn skill(dir: &Path, name: &str) -> Skill {
        let d = dir.join(name);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("SKILL.md");
        std::fs::write(
            &p,
            format!("---\nname: {name}\ndescription: Review code changes\n---\n\nBody.\n"),
        )
        .unwrap();
        pruf_core::load_skill(&p).unwrap()
    }

    fn harness(env: &[(&str, &str)]) -> ClaudeCodeHarness {
        let mut config = HarnessConfig::with_binary(fake_claude());
        for (k, v) in env {
            config = config.env(*k, *v);
        }
        ClaudeCodeHarness::new(config)
    }

    #[tokio::test]
    async fn fires_through_the_fake_agent() {
        let dir = tempfile::tempdir().unwrap();
        let s = skill(dir.path(), "code-review");
        let r = harness(&[])
            .execute_skill(&s, "review my PR")
            .await
            .unwrap();
        assert!(r.triggered);
        assert_eq!(r.invoked_skills, ["code-review"]);
    }

    #[tokio::test]
    async fn denied_invocation_is_reported_not_counted() {
        let dir = tempfile::tempdir().unwrap();
        let s = skill(dir.path(), "code-review");
        let r = harness(&[("FAKE_CLAUDE_MODE", "deny")])
            .execute_with_trace(&s, "review my PR")
            .await
            .unwrap();
        assert!(!r.triggered);
        assert_eq!(r.failed_invocations[0].skill, "code-review");
        let reason = &r.trace.unwrap().decision_trace[1].reason;
        assert!(reason.contains("Skill tool failed"), "{reason}");
    }

    #[tokio::test]
    async fn agent_failures_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let s = skill(dir.path(), "code-review");
        for (mode, expect) in [
            ("error", "Invalid API key"),
            ("malformed", "without a result"),
            ("exit", "exit"),
        ] {
            let err = harness(&[("FAKE_CLAUDE_MODE", mode)])
                .execute_skill(&s, "review my PR")
                .await
                .err()
                .unwrap_or_else(|| panic!("mode {mode} should fail"))
                .to_string();
            assert!(err.contains(expect), "{mode}: {err}");
        }
    }

    #[tokio::test]
    async fn timeout_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("claude");
        std::fs::write(&bin, "#!/bin/sh\nexec sleep 30\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let s = skill(dir.path(), "code-review");
        let h = ClaudeCodeHarness::new(
            HarnessConfig::with_binary(bin).timeout(std::time::Duration::from_millis(200)),
        );
        let err = h.execute_skill(&s, "review my PR").await.unwrap_err();
        assert!(matches!(err, HarnessError::Timeout(200)), "{err}");
    }

    #[tokio::test]
    async fn competitor_sharing_the_target_name_is_rejected() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let mut config = HarnessConfig::with_binary(fake_claude());
        config.competitors = vec![skill(b.path(), "code-review")];
        let err = ClaudeCodeHarness::new(config)
            .execute_skill(&skill(a.path(), "code-review"), "review my PR")
            .await
            .unwrap_err()
            .to_string();
        assert!(err.contains("would both install"), "{err}");
    }

    #[tokio::test]
    async fn prompt_starting_with_a_dash_is_not_a_flag() {
        let dir = tempfile::tempdir().unwrap();
        let s = skill(dir.path(), "code-review");
        let r = harness(&[])
            .execute_skill(&s, "--review my PR")
            .await
            .unwrap();
        assert!(r.triggered);
    }
}
