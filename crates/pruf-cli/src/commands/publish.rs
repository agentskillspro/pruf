//! `pruf publish`: publish a skill to the AgentSkillsPro marketplace.
//!
//! Lints locally first: a skill Claude won't load isn't published. Files that
//! look like secrets are refused unless you say they're meant to ship.

use anstream::{eprintln, println};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;

use crate::api::{self, ApiError, Client, NewListing};
use crate::commands::check::lint_file;
use crate::commands::registry::{self, MAX_BUNDLE_BYTES};
use crate::discover;

pub struct Options {
    pub path: PathBuf,
    /// `None`: 1.0.0 for a new listing, the listed version otherwise.
    pub version: Option<String>,
    pub price_cents: Option<i64>,
    pub vertical: Option<String>,
    pub category: Option<String>,
    pub private: bool,
    /// Re-upload the bundle of a version that's already published.
    pub replace: bool,
    /// Ship files that look like secrets.
    pub include_sensitive: bool,
    /// Show what would be uploaded; touch nothing.
    pub dry_run: bool,
    pub json: bool,
}

pub async fn run(o: Options) -> Result<()> {
    let skill_md = discover::skill_file(o.path.clone())?;
    let dir = skill_md
        .parent()
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from("."));

    let report = lint_file(&skill_md, &pruf_core::LintConfig::default());
    let Some(lint) = &report.lint else {
        bail!(
            "{} doesn't parse: {}",
            skill_md.display(),
            report.parse_error.unwrap_or_default()
        );
    };
    if !lint.valid {
        for e in &lint.errors {
            eprintln!("  \x1b[31mERROR\x1b[0m [{}]: {}", e.code, e.message);
        }
        bail!(
            "fix the errors above before publishing (pruf check {})",
            skill_md.display()
        );
    }
    let content = std::fs::read_to_string(&skill_md)?;
    let skill = pruf_core::parse_skill(&content)?;

    let files = registry::package_files(&dir)?;
    let sensitive: Vec<_> = files.iter().filter(|f| f.sensitive).collect();
    let refused = !sensitive.is_empty() && !o.include_sensitive;
    if refused && !o.dry_run {
        let list: String = sensitive
            .iter()
            .map(|f| format!("\n  {}", f.path))
            .collect();
        bail!(
            "{} would upload files that look like secrets:{list}\nDelete them, list them in a .gitignore next to SKILL.md, or pass --include-sensitive-files if they're meant to ship",
            dir.display()
        );
    }
    let bundle = registry::pack(&files)?;

    if o.dry_run {
        let total: u64 = files.iter().map(|f| f.bytes).sum();
        if o.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "slug": skill.name,
                    "files": files,
                    "bytes": total,
                    "compressed_bytes": bundle.len(),
                    "within_limit": bundle.len() <= MAX_BUNDLE_BYTES,
                    "refused_sensitive": refused,
                }))?
            );
        } else {
            println!(
                "`pruf publish` would upload `{}` with {} file(s):",
                skill.name,
                files.len()
            );
            for f in &files {
                let flag = if f.sensitive { "  (looks secret)" } else { "" };
                println!("  {:>9}  {}{flag}", human(f.bytes), f.path);
            }
            println!(
                "  {:>9}  total, {} compressed (limit {} MB)",
                human(total),
                human(bundle.len() as u64),
                MAX_BUNDLE_BYTES / (1024 * 1024)
            );
            if refused {
                println!(
                    "Publishing would stop here: remove the files that look secret, or pass --include-sensitive-files."
                );
            }
            println!("Nothing was uploaded (--dry-run).");
        }
        return Ok(());
    }

    anyhow::ensure!(
        bundle.len() <= MAX_BUNDLE_BYTES,
        "the skill folder is {} MB compressed; the limit is {} MB (see `pruf publish --dry-run`)",
        bundle.len() / (1024 * 1024),
        MAX_BUNDLE_BYTES / (1024 * 1024)
    );

    let client = Client::from_env()?;
    if !client.has_token() {
        bail!("publishing needs an AgentSkillsPro account: run `pruf login` first");
    }

    let listing = NewListing {
        slug: skill.name.clone(),
        name: skill.name.clone(),
        description: skill.description.clone().unwrap_or_default(),
        vertical: o.vertical.clone().unwrap_or_else(|| "general".into()),
        category: o.category.clone().unwrap_or_else(|| "general".into()),
        price_cents: o.price_cents.unwrap_or(0),
        version: o.version.clone().unwrap_or_else(|| "1.0.0".into()),
        private: o.private,
    };
    // A listing that already exists is fine if it's ours: an earlier publish may
    // have stopped before the upload. The upload-URL route is owner-only, so it
    // tells us which case this is.
    let resumed = match client.create_listing(&listing).await {
        Ok(_) => false,
        Err(ApiError::Conflict(_)) => true,
        Err(e) => return Err(e.into()),
    };
    let upload = match client.bundle_upload_url(&listing.slug).await {
        Ok(u) => u,
        Err(ApiError::Forbidden(_) | ApiError::NotFound(_)) if resumed => bail!(
            "the name `{}` is already taken on AgentSkillsPro; rename the skill (its frontmatter `name`)",
            listing.slug
        ),
        Err(e) => return Err(e.into()),
    };
    if resumed {
        let existing = client.skill(&listing.slug).await?;
        check_republish(&o, &existing)?;
        if !o.json {
            eprintln!(
                "`{}` {} is already listed under your account; uploading its bundle again.",
                existing.slug, existing.version
            );
        }
    }
    if let Some(max) = upload.max_bytes {
        anyhow::ensure!(
            bundle.len() as u64 <= max,
            "bundle exceeds the server's {max}-byte limit"
        );
    }
    client
        .put_bundle(&upload.upload_url, bundle)
        .await
        .context("uploading the bundle failed")?;
    let confirmed = client.confirm_bundle(&listing.slug).await?;

    if o.json {
        println!("{}", serde_json::to_string_pretty(&confirmed)?);
    } else {
        println!(
            "\x1b[32m✓\x1b[0m Published {} {} (quality {}/100, scan: {})",
            confirmed.slug, confirmed.version, lint.quality_score, confirmed.scan
        );
        println!("  https://www.agentskillspro.com/skills/{}", confirmed.slug);
        println!(
            "  Anyone can now run: \x1b[36mpruf install {}\x1b[0m",
            confirmed.slug
        );
    }
    Ok(())
}

