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
    summary: Option<PathBuf>,
) -> Result<bool> {
    let github_fmt = format == "github";
    if cloud {
        return run_cloud(&path, threshold, harness_name, github_fmt, timeout, summary).await;
    }

    if !github_fmt {
        println!("Running CI audit on: {}", path.display());
        println!("Quality threshold: {}", threshold);
    }

    let skills = discover::skill_files(&path)?;

    if skills.is_empty() {
        println!("No SKILL.md files found in {}", path.display());
        if let Some(file) = &summary {
            write_summary(file, &[], threshold)?;
        }
        return Ok(true);
    }

    let config = LintConfig::default();
    let mut all_passed = true;
    let mut total_score = 0u32;
    let mut parsed = Vec::new();
    let mut rows = Vec::new();

    // Lint phase
    for skill_path in &skills {
        let report = check::lint_file(skill_path, &config);
        let file = discover::slash(skill_path);
        let name = report.name.clone().unwrap_or_else(|| file.clone());
        total_score += report.quality() as u32;

        let passed = report.valid() && report.quality() >= threshold;
        all_passed &= passed;
        rows.push(SummaryRow::from_report(&report, &file, passed));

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

    if let Some(file) = &summary {
        write_summary(file, &rows, threshold)?;
    }

    Ok(all_passed)
}

/// One skill in the markdown summary.
#[derive(Debug)]
struct SummaryRow {
    passed: bool,
    has_warnings: bool,
    name: String,
    path: String,
    quality: Option<u8>,
    tokens: Option<usize>,
    issue: Option<(String, String)>,
}

impl SummaryRow {
    fn from_report(report: &check::FileReport, path: &str, passed: bool) -> Self {
        let lint = report.lint.as_ref();
        let issue = match (lint, &report.parse_error) {
            (_, Some(e)) => Some(("parse".to_string(), e.clone())),
            (Some(l), None) => l
                .errors
                .first()
                .map(|e| (e.code.clone(), e.message.clone()))
                .or_else(|| {
                    l.warnings
                        .first()
                        .map(|w| (w.code.clone(), w.message.clone()))
                }),
            (None, None) => None,
        };
        Self {
            passed,
            has_warnings: lint.is_some_and(|l| !l.warnings.is_empty()),
            name: report.name.clone().unwrap_or_else(|| path.to_string()),
            path: path.to_string(),
            quality: lint.map(|l| l.quality_score),
            tokens: lint.map(|l| l.token_count),
            issue,
        }
    }
}

/// Append a markdown summary (for `$GITHUB_STEP_SUMMARY`) to `file`.
fn write_summary(file: &std::path::Path, rows: &[SummaryRow], threshold: u8) -> Result<()> {
    use std::io::Write;
    let passing = rows.iter().filter(|r| r.passed).count();
    let mut md = String::new();
    if rows.is_empty() {
        md.push_str("### pruf: no SKILL.md files found\n");
    } else {
        md.push_str(&format!(
            "### pruf: {passing} of {} skill{} pass (quality threshold {threshold})\n\n",
            rows.len(),
            if rows.len() == 1 { "" } else { "s" }
        ));
        md.push_str("| | Skill | Quality | Tokens | Top issue |\n|---|---|---:|---:|---|\n");
        for r in rows {
            let mark = match (r.passed, r.has_warnings) {
                (false, _) => "❌",
                (true, true) => "⚠️",
                (true, false) => "✅",
            };
            let num = |v: Option<String>| v.unwrap_or_else(|| "-".into());
            let issue = r
                .issue
                .as_ref()
                .map(|(code, msg)| format!("`{code}` {}", md_cell(msg)))
                .unwrap_or_default();
            md.push_str(&format!(
                "| {mark} | {} <br><sub>`{}`</sub> | {} | {} | {issue} |\n",
                md_cell(&r.name),
                md_cell(&r.path),
                num(r.quality.map(|q| q.to_string())),
                num(r.tokens.map(|t| t.to_string())),
            ));
        }
        if passing < rows.len() {
            md.push_str(
                "\nSee what each code means at <https://pruf.agentskillspro.com/lint/>. \
                 Run `pruf why-not <skill> \"<prompt>\"` to see why a skill doesn't fire.\n",
            );
        }
    }
    md.push('\n');
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .with_context(|| format!("couldn't write the summary to {}", file.display()))?;
    f.write_all(md.as_bytes())?;
    Ok(())
}

/// Make text safe inside a markdown table cell.
fn md_cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\n', '\r'], " ")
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
    summary: Option<PathBuf>,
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
    if let Some(file) = &summary {
        let rows: Vec<SummaryRow> = job
            .results
            .iter()
            .map(|r| SummaryRow {
                passed: r.passed,
                has_warnings: !r.warnings.is_empty(),
                name: r.name.clone().unwrap_or_else(|| r.path.clone()),
                path: r.path.clone(),
                quality: r.parse_error.is_none().then_some(r.quality_score),
                tokens: r.parse_error.is_none().then_some(r.token_count),
                issue: r
                    .parse_error
                    .clone()
                    .map(|e| ("parse".to_string(), e))
                    .or_else(|| {
                        r.errors
                            .first()
                            .map(|e| (e.code.clone(), e.message.clone()))
                    })
                    .or_else(|| {
                        r.warnings
                            .first()
                            .map(|w| (w.code.clone(), w.message.clone()))
                    }),
            })
            .collect();
        write_summary(file, &rows, threshold)?;
    }
    Ok(job
        .passed
        .unwrap_or_else(|| job.results.iter().all(|r| r.passed)))
}
