//! CI command

use anyhow::{Context, Result};
use pruf_core::{lint_skill, parse_skill, LintConfig};
use pruf_harness::{HarnessConfig, HarnessType};
use std::path::PathBuf;

use crate::auth;

pub async fn run(
    path: PathBuf,
    threshold: u8,
    harness_name: Option<String>,
    format: String,
    cloud: bool,
) -> Result<()> {
    // If --cloud flag is set, delegate to cloud CI
    if cloud {
        return run_cloud(&path).await;
    }

    let github_fmt = format == "github";

    if !github_fmt {
        println!("Running CI audit on: {:?}", path);
        println!("Quality threshold: {}", threshold);
    }

    let skills = find_skills(&path)?;

    if skills.is_empty() {
        println!("No SKILL.md files found");
        return Ok(());
    }

    let config = LintConfig::default();
    let mut all_passed = true;
    let mut total_score = 0u32;

    // Lint phase
    for skill_path in &skills {
        let content = std::fs::read_to_string(skill_path)?;
        let skill = parse_skill(&content)?;
        let result = lint_skill(&skill, &config);

        total_score += result.quality_score as u32;

        let passed = result.valid && result.quality_score >= threshold;
        if !passed {
            all_passed = false;
        }

        if github_fmt {
            if !passed {
                println!(
                    "::error file={}::FAIL {} (score: {}, tokens: {})",
                    skill_path.display(),
                    skill.name,
                    result.quality_score,
                    result.token_count
                );
            }
            for error in &result.errors {
                println!(
                    "::error file={}::{}",
                    skill_path.display(),
                    error.message
                );
            }
            for warning in &result.warnings {
                println!(
                    "::warning file={}::{}",
                    skill_path.display(),
                    warning.message
                );
            }
        } else {
            let status = if passed {
                "\x1b[32mPASS\x1b[0m"
            } else {
                "\x1b[31mFAIL\x1b[0m"
            };

            println!(
                "{} {} (score: {}, tokens: {})",
                status,
                skill.name,
                result.quality_score,
                result.token_count
            );

            for error in &result.errors {
                println!("  \x1b[31mERROR\x1b[0m: {}", error.message);
            }
        }
    }

    // Smoke test phase (if harness specified)
    if let Some(ref harness_name) = harness_name {
        if !github_fmt {
            println!();
            println!("Running smoke tests with harness: {}", harness_name);
        }

        let harness_type: HarnessType = harness_name
            .parse()
            .with_context(|| format!("Unknown harness: {}", harness_name))?;
        let harness_config = HarnessConfig::default();
        let harness = pruf_harness::create_harness(harness_type, harness_config);

        if !harness.is_available().await {
            let msg = format!(
                "Harness '{}' is not available. Skipping smoke tests.",
                harness_type
            );
            if github_fmt {
                println!("::warning ::{}", msg);
            } else {
                println!("  \x1b[33mWARN\x1b[0m: {}", msg);
            }
        } else {
            for skill_path in &skills {
                let content = std::fs::read_to_string(skill_path)?;
                let skill = parse_skill(&content)?;

                // Use first trigger as prompt, or a generic one
                let prompt = skill
                    .metadata
                    .triggers
                    .first()
                    .cloned()
                    .unwrap_or_else(|| format!("Use the {} skill", skill.name));

                if !github_fmt {
                    print!("  Smoke test: {}...", skill.name);
                }

                match harness.execute_skill(&skill, &prompt).await {
                    Ok(result) => {
                        if result.triggered {
                            if !github_fmt {
                                println!(
                                    " \x1b[32mOK\x1b[0m ({:.1}s, {} tokens)",
                                    result.latency_ms as f64 / 1000.0,
                                    result.tokens_used
                                );
                            }
                        } else {
                            all_passed = false;
                            if github_fmt {
                                println!(
                                    "::error file={}::Smoke test failed: skill did not trigger",
                                    skill_path.display()
                                );
                            } else {
                                println!(
                                    " \x1b[31mFAIL\x1b[0m (not triggered, {:.1}s)",
                                    result.latency_ms as f64 / 1000.0
                                );
                            }
                        }
                    }
                    Err(e) => {
                        all_passed = false;
                        if github_fmt {
                            println!(
                                "::error file={}::Smoke test error: {}",
                                skill_path.display(),
                                e
                            );
                        } else {
                            println!(" \x1b[31mERROR\x1b[0m: {}", e);
                        }
                    }
                }
            }
        }
    }

    let avg_score = total_score / skills.len() as u32;
    if !github_fmt {
        println!();
        println!("Average quality score: {}", avg_score);
    }

    if !all_passed {
        std::process::exit(1);
    }

    Ok(())
}

