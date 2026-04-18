//! `pruf install` command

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
struct InstallInfo {
    git_url: String,
    file_path: String,
    version: String,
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

/// Get today's date as YYYY-MM-DD using the `date` command.
fn today_string() -> String {
    let output = std::process::Command::new("date")
        .args(["+%Y-%m-%d"])
        .output();
    match output {
        Ok(o) if o.status.success() => {
            String::from_utf8_lossy(&o.stdout).trim().to_string()
        }
        _ => "unknown".to_string(),
    }
}

pub async fn run(name: String, json: bool) -> Result<()> {
    let creds = auth::load_credentials().context(
        "Not logged in. Run `pruf login` first.",
    )?;

    let client = reqwest::Client::new();
    let url = format!("{}/api/skills/{}/install", creds.endpoint, name);

    let resp = client
        .get(&url)
        .bearer_auth(&creds.api_key)
        .send()
        .await
        .context("Failed to connect to pruf.dev")?;

    let status = resp.status();

    if status == reqwest::StatusCode::UNAUTHORIZED {
        anyhow::bail!("Authentication failed. Run `pruf login` to re-authenticate.");
    }

    if !status.is_success() {
        let body: serde_json::Value = resp.json().await.unwrap_or_default();
        let msg = body
            .get("error")
            .and_then(|v| v.as_str())
            .unwrap_or("Unknown error");
        anyhow::bail!("Install failed (HTTP {}): {}", status.as_u16(), msg);
    }

    let info: InstallInfo = resp
        .json()
        .await
        .context("Failed to parse install info from server")?;

    // Create skills/ directory if needed
    let skills_dir = PathBuf::from("skills");
    std::fs::create_dir_all(&skills_dir)?;

    // Download the SKILL.md from the git repo using raw URL or git archive
    let skill_content = download_skill_file(&info.git_url, &info.file_path).await?;

    let dest = skills_dir.join(format!("{}.md", name));
    std::fs::write(&dest, &skill_content)
        .with_context(|| format!("Failed to write {}", dest.display()))?;

    // Update installed.json
    let mut record = load_installed();
    // Remove existing entry if present
    record.skills.retain(|s| s.name != name);
    record.skills.push(InstalledSkill {
        name: name.clone(),
        version: info.version.clone(),
        source: info.git_url.clone(),
        installed_at: today_string(),
    });
    save_installed(&record)?;

    if json {
        let output = serde_json::json!({
            "name": name,
            "version": info.version,
            "source": info.git_url,
            "path": dest.display().to_string(),
        });
        println!("{}", serde_json::to_string_pretty(&output)?);
    } else {
        println!("Installed {} v{}", name, info.version);
        println!("  -> {}", dest.display());
    }

    Ok(())
}

/// Download a skill file from a git repository.
/// Tries `git archive` first, then falls back to constructing a raw URL.
async fn download_skill_file(git_url: &str, file_path: &str) -> Result<String> {
    // Try git archive first
    let output = std::process::Command::new("git")
        .args(["archive", "--remote", git_url, "HEAD", file_path])
        .output();

    if let Ok(o) = output {
        if o.status.success() {
            // git archive outputs a tar; extract the file content
            // Fall through to raw URL approach for simplicity
            let _ = o;
        }
    }

    // Build a raw file URL for common hosts
    let raw_url = if git_url.contains("github.com") {
        let base = git_url
            .trim_end_matches(".git")
            .replace("git@github.com:", "https://github.com/");
        format!(
            "{}/raw/main/{}",
            base,
            file_path.trim_start_matches('/')
        )
    } else if git_url.contains("gitlab.com") {
        let base = git_url
            .trim_end_matches(".git")
            .replace("git@gitlab.com:", "https://gitlab.com/");
        format!(
            "{}/-/raw/main/{}",
            base,
            file_path.trim_start_matches('/')
        )
    } else {
        // Generic: assume the URL is directly fetchable or try as-is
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
