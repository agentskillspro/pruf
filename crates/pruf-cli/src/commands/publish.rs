//! `pruf publish` command

use anyhow::{Context, Result};
use std::path::PathBuf;
use std::process::Command;

use crate::auth;

#[derive(serde::Serialize)]
struct PublishPayload {
    name: String,
    description: String,
    content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    git_url: Option<String>,
}

/// Try to extract the remote origin URL from the git repo containing `path`.
fn git_remote_url(path: &std::path::Path) -> Option<String> {
    let dir = if path.is_dir() { path } else { path.parent()? };
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .current_dir(dir)
        .output()
        .ok()?;
    if output.status.success() {
        let url = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if url.is_empty() {
            None
        } else {
            Some(url)
        }
    } else {
        None
    }
}

/// Parse a SKILL.md file, extracting name (first H1) and description (first paragraph).
fn parse_skill_md(content: &str) -> (String, String) {
    let mut name = String::new();
    let mut description = String::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if name.is_empty() {
            if let Some(h1) = trimmed.strip_prefix("# ") {
                name = h1.trim().to_string();
                continue;
            }
        }
        if !name.is_empty() && description.is_empty() && !trimmed.is_empty() {
            description = trimmed.to_string();
        }
        if !name.is_empty() && !description.is_empty() {
            break;
        }
    }

    if name.is_empty() {
        name = "unnamed-skill".to_string();
    }
    (name, description)
}

pub async fn run(path: PathBuf, json: bool) -> Result<()> {
    let creds = auth::load_credentials().context(
        "Not logged in. Run `pruf login` first.",
    )?;

    // Resolve the SKILL.md file
    let skill_path = if path.is_dir() {
        path.join("SKILL.md")
    } else {
        path.clone()
    };

    let content = std::fs::read_to_string(&skill_path)
        .with_context(|| format!("Could not read {}", skill_path.display()))?;

    let (name, description) = parse_skill_md(&content);
    let git_url = git_remote_url(&skill_path);

    let payload = PublishPayload {
        name: name.clone(),
        description,
        content,
        git_url,
    };

    let client = reqwest::Client::new();
    let url = format!("{}/api/skills", creds.endpoint);

    let resp = client
        .post(&url)
        .bearer_auth(&creds.api_key)
        .json(&payload)
        .send()
        .await
        .context("Failed to connect to pruf.dev")?;

    let status = resp.status();

    if status == reqwest::StatusCode::UNAUTHORIZED {
        anyhow::bail!("Authentication failed. Run `pruf login` to re-authenticate.");
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .context("Failed to parse response from server")?;

    if !status.is_success() {
        let msg = body
            .get("error")
            .and_then(|v| v.as_str())
            .or_else(|| body.get("message").and_then(|v| v.as_str()))
            .unwrap_or("Unknown error");
        anyhow::bail!("Publish failed (HTTP {}): {}", status.as_u16(), msg);
    }

    if json {
        println!("{}", serde_json::to_string_pretty(&body)?);
    } else {
        let skill_url = body
            .get("url")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
            .or_else(|| {
                body.get("slug")
                    .and_then(|v| v.as_str())
                    .map(|s| format!("{}/skills/{}", creds.endpoint, s))
            })
            .unwrap_or_else(|| format!("{}/skills/{}", creds.endpoint, name));

        println!("Published successfully!");
        println!("  {}", skill_url);
    }

    Ok(())
}
