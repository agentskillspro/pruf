//! End-to-end tests for the `pruf ci` command.

use assert_cmd::Command;
use predicates::prelude::*;
use std::fs;
use tempfile::TempDir;

/// Helper: create a temp dir with a well-formed SKILL.md that should pass CI.
fn create_good_skill_dir() -> TempDir {
    let dir = TempDir::new().expect("failed to create temp dir");
    let content = r#"---
name: deploy-service
description: Deploy applications to production with canary rollouts and health checks. Use when the user asks to deploy, ship or release a service.
author: Test Author
version: 1.0.0
triggers:
  - deploy
  - ship
  - release
tools:
  - Bash
  - Read
tags:
  - devops
  - deployment
---

# Deploy Service

Deploy applications to production infrastructure. This skill handles the full
deployment pipeline including build verification, canary rollouts, and health
checks.

## Usage

```
/deploy my-service --env production
```

## What This Skill Does

- **Build verification**: Ensures the build passes before deploying.
- **Canary rollout**: Gradually shifts traffic to the new version.
- **Health checks**: Monitors the deployment for errors.
- **Rollback**: Automatically rolls back if health checks fail.

## Examples

### Deploy to staging

```
/deploy my-service --env staging
```

### Deploy with dry-run

```
/deploy my-service --dry-run
```
"#;
    fs::write(dir.path().join("SKILL.md"), content).expect("write SKILL.md");
    dir
}

/// Helper: create a temp dir with a bare-bones, low-quality SKILL.md.
///
/// This skill has no frontmatter at all -- just a heading and one line.
/// The linter will flag missing triggers, missing author, etc., driving
/// the quality score well below 100.
fn create_low_quality_skill_dir() -> TempDir {
    let dir = TempDir::new().expect("failed to create temp dir");
    let content = "# Bad Skill\n\nDoes stuff.\n";
    fs::write(dir.path().join("SKILL.md"), content).expect("write SKILL.md");
    dir
}

// ---------------------------------------------------------------------------
// Test: valid skills directory → exits 0
// ---------------------------------------------------------------------------

#[test]
fn ci_with_valid_skills_exits_zero() {
    let dir = create_good_skill_dir();

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["ci", dir.path().to_str().unwrap()])
        .assert()
        .success();
}

// ---------------------------------------------------------------------------
// Test: --threshold 100 with a low-quality skill → exits non-zero
// ---------------------------------------------------------------------------

#[test]
fn ci_min_quality_100_rejects_low_quality_skill() {
    let dir = create_low_quality_skill_dir();

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["ci", "--threshold", "100", dir.path().to_str().unwrap()])
        .assert()
        .failure();
}

// ---------------------------------------------------------------------------
// Test: --format github → output contains `::` annotation format
// ---------------------------------------------------------------------------

#[test]
fn ci_format_github_produces_annotations() {
    let dir = create_low_quality_skill_dir();

    // Use a high threshold so the skill fails and we get `::error` annotations.
    let output = Command::cargo_bin("pruf")
        .expect("binary not found")
        .args([
            "ci",
            "--threshold",
            "100",
            "--format",
            "github",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .expect("failed to execute");

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("::error") || stdout.contains("::warning"),
        "Expected GitHub annotation format (::error or ::warning) in output, got:\n{}",
        stdout
    );
}

// ---------------------------------------------------------------------------
// Test: --cloud without login → exits with error about login
// ---------------------------------------------------------------------------

#[test]
fn ci_cloud_without_login_shows_login_error() {
    let dir = create_good_skill_dir();

    // Point HOME to a temp dir so there are no saved credentials.
    let fake_home = TempDir::new().expect("failed to create fake home");

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .env("HOME", fake_home.path())
        .args(["ci", "--cloud", dir.path().to_str().unwrap()])
        .assert()
        .failure()
        .stderr(predicate::str::contains("login").or(predicate::str::contains("logged in")));
}

// ---------------------------------------------------------------------------
// Test: valid skill passes default threshold
// ---------------------------------------------------------------------------

#[test]
fn ci_default_threshold_passes_good_skill() {
    let dir = create_good_skill_dir();

    Command::cargo_bin("pruf")
        .expect("binary not found")
        .args(["ci", dir.path().to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("PASS").or(predicate::str::contains("quality")));
}
