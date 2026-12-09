//! `pruf update` command

use anstream::{print, println};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::auth;

#[derive(Debug, Serialize, Deserialize)]
struct InstallRecord {
    skills: Vec<InstalledSkill>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct InstalledSkill {
    name: String,
    version: String,
    source: String,
    installed_at: String,
}

#[derive(Debug, Deserialize)]
struct SkillInfo {
    #[serde(default)]
    version: String,
    #[serde(default)]
    git_url: String,
    #[serde(default)]
    file_path: String,
}

fn installed_json_path() -> PathBuf {
    let home = dirs::home_dir().expect("could not determine home directory");
    home.join(".pruf").join("installed.json")
}

fn load_installed() -> InstallRecord {
    let path = installed_json_path();
    if let Ok(data) = std::fs::read_to_string(&path) {
        serde_json::from_str(&data).unwrap_or(InstallRecord { skills: vec![] })
    } else {
        InstallRecord { skills: vec![] }
    }
}

fn save_installed(record: &InstallRecord) -> Result<()> {
    let path = installed_json_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let data = serde_json::to_string_pretty(record)?;
    std::fs::write(&path, data)?;
    Ok(())
}

fn today_string() -> String {
    let output = std::process::Command::new("date")
        .args(["+%Y-%m-%d"])
        .output();
    match output {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        _ => "unknown".to_string(),
    }
}

pub async fn run(skill_name: Option<String>, json: bool) -> Result<()> {
    let creds = auth::load_credentials().context("Not logged in. Run `pruf login` first.")?;

    let mut record = load_installed();

    if record.skills.is_empty() {
        if json {
            println!("{{\"updated\": []}}");
        } else {
            println!("No installed skills found. Use `pruf install <name>` to install skills.");
        }
        return Ok(());
    }

    // Filter to specific skill if name given
    let skills_to_check: Vec<InstalledSkill> = if let Some(ref name) = skill_name {
        record
            .skills
            .iter()
            .filter(|s| s.name == *name)
            .cloned()
            .collect()
    } else {
        record.skills.clone()
    };

    if skills_to_check.is_empty()
        && let Some(ref name) = skill_name
    {
        anyhow::bail!("Skill '{}' is not installed.", name);
    }

    let client = reqwest::Client::new();
    let mut updated: Vec<serde_json::Value> = Vec::new();

    for skill in &skills_to_check {
        let url = format!("{}/api/skills/{}", creds.endpoint, skill.name);

        let resp = client
            .get(&url)
            .bearer_auth(&creds.api_key)
            .send()
            .await
            .context("Failed to connect to pruf.dev")?;

        if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
            anyhow::bail!("Authentication failed. Run `pruf login` to re-authenticate.");
        }

        if !resp.status().is_success() {
            if !json {
                println!(
                    "  \x1b[33mWARN\x1b[0m: Could not check {} (HTTP {})",
                    skill.name,
                    resp.status().as_u16()
                );
            }
            continue;
        }

        let info: SkillInfo = match resp.json().await {
            Ok(i) => i,
            Err(e) => {
                if !json {
                    println!(
                        "  \x1b[33mWARN\x1b[0m: Failed to parse info for {}: {}",
                        skill.name, e
                    );
                }
                continue;
            }
        };

        if info.version != skill.version && !info.version.is_empty() {
            if !json {
                print!(
                    "  Updating {} v{} -> v{}...",
                    skill.name, skill.version, info.version
                );
            }

            // Download the updated file
            match download_skill_file(&info.git_url, &info.file_path).await {
                Ok(content) => {
                    let skills_dir = PathBuf::from("skills");
                    std::fs::create_dir_all(&skills_dir)?;
                    let dest = skills_dir.join(format!("{}.md", skill.name));
                    std::fs::write(&dest, &content)?;

                    // Update record
                    if let Some(entry) = record.skills.iter_mut().find(|s| s.name == skill.name) {
                        entry.version = info.version.clone();
                        entry.source = info.git_url.clone();
                        entry.installed_at = today_string();
                    }

                    updated.push(serde_json::json!({
                        "name": skill.name,
                        "old_version": skill.version,
                        "new_version": info.version,
                    }));

                    if !json {
                        println!(" \x1b[32mOK\x1b[0m");
                    }
                }
                Err(e) => {
                    if !json {
                        println!(" \x1b[31mFAILED\x1b[0m: {}", e);
                    }
                }
            }
        } else if !json {
            println!("  {} v{} is up to date", skill.name, skill.version);
        }
    }

    save_installed(&record)?;

    if json {
        let output = serde_json::json!({ "updated": updated });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else if updated.is_empty() {
        println!("All skills are up to date.");
    } else {
        println!("{} skill(s) updated.", updated.len());
    }

    Ok(())
}

async fn download_skill_file(git_url: &str, file_path: &str) -> Result<String> {
    if git_url.is_empty() {
        anyhow::bail!("No git URL available for this skill");
    }

    let raw_url = if git_url.contains("github.com") {
        let base = git_url
            .trim_end_matches(".git")
            .replace("git@github.com:", "https://github.com/");
        format!("{}/raw/main/{}", base, file_path.trim_start_matches('/'))
    } else if git_url.contains("gitlab.com") {
        let base = git_url
            .trim_end_matches(".git")
            .replace("git@gitlab.com:", "https://gitlab.com/");
        format!("{}/-/raw/main/{}", base, file_path.trim_start_matches('/'))
    } else {
        format!(
            "{}/raw/main/{}",
            git_url.trim_end_matches(".git"),
            file_path.trim_start_matches('/')
        )
    };

    let client = reqwest::Client::new();
    let resp = client
        .get(&raw_url)
        .send()
        .await
        .with_context(|| format!("Failed to download from {}", raw_url))?;

    if !resp.status().is_success() {
        anyhow::bail!(
            "Failed to download SKILL.md from {} (HTTP {})",
            raw_url,
            resp.status().as_u16()
        );
    }

    let content = resp.text().await?;
    Ok(content)
}
