//! `pruf init`: install pruf's own skill so Claude Code and Codex know how to
//! use pruf without being told.

use anstream::println;
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// The bundled skill (a copy of `skills/pruf/SKILL.md`, checked by a test).
pub const SKILL: &str = include_str!("../../assets/pruf-skill.md");

/// Which agents to install the skill for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Agent {
    Claude,
    Codex,
    All,
}

#[derive(Serialize)]
struct Installed {
    agent: &'static str,
    path: String,
    /// `written`, `unchanged`, or `skipped` (a different copy exists; use --force).
    status: &'static str,
}

pub fn run(agent: Agent, global: bool, force: bool, json: bool) -> Result<()> {
    let base = if global {
        crate::discover::home_dir().context("couldn't find your home directory")?
    } else {
        std::env::current_dir()?
    };
    let mut done = Vec::new();
    for (name, dir) in targets(agent) {
        let path = base.join(dir).join("pruf").join("SKILL.md");
        let status = install(&path, force)?;
        done.push(Installed {
            agent: name,
            path: shown(&path, &base, global),
            status,
        });
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({ "installed": done }))?
        );
        return Ok(());
    }
    for d in &done {
        let note = match d.status {
            "written" => "\x1b[32minstalled\x1b[0m",
            "unchanged" => "\x1b[2malready up to date\x1b[0m",
            _ => "\x1b[33mskipped: a different copy is there (yours?); --force replaces it\x1b[0m",
        };
        println!("  {:<12} {}  {note}", d.agent, d.path);
    }
    println!(
        "\nYour agent now knows when and how to run pruf. Claude Code asks once before using \
         the skill; after that it runs pruf's offline commands (doctor, check, why-not) without \
         asking. Both agents still ask before editing files in .claude/ or .agents/.\n\
         \nOptional, pruf's tools over MCP:\n  claude mcp add pruf -- pruf mcp\n  codex mcp add pruf -- pruf mcp\n\
         Codex runs the read-only ones (skill_audit, skill_diagnose) without asking. Claude Code \
         asks once; to pre-approve them add \"mcp__pruf__skill_audit\" and \
         \"mcp__pruf__skill_diagnose\" to permissions.allow in .claude/settings.json."
    );
    Ok(())
}

fn targets(agent: Agent) -> Vec<(&'static str, &'static str)> {
    let claude = ("claude-code", ".claude/skills");
    let codex = ("codex", ".agents/skills");
    match agent {
        Agent::Claude => vec![claude],
        Agent::Codex => vec![codex],
        Agent::All => vec![claude, codex],
    }
}

fn install(path: &Path, force: bool) -> Result<&'static str> {
    match std::fs::read_to_string(path) {
        Ok(existing) if existing == SKILL => return Ok("unchanged"),
        Ok(_) if !force => return Ok("skipped"),
        _ => {}
    }
    let dir = path.parent().expect("SKILL.md has a parent");
    std::fs::create_dir_all(dir).with_context(|| format!("couldn't create {}", dir.display()))?;
    std::fs::write(path, SKILL).with_context(|| format!("couldn't write {}", path.display()))?;
    Ok("written")
}

fn shown(path: &Path, base: &Path, global: bool) -> String {
    let rel: PathBuf = path.strip_prefix(base).unwrap_or(path).to_path_buf();
    let rel = crate::discover::slash(&rel);
    if global { format!("~/{rel}") } else { rel }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The embedded copy must match the skill in the repository.
    #[test]
    fn embedded_skill_matches_the_repo() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills/pruf/SKILL.md");
        if let Ok(source) = std::fs::read_to_string(repo) {
            assert_eq!(
                SKILL, source,
                "copy skills/pruf/SKILL.md to crates/pruf-cli/assets/pruf-skill.md"
            );
        }
    }

    #[test]
    fn install_writes_then_leaves_other_copies_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(".claude/skills/pruf/SKILL.md");
        assert_eq!(install(&path, false).unwrap(), "written");
        assert_eq!(install(&path, false).unwrap(), "unchanged");
        std::fs::write(&path, "my own edits").unwrap();
        assert_eq!(install(&path, false).unwrap(), "skipped");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "my own edits");
        assert_eq!(install(&path, true).unwrap(), "written");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), SKILL);
    }
}
