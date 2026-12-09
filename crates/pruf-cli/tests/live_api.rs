//! Smoke tests against a real ClaudeSkillsPro API. Ignored by default.
//!
//! ```sh
//! PRUF_LIVE_API_URL=https://api.claudeskillspro.com \
//!   cargo test -p pruf --test live_api -- --ignored live_readonly
//! # Cloud CI too (needs a key; against a dev API any bearer works):
//! PRUF_LIVE_API_URL=http://127.0.0.1:8080 PRUF_LIVE_API_KEY=cspk_... \
//!   cargo test -p pruf --test live_api -- --ignored
//! ```

use assert_cmd::Command;
use std::path::Path;

fn pruf() -> Option<Command> {
    let url = std::env::var("PRUF_LIVE_API_URL").ok()?;
    let mut cmd = Command::cargo_bin("pruf").unwrap();
    cmd.env("PRUF_API_URL", url)
        .env("PRUF_HOME", tempfile::tempdir().unwrap().keep())
        .env_remove("PRUF_API_KEY");
    Some(cmd)
}

macro_rules! live {
    () => {
        match pruf() {
            Some(c) => c,
            None => {
                eprintln!("PRUF_LIVE_API_URL not set; skipping");
                return;
            }
        }
    };
}

#[test]
#[ignore = "needs PRUF_LIVE_API_URL"]
fn live_readonly_search() {
    live!()
        .args(["search", "review", "--json"])
        .assert()
        .success();
}

#[test]
#[ignore = "needs PRUF_LIVE_API_URL"]
fn live_readonly_leaderboard() {
    let out = live!()
        .args(["leaderboard", "--limit", "3", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let entries = v["entries"].as_array().unwrap();
    assert!(!entries.is_empty());
    let slug = entries[0]["slug"].as_str().unwrap().to_string();

    live!()
        .args(["results", &slug, "--json"])
        .assert()
        .success();
}

#[test]
#[ignore = "needs PRUF_LIVE_API_URL and PRUF_LIVE_API_KEY"]
fn live_ci_cloud_matches_local() {
    let Ok(key) = std::env::var("PRUF_LIVE_API_KEY") else {
        eprintln!("PRUF_LIVE_API_KEY not set; skipping");
        return;
    };
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project");
    let local = Command::cargo_bin("pruf")
        .unwrap()
        .current_dir(&project)
        .args(["ci", "."])
        .output()
        .unwrap();
    let cloud = live!()
        .current_dir(&project)
        .env("PRUF_API_KEY", key)
        .args(["ci", ".", "--cloud"])
        .output()
        .unwrap();
    assert_eq!(cloud.status.code(), local.status.code());
    let verdicts = |o: &std::process::Output| -> Vec<String> {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .filter(|l| l.starts_with("PASS") || l.starts_with("FAIL"))
            .map(String::from)
            .collect()
    };
    assert_eq!(verdicts(&cloud), verdicts(&local));
}
