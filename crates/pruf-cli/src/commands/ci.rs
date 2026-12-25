//! CI command

mod gitlab;

use anstream::{print, println};
use anyhow::{Context, Result};
use pruf_core::LintConfig;
use pruf_harness::{HarnessConfig, HarnessType};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::commands::check;
use crate::discover;

/// `ci --format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    /// Human-readable report
    Text,
    /// GitHub Actions workflow commands (annotations on the PR)
    Github,
    /// GitLab Code Quality report (JSON array)
    Gitlab,
    /// One JSON object: {passed, threshold, skills: [...], summary, problems, notes}
    Json,
}

/// One skill in `ci --format json`.
#[derive(Debug, Serialize)]
struct JsonSkill {
    #[serde(flatten)]
    report: check::FileReport,
    /// Passed the gate: valid, at or above the threshold, and (with a
    /// harness) fired.
    passed: bool,
    /// Outcome of the runtime check, when one was asked for.
    runtime: Option<String>,
}

/// `ci --format json` (local run).
#[derive(Debug, Serialize)]
struct JsonReport {
    passed: bool,
    threshold: u8,
    path: String,
    skills: Vec<JsonSkill>,
    summary: JsonSummary,
    /// What discovery couldn't scan (a partial scan fails the gate).
    problems: Vec<String>,
    /// Anything else that affected the verdict (no skills found, harness missing).
    notes: Vec<String>,
}

#[derive(Debug, Serialize)]
struct JsonSummary {
    total: usize,
    passed: usize,
    failed: usize,
    average_quality: Option<u32>,
}

impl JsonSummary {
    fn of(passed: impl Iterator<Item = bool>, qualities: impl Iterator<Item = u32>) -> Self {
        let passed: Vec<bool> = passed.collect();
        let q: Vec<u32> = qualities.collect();
        let ok = passed.iter().filter(|p| **p).count();
        Self {
            total: passed.len(),
            passed: ok,
            failed: passed.len() - ok,
            average_quality: (!q.is_empty()).then(|| q.iter().sum::<u32>() / q.len() as u32),
        }
    }
}

pub struct Options {
    pub path: PathBuf,
    pub threshold: u8,
    pub harness: Option<String>,
    /// Lint only when the requested harness isn't installed, instead of failing.
    pub skip_unavailable_harness: bool,
    /// Pass when no SKILL.md files are found, instead of failing.
    pub allow_empty: bool,
    pub format: Format,
    pub cloud: bool,
    pub timeout: std::time::Duration,
    pub summary: Option<PathBuf>,
}

