//! `pruf search`: find skills on ClaudeSkillsPro (no account needed).

use anstream::println;
use anyhow::Result;

use crate::api::Client;

pub async fn run(query: String, json: bool, limit: usize) -> Result<()> {
    let skills = Client::from_env()?.search(&query, limit).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&skills)?);
        return Ok(());
    }
    if skills.is_empty() {
        println!("No skills match \"{query}\".");
        return Ok(());
    }

    let w = skills
        .iter()
        .map(|s| s.slug.len())
        .max()
        .unwrap_or(4)
        .clamp(4, 32);
    println!(
        "\x1b[2m{:<w$}  {:>7}  {:>6}  DESCRIPTION\x1b[0m",
        "SKILL", "QUALITY", "PRICE"
    );
    for s in &skills {
        let mut desc: String = s.description.chars().take(60).collect();
        if s.description.chars().count() > 60 {
            desc.push('…');
        }
        let check = if s.verified {
            " \x1b[32m✓\x1b[0m"
        } else {
            ""
        };
        println!(
            "{:<w$}  {:>7}  {:>6}  {desc}{check}",
            s.slug,
            s.quality,
            s.price()
        );
    }
    println!(
        "\nInstall one with: \x1b[36mpruf install {}\x1b[0m",
        skills[0].slug
    );
    Ok(())
}
