//! `pruf search` command

use anstream::println;
use anyhow::{Context, Result};

use crate::auth;

pub async fn run(query: String, json: bool, limit: usize) -> Result<()> {
    let creds = auth::load_credentials().context("Not logged in. Run `pruf login` first.")?;

    let client = reqwest::Client::new();
    let url = format!(
        "{}/api/skills/search?q={}&limit={}",
        creds.endpoint,
        urlencoded(&query),
        limit
    );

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
        anyhow::bail!("Search failed (HTTP {}): {}", status.as_u16(), msg);
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .context("Failed to parse search results")?;

    if json {
        println!("{}", serde_json::to_string_pretty(&body)?);
        return Ok(());
    }

    // Display as a list
    let skills = body
        .get("skills")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    if skills.is_empty() {
        println!("No skills found matching \"{}\"", query);
        return Ok(());
    }

    println!("Search results for \"{}\":", query);
    println!();

    for skill in &skills {
        let name = skill
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let author = skill.get("author").and_then(|v| v.as_str()).unwrap_or("-");
        let description = skill
            .get("description")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let score = skill
            .get("quality_score")
            .and_then(|v| v.as_f64())
            .map(|s| format!("{:.0}", s))
            .unwrap_or_else(|| "-".to_string());

        println!("  \x1b[1m{}\x1b[0m by {} (score: {})", name, author, score);
        if !description.is_empty() {
            println!("    {}", description);
        }
    }

    println!();
    println!("{} result(s)", skills.len());

    Ok(())
}

/// Simple percent-encoding for query parameters.
fn urlencoded(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => out.push(ch),
            ' ' => out.push('+'),
            _ => {
                for b in ch.to_string().as_bytes() {
                    out.push_str(&format!("%{:02X}", b));
                }
            }
        }
    }
    out
}
