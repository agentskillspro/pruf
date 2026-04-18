# pruf

Skill validation and debugging tool for AI agent skills.

**56% of AI agent skills never fire.** Pruf tells you why -- and fixes it.

## What it does

- **`pruf check`** -- Static lint any SKILL.md file
- **`pruf trace`** -- Full decision tree of skill execution
- **`pruf why-not`** -- Diagnose why a skill didn't fire
- **`pruf compare`** -- Benchmark two skill versions side-by-side
- **`pruf bench`** -- Performance profiling (latency, tokens, trigger rate)
- **`pruf improve`** -- Auto-improve skills using traced data
- **`pruf ci`** -- CI/CD integration with exit codes and thresholds

All commands work locally, offline, against a single harness. No account required.

## Install

```bash
cargo install pruf-cli
```

Or build from source:

```bash
git clone https://github.com/pruf-dev/pruf
cd pruf
cargo build --release
```

## Quick start

```bash
# Lint a skill
pruf check ./skills/review/SKILL.md

# Trace execution
pruf trace ./skills/review/SKILL.md "review this PR"

# Find out why a skill didn't fire
pruf why-not ./skills/review/SKILL.md "look at my code"

# Run in CI
pruf ci --min-quality 80
```

## Cloud features (pruf.dev)

```bash
# Authenticate
pruf login

# Search and install community skills
pruf search "code review"
pruf install code-review

# Publish your skill for matrix testing (6 harnesses x 9 models)
pruf publish ./skills/review/SKILL.md

# Run full matrix in CI
pruf ci --cloud
```

## Architecture

```
crates/
├── pruf-core/       # Parser, linter, tracer, types
├── pruf-cli/        # CLI binary (pruf command)
├── pruf-mcp/        # MCP server (JSON-RPC tools)
├── pruf-harness/    # Agent harness adapters (Claude Code, Codex, etc.)
└── pruf-corpus/     # Test corpus generation
skill/               # The /pruf skill for Claude Code
```

## License

MIT
