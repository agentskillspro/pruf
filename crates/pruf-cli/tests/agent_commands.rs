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
