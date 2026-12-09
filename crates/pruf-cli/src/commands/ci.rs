//! CI command

use anstream::{print, println};
use anyhow::{Context, Result};
use pruf_core::{LintConfig, parse_skill};
use pruf_harness::{HarnessConfig, HarnessType};
use std::path::PathBuf;

use crate::auth;
use crate::commands::check;
use crate::discover;

/// Returns whether every skill passed.
pub async fn run(
    path: PathBuf,
    threshold: u8,
    harness_name: Option<String>,
    format: String,
    cloud: bool,
) -> Result<bool> {
    if cloud {
        run_cloud(&path).await?;
        return Ok(true);
    }

    let github_fmt = format == "github";

    if !github_fmt {
        println!("Running CI audit on: {}", path.display());
        println!("Quality threshold: {}", threshold);
    }

    let skills = discover::skill_files(&path)?;

    if skills.is_empty() {
        println!("No SKILL.md files found in {}", path.display());
        return Ok(true);
    }

    let config = LintConfig::default();
    let mut all_passed = true;
    let mut total_score = 0u32;
    let mut parsed = Vec::new();

    // Lint phase
    for skill_path in &skills {
        let report = check::lint_file(skill_path, &config);
        let file = discover::slash(skill_path);
        let name = report.name.clone().unwrap_or_else(|| file.clone());
        total_score += report.quality() as u32;

        let passed = report.valid() && report.quality() >= threshold;
        all_passed &= passed;

        let Some(result) = &report.lint else {
            let err = report.parse_error.as_deref().unwrap_or("unknown error");
            if github_fmt {
                println!(
                    "::error file={file},title=pruf parse error::{}",
                    gh_escape(err)
                );
            } else {
                println!("\x1b[31mFAIL\x1b[0m {name} (parse error)");
                println!("  \x1b[31mERROR\x1b[0m: {err}");
            }
            continue;
        };

        if github_fmt {
            if !passed {
                println!(
                    "::error file={file},title=pruf::{}",
                    gh_escape(&format!(
                        "FAIL {name} (quality {} < {threshold}, tokens {})",
                        result.quality_score, result.token_count
                    ))
                );
            }
            for error in &result.errors {
                println!(
                    "::error file={file},title=pruf {}::{}",
                    error.code,
                    gh_escape(&error.message)
                );
            }
            for warning in &result.warnings {
                println!(
                    "::warning file={file},title=pruf {}::{}",
                    warning.code,
                    gh_escape(&warning.message)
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
                status, name, result.quality_score, result.token_count
            );
            for error in &result.errors {
                println!("  \x1b[31mERROR\x1b[0m [{}]: {}", error.code, error.message);
            }
        }
        if let Ok(content) = std::fs::read_to_string(skill_path)
            && let Ok(skill) = parse_skill(&content)
        {
            parsed.push((skill_path.clone(), skill));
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
        let harness = pruf_harness::create_harness(harness_type, HarnessConfig::default());
        crate::commands::warn_if_experimental(harness_type);

        if !harness.is_available().await {
            let msg = format!(
                "Harness '{}' is not available. Skipping smoke tests.",
                harness_type
            );
            if github_fmt {
                println!("::warning ::{}", gh_escape(&msg));
            } else {
                println!("  \x1b[33mWARN\x1b[0m: {}", msg);
            }
        } else {
            for (skill_path, skill) in &parsed {
                let file = discover::slash(skill_path);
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

                match harness.execute_skill(skill, &prompt).await {
                    Ok(result) if result.triggered => {
                        if !github_fmt {
                            println!(
                                " \x1b[32mOK\x1b[0m ({:.1}s, {} tokens)",
                                result.latency_ms as f64 / 1000.0,
                                result.tokens_used
                            );
                        }
                    }
                    Ok(result) => {
                        all_passed = false;
                        if github_fmt {
                            println!(
                                "::error file={file},title=pruf smoke test::Skill did not trigger"
                            );
                        } else {
                            println!(
                                " \x1b[31mFAIL\x1b[0m (not triggered, {:.1}s)",
                                result.latency_ms as f64 / 1000.0
                            );
                        }
                    }
                    Err(e) => {
                        all_passed = false;
                        if github_fmt {
                            println!(
                                "::error file={file},title=pruf smoke test::{}",
                                gh_escape(&e.to_string())
                            );
                        } else {
                            println!(" \x1b[31mERROR\x1b[0m: {}", e);
                        }
                    }
                }
            }
        }
    }

    if !github_fmt {
        println!();
        println!(
            "Average quality score: {}",
            total_score / skills.len() as u32
        );
    }

    Ok(all_passed)
}

/// Escape a GitHub Actions workflow-command message.
fn gh_escape(s: &str) -> String {
    s.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// Run CI in the cloud via pruf.dev API.
async fn run_cloud(path: &std::path::Path) -> Result<()> {
    let creds = auth::load_credentials()
        .context("Not logged in. Run `pruf login` first to use cloud CI.")?;

    let skills = discover::skill_files(path)?;
    if skills.is_empty() {
        println!("No SKILL.md files found");
        return Ok(());
    }

    let skill_paths: Vec<String> = skills.iter().map(|p| p.display().to_string()).collect();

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
