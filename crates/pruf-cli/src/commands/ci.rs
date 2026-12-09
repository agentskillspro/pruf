//! CI command

use anstream::{print, println};
use anyhow::{Context, Result};
use pruf_core::{LintConfig, parse_skill};
use pruf_harness::{HarnessConfig, HarnessType};
use std::path::PathBuf;

use crate::commands::check;
use crate::discover;

/// Returns whether every skill passed.
pub async fn run(
    path: PathBuf,
    threshold: u8,
    harness_name: Option<String>,
    format: String,
    cloud: bool,
    timeout: std::time::Duration,
) -> Result<bool> {
    let github_fmt = format == "github";
    if cloud {
        return run_cloud(&path, threshold, harness_name, github_fmt, timeout).await;
    }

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

/// Run the checks on AgentSkillsPro: upload the SKILL.md files, poll the job,
/// report like a local run.
async fn run_cloud(
    path: &std::path::Path,
    threshold: u8,
    harness: Option<String>,
    github_fmt: bool,
    timeout: std::time::Duration,
) -> Result<bool> {
    use crate::api::{CiJobRequest, Client, SkillInput};

    let client = Client::from_env()?;
    if !client.has_token() {
        anyhow::bail!(
            "cloud CI needs an AgentSkillsPro account: run `pruf login` or set PRUF_API_KEY"
        );
    }
    client.require("pruf_ci").await?;

    let files = discover::skill_files(path)?;
    if files.is_empty() {
        println!("No SKILL.md files found in {}", path.display());
        return Ok(true);
    }
    let skills = files
        .iter()
        .map(|f| {
            Ok(SkillInput {
                path: discover::slash(f),
                content: std::fs::read_to_string(f)
                    .with_context(|| format!("couldn't read {}", f.display()))?,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    let created = client
        .create_ci_job(&CiJobRequest {
            skills,
            threshold,
            prompts: vec![],
            harnesses: harness.into_iter().collect(),
        })
        .await?;
    anstream::eprintln!("Cloud CI job {} ({})", created.job_id, client.base());

    let deadline = std::time::Instant::now() + timeout;
    let mut wait = std::time::Duration::from_secs(created.poll_after_secs.max(1));
    let job = loop {
        let job = client.ci_job(&created.job_id).await?;
        match job.status.as_str() {
            "completed" | "failed" => break job,
            _ if std::time::Instant::now() >= deadline => anyhow::bail!(
                "job {} didn't finish within {}s (the queue may be busy); try again with a longer --timeout",
                created.job_id,
                timeout.as_secs()
            ),
            _ => {
                tokio::time::sleep(wait).await;
                wait = std::time::Duration::from_secs(job.poll_after_secs.max(1));
            }
        }
    };
    if job.status == "failed" {
        anyhow::bail!(
            "cloud CI job {} failed: {}",
            job.job_id,
            job.error.unwrap_or_default()
        );
    }

    for r in &job.results {
        let name = r.name.clone().unwrap_or_else(|| r.path.clone());
        if github_fmt {
            if let Some(e) = &r.parse_error {
                println!(
                    "::error file={},title=pruf parse error::{}",
                    r.path,
                    gh_escape(e)
                );
            }
            if !r.passed && r.parse_error.is_none() {
                println!(
                    "::error file={},title=pruf::{}",
                    r.path,
                    gh_escape(&format!(
                        "FAIL {name} (quality {} < {threshold}, tokens {})",
                        r.quality_score, r.token_count
                    ))
                );
            }
            for e in &r.errors {
                println!(
                    "::error file={},title=pruf {}::{}",
                    r.path,
                    e.code,
                    gh_escape(&e.message)
                );
            }
            for w in &r.warnings {
                println!(
                    "::warning file={},title=pruf {}::{}",
                    r.path,
                    w.code,
                    gh_escape(&w.message)
                );
            }
            for c in r.cells.iter().filter(|c| c.status == "ok") {
                if let Some(rate) = c.trigger_rate {
                    println!(
                        "::notice file={},title=pruf {}/{}::fired in {:.0}% of {} runs",
                        r.path,
                        c.harness,
                        c.model,
                        rate * 100.0,
                        c.runs
                    );
                }
            }
        } else {
            let status = if r.passed {
                "\x1b[32mPASS\x1b[0m"
            } else {
                "\x1b[31mFAIL\x1b[0m"
            };
            println!(
                "{status} {name} (score: {}, tokens: {})",
                r.quality_score, r.token_count
            );
            if let Some(e) = &r.parse_error {
                println!("  \x1b[31mERROR\x1b[0m [parse]: {e}");
            }
            for e in &r.errors {
                println!("  \x1b[31mERROR\x1b[0m [{}]: {}", e.code, e.message);
            }
            for c in &r.cells {
                match (c.status.as_str(), c.trigger_rate) {
                    ("ok", Some(rate)) => println!(
                        "  {} / {}: fired in {:.0}% of {} run{}",
                        c.harness,
                        c.model,
                        rate * 100.0,
                        c.runs,
                        if c.runs == 1 { "" } else { "s" }
                    ),
                    _ => println!(
                        "  \x1b[2m{} / {}: {}\x1b[0m",
                        c.harness,
                        c.model,
                        c.reason.as_deref().unwrap_or("not run")
                    ),
                }
            }
        }
    }
    Ok(job
        .passed
        .unwrap_or_else(|| job.results.iter().all(|r| r.passed)))
}
