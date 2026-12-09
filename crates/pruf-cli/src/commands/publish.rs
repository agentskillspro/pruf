//! `pruf publish`: publish a skill to the AgentSkillsPro marketplace.
//!
//! Lints locally first: a skill Claude won't load isn't published.

use anstream::{eprintln, println};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;

use crate::api::{ApiError, Client, NewListing};
use crate::commands::check::lint_file;
use crate::commands::registry;
use crate::discover;

/// Largest bundle the marketplace accepts.
const MAX_BUNDLE_BYTES: usize = 10 * 1024 * 1024;

pub struct Options {
    pub path: PathBuf,
    pub version: String,
    pub price_cents: i64,
    pub vertical: String,
    pub category: String,
    pub private: bool,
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

    let client = Client::from_env()?;
    if !client.has_token() {
        bail!("publishing needs an AgentSkillsPro account: run `pruf login` first");
    }

    let bundle = registry::pack(&dir)?;
    anyhow::ensure!(
        bundle.len() <= MAX_BUNDLE_BYTES,
        "the skill folder is {} MB compressed; the limit is {} MB",
        bundle.len() / (1024 * 1024),
        MAX_BUNDLE_BYTES / (1024 * 1024)
    );

    let listing = NewListing {
        slug: skill.name.clone(),
        name: skill.name.clone(),
        description: skill.description.clone().unwrap_or_default(),
        vertical: o.vertical,
        category: o.category,
        price_cents: o.price_cents,
        version: o.version,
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
    if resumed && !o.json {
        eprintln!(
            "`{}` is already listed under your account; uploading the bundle again.",
            listing.slug
        );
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