fn find_skills(path: &PathBuf) -> Result<Vec<PathBuf>> {
    let mut skills = Vec::new();

    if path.is_file() {
        if path.file_name().is_some_and(|n| n == "SKILL.md") {
            skills.push(path.clone());
        }
    } else if path.is_dir() {
        for entry in walkdir(path)? {
            if entry.file_name().is_some_and(|n| n == "SKILL.md") {
                skills.push(entry);
            }
        }
    }

    Ok(skills)
}

fn walkdir(path: &PathBuf) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();

    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let entry_path = entry.path();

        if entry_path.is_dir() {
            let name = entry_path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.starts_with('.') && name != "node_modules" && name != "target" {
                files.extend(walkdir(&entry_path)?);
            }
        } else {
            files.push(entry_path);
        }
    }

    Ok(files)
}

/// Run CI in the cloud via pruf.dev API.
async fn run_cloud(path: &PathBuf) -> Result<()> {
    let creds = auth::load_credentials().context(
        "Not logged in. Run `pruf login` first to use cloud CI.",
    )?;

    let skills = find_skills(path)?;
    if skills.is_empty() {
        println!("No SKILL.md files found");
        return Ok(());
    }

    let skill_paths: Vec<String> = skills
        .iter()
        .map(|p| p.display().to_string())
        .collect();

    println!("Triggering cloud CI for {} skill(s)...", skill_paths.len());

    let client = reqwest::Client::new();

    // Trigger the CI job
    let trigger_url = format!("{}/api/ci/trigger", creds.endpoint);
    let payload = serde_json::json!({ "skill_paths": skill_paths });

    let resp = client
        .post(&trigger_url)
        .bearer_auth(&creds.api_key)
        .json(&payload)
        .send()
        .await
        .context("Failed to connect to pruf.dev")?;

    if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
        anyhow::bail!("Authentication failed. Run `pruf login` to re-authenticate.");
    }

    if !resp.status().is_success() {
        let status_code = resp.status().as_u16();
        let body: serde_json::Value = resp.json().await.unwrap_or_default();
        let msg = body
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown error");
        anyhow::bail!("Cloud CI trigger failed (HTTP {}): {}", status_code, msg);
    }

    let trigger_body: serde_json::Value = resp
        .json()
        .await
        .context("Failed to parse trigger response")?;

    let job_id = trigger_body
        .get("job_id")
        .and_then(|v| v.as_str())
        .context("Server did not return a job_id")?;

    println!("Job started: {}", job_id);

    // Poll for status every 5 seconds
    let status_url = format!("{}/api/ci/{}/status", creds.endpoint, job_id);

    loop {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;

        let resp = client
            .get(&status_url)
            .bearer_auth(&creds.api_key)
            .send()
            .await
            .context("Failed to poll job status")?;

        if !resp.status().is_success() {
            anyhow::bail!("Failed to get job status (HTTP {})", resp.status().as_u16());
        }

        let status_body: serde_json::Value = resp
            .json()
            .await
            .context("Failed to parse status response")?;

        let state = status_body
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");

        match state {
            "completed" | "done" | "success" => {
                println!();
                println!("Cloud CI completed successfully!");
                if let Some(results) = status_body.get("results") {
                    println!("{}", serde_json::to_string_pretty(results)?);
                }
                return Ok(());
            }
            "failed" | "error" => {
                println!();
                let msg = status_body
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Unknown error");
                anyhow::bail!("Cloud CI failed: {}", msg);
            }
            _ => {
                print!(".");
                // Continue polling
            }
        }
    }
}
