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

Use inside your agent (Claude Code, Codex):
  init         Install pruf's skill so your agent knows how to use pruf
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

/// The end of `pruf --help`: what an agent or script needs to drive pruf.
const AFTER_HELP: &str = "\
Run `pruf` with no arguments to check every skill in this project (.claude/skills,
.agents/skills) and your personal skills (~/.claude/skills, ~/.agents/skills, ~/.codex/skills).

For scripts and agents:
  --json       every command that reports something takes it (check, lint and ci also
               accept --format json); results on stdout, logs on stderr. With --json,
               an error is one object on stdout: {\"error\":{\"message\":..,\"kind\":..}}
  Exit codes   0 ok, 1 problems found (failing skills, a failed gate), 2 error or bad usage
  Offline      doctor, check, lint, why-not and ci (without --cloud). Nothing prompts.
  Accounts     set PRUF_API_KEY (`pruf login` opens a browser)
  Fixing       findings carry a `fix`; after editing, rerun the same command
  MCP          codex mcp add pruf -- pruf mcp   |   claude mcp add pruf -- pruf mcp

Docs: https://pruf.agentskillspro.com/docs/";

const CHECK_AFTER_HELP: &str = "\
Examples:
  pruf check .claude/skills/my-skill       # one skill (its folder or SKILL.md)
  pruf check . --json                      # [{path, name, valid, quality_score, errors, warnings}]

Each error and warning has a code (https://pruf.agentskillspro.com/lint/) and, where pruf
can name one, a `fix`. Exit codes: 0 all valid, 1 a skill has errors, 2 error.";

const WHY_NOT_AFTER_HELP: &str = "\
Examples:
  pruf why-not .claude/skills/code-review \"check my changes before I merge\"
  pruf why-not .claude/skills/code-review \"check my changes\" --all --json

Exit codes: 0 when it ran (read the verdict), 2 error.";

/// The end of `pruf ci --help`: copy-paste CI setup, pinned to this release.
const CI_AFTER_HELP: &str = concat!(
    "GitHub Actions (.github/workflows/skills.yml):\n",
    "  on: pull_request\n",
    "  jobs:\n",
    "    pruf:\n",
    "      runs-on: ubuntu-latest\n",
    "      steps:\n",
    "        - uses: actions/checkout@v4\n",
    "        - uses: agentskillspro/pruf@v",
    env!("CARGO_PKG_VERSION"),
    "\n",
    "          with:\n",
    "            path: .\n",
    "            threshold: 70\n",
    "\n",
    "Any other CI: pruf ci . --format github   (annotations; exit 1 fails the job)\n",
    "Machine-readable: pruf ci . --json\n",
    "Exit codes: 0 every skill passed, 1 a skill failed or nothing was found, 2 error"
);

#[derive(Parser)]
#[command(name = "pruf", version, propagate_version = true)]
#[command(about = "Find out why your Claude Agent Skill doesn't fire, and fix it.")]
#[command(
    help_template = "{about-with-newline}\n{usage-heading} {usage}\n\n{before-help}\n\nOptions:\n{options}{after-help}",
    before_help = COMMAND_GROUPS,
    after_help = AFTER_HELP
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
    #[command(after_help = "\
Examples:
  pruf                     # same as pruf doctor
  pruf doctor --json       # {skills: [...], conflicts: [...], next_steps: [...]}
  pruf doctor skills/      # only the skills under skills/
  pruf doctor --conflict-threshold 0.5   # report fewer competing pairs

Competing skills: pairs whose names and descriptions share at least
--conflict-threshold of their key words (keyword overlap, the measure
why-not uses; wording, not meaning), and pairs that both match one of either
skill's example prompts (triggers or quoted examples in the description), as
why-not --all would report for that prompt. Conflicts never fail doctor.")]
    Doctor {
        /// Only check skills under this path (default: the project's and your personal skills)
        path: Option<PathBuf>,

        /// Keyword overlap (0-1) at or above which two skills are reported as competing
        #[arg(long, value_name = "0-1", default_value_t = pruf_core::diagnose::CONFLICT_THRESHOLD, value_parser = parse_fraction)]
        conflict_threshold: f64,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Lint SKILL.md files: errors, warnings, quality score
    #[command(after_help = CHECK_AFTER_HELP)]
    Check {
        /// SKILL.md file or directory (default: the project's and your personal skills)
        path: Option<PathBuf>,

        /// Output format
        #[arg(short, long, value_enum, default_value_t = commands::check::Format::Text)]
        format: commands::check::Format,

        /// Output as JSON (same as --format json)
        #[arg(long, conflicts_with = "format")]
        json: bool,

        /// Maximum allowed token count (default: 10000)
        #[arg(long)]
        max_tokens: Option<usize>,
    },

    /// Alias for check
    #[command(after_help = CHECK_AFTER_HELP)]
    Lint {
        /// SKILL.md file or directory (default: the project's and your personal skills)
        path: Option<PathBuf>,

        /// Output format
        #[arg(short, long, value_enum, default_value_t = commands::check::Format::Text)]
        format: commands::check::Format,

        /// Output as JSON (same as --format json)
        #[arg(long, conflicts_with = "format")]
        json: bool,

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
    #[command(after_help = WHY_NOT_AFTER_HELP)]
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
    #[command(after_help = CI_AFTER_HELP)]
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

        /// Output as JSON (same as --format json)
        #[arg(long, conflicts_with = "format")]
        json: bool,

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

    /// Install pruf's skill for Claude Code and Codex, so they know when and how to run pruf
    #[command(
        after_help = "Writes .claude/skills/pruf/SKILL.md (Claude Code) and .agents/skills/pruf/SKILL.md (Codex)\nin this project, or under your home directory with --global."
    )]
    Init {
        /// Which agent to install it for
        #[arg(long, value_enum, default_value_t = commands::init::Agent::All)]
        agent: commands::init::Agent,

        /// Install for every project (~/.claude/skills, ~/.agents/skills)
        #[arg(long)]
        global: bool,

        /// Replace a copy that differs (e.g. one you edited)
        #[arg(long)]
        force: bool,

        /// Output as JSON
        #[arg(long)]
        json: bool,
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

        /// Version to publish [default: `version` in SKILL.md, else 1.0.0 for a new listing].
        /// Newer than the listed version publishes a new version
        #[arg(long, value_name = "VERSION")]
        skill_version: Option<String>,

        /// Price in cents (0 = free) [default: 0 for a new listing]; changes an existing one
        #[arg(long)]
        price_cents: Option<i64>,

        /// Industry vertical (legal, finance, healthcare, marketing, hr, general) [default: general]; changes an existing listing
        #[arg(long)]
        vertical: Option<String>,

        /// Functional category [default: general]; changes an existing listing
        #[arg(long)]
        category: Option<String>,

        /// Visible only to your workspace (Enterprise); also makes an existing listing private
        #[arg(long)]
        private: bool,

        /// Re-upload the files of the listed version in place instead of publishing a new version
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

impl Commands {
    /// Whether the caller asked for machine-readable output.
    fn wants_json(&self) -> bool {
        match self {
            Commands::Check { json, format, .. } | Commands::Lint { json, format, .. } => {
                *json || *format == commands::check::Format::Json
            }
            Commands::Ci { json, format, .. } => *json || *format == commands::ci::Format::Json,
            Commands::Doctor { json, .. }
            | Commands::Trace { json, .. }
            | Commands::WhyNot { json, .. }
            | Commands::Compare { json, .. }
            | Commands::Bench { json, .. }
            | Commands::Improve { json, .. }
            | Commands::Publish { json, .. }
            | Commands::Leaderboard { json, .. }
            | Commands::Results { json, .. }
            | Commands::Install { json, .. }
            | Commands::Search { json, .. }
            | Commands::Submit { json, .. }
            | Commands::Update { json, .. }
            | Commands::Init { json, .. } => *json,
            Commands::Mcp { .. } | Commands::Login { .. } | Commands::Logout => false,
        }
    }
}

/// Whether raw arguments ask for JSON, for errors clap reports before a
/// command exists.
fn args_want_json(args: &[String]) -> bool {
    args.iter().any(|a| a == "--json" || a == "--format=json")
        || args
            .windows(2)
            .any(|w| matches!(w[0].as_str(), "--format" | "-f") && w[1] == "json")
}

/// What went wrong, coarsely, so a script can decide what to do next.
fn error_kind(e: &anyhow::Error) -> &'static str {
    use api::ApiError;
    for cause in e.chain() {
        if let Some(api) = cause.downcast_ref::<ApiError>() {
            return match api {
                ApiError::Unauthorized | ApiError::Forbidden(_) | ApiError::PaymentRequired(_) => {
                    "auth"
                }
                ApiError::NotFound(_) => "not_found",
                ApiError::Network { .. } => "network",
                ApiError::RateLimited => "rate_limited",
                ApiError::Conflict(_) => "conflict",
                ApiError::BadRequest(_) => "invalid",
                ApiError::Unsupported(_) | ApiError::Server { .. } | ApiError::Decode(..) => "api",
            };
        }
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            return match io.kind() {
                std::io::ErrorKind::NotFound => "not_found",
                std::io::ErrorKind::PermissionDenied => "permission",
                _ => "io",
            };
        }
    }
    let msg = e.to_string();
    if msg.starts_with("path not found") || msg.starts_with("no SKILL.md in") {
        "not_found"
    } else {
        "error"
    }
}

/// `{"error":{"message":..,"kind":..}}` on stdout.
fn print_json_error(message: &str, kind: &str) {
    let v = serde_json::json!({ "error": { "message": message, "kind": kind } });
    println!("{v}");
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            use clap::error::ErrorKind;
            let args: Vec<String> = std::env::args().collect();
            let shows_help = matches!(
                e.kind(),
                ErrorKind::DisplayHelp
                    | ErrorKind::DisplayVersion
                    | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            );
            if !shows_help && args_want_json(&args) {
                let rendered = e.render().to_string();
                let first = rendered
                    .lines()
                    .next()
                    .unwrap_or("invalid arguments")
                    .trim_start_matches("error: ");
                print_json_error(first, "usage");
            }
            e.exit();
        }
    };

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

    let command = cli.command.unwrap_or(Commands::Doctor {
        path: None,
        conflict_threshold: pruf_core::diagnose::CONFLICT_THRESHOLD,
        json: false,
    });
    let json = command.wants_json();
    match run(command).await {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(e) => {
            anstream::eprintln!("\x1b[31merror:\x1b[0m {e:#}");
            if json {
                print_json_error(&format!("{e:#}"), error_kind(&e));
            }
            ExitCode::from(2)
        }
    }
}

/// Run a command. `Ok(false)` means it ran but found failures (exit 1).
async fn run(command: Commands) -> Result<bool> {
    let ok = |r: Result<()>| r.map(|()| true);
    match command {
        Commands::Doctor {
            path,
            conflict_threshold,
            json,
        } => commands::doctor::run(path, conflict_threshold, json).await,
        Commands::Check {
            path,
            format,
            json,
            max_tokens,
        }
        | Commands::Lint {
            path,
            format,
            json,
            max_tokens,
        } => {
            let format = if json {
                commands::check::Format::Json
            } else {
                format
            };
            commands::check::run(path, format, max_tokens).await
        }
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
            json,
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
                format: if json {
                    commands::ci::Format::Json
                } else {
                    format
                },
                cloud,
                timeout: std::time::Duration::from_secs(timeout),
                summary,
            })
            .await
        }
        Commands::Init {
            agent,
            global,
            force,
            json,
        } => ok(commands::init::run(agent, global, force, json)),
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

/// A number from 0 to 1, for thresholds on a 0-1 score.
fn parse_fraction(s: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("`{s}` isn't a number"))?;
    if (0.0..=1.0).contains(&v) {
        Ok(v)
    } else {
        Err(format!("{v} is outside 0-1"))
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