/// Returns whether every skill passed.
pub async fn run(o: Options) -> Result<bool> {
    let github_fmt = o.format == Format::Github;
    let text = o.format == Format::Text;
    if o.cloud {
        return run_cloud(&o).await;
    }

    if text {
        println!("Running CI audit on: {}", o.path.display());
        println!("Quality threshold: {}", o.threshold);
    }

    let scan = discover::scan(&o.path)?;
    let mut notes = Vec::new();
    let mut all_passed = report_scan_problems(&scan, o.format);
    let skills = scan.files.clone();

    if skills.is_empty() {
        let passed = report_empty(&o, &mut notes) && all_passed;
        if let Some(file) = &o.summary {
            write_summary(file, &[], o.threshold, &scan.problems)?;
        }
        if o.format == Format::Json {
            print_json(&JsonReport {
                passed,
                threshold: o.threshold,
                path: discover::slash(&o.path),
                skills: vec![],
                summary: JsonSummary::of(std::iter::empty(), std::iter::empty()),
                problems: scan.problems.clone(),
                notes,
            })?;
        }
        if o.format == Format::Gitlab {
            println!("[]");
        }
        return Ok(passed);
    }

    let config = LintConfig::default();
    let mut total_score = 0u32;
    let mut parsed = Vec::new();
    let mut rows = Vec::new();
    let mut reports = Vec::new();

    // Lint phase
    for skill_path in &skills {
        let report = check::lint_file(skill_path, &config);
        let file = discover::slash(skill_path);
        let name = report.name.clone().unwrap_or_else(|| file.clone());
        total_score += report.quality() as u32;

        let passed = report.valid() && report.quality() >= o.threshold;
        all_passed &= passed;
        rows.push(SummaryRow::from_report(&report, &file, passed));

        match &report.lint {
            None => {
                let err = report.parse_error.as_deref().unwrap_or("unknown error");
                if github_fmt {
                    annotate("error", Some(&file), "pruf parse error", err);
                } else if text {
                    println!("\x1b[31mFAIL\x1b[0m {name} (parse error)");
                    println!("  \x1b[31mERROR\x1b[0m: {err}");
                }
            }
            Some(result) if github_fmt => {
                if !passed {
                    annotate(
                        "error",
                        Some(&file),
                        "pruf",
                        &format!(
                            "FAIL {name} (quality {} < {}, tokens {})",
                            result.quality_score, o.threshold, result.token_count
                        ),
                    );
                }
                for error in &result.errors {
                    annotate(
                        "error",
                        Some(&file),
                        &format!("pruf {}", error.code),
                        &with_fix(&error.message, error.fix.as_deref()),
                    );
                }
                for warning in &result.warnings {
                    annotate(
                        "warning",
                        Some(&file),
                        &format!("pruf {}", warning.code),
                        &with_fix(&warning.message, warning.fix.as_deref()),
                    );
                }
            }
            Some(result) if text => {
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
                    check::print_fix(error.fix.as_deref());
                }
            }
            Some(_) => {}
        }
        if report.lint.is_some()
            && let Ok(skill) = pruf_core::load_skill(skill_path)
        {
            parsed.push((rows.len() - 1, skill_path.clone(), skill));
        }
        reports.push(report);
    }

    // Smoke test phase (if harness specified)
    if let Some(ref harness_name) = o.harness {
        if text {
            println!();
            println!("Running smoke tests with harness: {}", harness_name);
        }

        let harness_type: HarnessType = harness_name
            .parse()
            .with_context(|| format!("Unknown harness: {}", harness_name))?;
        let harness = pruf_harness::create_harness(harness_type, HarnessConfig::default());
        crate::commands::warn_if_experimental(harness_type);

        if !harness.is_available().await {
            let (level, msg, runtime) = if o.skip_unavailable_harness {
                (
                    "warning",
                    format!(
                        "Harness '{harness_type}' is not available. Skipping smoke tests (--skip-unavailable-harness)."
                    ),
                    "skipped: harness not available",
                )
            } else {
                all_passed = false;
                (
                    "error",
                    format!(
                        "Harness '{harness_type}' is not available, so the smoke tests couldn't run. \
                         Install it, or pass --skip-unavailable-harness to lint only."
                    ),
                    "not run: harness not available",
                )
            };
            if github_fmt {
                annotate(level, None, "pruf smoke test", &msg);
            } else if o.format == Format::Gitlab {
                anstream::eprintln!("{msg}");
            } else if !text {
                notes.push(msg);
            } else if level == "error" {
                println!("  \x1b[31mERROR\x1b[0m: {msg}");
            } else {
                println!("  \x1b[33mWARN\x1b[0m: {msg}");
            }
            for (row, _, _) in &parsed {
                rows[*row].runtime = Some(runtime.to_string());
                rows[*row].passed &= o.skip_unavailable_harness;
            }
        } else {
            for (row, skill_path, skill) in &parsed {
                let file = discover::slash(skill_path);
                // Use first trigger as prompt, or a generic one
                let prompt = skill
                    .metadata
                    .triggers
                    .first()
                    .cloned()
                    .unwrap_or_else(|| format!("Use the {} skill", skill.name));

                if text {
                    print!("  Smoke test: {}...", skill.name);
                }

                let row = &mut rows[*row];
                match harness.execute_skill(skill, &prompt).await {
                    Ok(result) if result.triggered => {
                        row.runtime = Some("fired".into());
                        if text {
                            println!(
                                " \x1b[32mOK\x1b[0m ({:.1}s, {} tokens)",
                                result.latency_ms as f64 / 1000.0,
                                result.tokens_used
                            );
                        }
                    }
                    Ok(result) => {
                        all_passed = false;
                        row.passed = false;
                        row.runtime = Some("did not fire".into());
                        if github_fmt {
                            annotate(
                                "error",
                                Some(&file),
                                "pruf smoke test",
                                "Skill did not trigger",
                            );
                        } else if text {
                            println!(
                                " \x1b[31mFAIL\x1b[0m (not triggered, {:.1}s)",
                                result.latency_ms as f64 / 1000.0
                            );
                        }
                    }
                    Err(e) => {
                        all_passed = false;
                        row.passed = false;
                        row.runtime = Some(format!("error: {e}"));
                        if github_fmt {
                            annotate("error", Some(&file), "pruf smoke test", &e.to_string());
                        } else if text {
                            println!(" \x1b[31mERROR\x1b[0m: {}", e);
                        }
                    }
                }
            }
        }
    }

    if text {
        println!();
        println!(
            "Average quality score: {}",
            total_score / skills.len() as u32
        );
    }

    if let Some(file) = &o.summary {
        write_summary(file, &rows, o.threshold, &scan.problems)?;
    }

    if o.format == Format::Gitlab {
        print_json(&gitlab::local(
            &reports,
            o.threshold,
            &gitlab::root(&o.path)?,
        ))?;
    }
    if o.format == Format::Json {
        let summary = JsonSummary::of(
            rows.iter().map(|r| r.passed),
            reports.iter().map(|r| r.quality() as u32),
        );
        let skills = reports
            .into_iter()
            .zip(&rows)
            .map(|(report, row)| JsonSkill {
                report,
                passed: row.passed,
                runtime: row.runtime.clone(),
            })
            .collect();
        print_json(&JsonReport {
            passed: all_passed,
            threshold: o.threshold,
            path: discover::slash(&o.path),
            skills,
            summary,
            problems: scan.problems.clone(),
            notes,
        })?;
    }

    Ok(all_passed)
}

