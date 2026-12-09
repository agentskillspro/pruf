//! Pruf CLI - Skill validation and debugging

use anyhow::Result;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

mod auth;
mod commands;

#[derive(Parser)]
#[command(name = "pruf")]
#[command(author, version, about, long_about = None)]
#[command(propagate_version = true)]
struct Cli {
    #[command(subcommand)]
    command: Commands,

    /// Enable verbose output
    #[arg(short, long, global = true)]
    verbose: bool,
}

#[derive(Subcommand)]
enum Commands {
    /// Check/lint SKILL.md files
    Check {
        /// Path to SKILL.md file(s)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output format (text, json)
        #[arg(short, long, default_value = "text")]
        format: String,

        /// Maximum allowed token count (default: 10000)
        #[arg(long)]
        max_tokens: Option<usize>,
    },

    /// Lint SKILL.md files (alias for check)
    Lint {
        /// Path to SKILL.md file(s)
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output format (text, json)
        #[arg(short, long, default_value = "text")]
        format: String,

        /// Maximum allowed token count (default: 10000)
        #[arg(long)]
        max_tokens: Option<usize>,
    },

    /// Trace skill execution
    Trace {
        /// Path to SKILL.md
        skill: PathBuf,

        /// The prompt to trace
        prompt: String,

        /// Agent to test on (claude, cursor, codex, opencode, aider, droid)
        #[arg(short, long, default_value = "claude")]
        agent: String,

        /// Model to use (e.g. ollama-cloud/gemma3:4b)
        #[arg(short, long)]
        model: Option<String>,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Diagnose why a skill didn't fire
    WhyNot {
        /// Path to SKILL.md
        skill: PathBuf,

        /// The prompt that should have triggered the skill
        prompt: String,

        /// Check all skills in directory for trigger collisions
        #[arg(long)]
        all: bool,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Compare two skill versions
    Compare {
        /// Path to skill v1
        v1: PathBuf,

        /// Path to skill v2
        v2: PathBuf,

        /// File with test prompts (one per line)
        #[arg(short, long)]
        prompts: Option<PathBuf>,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Run benchmarks on a skill across prompts and models (with competition)
    Bench {
        /// Path to SKILL.md
        skill: PathBuf,

        /// Single prompt to benchmark
        #[arg(short, long)]
        prompt: Option<String>,

        /// File with prompts (one per line) for boundary testing
        #[arg(long)]
        prompts: Option<PathBuf>,

        /// Number of iterations per prompt/model combination
        #[arg(short, long, default_value = "1")]
        iterations: usize,

        /// Agent harness to use
        #[arg(long, default_value = "claude")]
        harness: String,

        /// Comma-separated models to test (e.g. ollama-cloud/gemma3:4b,ollama-cloud/qwen3.5:397b)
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

    /// Auto-improve a skill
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

    /// Full CI audit (lint + runtime tests)
    Ci {
        /// Path to check
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Minimum quality score threshold
        #[arg(long, default_value = "70")]
        threshold: u8,

        /// Agent harness for smoke testing
        #[arg(long)]
        harness: Option<String>,

        /// Output format (text, github)
        #[arg(long, default_value = "text")]
        format: String,

        /// Run CI in the cloud via pruf.dev
        #[arg(long)]
        cloud: bool,
    },

    /// Start MCP server
    Mcp {
        /// Port to listen on
        #[arg(short, long, default_value = "3333")]
        port: u16,
    },

    /// Log in to pruf.dev
    Login {
        /// API key (prompted interactively if not provided)
        #[arg(long)]
        api_key: Option<String>,
    },

    /// Log out from pruf.dev
    Logout,

    /// Publish a skill to pruf.dev
    Publish {
        /// Path to skill directory or SKILL.md file
        #[arg(default_value = ".")]
        path: PathBuf,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Show the skill leaderboard
    Leaderboard {
        /// Maximum number of entries to show
        #[arg(short, long, default_value = "20")]
        limit: usize,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Show evaluation results for a skill
    Results {
        /// Skill name or ID
        skill: String,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Install a skill from pruf.dev
    Install {
        /// Skill name to install
        name: String,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Search for skills on pruf.dev
    Search {
        /// Search query
        query: String,

        /// Maximum number of results
        #[arg(short, long, default_value = "10")]
        limit: usize,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Update installed skills
    Update {
        /// Skill name (omit to update all)
        name: Option<String>,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Initialize logging
    let filter = if cli.verbose {
        "pruf=debug"
    } else {
        "pruf=info"
    };

    tracing_subscriber::fmt().with_env_filter(filter).init();

    match cli.command {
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
        } => commands::trace::run(skill, prompt, agent, model, json).await,
        Commands::WhyNot {
            skill,
            prompt,
            all,
            json,
        } => commands::why_not::run(skill, prompt, all, json).await,
        Commands::Compare {
            v1,
            v2,
            prompts,
            json,
        } => commands::compare::run(v1, v2, prompts, json).await,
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
        } => {
            commands::bench::run(
                skill,
                prompt,
                prompts,
                iterations,
                harness,
                models,
                skills_dir,
                compete_with,
                json,
            )
            .await
        }
        Commands::Improve {
            skill,
            dry_run,
            apply,
            prompts,
            json,
        } => commands::improve::run(skill, dry_run, apply, prompts, json).await,
        Commands::Ci {
            path,
            threshold,
            harness,
            format,
            cloud,
        } => commands::ci::run(path, threshold, harness, format, cloud).await,
        Commands::Mcp { port } => commands::mcp::run(port).await,
        Commands::Login { api_key } => commands::login::run(api_key).await,
        Commands::Logout => commands::logout::run().await,
        Commands::Publish { path, json } => commands::publish::run(path, json).await,
        Commands::Leaderboard { limit, json } => commands::leaderboard::run(limit, json).await,
        Commands::Results { skill, json } => commands::results::run(skill, json).await,
        Commands::Install { name, json } => commands::install::run(name, json).await,
        Commands::Search { query, json, limit } => commands::search::run(query, json, limit).await,
        Commands::Update { name, json } => commands::update::run(name, json).await,
    }
}
