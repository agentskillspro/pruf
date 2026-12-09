//! `pruf results`: a published skill's pruf report (no account needed).

use anstream::println;
use anyhow::Result;

use crate::api::Client;

pub async fn run(slug: String, json: bool) -> Result<()> {
    let client = Client::from_env()?;
    client.require("pruf_results").await?;
    let r = client.results(&slug).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&r)?);
        return Ok(());
    }

    let verified = if r.verified {
        "  \x1b[32m✓ verified\x1b[0m"
    } else {
        ""
    };
    println!("\n\x1b[1m{}\x1b[0m {}{verified}", r.slug, r.version);
    println!("  Quality: {}/100", r.quality_score);
    if let Some(e) = r.eval_score {
        println!("  Eval score: {e}/100");
    }
    match &r.report {
        Some(rep) => {
            for e in &rep.errors {
                println!("  \x1b[31mERROR\x1b[0m [{}]: {}", e.code, e.message);
            }
            for w in &rep.warnings {
                println!("  \x1b[33mWARN\x1b[0m  [{}]: {}", w.code, w.message);
            }
            if let Some(at) = &r.checked_at {
                println!("  \x1b[2mChecked {at}\x1b[0m");
            }
        }
        None => println!("  \x1b[2mNot checked by pruf yet.\x1b[0m"),
    }
    if r.matrix.is_empty() {
        if let Some(note) = &r.matrix_note {
            println!("\n  \x1b[2mTrigger rates: {note}\x1b[0m");
        }
    } else {
        println!("\n  Trigger rates:");
        for c in &r.matrix {
            let rate = c
                .trigger_rate
                .map(|t| format!("{:.0}%", t * 100.0))
                .unwrap_or_else(|| "-".into());
            println!("    {:<12} {:<20} {rate}", c.harness, c.model);
        }
    }
    println!();
    Ok(())
}
