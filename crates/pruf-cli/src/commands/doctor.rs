//! `pruf` / `pruf doctor`: a health check of every skill an agent would see.
//!
//! Offline and zero-config: finds the project's skills and your personal ones
//! (Claude Code and Codex locations; see `discover::installed`), lints
//! them, flags skills that compete for the same prompts, and suggests the next
//! command to run.

use anstream::println;
use anyhow::Result;
use pruf_core::{LintConfig, Skill, find_conflicts, parse_skill};
use serde::Serialize;
use std::path::{Path, PathBuf};

use crate::commands::check::{FileReport, lint_file};
use crate::discover::{self, Found, Source};

const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const RED: &str = "\x1b[31m";
const GREEN: &str = "\x1b[32m";
const YELLOW: &str = "\x1b[33m";
const CYAN: &str = "\x1b[36m";
const RESET: &str = "\x1b[0m";

const DOCS: &str = "https://pruf.agentskillspro.com/docs/";

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Status {
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Serialize)]
struct Row {
    #[serde(rename = "display_path")]
    path: String,
    source: &'static str,
    /// The agent that loads it from there (`claude-code`, `codex`), if any.
    agent: Option<&'static str>,
    status: Status,
    #[serde(flatten)]
    report: FileReport,
}

#[derive(Debug, Serialize)]
struct ConflictRow {
    a: String,
    b: String,
    /// Keyword overlap of the two skills' names and descriptions.
    overlap: f64,
    /// An example prompt both match (what why-not --all reports for it).
    #[serde(skip_serializing_if = "Option::is_none")]
    prompt: Option<String>,
}

#[derive(Debug, Serialize)]
struct Report {
    skills: Vec<Row>,
    conflicts: Vec<ConflictRow>,
    /// How `overlap` is measured, and the cut-off used.
    conflict_measure: &'static str,
    conflict_threshold: f64,
    next_steps: Vec<String>,
}

const CONFLICT_MEASURE: &str = "keyword_overlap";

/// Returns whether every skill is free of errors.
pub async fn run(path: Option<PathBuf>, conflict_threshold: f64, json: bool) -> Result<bool> {
    let cwd = std::env::current_dir()?;
    let home = crate::discover::home_dir();
    let base = path.clone().unwrap_or_else(|| cwd.clone());

    let found: Vec<Found> = match &path {
        Some(p) => discover::skill_files(p)?
            .into_iter()
            .map(|path| Found {
                path,
                source: Source::Project,
            })
            .collect(),
        None => discover::installed(&cwd, home.as_deref()),
    };

    if found.is_empty() {
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&Report {
                    skills: vec![],
                    conflicts: vec![],
                    conflict_measure: CONFLICT_MEASURE,
                    conflict_threshold,
                    next_steps: vec![],
                })?
            );
        } else {
            print_nothing_found(&base, path.is_none(), home.as_deref());
        }
        return Ok(true);
    }

    let config = LintConfig::default();
    let rows: Vec<Row> = found
        .iter()
        .map(|f| {
            let report = lint_file(&f.path, &config);
            let status = match &report.lint {
                Some(l) if !l.valid => Status::Fail,
                Some(l) if !l.warnings.is_empty() => Status::Warn,
                Some(_) => Status::Pass,
                None => Status::Fail,
            };
            Row {
                path: discover::display_path(&f.path, &base, home.as_deref()),
                source: match f.source {
                    Source::Project => "project",
                    Source::User => "personal",
                },
                agent: discover::agent_for(&f.path),
                status,
                report,
            }
        })
        .collect();

    // Conflicts among skills that parsed.
    let parsed: Vec<(usize, Skill)> = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.report.lint.is_some())
        .filter_map(|(i, _)| {
            let content = std::fs::read_to_string(&found[i].path).ok()?;
            Some((i, parse_skill(&content).ok()?))
        })
        .collect();
    let refs: Vec<&Skill> = parsed.iter().map(|(_, s)| s).collect();
    let conflicts: Vec<ConflictRow> = find_conflicts(&refs, conflict_threshold)
        .into_iter()
        // Skills only compete if the same agent loads both: a skill installed
        // for Claude Code (.claude/skills) and for Codex (.agents/skills), as
        // `pruf init` does, isn't a conflict.
        .filter(|c| {
            let (a, b) = (rows[parsed[c.a].0].agent, rows[parsed[c.b].0].agent);
            a.is_none() || b.is_none() || a == b
        })
        .map(|c| ConflictRow {
            a: rows[parsed[c.a].0].path.clone(),
            b: rows[parsed[c.b].0].path.clone(),
            overlap: (c.overlap * 100.0).round() / 100.0,
            prompt: c.prompt,
        })
        .collect();

    let next_steps = next_steps(&rows, &conflicts, &parsed);
    let all_ok = rows.iter().all(|r| r.status != Status::Fail);
    let report = Report {
        skills: rows,
        conflicts,
        conflict_measure: CONFLICT_MEASURE,
        conflict_threshold,
        next_steps,
    };

    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_report(&report);
    }
    Ok(all_ok)
}

fn next_steps(rows: &[Row], conflicts: &[ConflictRow], parsed: &[(usize, Skill)]) -> Vec<String> {
    let mut steps = Vec::new();

    if let Some(r) = rows.iter().find(|r| r.status == Status::Fail) {
        steps.push(format!("Fix {}: pruf check {}", skill_label(r), r.path));
    }

    if let Some(c) = conflicts.first() {
        let dir = skill_dir(&c.a);
        let prompt = c.prompt.as_deref().unwrap_or("<a prompt meant for it>");
        steps.push(format!(
            "Separate overlapping skills: pruf why-not {dir} \"{prompt}\" --all"
        ));
    } else if let Some((i, skill)) = parsed.first() {
        let example = skill
            .metadata
            .triggers
            .first()
            .cloned()
            .unwrap_or_else(|| "<a prompt that should use it>".to_string());
        steps.push(format!(
            "See whether {} fires for a prompt: pruf why-not {} \"{}\"",
            skill.name,
            skill_dir(&rows[*i].path),
            example
        ));
    }

    steps.push("Block broken skills in CI: pruf ci --format github".to_string());
    steps.truncate(3);
    steps
}

