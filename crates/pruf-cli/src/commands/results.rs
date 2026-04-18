//! `pruf results` command

use anyhow::{Context, Result};

use crate::auth;

pub async fn run(skill: String, json: bool) -> Result<()> {
    let creds = auth::load_credentials().context(
        "Not logged in. Run `pruf login` first.",
    )?;

    let client = reqwest::Client::new();
    let url = format!("{}/api/skills/{}/results", creds.endpoint, skill);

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

    if status == reqwest::StatusCode::NOT_FOUND {
        anyhow::bail!("Skill '{}' not found.", skill);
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

    // Extract matrix data: expect { harnesses: [...], models: [...], matrix: { "harness": { "model": score } } }
    // or a flat results array. We handle both shapes.

    if let Some(matrix) = body.get("matrix").and_then(|v| v.as_object()) {
        // Collect all model names across all harnesses
        let mut models: Vec<String> = Vec::new();
        for (_, scores) in matrix {
            if let Some(obj) = scores.as_object() {
                for key in obj.keys() {
                    if !models.contains(key) {
                        models.push(key.clone());
                    }
                }
            }
        }
        models.sort();

        let harnesses: Vec<&String> = matrix.keys().collect();

        if models.is_empty() || harnesses.is_empty() {
            println!("No results available for '{}'.", skill);
            return Ok(());
        }

        // Column widths
        let harness_width = harnesses.iter().map(|h| h.len()).max().unwrap_or(7).max(7);
        let col_width = models.iter().map(|m| m.len()).max().unwrap_or(6).max(6);

        // Header row
        print!(" {:<hw$}", "Harness", hw = harness_width);
        for model in &models {
            print!(" \u{2502} {:>cw$}", model, cw = col_width);
        }
        println!();

        // Separator
        print!("\u{2500}{}", "\u{2500}".repeat(harness_width));
        for _ in &models {
            print!("\u{2500}\u{253c}\u{2500}{}", "\u{2500}".repeat(col_width));
        }
        println!();

        // Data rows
        for harness in &harnesses {
            print!(" {:<hw$}", harness, hw = harness_width);
            let scores = matrix.get(*harness).and_then(|v| v.as_object());
            for model in &models {
                let val = scores
                    .and_then(|s| s.get(model))
                    .and_then(|v| v.as_f64());
                match val {
                    Some(score) => print!(" \u{2502} {:>cw$.1}", score, cw = col_width),
                    None => print!(" \u{2502} {:>cw$}", "-", cw = col_width),
                }
            }
            println!();
        }
    } else if let Some(results) = body.get("results").and_then(|v| v.as_array()) {
        // Flat results list
        if results.is_empty() {
            println!("No results available for '{}'.", skill);
            return Ok(());
        }

        println!("Results for '{}':", skill);
        println!();

        for entry in results {
            let harness = entry
                .get("harness")
                .and_then(|v| v.as_str())
                .unwrap_or("?");
            let model = entry
                .get("model")
                .and_then(|v| v.as_str())
                .unwrap_or("?");
            let score = entry.get("score").and_then(|v| v.as_f64());

            match score {
                Some(s) => println!("  {} / {} : {:.1}", harness, model, s),
                None => println!("  {} / {} : -", harness, model),
            }
        }
    } else {
        // Unknown shape -- just pretty-print
        println!("{}", serde_json::to_string_pretty(&body)?);
    }

    Ok(())
}
