//! `pruf update`: update skills installed with `pruf install`.

use anstream::println;
use anyhow::{Result, bail};
use serde_json::json;

use crate::api::Client;
use crate::commands::registry::{self, Scope};

pub async fn run(name: Option<String>, json: bool) -> Result<()> {
    let installed = registry::installed()?;
    let targets: Vec<_> = installed
        .into_iter()
        .filter(|i| name.as_ref().is_none_or(|n| &i.slug == n))
        .collect();
    if targets.is_empty() {
        match name {
            Some(n) => bail!("{n} wasn't installed with `pruf install`"),
            None => {
                println!("No skills installed with `pruf install`.");
                return Ok(());
            }
        }
    }

    let client = Client::from_env()?;
    let home_skills = Scope::Personal.dir()?;
    let mut report = Vec::new();
    for t in targets {
        let latest = client.skill(&t.slug).await?;
        if latest.version == t.version {
            report.push(json!({ "slug": t.slug, "version": t.version, "updated": false }));
            if !json {
                println!("  {} {} is up to date", t.slug, t.version);
            }
            continue;
        }
        let scope = if t.path.starts_with(&home_skills) {
            Scope::Personal
        } else {
            Scope::Project
        };
        let new = registry::install(&client, &t.slug, scope).await?;
        if !json {
            println!(
                "\x1b[32m✓\x1b[0m {} {} -> {}",
                t.slug, t.version, new.version
            );
        }
        report.push(
            json!({ "slug": t.slug, "from": t.version, "version": new.version, "updated": true }),
        );
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    }
    Ok(())
}