fn print_json(v: &impl Serialize) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(v)?);
    Ok(())
}

/// A finding's message with its fix, for annotations.
fn with_fix(message: &str, fix: Option<&str>) -> String {
    match fix {
        Some(f) => format!("{message}\nFix: {f}"),
        None => message.to_string(),
    }
}

/// Report what discovery couldn't scan. Returns false if anything was missed:
/// a partial scan must not pass the gate.
fn report_scan_problems(scan: &discover::Scan, format: Format) -> bool {
    for p in &scan.problems {
        let msg = format!("couldn't scan {p}; fix or remove it so every skill is checked");
        match format {
            Format::Github => annotate("error", None, "pruf incomplete scan", &msg),
            Format::Text => println!("\x1b[31mERROR\x1b[0m {msg}"),
            Format::Gitlab => anstream::eprintln!("{msg}"),
            // Listed under `problems`.
            Format::Json => {}
        }
    }
    scan.problems.is_empty()
}

/// Report that nothing was found. Returns whether that's acceptable. In JSON
/// mode the message goes into `notes`.
fn report_empty(o: &Options, notes: &mut Vec<String>) -> bool {
    if o.allow_empty {
        let msg = format!("No SKILL.md files found in {}", o.path.display());
        match o.format {
            Format::Text => println!("{msg}"),
            Format::Json => notes.push(msg),
            Format::Github | Format::Gitlab => {}
        }
        return true;
    }
    let msg = format!(
        "No SKILL.md files found in {}, so nothing was checked. \
         Point pruf ci at your skills, or pass --allow-empty if that's expected.",
        o.path.display()
    );
    match o.format {
        Format::Github => annotate("error", None, "pruf", &msg),
        Format::Gitlab => anstream::eprintln!("{msg}"),
        Format::Text => println!("\x1b[31mFAIL\x1b[0m {msg}"),
        Format::Json => notes.push(msg),
    }
    false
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
    /// Outcome of the runtime check, when one was asked for.
    runtime: Option<String>,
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
            runtime: None,
        }
    }
}

