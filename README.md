# pruf

[![CI](https://github.com/claudeskillspro/pruf/actions/workflows/ci.yml/badge.svg)](https://github.com/claudeskillspro/pruf/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/pruf-cli.svg)](https://crates.io/crates/pruf-cli)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](https://opensource.org/licenses/MIT)
[![Docs](https://img.shields.io/badge/docs-ClaudeSkillPro-blue)](https://pruf.claudeskillspro.com)

**56% of AI agent skills never fire. Pruf tells you why -- and fixes it.**

Pruf is a CLI tool for validating, debugging, and improving AI agent skills (`SKILL.md` files). It works with Claude Code, Cursor, Codex, Aider, Opencode, and Droid -- locally, offline, no account required.

## The Problem

AI coding agents rely on skill files to extend their capabilities. But most skills are written blind: authors have no way to know whether a skill actually triggers, how it performs against different prompts, or why it silently fails. The result is that over half of published skills never fire in real usage.

Pruf gives you the missing feedback loop: static analysis, execution tracing, failure diagnosis, version comparison, benchmarking, and automated improvement -- all from the command line.

## Features

- **Static lint** -- Catch missing fields, token budget violations, empty sections, and structural issues before deployment
- **Execution tracing** -- See the full decision tree: trigger matching, context injection, token usage, and output
- **Failure diagnosis** -- Understand exactly why a skill did not fire for a given prompt, with semantic overlap scoring
- **Version comparison** -- Benchmark two skill versions side-by-side on trigger rate, quality, latency, and token cost
- **Benchmarking** -- Profile performance across prompts, models, and competing skills
- **Auto-improvement** -- LLM-powered rewriting that improves trigger rate and quality based on traced data
- **CI/CD integration** -- Enforce quality thresholds with exit codes and GitHub Actions output
- **MCP server** -- Expose skill validation tools via the Model Context Protocol for IDE integration
- **Cloud matrix testing** -- Test skills across 6 harnesses and 9 models on [ClaudeSkillPro](https://pruf.claudeskillspro.com)

## Installation

### From crates.io

```bash
cargo install pruf-cli
```

### From source

```bash
git clone https://github.com/claudeskillspro/pruf
cd pruf
cargo build --release
# Binary is at ./target/release/pruf
```

### Pre-built binaries

Pre-built binaries for Linux, macOS, and Windows are available on the [GitHub Releases](https://github.com/claudeskillspro/pruf/releases) page.

## Quick Start

### Lint a skill

```bash
$ pruf check ./skills/review/SKILL.md

PASS code-review (./skills/review/SKILL.md)
  Tokens: 1250 | Quality: 92/100

FAIL git-commit (./skills/commit/SKILL.md)
  Tokens: 3500 | Quality: 45/100
  ERROR [E001]: Token count 3500 exceeds maximum 3000
  WARN  [W002]: Missing author field
```

### Trace execution

```bash
$ pruf trace ./skills/review/SKILL.md "review this PR"

Trace: code-review
  Step 1: trigger_match ........... PASS  (keyword "review" matched)
  Step 2: context_injection ....... PASS  (3 files injected)
  Step 3: token_budget ............ PASS  (1250 / 10000 tokens)
  Step 4: execution ............... PASS  (latency: 1.2s)

  Triggered: true
  Tokens: 1250
  Latency: 1.2s
```

### Diagnose a failure

```bash
$ pruf why-not ./skills/review/SKILL.md "look at my code"

Diagnosis for ./skills/review/SKILL.md

  Failure Mode: description_mismatch
  Explanation: The skill description focuses on "code review" but the prompt
               asks to "look at code" without using the word "review".

  Semantic Overlap Score: 0.42 (threshold: 0.60)

  Suggested Rewrite:
    - Current: "Review code for best practices and bugs"
    + Suggested: "Examine, look at, or review code for issues and improvements"
```

### Compare two versions

```bash
$ pruf compare ./v1/SKILL.md ./v2/SKILL.md

Comparing v1 vs v2

             |    v1    |    v2    |  Delta
-------------+----------+----------+---------
Trigger Rate |   78%    |   91%    |  +13%
Quality      |   85     |   89     |  +4
Latency p50  |  1.2s    |  1.4s    |  +0.2s
Token Cost   |  1250    |  1180    |  -70

Recommendation: v2
Reasoning: v2 has significantly better trigger rate (+13%) with minimal
           latency increase. Quality also improved.
```

### Run in CI

```bash
$ pruf ci --threshold 80 --format github

::notice file=skills/review/SKILL.md::PASS code-review (quality: 92)
::error file=skills/commit/SKILL.md::FAIL git-commit (quality: 45, below threshold 80)
```

## Commands

| Command | Description |
|---------|-------------|
| `pruf check [path]` | Static lint SKILL.md files (alias: `pruf lint`) |
| `pruf trace <skill> "<prompt>"` | Trace skill execution against a prompt |
| `pruf why-not <skill> "<prompt>"` | Diagnose why a skill did not fire |
| `pruf compare <v1> <v2>` | Benchmark two skill versions side-by-side |
| `pruf bench <skill>` | Performance profiling across prompts, models, and competitors |
| `pruf improve <skill>` | Auto-improve a skill using LLM-powered rewriting |
| `pruf ci [path]` | CI/CD audit with thresholds and exit codes |
| `pruf mcp` | Start the MCP server for IDE integration |
| `pruf login` | Authenticate with ClaudeSkillPro |
| `pruf logout` | Remove stored credentials |
| `pruf search "<query>"` | Search for community skills on ClaudeSkillPro |
| `pruf install <name>` | Install a skill from the ClaudeSkillPro registry |
| `pruf update [name]` | Update installed skills to latest version |
| `pruf publish [path]` | Publish a skill to ClaudeSkillPro for matrix testing |
| `pruf leaderboard` | View skill and author rankings |
| `pruf results <skill>` | Fetch matrix testing results |

All commands support `--json` for machine-readable output. Use `-v` / `--verbose` for debug logging.

## MCP Server

Pruf includes an MCP (Model Context Protocol) server that exposes skill validation as tools for AI-powered IDEs and editors.

```bash
# Start the MCP server
pruf mcp --port 3333
```

Available MCP tools:

| Tool | Description |
|------|-------------|
| `skill/audit` | Static lint and runtime smoke test a SKILL.md |
| `skill/trace` | Trace skill execution and capture the decision tree |
| `skill/diagnose` | Explain why a skill did not fire |
| `skill/compare` | Benchmark two skill versions |

To configure in Claude Desktop or VS Code, add to your MCP settings:

```json
{
  "mcpServers": {
    "pruf": {
      "command": "pruf",
      "args": ["mcp"]
    }
  }
}
```

See the [MCP Server documentation](https://pruf.claudeskillspro.com/mcp-server/) for full setup instructions.

## Cloud Features (ClaudeSkillPro)

The local CLI works offline with a single harness. [ClaudeSkillPro](https://pruf.claudeskillspro.com) adds matrix testing, a skill registry, and a leaderboard.

```bash
# Authenticate
pruf login

# Search and install community skills
pruf search "code review"
pruf install code-review

# Publish for matrix testing (6 harnesses x 9 models)
pruf publish ./skills/review/SKILL.md

# Run full matrix in CI
pruf ci --cloud

# View results
pruf results code-review
pruf leaderboard
```

| Feature | Local (free) | Cloud (ClaudeSkillPro) |
|---------|:---:|:---:|
| Static lint | Single skill | All synced skills |
| Trace / why-not / compare | Single harness | -- |
| Bench / improve | Single harness | -- |
| Matrix testing (6x9) | -- | Yes |
| CI/CD integration | Local tests | `--cloud` full matrix |
| Skill registry | `pruf install` | Browse + one-click |
| Git repo sync | -- | Auto-discover + test |
| Leaderboard | View via CLI | Full web dashboard |

## Architecture

```
crates/
  pruf-core/       Core library: parser, linter, tracer, scorer, rewriter
  pruf-cli/        CLI binary (the `pruf` command)
  pruf-mcp/        MCP server (JSON-RPC over stdio)
  pruf-harness/    Agent harness adapters (Claude Code, Codex, Cursor, Aider, Opencode, Droid)
  pruf-corpus/     Test corpus generation for benchmarking
skill/             The /pruf skill for Claude Code (pruf validates itself)
```

The workspace is a standard Cargo workspace. `pruf-cli` depends on all other crates. `pruf-core` has no internal dependencies and can be used as a library.

See the [Architecture documentation](https://pruf.claudeskillspro.com/architecture/) for details on data flow, key types, and extension points.

## Configuration

Pruf uses sensible defaults. You can override lint settings via CLI flags:

```bash
# Custom token limit
pruf check --max-tokens 5000 ./SKILL.md

# CI threshold
pruf ci --threshold 90

# Choose a harness
pruf trace --agent codex ./SKILL.md "test prompt"

# Choose a model
pruf trace --model ollama-cloud/gemma3:4b ./SKILL.md "test prompt"
```

Credentials are stored in `~/.pruf/credentials.json` after `pruf login`. Installed skills are tracked in `~/.pruf/installed.json`.

## Contributing

### Prerequisites

- Rust 1.85+ (edition 2024)
- Cargo

### Build

```bash
cargo build --workspace
```

### Test

```bash
cargo test --workspace
```

### Lint

```bash
cargo clippy --workspace -- -D warnings
```

### Format

```bash
cargo fmt --all
# Check only:
cargo fmt --all -- --check
```

### Project structure

The project uses a Cargo workspace with five crates. See `Cargo.toml` at the root for the full dependency graph.

## License

MIT. See [LICENSE](LICENSE) for details.

## Links

- [Documentation](https://pruf.claudeskillspro.com)
- [Cloud Platform](https://pruf.claudeskillspro.com)
- [GitHub](https://github.com/claudeskillspro/pruf)
- [Crates.io](https://crates.io/crates/pruf-cli)
