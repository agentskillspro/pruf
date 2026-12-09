//! Commands that drive a real agent CLI, run against a fake `claude` that
//! speaks Claude Code's stream-json (tests/fake-agent/claude).
#![cfg(unix)]

use assert_cmd::Command;
use predicates::prelude::*;
use std::path::{Path, PathBuf};

fn project() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project")
}

fn fake_claude() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake-agent/claude")
}

fn pruf() -> Command {
    let home = tempfile::tempdir().unwrap().keep();
    let mut cmd = Command::cargo_bin("pruf").unwrap();
    cmd.current_dir(project())
        .env("HOME", home)
        .env("PRUF_CLAUDE_BIN", fake_claude())
        .env_remove("FAKE_CLAUDE_NEVER_FIRE");
    cmd
}

fn json(cmd: &mut Command) -> serde_json::Value {
    let out = cmd.output().unwrap();
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)))
}

#[test]
fn trace_reports_skill_invoked() {
    let v = json(pruf().args([
        "trace",
        ".claude/skills/code-review/SKILL.md",
        "review my PR",
        "--json",
    ]));
    assert_eq!(v["triggered"], true);
    assert_eq!(v["decision_trace"][0]["step"], "skill_loaded");
    assert_eq!(v["decision_trace"][1]["outcome"], "pass");
}