/// Publishing again only re-uploads the bundle: the API has no way to change
/// an existing listing's version, price or visibility. Refuse options that
/// would silently not apply, and refuse to swap the files behind a version
/// people already install unless asked to.
fn check_republish(o: &Options, existing: &api::Skill) -> Result<()> {
    let mut conflicts = Vec::new();
    if o.private && !existing.private {
        conflicts.push("--private: the listing is public".to_string());
    }
    if let Some(v) = o.version.as_ref().filter(|v| **v != existing.version) {
        conflicts.push(format!(
            "--skill-version {v}: the listing serves {}, and publishing a new version of an existing listing isn't supported yet",
            existing.version
        ));
    }
    if let Some(p) = o.price_cents.filter(|p| *p != existing.price_cents) {
        conflicts.push(format!(
            "--price-cents {p}: the listing costs {}",
            existing.price_cents
        ));
    }
    if let Some(v) = o.vertical.as_ref().filter(|v| **v != existing.vertical) {
        conflicts.push(format!(
            "--vertical {v}: the listing is in {}",
            existing.vertical
        ));
    }
    if let Some(c) = o.category.as_ref().filter(|c| **c != existing.category) {
        conflicts.push(format!(
            "--category {c}: the listing is in {}",
            existing.category
        ));
    }
    if !conflicts.is_empty() {
        let list: String = conflicts.iter().map(|c| format!("\n  {c}")).collect();
        bail!(
            "`{}` is already listed under your account, and publish can't change it:{list}\nNothing was uploaded. Change the listing in the AgentSkillsPro console, or drop these options to re-upload the bundle as listed",
            existing.slug
        );
    }
    if existing.bundle_sha256.is_some() && !o.replace {
        bail!(
            "`{slug}` {version} is already published. Uploading again changes what everyone running `pruf install {slug}` gets, under the same version. Pass --replace to do it anyway",
            slug = existing.slug,
            version = existing.version
        );
    }
    Ok(())
}

fn human(bytes: u64) -> String {
    match bytes {
        b if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
        b if b >= 1024 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{b} B"),
    }
}
