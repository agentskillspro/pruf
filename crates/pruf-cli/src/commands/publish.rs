//! `pruf publish`: publish a skill to the AgentSkillsPro marketplace.
//!
//! Lints locally first: a skill Claude won't load isn't published. Files that
//! look like secrets are refused unless you say they're meant to ship.

use anstream::{eprintln, println};
use anyhow::{Context, Result, bail};
use std::path::PathBuf;

use crate::api::{self, ApiError, Client, ListingSettings, NewListing};
use crate::commands::check::lint_file;
use crate::commands::registry::{self, MAX_BUNDLE_BYTES};
use crate::discover;

pub struct Options {
    pub path: PathBuf,
    /// `None`: the `version` in SKILL.md, else 1.0.0 for a new listing and
    /// the listed version for an existing one.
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

    // The version: --skill-version, else what SKILL.md declares.
    let declared = declared_version(&skill);
    let wanted = o.version.clone().or(declared);
    if let Some(v) = &wanted {
        parse_version(v)?;
    }

    let listing = NewListing {
        slug: skill.name.clone(),
        name: skill.name.clone(),
        description: skill.description.clone().unwrap_or_default(),
        vertical: o.vertical.clone().unwrap_or_else(|| "general".into()),
        category: o.category.clone().unwrap_or_else(|| "general".into()),
        price_cents: o.price_cents.unwrap_or(0),
        version: wanted.clone().unwrap_or_else(|| "1.0.0".into()),
        private: o.private,
    };
    let slug = listing.slug.clone();
    let taken = || {
        anyhow::anyhow!(
            "the name `{slug}` is already taken on AgentSkillsPro; rename the skill (its frontmatter `name`)"
        )
    };

    // A new listing gets its first version. An existing one must be ours; then
    // its settings are brought in line with the options first (so a listing
    // made private is private before anything is uploaded), and the bundle
    // goes up as a new version, in place with --replace, or not at all.
    // Who can install it once published: (private, price in cents).
    let mut audience = (listing.private, listing.price_cents);
    let upload_version = match client.create_listing(&listing).await {
        Ok(_) => Some(listing.version.clone()),
        Err(ApiError::Conflict(_)) => {
            let existing = match client.skill(&slug).await {
                Ok(s) => s,
                // Someone else's private listing is invisible to us.
                Err(ApiError::NotFound(_)) => return Err(taken()),
                Err(e) => return Err(e.into()),
            };
            let plan = plan_republish(&o, wanted.as_deref(), &existing)?;
            audience = (
                existing.private || plan.settings.private == Some(true),
                plan.settings.price_cents.unwrap_or(existing.price_cents),
            );
            if !plan.settings.is_empty() {
                update_settings(&client, &slug, &plan.settings, &taken).await?;
                if !o.json {
                    eprintln!("Updated `{slug}`: {}", describe(&plan.settings));
                }
            }
            match plan.upload {
                Upload::None => {
                    if o.json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&serde_json::json!({
                                "slug": slug,
                                "version": existing.version,
                                "settings_updated": true,
                                "uploaded": false,
                            }))?
                        );
                    } else {
                        println!(
                            "\x1b[32m✓\x1b[0m Updated {slug}'s settings; {} is unchanged.",
                            existing.version
                        );
                    }
                    return Ok(());
                }
                Upload::Replace => {
                    if !o.json {
                        eprintln!(
                            "Re-uploading {slug} {} in place (--replace).",
                            existing.version
                        );
                    }
                    None
                }
                Upload::Version(v) => {
                    if !o.json {
                        if v == existing.version {
                            eprintln!(
                                "`{slug}` {v} is listed under your account but has no bundle yet; uploading it."
                            );
                        } else {
                            eprintln!(
                                "Publishing {slug} {v} (the listing was at {}).",
                                existing.version
                            );
                        }
                    }
                    Some(v)
                }
            }
        }
        // The API checks the plan and payout rules before it looks for an
        // existing listing, so these come back for new and existing alike.
        Err(ApiError::Forbidden(_)) if o.private => bail!(
            "couldn't publish `{slug}` as private: private listings need an Enterprise plan. Nothing was uploaded"
        ),
        Err(ApiError::Forbidden(m)) => {
            bail!("AgentSkillsPro won't let this account publish ({m}). Nothing was uploaded")
        }
        Err(ApiError::PaymentRequired(_)) => bail!(
            "charging for `{slug}` needs a connected payout account (AgentSkillsPro console, Publisher). Nothing was uploaded"
        ),
        Err(e) => return Err(e.into()),
    };

    let upload = match client
        .bundle_upload_url(&slug, upload_version.as_deref())
        .await
    {
        Ok(u) => u,
        Err(ApiError::Forbidden(_) | ApiError::NotFound(_)) => return Err(taken()),
        Err(ApiError::Conflict(m)) => bail!("{m}"),
        Err(e) => return Err(e.into()),
    };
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
    let confirmed = client
        .confirm_bundle(&slug, upload_version.as_deref())
        .await?;

    if o.json {
        println!("{}", serde_json::to_string_pretty(&confirmed)?);
    } else {
        println!(
            "\x1b[32m✓\x1b[0m Published {} {} (quality {}/100, scan: {})",
            confirmed.slug, confirmed.version, lint.quality_score, confirmed.scan
        );
        println!("  https://www.agentskillspro.com/skills/{}", confirmed.slug);
        let who = match audience {
            (true, _) => "People in your workspace",
            (false, p) if p > 0 => "Anyone who buys it",
            _ => "Anyone",
        };
        println!(
            "  {who} can now run: \x1b[36mpruf install {}\x1b[0m",
            confirmed.slug
        );
    }
    Ok(())
}

