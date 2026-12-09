//! `pruf submit`: ask AgentSkillsPro to crawl a public GitHub repo for skills.

use anstream::println;
use anyhow::{Result, bail};

use crate::api::Client;

/// Normalise a GitHub repo URL to `https://github.com/owner/repo`.
pub fn normalize_repo_url(input: &str) -> Option<String> {
    let s = input.trim().trim_end_matches('/').trim_end_matches(".git");
    let rest = s
        .strip_prefix("https://github.com/")
        .or_else(|| s.strip_prefix("http://github.com/"))
        .or_else(|| s.strip_prefix("github.com/"))
        .or_else(|| s.strip_prefix("git@github.com:"))?;
    let mut parts = rest.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    let valid = |p: &str| {
        !p.is_empty()
            && p.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (valid(owner) && valid(repo)).then(|| format!("https://github.com/{owner}/{repo}"))
}

pub async fn run(repo: String, json: bool) -> Result<()> {
    let Some(url) = normalize_repo_url(&repo) else {
        bail!("`{repo}` isn't a GitHub repository URL (expected https://github.com/owner/repo)");
    };
    let client = Client::from_env()?;
    if !client.has_token() {
        bail!("submitting needs an AgentSkillsPro account: run `pruf login` first");
    }
    client.require("pruf_submissions").await?;
    let submitted = client.submit(&url).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&submitted)?);
    } else {
        let short = url.trim_start_matches("https://github.com/");
        println!(
            "\x1b[32m✓\x1b[0m Thanks. AgentSkillsPro will crawl {short} and list the skills that pass pruf."
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_repo_urls() {
        for input in [
            "https://github.com/acme/skills",
            "https://github.com/acme/skills/",
            "https://github.com/acme/skills.git",
            "github.com/acme/skills",
            "git@github.com:acme/skills.git",
            "https://github.com/acme/skills/tree/main/x",
        ] {
            assert_eq!(
                normalize_repo_url(input).as_deref(),
                Some("https://github.com/acme/skills"),
                "{input}"
            );
        }
        for bad in [
            "https://gitlab.com/a/b",
            "acme/skills",
            "https://github.com/acme",
            "https://github.com/a b/c",
        ] {
            assert_eq!(normalize_repo_url(bad), None, "{bad}");
        }
    }
}