/// Append a markdown summary (for `$GITHUB_STEP_SUMMARY`) to `file`.
fn write_summary(
    file: &Path,
    rows: &[SummaryRow],
    threshold: u8,
    problems: &[String],
) -> Result<()> {
    use std::io::Write;
    let passing = rows.iter().filter(|r| r.passed).count();
    let runtime = rows.iter().any(|r| r.runtime.is_some());
    let mut md = String::new();
    if rows.is_empty() {
        md.push_str("### pruf: no SKILL.md files found\n");
    } else {
        md.push_str(&format!(
            "### pruf: {passing} of {} skill{} pass (quality threshold {threshold})\n\n",
            rows.len(),
            if rows.len() == 1 { "" } else { "s" }
        ));
        if runtime {
            md.push_str(
                "| | Skill | Quality | Tokens | Runtime | Top issue |\n|---|---|---:|---:|---|---|\n",
            );
        } else {
            md.push_str("| | Skill | Quality | Tokens | Top issue |\n|---|---|---:|---:|---|\n");
        }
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
            let runtime_cell = if runtime {
                format!(" {} |", md_cell(r.runtime.as_deref().unwrap_or("-")))
            } else {
                String::new()
            };
            md.push_str(&format!(
                "| {mark} | {} <br><sub>`{}`</sub> | {} | {} |{runtime_cell} {issue} |\n",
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
    if !problems.is_empty() {
        md.push_str("\n**Incomplete scan.** pruf couldn't read:\n\n");
        for p in problems {
            md.push_str(&format!("- {}\n", md_cell(p)));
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

/// Print a GitHub Actions workflow command, e.g.
/// `::error file=a/SKILL.md,title=pruf E002::message`.
fn annotate(level: &str, file: Option<&str>, title: &str, message: &str) {
    println!("{}", annotation(level, file, title, message));
}

fn annotation(level: &str, file: Option<&str>, title: &str, message: &str) -> String {
    let mut props = Vec::new();
    if let Some(f) = file {
        props.push(format!("file={}", gh_property(f)));
    }
    props.push(format!("title={}", gh_property(title)));
    format!("::{level} {}::{}", props.join(","), gh_escape(message))
}

/// Escape a GitHub Actions workflow-command message.
fn gh_escape(s: &str) -> String {
    s.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// Escape a workflow-command property value (`file=`, `title=`): like a
/// message, plus the `:` and `,` that separate properties.
fn gh_property(s: &str) -> String {
    gh_escape(s).replace(':', "%3A").replace(',', "%2C")
}

/// The directory cloud CI may upload from: the path itself, or a file's parent.
fn upload_root(path: &Path) -> Result<PathBuf> {
    let dir = if path.is_dir() {
        path
    } else {
        path.parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    };
    dir.canonicalize()
        .with_context(|| format!("couldn't resolve {}", dir.display()))
}

/// Why a discovered file won't be uploaded.
enum Rejected {
    /// It resolves outside the selected root (a symlink): a hard error.
    Outside(String),
    /// It isn't a SKILL.md: reported as a failing skill, not uploaded.
    NotASkill(String),
}

/// Read `file` for upload, refusing anything that resolves outside `root`
/// or doesn't parse at all.
fn upload_input(file: &Path, root: &Path) -> Result<crate::api::SkillInput, Rejected> {
    let real = file
        .canonicalize()
        .map_err(|e| Rejected::NotASkill(format!("couldn't resolve it: {e}")))?;
    if !real.starts_with(root) {
        return Err(Rejected::Outside(format!(
            "refusing to upload {}: it resolves to {}, outside {}. Cloud CI only uploads files \
             inside the path you pass; replace the link with the skill itself, or run without --cloud.",
            file.display(),
            real.display(),
            root.display()
        )));
    }
    let content = std::fs::read_to_string(&real)
        .map_err(|e| Rejected::NotASkill(format!("couldn't read it: {e}")))?;
    // A file inside the root is the user's own SKILL.md even without
    // frontmatter: upload it so the job reports E005 exactly as a local run.
    pruf_core::parse_skill(&content)
        .map_err(|e| Rejected::NotASkill(format!("not uploaded: {e}")))?;
    Ok(crate::api::SkillInput {
        path: discover::slash(file),
        content,
    })
}

/// Check that the job returned exactly one result per uploaded file.
fn reconcile(submitted: &[String], results: &[crate::api::CiFileResult]) -> Result<()> {
    let expected: HashSet<&str> = submitted.iter().map(String::as_str).collect();
    let mut seen = HashSet::new();
    let mut problems = Vec::new();
    for r in results {
        if !expected.contains(r.path.as_str()) {
            problems.push(format!("unexpected result for {}", r.path));
        } else if !seen.insert(r.path.as_str()) {
            problems.push(format!("duplicate results for {}", r.path));
        }
    }
    for p in submitted {
        if !seen.contains(p.as_str()) {
            problems.push(format!("no result for {p}"));
        }
    }
    anyhow::ensure!(
        problems.is_empty(),
        "the cloud CI job returned incomplete results ({}); not trusting it",
        problems.join("; ")
    );
    Ok(())
}

/// Run the checks on AgentSkillsPro: upload the SKILL.md files, poll the job,
/// report like a local run.
async fn run_cloud(o: &Options) -> Result<bool> {
    use crate::api::{CiFileResult, CiJobRequest, Client};

    let github_fmt = o.format == Format::Github;
    let text = o.format == Format::Text;
    // Decide what to upload before touching the network.
    let scan = discover::scan(&o.path)?;
    let mut notes = Vec::new();
    let mut all_passed = report_scan_problems(&scan, o.format);
    if scan.files.is_empty() {
        let passed = report_empty(o, &mut notes) && all_passed;
        if let Some(file) = &o.summary {
            write_summary(file, &[], o.threshold, &scan.problems)?;
        }
        if o.format == Format::Json {
            print_json(&serde_json::json!({
                "passed": passed,
                "threshold": o.threshold,
                "path": discover::slash(&o.path),
                "cloud": true,
                "job_id": null,
                "skills": [],
                "summary": JsonSummary::of(std::iter::empty(), std::iter::empty()),
                "problems": scan.problems,
                "notes": notes,
            }))?;
        }
        if o.format == Format::Gitlab {
            println!("[]");
        }
        return Ok(passed);
    }
    let mut job_id = None;
    let root = upload_root(&o.path)?;
    let mut skills = Vec::new();
    let mut rejected = Vec::new();
    for f in &scan.files {
        match upload_input(f, &root) {
            Ok(input) => skills.push(input),
            Err(Rejected::Outside(msg)) => anyhow::bail!(msg),
            Err(Rejected::NotASkill(reason)) => rejected.push(CiFileResult {
                path: discover::slash(f),
                name: None,
                valid: false,
                passed: false,
                quality_score: 0,
                token_count: 0,
                errors: vec![],
                warnings: vec![],
                parse_error: Some(reason),
                cells: vec![],
            }),
        }
    }

    let mut results = rejected;
    if !skills.is_empty() {
        let client = Client::from_env()?;
        if !client.has_token() {
            anyhow::bail!(
                "cloud CI needs an AgentSkillsPro account: run `pruf login` or set PRUF_API_KEY"
            );
        }
        client.require("pruf_ci").await?;

        let submitted: Vec<String> = skills.iter().map(|s| s.path.clone()).collect();
        let created = client
            .create_ci_job(&CiJobRequest {
                skills,
                threshold: o.threshold,
                prompts: vec![],
                harnesses: o.harness.clone().into_iter().collect(),
            })
            .await?;
        anstream::eprintln!("Cloud CI job {} ({})", created.job_id, client.base());
        job_id = Some(created.job_id.clone());

        let deadline = std::time::Instant::now() + o.timeout;
        let mut wait = std::time::Duration::from_secs(created.poll_after_secs.max(1));
        let job = loop {
            let job = client.ci_job(&created.job_id).await?;
            match job.status.as_str() {
                "completed" | "failed" => break job,
                _ if std::time::Instant::now() >= deadline => anyhow::bail!(
                    "job {} didn't finish within {}s (the queue may be busy); try again with a longer --timeout",
                    created.job_id,
                    o.timeout.as_secs()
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
        reconcile(&submitted, &job.results)?;
        // The job's own verdict can only make things stricter.
        all_passed &= job.passed != Some(false);
        results.extend(job.results);
        // Report in discovery order, like a local run.
        let order: Vec<String> = scan.files.iter().map(|f| discover::slash(f)).collect();
        results.sort_by_key(|r| order.iter().position(|p| *p == r.path));
    }
    all_passed &= results.iter().all(|r| r.passed);

    for r in &results {
        let name = r.name.clone().unwrap_or_else(|| r.path.clone());
        let file = Some(r.path.as_str());
        if github_fmt {
            if let Some(e) = &r.parse_error {
                annotate("error", file, "pruf parse error", e);
            }
            if !r.passed && r.parse_error.is_none() {
                annotate(
                    "error",
                    file,
                    "pruf",
                    &format!(
                        "FAIL {name} (quality {} < {}, tokens {})",
                        r.quality_score, o.threshold, r.token_count
                    ),
                );
            }
            for e in &r.errors {
                annotate(
                    "error",
                    file,
                    &format!("pruf {}", e.code),
                    &with_fix(&e.message, e.fix.as_deref()),
                );
            }
            for w in &r.warnings {
                annotate(
                    "warning",
                    file,
                    &format!("pruf {}", w.code),
                    &with_fix(&w.message, w.fix.as_deref()),
                );
            }
            for c in r.cells.iter().filter(|c| c.status == "ok") {
                if let Some(rate) = c.trigger_rate {
                    annotate(
                        "notice",
                        file,
                        &format!("pruf {}/{}", c.harness, c.model),
                        &format!("fired in {:.0}% of {} runs", rate * 100.0, c.runs),
                    );
                }
            }
        } else if text {
            let status = if r.passed {
                "\x1b[32mPASS\x1b[0m"
            } else {
                "\x1b[31mFAIL\x1b[0m"
            };
            if r.parse_error.is_some() {
                println!("{status} {name} (parse error)");
            } else {
                println!(
                    "{status} {name} (score: {}, tokens: {})",
                    r.quality_score, r.token_count
                );
            }
            if let Some(e) = &r.parse_error {
                println!("  \x1b[31mERROR\x1b[0m [parse]: {e}");
            }
            for e in &r.errors {
                println!("  \x1b[31mERROR\x1b[0m [{}]: {}", e.code, e.message);
                check::print_fix(e.fix.as_deref());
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
    if let Some(file) = &o.summary {
        let rows: Vec<SummaryRow> = results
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
                runtime: (!r.cells.is_empty()).then(|| {
                    r.cells
                        .iter()
                        .map(|c| match (c.status.as_str(), c.trigger_rate) {
                            ("ok", Some(rate)) => {
                                format!("{}/{}: fired {:.0}%", c.harness, c.model, rate * 100.0)
                            }
                            (status, _) => format!("{}/{}: {status}", c.harness, c.model),
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                }),
            })
            .collect();
        write_summary(file, &rows, o.threshold, &scan.problems)?;
    }
    if o.format == Format::Gitlab {
        print_json(&gitlab::cloud(
            &results,
            o.threshold,
            &gitlab::root(&o.path)?,
        ))?;
    }
    if o.format == Format::Json {
        let summary = JsonSummary::of(
            results.iter().map(|r| r.passed),
            results
                .iter()
                .filter(|r| r.parse_error.is_none())
                .map(|r| r.quality_score as u32),
        );
        print_json(&serde_json::json!({
            "passed": all_passed,
            "threshold": o.threshold,
            "path": discover::slash(&o.path),
            "cloud": true,
            "job_id": job_id,
            "skills": results,
            "summary": summary,
            "problems": scan.problems,
            "notes": notes,
        }))?;
    }
    Ok(all_passed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_escape_separators_and_newlines() {
        let line = annotation(
            "error",
            Some("a,b:c\n::warning ::injected/SKILL.md"),
            "pruf E002",
            "50% done\nnext",
        );
        assert_eq!(
            line,
            "::error file=a%2Cb%3Ac%0A%3A%3Awarning %3A%3Ainjected/SKILL.md,title=pruf E002::50%25 done%0Anext"
        );
        assert_eq!(line.lines().count(), 1);
    }

    fn result(path: &str) -> crate::api::CiFileResult {
        serde_json::from_value(serde_json::json!({ "path": path })).unwrap()
    }

    #[test]
    fn reconcile_requires_one_result_per_file() {
        let sent = vec!["a/SKILL.md".to_string(), "b/SKILL.md".to_string()];
        assert!(reconcile(&sent, &[result("a/SKILL.md"), result("b/SKILL.md")]).is_ok());
        let missing = reconcile(&sent, &[result("a/SKILL.md")]).unwrap_err();
        assert!(missing.to_string().contains("no result for b/SKILL.md"));
        let dup = reconcile(
            &sent,
            &[
                result("a/SKILL.md"),
                result("a/SKILL.md"),
                result("b/SKILL.md"),
            ],
        )
        .unwrap_err();
        assert!(dup.to_string().contains("duplicate"));
        let extra = reconcile(
            &sent,
            &[
                result("a/SKILL.md"),
                result("b/SKILL.md"),
                result("c/SKILL.md"),
            ],
        )
        .unwrap_err();
        assert!(
            extra
                .to_string()
                .contains("unexpected result for c/SKILL.md")
        );
        assert!(reconcile(&sent, &[]).is_err());
    }
}
