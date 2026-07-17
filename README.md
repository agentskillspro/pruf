# pruf — does your Claude skill actually fire?

[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](https://opensource.org/licenses/MIT)
[![Website](https://img.shields.io/badge/site-pruf.claudeskillspro.com-blue)](https://pruf.claudeskillspro.com)
[![Docs](https://img.shields.io/badge/docs-ClaudeSkillPro-blue)](https://pruf.claudeskillspro.com)

**pruf is an open-source tool that validates whether a Claude Agent Skill (`SKILL.md`) will actually fire** — it lints the skill definition, traces why a skill did or didn't activate for a given prompt, and diagnoses trigger problems. It runs **offline, with no account required**.

If you've ever asked *"why isn't my skill triggering?"*, pruf is the agent skill linter and trace tool that answers it. Point it at a `SKILL.md`, give it a prompt, and it shows you the decision tree: whether the trigger matched, where the description falls short, and how to fix it. Works with Claude Code, Cursor, Codex, Aider, Opencode, and Droid — locally, from the command line, or as an [MCP](https://modelcontextprotocol.io) server.

```bash
npx @claudeskillspro/pruf why-not ./skills/review/SKILL.md "look at my code"
```

## Why skill validation matters

Agent Skills extend AI coding agents with reusable capabilities, but most skills are written blind. Authors have no reliable way to know whether a skill actually triggers, how it behaves across different prompts, or why it silently fails. A skill that never fires is dead weight — and the failure is invisible until you go looking for it.

pruf gives you the missing feedback loop for `SKILL.md` files: static linting, execution tracing, failure diagnosis, version comparison, and benchmarking — all from the CLI, all offline.

## Quickstart

Run it instantly with `npx` (downloads the prebuilt binary for your platform, no Rust toolchain needed):

```bash
# Lint a skill definition
npx @claudeskillspro/pruf check ./skills/review/SKILL.md

# Find out why a skill didn't fire for a prompt
npx @claudeskillspro/pruf why-not ./skills/review/SKILL.md "look at my code"
```

Or install the native CLI from crates.io:

```bash
cargo install pruf-cli
# then:
pruf check ./skills/review/SKILL.md
```

## Key features

- **Static lint** — catch missing frontmatter fields, token-budget violations, empty sections, and structural issues in `SKILL.md` before you ship.
- **Execution tracing** — see the full decision tree: trigger matching, context injection, token usage, and output.
- **Trigger diagnosis (`why-not`)** — understand exactly why a skill did *not* fire for a prompt, with a semantic-overlap score and a suggested description rewrite.
- **Version comparison** — benchmark two skill versions side by side on trigger rate, quality, latency, and token cost.
- **Benchmarking** — profile a skill across prompts, models, and competing skills.
- **MCP server** — expose skill validation as tools over the Model Context Protocol for AI-powered IDEs and editors.
- **CI-friendly** — enforce quality thresholds with exit codes and GitHub Actions output; every command emits machine-readable output (`check`/`lint`/`ci` via `--format`, other commands via `--json`).
- **Offline, no account** — the core linting, tracing, and diagnosis run entirely on your machine.

## The confidence stack

pruf answers one question — *does the skill fire?* — as part of a family of open-source tools from [ClaudeSkillPro](https://www.claudeskillspro.com) that together tell you whether an Agent Skill is worth trusting:

| Question | Tool | |
|---|---|---|
| Does the skill fire? | **[pruf](https://pruf.claudeskillspro.com)** | validation & tracing for `SKILL.md` |
| Is it safe? Can I self-host? | **[kungfu](https://kungfu.claudeskillspro.com)** | security scanning + private skills server |
| Which model should run it? | **[serum](https://serum.claudeskillspro.com)** | behavioral LLM testing & AQ scoring |
| Does it produce good output? | **[ClaudeSkillPro](https://www.claudeskillspro.com/benchmarks)** | curated skill evals & benchmarks |

## Usage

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

### Diagnose why a skill didn't fire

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
| `pruf check [path]` | Static lint `SKILL.md` files (alias: `pruf lint`) |
| `pruf trace <skill> "<prompt>"` | Trace skill execution against a prompt |
| `pruf why-not <skill> "<prompt>"` | Diagnose why a skill did not fire |
| `pruf compare <v1> <v2>` | Benchmark two skill versions side by side |
| `pruf bench <skill>` | Performance profiling across prompts, models, and competitors |
| `pruf improve <skill>` | Auto-improve a skill using LLM-powered rewriting |
| `pruf ci [path]` | CI/CD audit with thresholds and exit codes |
| `pruf mcp` | Start the MCP server for IDE integration |
| `pruf search "<query>"` | Search community skills on ClaudeSkillPro |
| `pruf install <name>` | Install a skill from the ClaudeSkillPro registry |
| `pruf publish [path]` | Publish a skill to ClaudeSkillPro for matrix testing |
| `pruf leaderboard` | View skill and author rankings |

All commands emit machine-readable output: `check`, `lint`, and `ci` via `--format json` (`ci` also supports `--format github`); `trace`, `why-not`, `compare`, `bench`, and `improve` via `--json`. Use `-v` / `--verbose` for debug logging.

## MCP server

pruf ships an MCP (Model Context Protocol) server that exposes skill validation as tools for AI-powered IDEs and editors.

```bash
pruf mcp --port 3333
```

| Tool | Description |
|------|-------------|
| `skill/audit` | Static lint and runtime smoke test a `SKILL.md` |
| `skill/trace` | Trace skill execution and capture the decision tree |
| `skill/diagnose` | Explain why a skill did not fire |
| `skill/compare` | Benchmark two skill versions |

To register in Claude Desktop or VS Code, add to your MCP settings:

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

See the [MCP server documentation](https://pruf.claudeskillspro.com/mcp-server/) for full setup.

## Who it's for

- **Skill authors & agent developers** — stop guessing whether your `SKILL.md` will trigger. Lint it, trace it against real prompts, and see the exact word that broke the match before you publish.
- **Teams shipping AI agents** — wire `pruf ci` into your pipeline so a skill that stops firing fails the build instead of silently degrading in production.
- **Enterprises standardizing on Agent Skills** — validate every skill offline, with no data leaving your machine and no account required, then optionally run cloud matrix testing across harnesses and models when you need broader coverage.

## Cloud (optional)

The local CLI is fully offline. [ClaudeSkillPro](https://pruf.claudeskillspro.com) adds matrix testing across multiple harnesses and models, a skill registry, and a leaderboard via `pruf login`, `pruf search`, `pruf install`, `pruf publish`, and `pruf results`. None of it is required to lint, trace, or diagnose a skill.

## Architecture

```
crates/
  pruf-core/       Core library: parser, linter, tracer, scorer, rewriter
  pruf-cli/        CLI binary (the `pruf` command)
  pruf-mcp/        MCP server (JSON-RPC over stdio)
  pruf-harness/    Agent harness adapters (Claude Code, Codex, Cursor, Aider, Opencode, Droid)
  pruf-corpus/     Test corpus generation for benchmarking
  pruf-wasm/       WebAssembly bindings powering the in-browser playground
skill/             The /pruf skill for Claude Code (pruf validates itself)
```

The workspace is a standard Cargo workspace. `pruf-cli` depends on the other crates; `pruf-core` has no internal dependencies and can be used as a standalone library. See the [architecture docs](https://pruf.claudeskillspro.com/architecture/) for data flow and extension points.

## Contributing

Requires Rust 1.85+ (edition 2024).

```bash
cargo build --workspace       # build
cargo test --workspace        # test
cargo clippy --workspace -- -D warnings   # lint
cargo fmt --all               # format
```

## Links

- **Website & docs:** https://pruf.claudeskillspro.com
- **Marketplace:** https://www.claudeskillspro.com
- **Sibling tools:** [kungfu](https://kungfu.claudeskillspro.com) · [serum](https://serum.claudeskillspro.com)
- **Source:** https://github.com/claudeskillspro/pruf
- **crates.io:** https://crates.io/crates/pruf-cli
- **npm:** https://www.npmjs.com/package/@claudeskillspro/pruf

## License

MIT. See [LICENSE](LICENSE).
