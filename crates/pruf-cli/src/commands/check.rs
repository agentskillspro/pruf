//! Check/lint command

use anstream::println;
use anyhow::Result;
use pruf_core::{LintConfig, LintResult, lint_skill_at, parse_skill};
use serde::Serialize;
use std::path::{Path, PathBuf};

use crate::discover;

/// Lint outcome for one SKILL.md file.
#[derive(Debug, Serialize)]
pub struct FileReport {
    pub path: PathBuf,
    pub name: Option<String>,
    /// Set when the file couldn't be read or parsed.
    pub parse_error: Option<String>,
    #[serde(flatten)]
    pub lint: Option<LintResult>,
}

impl FileReport {
    pub fn valid(&self) -> bool {
        self.lint.as_ref().is_some_and(|l| l.valid)
    }

    pub fn quality(&self) -> u8 {
        self.lint.as_ref().map_or(0, |l| l.quality_score)
    }
}

/// Read, parse and lint one file. Never fails: problems become a report.
pub fn lint_file(path: &Path, config: &LintConfig) -> FileReport {
    let parsed = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|c| parse_skill(&c).map_err(|e| e.to_string()));
    match parsed {
        Ok(skill) => FileReport {
            path: path.to_path_buf(),
            lint: Some(lint_skill_at(&skill, config, path)),
            name: Some(skill.name),
            parse_error: None,
        },
        Err(e) => FileReport {
            path: path.to_path_buf(),
            name: None,
            parse_error: Some(e),
            lint: None,
        },
    }
}

/// `check --format`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Format {
    /// Human-readable report
    Text,
    /// One JSON array with a report per file
    Json,
}

/// Returns whether every skill passed.
pub async fn run(path: Option<PathBuf>, format: Format, max_tokens: Option<usize>) -> Result<bool> {
    let skills = match &path {
        Some(p) => discover::skill_files(p)?,
        None => {
            let cwd = std::env::current_dir()?;
            discover::installed(&cwd, crate::discover::home_dir().as_deref())
                .into_iter()
                .map(|f| f.path)
                .collect()
        }
    };

    let mut config = LintConfig::default();
    if let Some(mt) = max_tokens {
        config.max_tokens = mt;
    }

    let reports: Vec<FileReport> = skills.iter().map(|p| lint_file(p, &config)).collect();
    let all_valid = reports.iter().all(FileReport::valid);

    if format == Format::Json {
        println!("{}", serde_json::to_string_pretty(&reports)?);
        return Ok(all_valid);
    }

    if reports.is_empty() {
        let where_ = path.map_or_else(
            || {
                "the project (.claude/skills, .agents/skills) or your personal skills \
                 (~/.claude/skills, ~/.agents/skills, ~/.codex/skills)"
                    .to_string()
            },
            |p| p.display().to_string(),
        );
        println!("No SKILL.md files found in {where_}.");
        return Ok(true);
    }

    for report in &reports {
        print_report(report);
    }
    Ok(all_valid)
}

fn print_report(report: &FileReport) {
    let path = discover::slash(&report.path);
    let Some(result) = &report.lint else {
        println!("\n\x1b[31mFAIL\x1b[0m {path}");
        println!(
            "  \x1b[31mERROR\x1b[0m [parse]: {}",
            report.parse_error.as_deref().unwrap_or("unknown error")
        );
        return;
    };

    let (status, color) = if result.valid {
        ("PASS", "\x1b[32m")
    } else {
        ("FAIL", "\x1b[31m")
    };
    println!(
        "\n{color}{status}\x1b[0m {} ({path})",
        report.name.as_deref().unwrap_or("?")
    );
    println!(
        "  Tokens: {} | Quality: {}/100",
        result.token_count, result.quality_score
    );
    for error in &result.errors {
        println!("  \x1b[31mERROR\x1b[0m [{}]: {}", error.code, error.message);
        print_fix(error.fix.as_deref());
    }
    for warning in &result.warnings {
        println!(
            "  \x1b[33mWARN\x1b[0m  [{}]: {}",
            warning.code, warning.message
        );
        print_fix(warning.fix.as_deref());
    }
}

/// An indented `fix:` line under a finding; multi-line fixes stay aligned.
pub fn print_fix(fix: Option<&str>) {
    if let Some(fix) = fix {
        let mut lines = fix.lines();
        if let Some(first) = lines.next() {
            println!("         \x1b[2mfix:\x1b[0m {first}");
        }
        for line in lines {
            println!("              {line}");
        }
    }
}