/// The version SKILL.md declares: top-level `version`, or `metadata.version`
/// as the Agent Skills spec puts it.
fn declared_version(skill: &pruf_core::Skill) -> Option<String> {
    let text = |v: &serde_json::Value| match v {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    };
    let custom = &skill.metadata.custom;
    custom
        .get("version")
        .and_then(text)
        .or_else(|| custom.get("metadata")?.get("version").and_then(text))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn parse_version(v: &str) -> Result<semver::Version> {
    semver::Version::parse(v.strip_prefix('v').unwrap_or(v)).map_err(|_| {
        anyhow::anyhow!(
            "version `{v}` isn't SemVer (for example 1.2.0); set --skill-version or the `version` in SKILL.md"
        )
    })
}

/// What publishing to an existing listing should upload.
#[derive(Debug, PartialEq)]
enum Upload {
    /// Settings only; the published bundle stays.
    None,
    /// Re-upload the current version's bundle in place (--replace).
    Replace,
    /// Upload this version: a newer one, or the listed one if it has no bundle yet.
    Version(String),
}

#[derive(Debug, PartialEq)]
struct Plan {
    settings: ListingSettings,
    upload: Upload,
}

/// Decide how to publish over an existing listing of ours.
fn plan_republish(o: &Options, wanted: Option<&str>, existing: &api::Skill) -> Result<Plan> {
    let settings = ListingSettings {
        private: (o.private && !existing.private).then_some(true),
        price_cents: o.price_cents.filter(|p| *p != existing.price_cents),
        vertical: o.vertical.clone().filter(|v| *v != existing.vertical),
        category: o.category.clone().filter(|c| *c != existing.category),
    };
    let slug = &existing.slug;
    let current = &existing.version;
    let target = wanted.unwrap_or(current);
    let newer = match (parse_version(target), parse_version(current)) {
        (Ok(t), Ok(c)) if t < c => bail!(
            "`{slug}` is at {current}, and {target} is older. Publish a newer version: --skill-version, or `version` in SKILL.md"
        ),
        (Ok(t), Ok(c)) => t > c,
        // A listed version that isn't SemVer: anything different is new.
        _ => target.trim_start_matches('v') != current.trim_start_matches('v'),
    };
    let upload = if newer || existing.bundle_sha256.is_none() {
        Upload::Version(target.trim_start_matches('v').to_string())
    } else if o.replace {
        Upload::Replace
    } else if !settings.is_empty() {
        Upload::None
    } else {
        bail!(
            "`{slug}` {current} is already published. To publish changes, bump the version (--skill-version, or `version` in SKILL.md); --replace re-uploads {current} in place"
        )
    };
    Ok(Plan { settings, upload })
}

/// Change the listing's settings, with errors that say what to do.
async fn update_settings(
    client: &Client,
    slug: &str,
    settings: &ListingSettings,
    taken: &dyn Fn() -> anyhow::Error,
) -> Result<()> {
    match client.update_listing(slug, settings).await {
        Ok(_) => Ok(()),
        Err(ApiError::NotFound(_)) => Err(taken()),
        Err(ApiError::Forbidden(_)) if settings.private == Some(true) => bail!(
            "couldn't make `{slug}` private: private listings need an Enterprise plan. Nothing was uploaded"
        ),
        Err(ApiError::Forbidden(_)) => Err(taken()),
        Err(ApiError::PaymentRequired(_)) => bail!(
            "charging for `{slug}` needs a connected payout account (AgentSkillsPro console, Publisher). Nothing was uploaded"
        ),
        Err(ApiError::BadRequest(m)) => bail!("AgentSkillsPro refused the settings: {m}"),
        Err(e) => Err(e.into()),
    }
}

/// "private, price 500, vertical legal", for messages.
fn describe(s: &ListingSettings) -> String {
    let mut parts = Vec::new();
    if s.private == Some(true) {
        parts.push("private".to_string());
    }
    if let Some(p) = s.price_cents {
        parts.push(format!("price {p} cents"));
    }
    if let Some(v) = &s.vertical {
        parts.push(format!("vertical {v}"));
    }
    if let Some(c) = &s.category {
        parts.push(format!("category {c}"));
    }
    parts.join(", ")
}

fn human(bytes: u64) -> String {
    match bytes {
        b if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
        b if b >= 1024 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{b} B"),
    }
}
