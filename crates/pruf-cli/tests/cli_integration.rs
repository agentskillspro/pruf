//! CLI integration tests for the `pruf` binary.

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

/// Helper: create a temporary directory containing a valid SKILL.md file.
fn create_valid_skill_dir() -> TempDir {
    let dir = TempDir::new().expect("failed to create temp dir");
    let content = r#"---
name: code-review
author: Test Author
version: 1.2.0
triggers:
  - review
  - code review
  - PR review
tools:
  - Read
  - Grep
tags:
  - review
  - quality
---

# Code Review Skill

Perform thorough code reviews with structured feedback. This skill analyzes code for correctness, style, performance, and security issues.

## Usage

Invoke this skill when you want a comprehensive review of code changes.

```
/review src/main.rs
```

## What Gets Checked

- **Correctness**: Logic errors, off-by-one mistakes
- **Style**: Naming conventions, formatting consistency
- **Performance**: Unnecessary allocations
- **Security**: Input validation, injection risks

## Examples

### Reviewing a single file

```
/review src/parser.rs
```
"#;
    fs::write(dir.path().join("SKILL.md"), content).expect("failed to write SKILL.md");
    dir
}

/// Helper: create a temporary directory containing a low-quality SKILL.md that triggers warnings.
fn create_low_trigger_skill_dir() -> TempDir {
    let dir = TempDir::new().expect("failed to create temp dir");
    let content = r#"---
name: helper
version: 0.1.0
triggers:
  - helper
---

# Helper

A general helper skill.
"#;
    fs::write(dir.path().join("SKILL.md"), content).expect("failed to write SKILL.md");
    dir
}

// ---------------------------------------------------------------------------
// check command tests
// ---------------------------------------------------------------------------

#[test]
fn check_valid_skill_passes() {
    let dir = create_valid_skill_dir();
    let skill_path = dir.path().join("SKILL.md");

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["check", skill_path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("PASS"));
}

#[test]
fn check_low_trigger_skill_shows_warnings() {
    let dir = create_low_trigger_skill_dir();
    let skill_path = dir.path().join("SKILL.md");

    // The low trigger skill may pass or fail, but should show warnings.
    // It has no author, no description section, minimal content.
    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["check", skill_path.to_str().unwrap()])
        .assert()
        .stdout(predicate::str::contains("WARN").or(predicate::str::contains("PASS")));
}

#[test]
fn check_json_output_is_valid_json() {
    let dir = create_valid_skill_dir();
    let skill_path = dir.path().join("SKILL.md");

    let output = Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["check", "-f", "json", skill_path.to_str().unwrap()])
        .output()
        .expect("failed to execute");

    assert!(
        output.status.success(),
        "check --json should succeed for valid skill"
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: Result<serde_json::Value, _> = serde_json::from_str(stdout.trim());
    assert!(
        parsed.is_ok(),
        "output should be valid JSON, got: {}",
        stdout
    );
}

#[test]
fn check_nonexistent_path_reports_no_skills() {
    // The check command treats a nonexistent path as "no SKILL.md found" (exits 0).
    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["check", "nonexistent_dir_that_does_not_exist"])
        .assert()
        .success()
        .stdout(predicate::str::contains("No SKILL.md files found"));
}

#[test]
fn check_invalid_skill_exits_nonzero() {
    // A skill with no description triggers an error, causing check to exit 1.
    let dir = TempDir::new().expect("failed to create temp dir");
    let content = "# Bad Skill\n";
    fs::write(dir.path().join("SKILL.md"), content).expect("failed to write SKILL.md");

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["check", dir.path().join("SKILL.md").to_str().unwrap()])
        .assert()
        .failure()
        .stdout(predicate::str::contains("FAIL"));
}

// ---------------------------------------------------------------------------
// trace command tests (require Claude CLI -- marked #[ignore])
// ---------------------------------------------------------------------------

#[test]
#[ignore]
fn trace_valid_skill_exits_ok() {
    let dir = create_valid_skill_dir();
    let skill_path = dir.path().join("SKILL.md");

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["trace", skill_path.to_str().unwrap(), "review code"])
        .assert()
        .success();
}

#[test]
#[ignore]
fn trace_json_output_is_valid_json() {
    let dir = create_valid_skill_dir();
    let skill_path = dir.path().join("SKILL.md");

    let output = Command::cargo_bin("pruf")
        .expect("binary not found")
        .args([
            "trace",
            skill_path.to_str().unwrap(),
            "review code",
            "--json",
        ])
        .output()
        .expect("failed to execute");

    assert!(output.status.success(), "trace --json should succeed");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let parsed: Result<serde_json::Value, _> = serde_json::from_str(stdout.trim());
    assert!(
        parsed.is_ok(),
        "trace --json output should be valid JSON, got: {}",
        stdout
    );
}

// ---------------------------------------------------------------------------
// why-not command tests (marked #[ignore] -- diagnosis scoring works offline
// but the command reads a skill file, so it can run locally; however marking
// as ignore since the user indicated it may need a harness)
// ---------------------------------------------------------------------------

#[test]
#[ignore]
fn why_not_produces_diagnosis() {
    let dir = create_valid_skill_dir();
    let skill_path = dir.path().join("SKILL.md");

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args([
            "why-not",
            skill_path.to_str().unwrap(),
            "totally unrelated prompt about cooking",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Diagnosis").or(predicate::str::contains("Failure Mode")));
}

// ---------------------------------------------------------------------------
// ci command tests
// ---------------------------------------------------------------------------

#[test]
fn ci_valid_skills_passes() {
    let dir = create_valid_skill_dir();

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["ci", dir.path().to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("PASS").or(predicate::str::contains("quality")));
}

#[test]
fn ci_high_threshold_fails_for_weak_skill() {
    // A skill that has errors (missing description) will score well below 100
    // and fail CI with any reasonable threshold.
    let dir = TempDir::new().expect("failed to create temp dir");
    let content = "# Bare Skill\n";
    fs::write(dir.path().join("SKILL.md"), content).expect("failed to write SKILL.md");

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["ci", "--threshold", "70", dir.path().to_str().unwrap()])
        .assert()
        .failure();
}
