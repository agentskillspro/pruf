//! `pruf install`: install a skill from AgentSkillsPro where Claude Code finds it.

use anstream::println;
use anyhow::Result;

use crate::api::Client;
use crate::commands::registry::{self, Scope};

pub async fn run(slug: String, project: bool, force: bool, json: bool) -> Result<()> {
    let scope = if project {
        Scope::Project
    } else {
        Scope::Personal
    };
    let client = Client::from_env()?;
    let installed = registry::install(&client, &slug, scope, force).await?;

    if json {
        println!("{}", serde_json::to_string_pretty(&installed)?);
    } else {
        println!(
            "\x1b[32m✓\x1b[0m Installed {} {} to {}",
            installed.slug,
            installed.version,
            installed.path.display()
        );
        println!(
            "  Check it: \x1b[36mpruf check {}\x1b[0m",
            installed.path.display()
        );
    }
    Ok(())
}