fn skill_label(r: &Row) -> String {
    r.report.name.clone().unwrap_or_else(|| r.path.clone())
}

/// `foo/SKILL.md` -> `foo` (why-not accepts the directory).
fn skill_dir(path: &str) -> String {
    let p = Path::new(path);
    match p.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.display().to_string(),
        _ => path.to_string(),
    }
}

fn print_report(report: &Report) {
    let n = report.skills.len();
    let personal = report
        .skills
        .iter()
        .filter(|r| r.source == "personal")
        .count();
    let summary = if personal > 0 {
        format!(
            " {DIM}({} project, {} personal){RESET}",
            n - personal,
            personal
        )
    } else {
        String::new()
    };
    println!(
        "\n{BOLD}pruf{RESET} skills health check {DIM}·{RESET} {n} skill{}{summary}\n",
        if n == 1 { "" } else { "s" }
    );

    let name_w = report
        .skills
        .iter()
        .map(|r| skill_label(r).chars().count())
        .max()
        .unwrap_or(5)
        .clamp(5, 32);

    println!(
        "  {DIM}{:<6} {:<name_w$} {:>7} {:>7}  {}{RESET}",
        "STATUS", "SKILL", "QUALITY", "TOKENS", "TOP ISSUE"
    );
    for r in &report.skills {
        let (label, color) = match r.status {
            Status::Pass => ("PASS", GREEN),
            Status::Warn => ("WARN", YELLOW),
            Status::Fail => ("FAIL", RED),
        };
        let name = truncate(&skill_label(r), name_w);
        let (quality, tokens) = match &r.report.lint {
            Some(l) => (l.quality_score.to_string(), l.token_count.to_string()),
            None => ("-".into(), "-".into()),
        };
        println!(
            "  {color}{label:<6}{RESET} {name:<name_w$} {quality:>7} {tokens:>7}  {}",
            top_issue(r)
        );
    }

    if !report.conflicts.is_empty() {
        println!("\n{BOLD}Skills competing for the same prompts{RESET}");
        for c in &report.conflicts {
            println!(
                "  {YELLOW}{}{RESET}  {DIM}<->{RESET}  {YELLOW}{}{RESET}  {DIM}keyword overlap {:.2}{RESET}",
                skill_dir(&c.a),
                skill_dir(&c.b),
                c.overlap
            );
            if let Some(p) = &c.prompt {
                println!("    {DIM}both match{RESET} \"{p}\"");
            }
        }
        println!(
            "  {DIM}Keyword overlap: the share of one skill's key words (name and description) the\n  \
             other also uses, reported at {:.2} or more (--conflict-threshold). It measures wording,\n  \
             not meaning: skills meant to work together share words too. If they compete, say when\n  \
             to use each one instead of the other, but keep the words users type for both (check\n  \
             each with why-not --all).{RESET}",
            report.conflict_threshold
        );
    }

    let fails = report
        .skills
        .iter()
        .filter(|r| r.status == Status::Fail)
        .count();
    let warns = report
        .skills
        .iter()
        .filter(|r| r.status == Status::Warn)
        .count();
    println!(
        "\n  {GREEN}{} passing{RESET}  {YELLOW}{warns} with warnings{RESET}  {RED}{fails} failing{RESET}  {YELLOW}{} conflict{}{RESET}",
        n - fails - warns,
        report.conflicts.len(),
        if report.conflicts.len() == 1 { "" } else { "s" }
    );

    println!("\n{BOLD}Next{RESET}");
    for step in &report.next_steps {
        match step.split_once(": ") {
            Some((what, cmd)) => println!("  {DIM}→{RESET} {what}: {CYAN}{cmd}{RESET}"),
            None => println!("  {DIM}→{RESET} {step}"),
        }
    }
    println!();
}

fn top_issue(r: &Row) -> String {
    if let Some(e) = &r.report.parse_error {
        return format!("{RED}parse{RESET} {}", truncate(e, 64));
    }
    let Some(l) = &r.report.lint else {
        return String::new();
    };
    if let Some(e) = l.errors.first() {
        format!("{RED}{}{RESET} {}", e.code, truncate(&e.message, 64))
    } else if let Some(w) = l.warnings.first() {
        format!("{YELLOW}{}{RESET} {}", w.code, truncate(&w.message, 64))
    } else {
        String::new()
    }
}

pub(crate) fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn print_nothing_found(base: &Path, default_scan: bool, home: Option<&Path>) {
    println!("\n{BOLD}pruf{RESET} found no SKILL.md files.\n");
    println!("  Looked in:");
    let places = if default_scan {
        discover::searched_locations(base, home)
    } else {
        vec![base.to_path_buf()]
    };
    for p in places {
        println!("    {DIM}{}{RESET}", p.display());
    }
    println!("\n  A skill is a folder with a SKILL.md file:");
    println!("    {CYAN}.claude/skills/my-skill/SKILL.md{RESET}   {DIM}(Claude Code){RESET}");
    println!("    {CYAN}.agents/skills/my-skill/SKILL.md{RESET}   {DIM}(Codex){RESET}");
    println!("\n  Docs: {DOCS}getting-started/\n");
}
