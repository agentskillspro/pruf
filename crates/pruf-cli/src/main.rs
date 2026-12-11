//! pruf: find out why your Claude Agent Skill doesn't fire.

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

mod api;
mod auth;
mod commands;
mod discover;

/// Subcommands grouped by what you're trying to do. Kept in sync with
/// `Commands` by the `help_lists_every_command` test.
const COMMAND_GROUPS: &str = "\
Diagnose your skills (offline):
  doctor       Health-check every skill an agent would see (default)
  check        Lint SKILL.md files: errors, warnings, quality score
  lint         Alias for check
  why-not      Explain why a skill didn't fire for a prompt

Test against your real agent (needs that agent's CLI):
  trace        Run a skill through an agent and record whether it fired
  compare      Compare two versions of a skill on the same prompts
  bench        Measure trigger rate across prompts, models and rival skills
  improve      Rewrite a skill's description to fire more reliably

Gate in CI:
  ci           Fail the build on broken or low-quality skills

Use inside Claude:
  mcp          Serve pruf's tools over MCP (claude mcp add pruf -- pruf mcp)

AgentSkillsPro (optional account):
  search       Search the skill marketplace (--like <skill>: skills that compete with yours)
  install      Install a skill
  update       Update installed skills
  results      Show a skill's trigger-rate results
  leaderboard  Show the top skills
  publish      Publish a skill
  submit       Ask AgentSkillsPro to list skills from a GitHub repo
  login        Log in to AgentSkillsPro
  logout       Log out";

#[derive(Parser)]
#[command(name = "pruf", version, propagate_version = true)]
#[command(about = "Find out why your Claude Agent Skill doesn't fire, and fix it.")]
#[command(
    help_template = "{about-with-newline}\n{usage-heading} {usage}\n\n{before-help}\n\nOptions:\n{options}{after-help}",
    before_help = COMMAND_GROUPS,
    after_help = "Run `pruf` with no arguments to check every skill in this project and ~/.claude/skills.\nDocs: https://pruf.agentskillspro.com/docs/"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Enable verbose output
    #[arg(short, long, global = true)]
    verbose: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Health-check every skill an agent would see: lint, conflicts, next steps
    Doctor {
        /// Only check skills under this path (default: project + ~/.claude/skills)
        path: Option<PathBuf>,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Lint SKILL.md files: errors, warnings, quality score
    Check {
        /// SKILL.md file or directory (default: project + ~/.claude/skills)
        path: Option<PathBuf>,

        /// Output format
        #[arg(short, long, value_enum, default_value_t = commands::check::Format::Text)]
        format: commands::check::Format,

        /// Maximum allowed token count (default: 10000)
        #[arg(long)]
        max_tokens: Option<usize>,
    },

    /// Alias for check
    Lint {
        /// SKILL.md file or directory (default: project + ~/.claude/skills)
        path: Option<PathBuf>,

        /// Output format
        #[arg(short, long, value_enum, default_value_t = commands::check::Format::Text)]
        format: commands::check::Format,

        /// Maximum allowed token count (default: 10000)
        #[arg(long)]
        max_tokens: Option<usize>,
    },

    /// Run a skill through a real agent CLI and record whether it fired
    Trace {
        /// Path to SKILL.md
        skill: PathBuf,

        /// The prompt to trace
        prompt: String,

        /// Agent to test on (claude, cursor, codex, opencode, aider, droid)
        #[arg(short, long, default_value = "claude")]
        agent: String,

        /// Model to use (e.g. sonnet, haiku, opus)
        #[arg(short, long)]
        model: Option<String>,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Explain why a skill didn't fire for a prompt (offline)
    WhyNot {
        /// SKILL.md file or its directory
        skill: PathBuf,

        /// The prompt that should have triggered the skill
        prompt: String,

        /// Also check every other installed skill for one that matches the prompt
        #[arg(long)]
        all: bool,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Compare two versions of a skill on the same prompts
    Compare {
        /// Path to skill v1
        v1: PathBuf,

        /// Path to skill v2
        v2: PathBuf,

        /// File with test prompts (one per line)
        #[arg(short, long)]
        prompts: Option<PathBuf>,

        /// Agent to test on (claude, cursor, codex, opencode, aider, droid)
        #[arg(short, long, default_value = "claude")]
        agent: String,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Measure trigger rate across prompts, models and rival skills
    Bench {
        /// Path to SKILL.md
        skill: PathBuf,

        /// Single prompt to benchmark
        #[arg(short, long)]
        prompt: Option<String>,

        /// File with prompts (one per line) for boundary testing; prefix a line
        /// with `!` for a prompt the skill should NOT fire on
        #[arg(long)]
        prompts: Option<PathBuf>,

        /// Number of iterations per prompt/model combination (at least 1)
        #[arg(short, long, default_value = "1", value_parser = clap::value_parser!(u32).range(1..))]
        iterations: u32,

        /// Agent harness to use
        #[arg(long, default_value = "claude")]
        harness: String,

        /// Comma-separated models to test (e.g. sonnet,haiku)
        #[arg(short, long, value_delimiter = ',')]
        models: Option<Vec<String>>,

        /// Directory of competing skills (default: auto-discover ~/.claude/skills/)
        #[arg(long)]
        skills_dir: Option<PathBuf>,

        /// Explicit competitor skill files
        #[arg(long)]
        compete_with: Option<Vec<PathBuf>>,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Rewrite a skill's description to fire more reliably
    Improve {
        /// Path to SKILL.md
        skill: PathBuf,

        /// Dry run (don't write changes) - this is the default
        #[arg(long)]
        dry_run: bool,

        /// Apply changes to the SKILL.md file
        #[arg(long)]
        apply: bool,

        /// File with test prompts (one per line)
        #[arg(short, long)]
        prompts: Option<PathBuf>,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Fail the build on broken or low-quality skills
    Ci {
        /// Path to check
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Minimum quality score threshold
        #[arg(long, default_value = "70")]
        threshold: u8,

        /// Agent harness for smoke testing; the build fails if it isn't installed
        #[arg(long)]
        harness: Option<String>,

        /// With --harness: lint only (and pass) when the harness isn't installed
        #[arg(long, requires = "harness")]
        skip_unavailable_harness: bool,

        /// Pass when no SKILL.md files are found (by default that fails the build)
        #[arg(long)]
        allow_empty: bool,

        /// Output format
        #[arg(long, value_enum, default_value_t = commands::ci::Format::Text)]
        format: commands::ci::Format,

        /// Run the checks on AgentSkillsPro instead of locally (needs `pruf login`)
        #[arg(long)]
        cloud: bool,

        /// With --cloud: seconds to wait for the job
        #[arg(long, default_value = "900", requires = "cloud")]
        timeout: u64,

        /// Also append a markdown summary to this file (e.g. $GITHUB_STEP_SUMMARY)
        #[arg(long, value_name = "FILE")]
        summary: Option<PathBuf>,
    },

    /// Serve pruf's tools over MCP (stdio)
    Mcp {
        /// Ignored: the server speaks stdio
        #[arg(short, long, hide = true)]
        port: Option<u16>,
    },

    /// Log in to AgentSkillsPro
    Login {
        /// Use an API key instead of the browser device-code flow (or set PRUF_API_KEY)
        #[arg(long)]
        api_key: Option<String>,
    },

    /// Log out of AgentSkillsPro
    Logout,

    /// Publish a skill to the AgentSkillsPro marketplace
    Publish {
        /// Skill directory or its SKILL.md
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Version of a new listing [default: 1.0.0]
        #[arg(long, value_name = "VERSION")]
        skill_version: Option<String>,

        /// Price in cents of a new listing (0 = free) [default: 0]
        #[arg(long)]
        price_cents: Option<i64>,

        /// Industry vertical of a new listing (legal, finance, healthcare, marketing, hr, general) [default: general]
        #[arg(long)]
        vertical: Option<String>,

        /// Functional category of a new listing [default: general]
        #[arg(long)]
        category: Option<String>,

        /// Visible only to your workspace (Enterprise)
        #[arg(long)]
        private: bool,

        /// Re-upload the files of a version that's already published
        #[arg(long)]
        replace: bool,

        /// Upload files that look like secrets (.env, private keys, credentials)
        #[arg(long)]
        include_sensitive_files: bool,

        /// List the files that would be uploaded, and stop
        #[arg(long)]
        dry_run: bool,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Show the top skills on AgentSkillsPro
    Leaderboard {
        /// Maximum number of entries to show
        #[arg(short, long, default_value = "20")]
        limit: usize,

        /// Only this vertical or category
        #[arg(long)]
        vertical: Option<String>,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Show a skill's trigger-rate results on AgentSkillsPro
    Results {
        /// Skill name or ID
        skill: String,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Install a skill from AgentSkillsPro
    Install {
        /// Skill name to install
        name: String,

        /// Install into this project's .claude/skills instead of ~/.claude/skills
        #[arg(long)]
        project: bool,

        /// Replace a same-named skill pruf didn't install, or one you've edited
        #[arg(long)]
        force: bool,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Search the AgentSkillsPro skill marketplace
    #[command(
        after_help = "Find skills that compete with yours: pruf search --like .claude/skills/my-skill"
    )]
    Search {
        /// Search query
        #[arg(required_unless_present = "like")]
        query: Option<String>,

        /// Find marketplace skills that compete with this skill (SKILL.md or its folder)
        #[arg(long, value_name = "SKILL", conflicts_with = "query")]
        like: Option<PathBuf>,

        /// Maximum number of results
        #[arg(short, long, default_value = "10")]
        limit: usize,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Ask AgentSkillsPro to crawl a public GitHub repo and list its skills
    Submit {
        /// GitHub repository URL, e.g. https://github.com/owner/repo
        repo: String,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Update installed skills
    Update {
        /// Skill name (omit to update all)
        name: Option<String>,

        /// Overwrite skills you've edited since installing them
        #[arg(long)]
        force: bool,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    // Logs go to stderr so stdout stays clean for JSON and MCP.
    let filter = if cli.verbose {
        "pruf=debug"
    } else {
        "pruf=warn"
    };
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    match run(cli.command.unwrap_or(Commands::Doctor {
        path: None,
        json: false,
    }))
    .await
    {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            anstream::eprintln!("\x1b[31merror:\x1b[0m {e:#}");
            ExitCode::from(2)
        }
    }
}

/// Run a command. `Ok(false)` means it ran but found failures (exit 1).
async fn run(command: Commands) -> Result<bool> {
    let ok = |r: Result<()>| r.map(|()| true);
    match command {
        Commands::Doctor { path, json } => commands::doctor::run(path, json).await,
        Commands::Check {
            path,
            format,
            max_tokens,
        }
        | Commands::Lint {
            path,
            format,
            max_tokens,
        } => commands::check::run(path, format, max_tokens).await,
        Commands::Trace {
            skill,
            prompt,
            agent,
            model,
            json,
        } => ok(commands::trace::run(skill, prompt, agent, model, json).await),
        Commands::WhyNot {
            skill,
            prompt,
            all,
            json,
        } => ok(commands::why_not::run(skill, prompt, all, json).await),
        Commands::Compare {
            v1,
            v2,
            prompts,
            agent,
            json,
        } => ok(commands::compare::run(v1, v2, prompts, agent, json).await),
        Commands::Bench {
            skill,
            prompt,
            prompts,
            iterations,
            harness,
            models,
            skills_dir,
            compete_with,
            json,
        } => ok(commands::bench::run(
            skill,
            prompt,
            prompts,
            iterations as usize,
            harness,
            models,
            skills_dir,
            compete_with,
            json,
        )
        .await),
        Commands::Improve {
            skill,
            dry_run,
            apply,
            prompts,
            json,
        } => ok(commands::improve::run(skill, dry_run, apply, prompts, json).await),
        Commands::Ci {
            path,
            threshold,
            harness,
            skip_unavailable_harness,
            allow_empty,
            format,
            cloud,
            timeout,
            summary,
        } => {
            commands::ci::run(commands::ci::Options {
                path,
                threshold,
                harness,
                skip_unavailable_harness,
                allow_empty,
                format,
                cloud,
                timeout: std::time::Duration::from_secs(timeout),
                summary,
            })
            .await
        }
        Commands::Mcp { port } => ok(commands::mcp::run(port).await),
        Commands::Login { api_key } => ok(commands::login::run(api_key).await),
        Commands::Logout => ok(commands::logout::run().await),
        Commands::Publish {
            path,
            skill_version: version,
            price_cents,
            vertical,
            category,
            private,
            replace,
            include_sensitive_files,
            dry_run,
            json,
        } => ok(commands::publish::run(commands::publish::Options {
            path,
            version,
            price_cents,
            vertical,
            category,
            private,
            replace,
            include_sensitive: include_sensitive_files,
            dry_run,
            json,
        })
        .await),
        Commands::Leaderboard {
            limit,
            vertical,
            json,
        } => ok(commands::leaderboard::run(limit, vertical, json).await),
        Commands::Results { skill, json } => ok(commands::results::run(skill, json).await),
        Commands::Install {
            name,
            project,
            force,
            json,
        } => ok(commands::install::run(name, project, force, json).await),
        Commands::Search {
            query,
            like,
            json,
            limit,
        } => ok(match (like, query) {
            (Some(skill), _) => commands::search::like(skill, json, limit).await,
            (None, Some(q)) => commands::search::run(q, json, limit).await,
            (None, None) => unreachable!("clap requires a query or --like"),
        }),
        Commands::Submit { repo, json } => ok(commands::submit::run(repo, json).await),
        Commands::Update { name, force, json } => {
            ok(commands::update::run(name, force, json).await)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn help_lists_every_command() {
        for sub in Cli::command().get_subcommands() {
            let name = sub.get_name();
            assert!(
                COMMAND_GROUPS.contains(&format!("  {name} ")),
                "`{name}` missing from COMMAND_GROUPS"
            );
        }
    }

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
