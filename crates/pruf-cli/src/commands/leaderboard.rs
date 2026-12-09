//! `pruf leaderboard`: top skills by pruf quality (no account needed).

use anstream::println;
use anyhow::Result;

use crate::api::Client;

pub async fn run(limit: usize, vertical: Option<String>, json: bool) -> Result<()> {
    let client = Client::from_env()?;
    client.require("pruf_leaderboard").await?;
    let board = client.leaderboard(limit, vertical.as_deref()).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&board)?);
        return Ok(());
    }
    if board.entries.is_empty() {
        println!("No skills ranked yet.");
        return Ok(());
    }
    let w = board
        .entries
        .iter()
        .map(|e| e.slug.len())
        .max()
        .unwrap_or(5)
        .clamp(5, 32);
    println!(
        "\x1b[2m{:>4}  {:<w$}  {:>7}  {:>4}  VERTICAL\x1b[0m",
        "#", "SKILL", "QUALITY", "EVAL"
    );
    for e in &board.entries {
        let eval = e
            .eval_score
            .map(|s| s.to_string())
            .unwrap_or_else(|| "-".into());
        let check = if e.verified {
            " \x1b[32m✓\x1b[0m"
        } else {
            ""
        };
        println!(
            "{:>4}  {:<w$}  {:>7}  {:>4}  {}{check}",
            e.rank, e.slug, e.quality_score, eval, e.vertical
        );
    }
    Ok(())
}