#[test]
fn trace_reports_skill_not_invoked() {
    pruf()
        .args([
            "trace",
            ".claude/skills/code-review/SKILL.md",
            "save my changes",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Triggered: no"))
        .stdout(predicate::str::contains("without invoking any skill"));
}

#[test]
fn trace_without_agent_installed_explains() {
    pruf()
        .env("PRUF_CLAUDE_BIN", "/nonexistent/claude")
        .args([
            "trace",
            ".claude/skills/code-review/SKILL.md",
            "review my PR",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("not available"));
}

#[test]
fn bench_installs_rivals_and_names_the_winner() {
    let v = json(pruf().args([
        "bench",
        ".claude/skills/git-commit/SKILL.md",
        "--prompt",
        "commit my staged changes",
        "--compete-with",
        ".claude/skills/commit-helper/SKILL.md",
        "--json",
    ]));
    let cell = &v["matrix"][0];
    assert_eq!(cell["triggered"], 0);
    assert_eq!(cell["chosen_skill"], "commit-helper");
}

#[test]
fn bench_simple_mode_counts_fires() {
    let empty = tempfile::tempdir().unwrap();
    let v = json(pruf().args([
        "bench",
        ".claude/skills/code-review/SKILL.md",
        "--prompt",
        "review my PR",
        "--iterations",
        "2",
        "--skills-dir",
        empty.path().to_str().unwrap(),
        "--json",
    ]));
    assert!(v.to_string().contains("\"trigger_rate\":1.0"), "{v}");
}

#[test]
fn bench_counts_a_quiet_negative_control_as_a_pass() {
    let empty = tempfile::tempdir().unwrap();
    let prompts = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(
        prompts.path(),
        "review my PR\n! what is the weather today\n",
    )
    .unwrap();
    let v = json(pruf().args([
        "bench",
        ".claude/skills/code-review/SKILL.md",
        "--prompts",
        prompts.path().to_str().unwrap(),
        "--skills-dir",
        empty.path().to_str().unwrap(),
        "--json",
    ]));
    assert_eq!(v["matrix"][1]["should_fire"], false, "{v}");
    assert_eq!(v["matrix"][1]["outcome"], "pass", "{v}");
    assert_eq!(v["summary"]["passed"], 2, "{v}");
    assert_eq!(v["summary"]["false_negatives"], 0, "{v}");
}

#[test]
fn bench_fails_when_nothing_was_measured() {
    let empty = tempfile::tempdir().unwrap();
    let prompts = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(prompts.path(), "review my PR\nsave my changes\n").unwrap();
    pruf()
        .env("PRUF_CLAUDE_BIN", "/nonexistent/claude")
        .args([
            "bench",
            ".claude/skills/code-review/SKILL.md",
            "--prompts",
            prompts.path().to_str().unwrap(),
            "--skills-dir",
            empty.path().to_str().unwrap(),
        ])
        .assert()
        .code(2)
        .stdout(predicate::str::contains("Skipped: 2"))
        .stderr(predicate::str::contains("nothing was measured"));
}

#[test]
fn bench_rejects_zero_iterations() {
    pruf()
        .args([
            "bench",
            ".claude/skills/code-review/SKILL.md",
            "--iterations",
            "0",
        ])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("iterations"));
}

#[test]
fn compare_runs_both_versions() {
    let prompts = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(prompts.path(), "review my PR\nsave my changes\n").unwrap();
    let v = json(pruf().args([
        "compare",
        ".claude/skills/code-review/SKILL.md",
        ".claude/skills/pdf-tables/SKILL.md",
        "--prompts",
        prompts.path().to_str().unwrap(),
        "--json",
    ]));
    assert!(v.get("recommendation").is_some(), "{v}");
    // Same engine and units as the MCP tool: rates are fractions.
    assert_eq!(v["v1"]["runs"], 2, "{v}");
    assert_eq!(v["v1"]["trigger_rate"], 0.5, "{v}");
    assert_eq!(v["comparison"]["trigger_rate_delta"], -0.5, "{v}");
}

#[test]
fn improve_suggests_rewrite_for_missed_prompts() {
    let prompts = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(prompts.path(), "check my diff for bugs\n").unwrap();
    pruf()
        .env("FAKE_CLAUDE_NEVER_FIRE", "1")
        .args([
            "improve",
            ".claude/skills/code-review/SKILL.md",
            "--prompts",
            prompts.path().to_str().unwrap(),
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("0/1 passed"));
}

#[test]
fn improve_apply_writes_valid_yaml_and_reports_it() {
    let dir = tempfile::tempdir().unwrap();
    let skill_dir = dir.path().join("code-review");
    std::fs::create_dir_all(&skill_dir).unwrap();
    let skill = skill_dir.join("SKILL.md");
    std::fs::copy(
        project().join(".claude/skills/code-review/SKILL.md"),
        &skill,
    )
    .unwrap();
    let prompts = dir.path().join("prompts.txt");
    std::fs::write(&prompts, "audit the kubernetes manifests\n").unwrap();

    let v = json(pruf().env("FAKE_CLAUDE_NEVER_FIRE", "1").args([
        "improve",
        skill.to_str().unwrap(),
        "--prompts",
        prompts.to_str().unwrap(),
        "--apply",
        "--json",
    ]));
    assert_eq!(v["applied"], true, "{v}");
    let suggested = v["suggestion"]["suggested_description"].as_str().unwrap();
    assert!(
        suggested.contains(':'),
        "the case that used to break YAML: {suggested}"
    );

    let written = std::fs::read_to_string(&skill).unwrap();
    let parsed = pruf_core::parse_skill(&written).expect("still valid YAML");
    assert_eq!(parsed.description.as_deref(), Some(suggested));
    pruf()
        .args(["check", skill.to_str().unwrap()])
        .assert()
        .success();

    // --dry-run wins over --apply, and says so in the JSON.
    let before = std::fs::read_to_string(&skill).unwrap();
    let v = json(pruf().env("FAKE_CLAUDE_NEVER_FIRE", "1").args([
        "improve",
        skill.to_str().unwrap(),
        "--prompts",
        prompts.to_str().unwrap(),
        "--apply",
        "--dry-run",
        "--json",
    ]));
    assert_eq!(v["applied"], false, "{v}");
    assert_eq!(std::fs::read_to_string(&skill).unwrap(), before);
}

#[test]
fn ci_harness_smoke_test_passes_and_fails() {
    let dir = tempfile::tempdir().unwrap();
    let skill = dir.path().join("code-review");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::copy(
        project().join(".claude/skills/code-review/SKILL.md"),
        skill.join("SKILL.md"),
    )
    .unwrap();
    let path = dir.path().to_str().unwrap();

    pruf()
        .args(["ci", path, "--harness", "claude"])
        .assert()
        .success()
        .stdout(predicate::str::contains("OK"));

    pruf()
        .env("FAKE_CLAUDE_NEVER_FIRE", "1")
        .args(["ci", path, "--harness", "claude"])
        .assert()
        .code(1)
        .stdout(predicate::str::contains("not triggered"));
}

#[test]
fn ci_fails_when_the_requested_harness_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let skill = dir.path().join("code-review");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::copy(
        project().join(".claude/skills/code-review/SKILL.md"),
        skill.join("SKILL.md"),
    )
    .unwrap();
    let path = dir.path().to_str().unwrap();
    let summary = dir.path().join("summary.md");

    pruf()
        .env("PRUF_CLAUDE_BIN", "/nonexistent/claude")
        .args(["ci", path, "--harness", "claude", "--summary"])
        .arg(&summary)
        .assert()
        .code(1)
        .stdout(predicate::str::contains("--skip-unavailable-harness"));
    let md = std::fs::read_to_string(&summary).unwrap();
    assert!(md.contains("0 of 1 skill pass"), "{md}");
    assert!(md.contains("not run: harness not available"), "{md}");

    pruf()
        .env("PRUF_CLAUDE_BIN", "/nonexistent/claude")
        .args([
            "ci",
            path,
            "--harness",
            "claude",
            "--skip-unavailable-harness",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Skipping smoke tests"));
}

#[test]
fn ci_summary_reports_runtime_failures() {
    let dir = tempfile::tempdir().unwrap();
    let skill = dir.path().join("code-review");
    std::fs::create_dir_all(&skill).unwrap();
    std::fs::copy(
        project().join(".claude/skills/code-review/SKILL.md"),
        skill.join("SKILL.md"),
    )
    .unwrap();
    let summary = dir.path().join("summary.md");
    pruf()
        .env("FAKE_CLAUDE_NEVER_FIRE", "1")
        .args([
            "ci",
            dir.path().to_str().unwrap(),
            "--harness",
            "claude",
            "--summary",
        ])
        .arg(&summary)
        .assert()
        .code(1);
    let md = std::fs::read_to_string(&summary).unwrap();
    assert!(md.contains("0 of 1 skill pass"), "{md}");
    assert!(md.contains("| Runtime |"), "{md}");
    assert!(md.contains("did not fire"), "{md}");
}

#[test]
fn experimental_agent_warns() {
    pruf()
        .args([
            "trace",
            ".claude/skills/code-review/SKILL.md",
            "review my PR",
            "--agent",
            "aider",
        ])
        .assert()
        .stderr(predicate::str::contains("experimental"));
}

/// A skill with supporting files and frontmatter beyond name/description.
fn skill_with_resources(dir: &Path, frontmatter: &str) -> PathBuf {
    let skill = dir.join("code-review");
    std::fs::create_dir_all(skill.join("reference")).unwrap();
    std::fs::write(
        skill.join("SKILL.md"),
        format!(
            "---\nname: code-review\ndescription: Review pull requests for bugs\n{frontmatter}---\n\n# Code Review\n\nFollow reference/checklist.md.\n"
        ),
    )
    .unwrap();
    std::fs::write(skill.join("reference/checklist.md"), "- bugs first\n").unwrap();
    skill.join("SKILL.md")
}

#[test]
fn trace_installs_the_real_skill_directory_in_isolation() {
    let dir = tempfile::tempdir().unwrap();
    let path = skill_with_resources(dir.path(), "allowed-tools: Read Grep\n");
    let record = dir.path().join("record.txt");
    pruf()
        .env("FAKE_CLAUDE_RECORD", &record)
        .args(["trace", path.to_str().unwrap(), "review my PR"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Triggered: yes"));

    let record = std::fs::read_to_string(record).unwrap();
    assert!(record.contains("--strict-mcp-config"), "{record}");
    assert!(
        record.contains(".claude/skills/code-review/reference/checklist.md"),
        "{record}"
    );
    let original = std::fs::read_to_string(&path).unwrap();
    assert!(
        record.contains(&original),
        "SKILL.md must be installed byte for byte:\n{record}"
    );
}

#[test]
fn trace_respects_disable_model_invocation() {
    let dir = tempfile::tempdir().unwrap();
    let path = skill_with_resources(dir.path(), "disable-model-invocation: true\n");
    pruf()
        .args(["trace", path.to_str().unwrap(), "review my PR"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Triggered: no"));
}

#[test]
fn trace_reports_a_denied_skill_call_as_not_triggered() {
    pruf()
        .env("FAKE_CLAUDE_MODE", "deny")
        .args([
            "trace",
            ".claude/skills/code-review/SKILL.md",
            "review my PR",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Triggered: no"))
        .stdout(predicate::str::contains("Skill tool failed"));
}

#[test]
fn trace_fails_when_the_agent_errors() {
    for (mode, expect) in [
        ("error", "Invalid API key"),
        ("malformed", "without a result"),
        ("exit", "exit status: 3"),
    ] {
        pruf()
            .env("FAKE_CLAUDE_MODE", mode)
            .args([
                "trace",
                ".claude/skills/code-review/SKILL.md",
                "review my PR",
            ])
            .assert()
            .failure()
            .stderr(predicate::str::contains(expect));
    }
}

#[test]
fn ci_harness_fails_when_the_agent_errors() {
    let dir = tempfile::tempdir().unwrap();
    skill_with_resources(dir.path(), "");
    pruf()
        .env("FAKE_CLAUDE_MODE", "error")
        .args(["ci", dir.path().to_str().unwrap(), "--harness", "claude"])
        .assert()
        .code(1);
}
