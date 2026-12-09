//! Check/lint command

use anyhow::Result;
use pruf_core::{LintConfig, lint_skill, parse_skill};
use std::path::{Path, PathBuf};

pub async fn run(path: PathBuf, format: String, max_tokens: Option<usize>) -> Result<()> {
    let skills = find_skills(&path)?;

    if skills.is_empty() {
        println!("No SKILL.md files found in {:?}", path);
        return Ok(());
    }

    let mut config = LintConfig::default();
    if let Some(mt) = max_tokens {
        config.max_tokens = mt;
    }
    let mut all_valid = true;

    for skill_path in &skills {
        let content = std::fs::read_to_string(skill_path)?;
        let skill = parse_skill(&content)?;
        let result = lint_skill(&skill, &config);

        if !result.valid {
            all_valid = false;
        }

        if format == "json" {
            println!("{}", serde_json::to_string_pretty(&result)?);
        } else {
            print_result(skill_path, &skill.name, &result);
        }
    }

    if !all_valid {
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
        // Look for SKILL.md files recursively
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
            // Skip hidden directories and common non-skill directories
            let name = entry_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("");
            if !name.starts_with('.') && name != "node_modules" && name != "target" {
                files.extend(walkdir(&entry_path)?);
            }
        } else {
            files.push(entry_path);
        }
    }

    Ok(files)
}

fn print_result(path: &Path, name: &str, result: &pruf_core::LintResult) {
    let status = if result.valid { "PASS" } else { "FAIL" };
    let status_color = if result.valid { "\x1b[32m" } else { "\x1b[31m" };

    println!(
        "\n{}{}\x1b[0m {} ({})",
        status_color,
        status,
        name,
        path.display()
    );
    println!(
        "  Tokens: {} | Quality: {}/100",
        result.token_count, result.quality_score
    );

    for error in &result.errors {
        println!("  \x1b[31mERROR\x1b[0m [{}]: {}", error.code, error.message);
    }

    for warning in &result.warnings {
        println!(
            "  \x1b[33mWARN\x1b[0m  [{}]: {}",
            warning.code, warning.message
        );
    }
}
