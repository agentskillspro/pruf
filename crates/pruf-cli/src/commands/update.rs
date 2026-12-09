//! `pruf update`: update skills installed with `pruf install`.
//!
//! Each skill is updated where it was installed, whichever project you run
//! this from.

use anstream::{eprintln, println};
use anyhow::{Result, bail};
use serde_json::json;

use crate::api::Client;
use crate::commands::registry;

pub async fn run(name: Option<String>, force: bool, json: bool) -> Result<()> {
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
    let mut report = Vec::new();
    let mut failed = 0;
    for t in targets {
        let at = t.path.display().to_string();
        // The record names a folder pruf may replace: it must still be the
        // skill's own folder, named after its slug.
        let named_right = registry::slug_dir(&t.slug).is_ok()
            && t.path.file_name().is_some_and(|n| n == t.slug.as_str());
        if !named_right {
            failed += 1;
            eprintln!(
                "\x1b[31m✗\x1b[0m {}: the install record points at {at}, which isn't a `{}` folder; reinstall it with `pruf install`",
                t.slug, t.slug
            );
            report.push(json!({ "slug": t.slug, "path": at, "error": "bad install record" }));
            continue;
        }
        if !t.path.is_dir() {
            eprintln!(
                "  {} at {at} was removed; skipping (reinstall with `pruf install {}`)",
                t.slug, t.slug
            );
            report.push(json!({ "slug": t.slug, "path": at, "updated": false, "missing": true }));
            continue;
        }

        let latest = client.skill(&t.slug).await?;
        if latest.version == t.version {
            report.push(
                json!({ "slug": t.slug, "path": at, "version": t.version, "updated": false }),
            );
            if !json {
                println!("  {} {} is up to date ({at})", t.slug, t.version);
            }
            continue;
        }
        match registry::install_into(&client, &t.slug, &t.path, force).await {
            Ok(new) => {
                if !json {
                    println!(
                        "\x1b[32m✓\x1b[0m {} {} -> {} ({at})",
                        t.slug, t.version, new.version
                    );
                }
                report.push(json!({
                    "slug": t.slug, "path": at, "from": t.version, "version": new.version, "updated": true
                }));
            }
            Err(e) => {
                failed += 1;
                eprintln!("\x1b[31m✗\x1b[0m {}: {e:#}", t.slug);
                report.push(json!({ "slug": t.slug, "path": at, "error": format!("{e:#}") }));
            }
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    }
    if failed > 0 {
        bail!("{failed} skill(s) couldn't be updated");
    }
    Ok(())
}
