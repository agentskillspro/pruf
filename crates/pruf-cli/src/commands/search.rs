//! `pruf search`: find skills on AgentSkillsPro (no account needed).

use anstream::println;
use anyhow::{Context, Result};
use std::path::PathBuf;

use crate::api::Client;
use crate::discover;

/// `pruf search --like <skill>`: marketplace skills that would compete with
/// yours for the same prompts.
pub async fn like(skill: PathBuf, json: bool, limit: usize) -> Result<()> {
    let file = discover::skill_file(skill)?;
    let content = std::fs::read_to_string(&file)
        .with_context(|| format!("couldn't read {}", file.display()))?;
    let name = pruf_core::parse_skill(&content)
        .map(|s| s.name)
        .unwrap_or_else(|_| discover::slash(&file));

    let client = Client::from_env()?;
    client.require("pruf_similar").await?;
    let similar = client.similar(&content, limit).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&similar)?);
        return Ok(());
    }
    if similar.results.is_empty() {
        println!("No skills on AgentSkillsPro compete with {name}.");
        return Ok(());
    }

    println!("\n\x1b[1mSkills on AgentSkillsPro that compete with {name}\x1b[0m\n");
    let w = similar
        .results
        .iter()
        .map(|s| s.slug.len())
        .max()
        .unwrap_or(5)
        .clamp(5, 32);
    println!(
        "\x1b[2m{:<w$}  {:>7}  {:>7}  DESCRIPTION\x1b[0m",
        "SKILL", "OVERLAP", "QUALITY"
    );
    for s in &similar.results {
        let mut desc: String = s.description.chars().take(56).collect();
        if s.description.chars().count() > 56 {
            desc.push('…');
        }
        let check = if s.verified {
            " \x1b[32m✓\x1b[0m"
        } else {
            ""
        };
        println!(
            "{:<w$}  {:>7.2}  {:>7}  {desc}{check}",
            s.slug, s.overlap, s.quality
        );
    }
    println!(
        "\nIf people install both, Claude may pick the other one. Make your description name the task only yours does."
    );
    Ok(())
}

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
