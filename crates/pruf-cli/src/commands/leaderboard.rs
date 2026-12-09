//! `pruf leaderboard` command

use anstream::println;
use anyhow::{Context, Result};

use crate::auth;

#[derive(serde::Deserialize)]
struct LeaderboardEntry {
    rank: u32,
    name: String,
    author: String,
    trigger_rate: f64,
    quality_score: f64,
}

pub async fn run(limit: usize, json: bool) -> Result<()> {
    let creds = auth::load_credentials().context("Not logged in. Run `pruf login` first.")?;

    let client = reqwest::Client::new();
    let url = format!("{}/api/leaderboard", creds.endpoint);

    let resp = client
        .get(&url)
        .bearer_auth(&creds.api_key)
        .query(&[("limit", limit.to_string())])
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
        anyhow::bail!("Request failed (HTTP {}): {}", status.as_u16(), msg);
    }

    let body: serde_json::Value = resp
        .json()
        .await
        .context("Failed to parse response from server")?;

    if json {
        println!("{}", serde_json::to_string_pretty(&body)?);
        return Ok(());
    }

    // Parse entries from the response (may be top-level array or nested)
    let entries_val = if body.is_array() {
        &body
    } else {
        body.get("data")
            .or_else(|| body.get("skills"))
            .unwrap_or(&body)
    };

    let entries: Vec<LeaderboardEntry> = serde_json::from_value(entries_val.clone())
        .context("Failed to parse leaderboard entries")?;

    if entries.is_empty() {
        println!("No leaderboard data available.");
        return Ok(());
    }

    // Calculate column widths
    let name_width = entries
        .iter()
        .map(|e| e.name.len())
        .max()
        .unwrap_or(5)
        .max(5);
    let author_width = entries
        .iter()
        .map(|e| e.author.len())
        .max()
        .unwrap_or(6)
        .max(6);

    // Header
    println!(
        " {:<4} \u{2502} {:<name_w$} \u{2502} {:<author_w$} \u{2502} {:>7} \u{2502} {:>7}",
        "Rank",
        "Skill",
        "Author",
        "Trigger",
        "Quality",
        name_w = name_width,
        author_w = author_width,
    );

    // Separator
    println!(
        "\u{2500}{}\u{2500}\u{253c}\u{2500}{}\u{2500}\u{253c}\u{2500}{}\u{2500}\u{253c}\u{2500}{}\u{2500}\u{253c}\u{2500}{}",
        "\u{2500}".repeat(4),
        "\u{2500}".repeat(name_width),
        "\u{2500}".repeat(author_width),
        "\u{2500}".repeat(7),
        "\u{2500}".repeat(7),
    );

    // Rows
    for entry in &entries {
        println!(
            " {:<4} \u{2502} {:<name_w$} \u{2502} {:<author_w$} \u{2502} {:>6}% \u{2502} {:>7.0}",
            entry.rank,
            entry.name,
            entry.author,
            entry.trigger_rate as u32,
            entry.quality_score,
            name_w = name_width,
            author_w = author_width,
        );
    }

    Ok(())
}
