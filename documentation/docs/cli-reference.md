# CLI Reference

Complete reference for every pruf command, flag, and output format.

## Global flags

These flags are available on all commands:

| Flag | Short | Description |
|------|-------|-------------|
| `--verbose` | `-v` | Enable debug-level logging output |
| `--version` | | Print version and exit |
| `--help` | `-h` | Print help for the command |

## Commands

### pruf check

Static lint one or more SKILL.md files.

**Aliases:** `pruf lint`

```
pruf check [OPTIONS] [PATH]
```

**Arguments:**

| Argument | Default | Description |
|----------|---------|-------------|
| `PATH` | `.` | Path to a SKILL.md file or a directory to scan recursively |

**Options:**

| Flag | Short | Default | Description |
|------|-------|---------|-------------|
| `--format` | `-f` | `text` | Output format: `text` or `json` |
| `--max-tokens` | | `10000` | Maximum allowed token count |

**Examples:**

```bash
# Lint a single skill
pruf check ./skills/review/SKILL.md

# Lint all skills in a directory
pruf check ./skills/

# Lint with custom token limit
pruf check --max-tokens 5000 ./SKILL.md

# Output as JSON
pruf check --format json ./skills/
```

**Output (text):**

```
PASS code-review (./skills/review/SKILL.md)
  Tokens: 1250 | Quality: 92/100

FAIL git-commit (./skills/commit/SKILL.md)
  Tokens: 3500 | Quality: 45/100
  ERROR [E001]: Token count 3500 exceeds maximum 3000
  WARN  [W002]: Missing author field
```

**Exit codes:**

- `0` -- All skills passed
- `1` -- One or more skills failed

---

### pruf trace

Trace the execution of a skill against a prompt. Shows the full decision tree: trigger matching, context injection, token budget, and execution.

```
pruf trace [OPTIONS] <SKILL> <PROMPT>
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `SKILL` | Path to the SKILL.md file |
| `PROMPT` | The prompt to trace (quoted string) |

**Options:**

| Flag | Short | Default | Description |
|------|-------|---------|-------------|
| `--agent` | `-a` | `claude` | Agent harness: `claude`, `cursor`, `codex`, `opencode`, `aider`, `droid` |
| `--model` | `-m` | | Model to use (e.g., `ollama-cloud/gemma3:4b`) |
| `--json` | | | Output as JSON |

**Examples:**

```bash
# Basic trace
pruf trace ./skills/review/SKILL.md "review this PR"

# Trace on Codex
pruf trace --agent codex ./skills/review/SKILL.md "review this PR"

# Trace with a specific model
pruf trace --model ollama-cloud/qwen3.5:397b ./skills/review/SKILL.md "review this PR"

# JSON output
pruf trace --json ./skills/review/SKILL.md "review this PR"
```

**Output (text):**

```
Trace: code-review
  Step 1: trigger_match ........... PASS  (keyword "review" matched)
  Step 2: context_injection ....... PASS  (3 files injected)
  Step 3: token_budget ............ PASS  (1250 / 10000 tokens)
  Step 4: execution ............... PASS  (latency: 1.2s)

  Triggered: true
  Tokens: 1250
  Latency: 1.2s
```

---

### pruf why-not

Diagnose why a skill did not fire for a given prompt. Performs semantic analysis, checks for trigger collisions, and suggests rewrites.

```
pruf why-not [OPTIONS] <SKILL> <PROMPT>
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `SKILL` | Path to the SKILL.md file |
| `PROMPT` | The prompt that should have triggered the skill |

**Options:**

| Flag | Default | Description |
|------|---------|-------------|
| `--all` | | Check all skills in the directory for trigger collisions |
| `--json` | | Output as JSON |

**Examples:**

```bash
# Basic diagnosis
pruf why-not ./skills/review/SKILL.md "look at my code"

# Check for collisions with other skills
pruf why-not --all ./skills/review/SKILL.md "look at my code"

# JSON output
pruf why-not --json ./skills/review/SKILL.md "look at my code"
```

**Output (text):**

```
Diagnosis for ./skills/review/SKILL.md

  Failure Mode: description_mismatch
  Explanation: The skill description focuses on "code review" but the prompt
               asks to "look at code" without using the word "review".

  Semantic Overlap Score: 0.42 (threshold: 0.60)

  Suggested Rewrite:
    - Current: "Review code for best practices and bugs"
    + Suggested: "Examine, look at, or review code for issues and improvements"
```

**Failure modes:**

| Mode | Description |
|------|-------------|
| `description_mismatch` | The skill description does not semantically match the prompt |
| `trigger_collision` | Another skill took priority for this prompt |
| `token_budget_exceeded` | The skill exceeds the agent's token budget |
| `agent_chose_not_to` | The agent deliberately chose not to trigger the skill |
| `syntax_error` | The SKILL.md file has parsing errors |
| `unknown` | The failure reason could not be determined |

---

### pruf compare

Benchmark two skill versions side-by-side. Runs both through a set of test prompts and compares trigger rate, quality, latency, and token cost.

```
pruf compare [OPTIONS] <V1> <V2>
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `V1` | Path to the first skill version |
| `V2` | Path to the second skill version |

**Options:**

| Flag | Short | Description |
|------|-------|-------------|
| `--prompts` | `-p` | File with test prompts, one per line |
| `--json` | | Output as JSON |

**Examples:**

```bash
# Compare two versions
pruf compare ./v1/SKILL.md ./v2/SKILL.md

# Compare with custom prompt set
pruf compare --prompts ./test-prompts.txt ./v1/SKILL.md ./v2/SKILL.md
```

**Output (text):**

```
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

---

### pruf bench

Performance benchmarking across prompts, models, and competing skills. Tests how a skill performs under various conditions and against alternatives.

```
pruf bench [OPTIONS] <SKILL>
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `SKILL` | Path to the SKILL.md file |

**Options:**

| Flag | Short | Default | Description |
|------|-------|---------|-------------|
| `--prompt` | `-p` | | Single prompt to benchmark |
| `--prompts` | | | File with prompts, one per line |
| `--iterations` | `-i` | `1` | Number of iterations per prompt/model combination |
| `--harness` | | `claude` | Agent harness to use |
| `--models` | `-m` | | Comma-separated list of models to test |
| `--skills-dir` | | | Directory of competing skills (default: auto-discover `~/.claude/skills/`) |
| `--compete-with` | | | Explicit paths to competitor skill files |
| `--json` | | | Output as JSON |

**Examples:**

```bash
# Benchmark with a single prompt
pruf bench --prompt "review my code" ./skills/review/SKILL.md

# Benchmark across multiple prompts
pruf bench --prompts ./test-prompts.txt ./skills/review/SKILL.md

# Benchmark across multiple models
pruf bench --models ollama-cloud/gemma3:4b,ollama-cloud/qwen3.5:397b ./skills/review/SKILL.md

# Benchmark against competing skills
pruf bench --compete-with ./skills/lint/SKILL.md ./skills/review/SKILL.md

# Multiple iterations for statistical significance
pruf bench --iterations 5 --prompt "review my code" ./skills/review/SKILL.md
```

---

### pruf improve

Auto-improve a skill using LLM-powered rewriting. Analyzes the skill's weaknesses (from traces and diagnosis) and generates an improved version.

```
pruf improve [OPTIONS] <SKILL>
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `SKILL` | Path to the SKILL.md file |

**Options:**

| Flag | Short | Description |
|------|-------|-------------|
| `--dry-run` | | Preview changes without writing (this is the default) |
| `--apply` | | Write the improved version to the SKILL.md file |
| `--prompts` | `-p` | File with test prompts for improvement validation |
| `--json` | | Output as JSON |

**Examples:**

```bash
# Preview improvements (dry run is default)
pruf improve ./skills/review/SKILL.md

# Apply improvements to the file
pruf improve --apply ./skills/review/SKILL.md

# Improve with custom test prompts
pruf improve --prompts ./test-prompts.txt --apply ./skills/review/SKILL.md
```

!!! note
    By default, `pruf improve` runs in dry-run mode and prints the suggested changes without modifying files. Use `--apply` to write changes.

---

### pruf ci

CI/CD audit that combines linting and runtime smoke tests. Designed for build pipelines with configurable thresholds and machine-readable output.

```
pruf ci [OPTIONS] [PATH]
```

**Arguments:**

| Argument | Default | Description |
|----------|---------|-------------|
| `PATH` | `.` | Path to scan for SKILL.md files |

**Options:**

| Flag | Default | Description |
|------|---------|-------------|
| `--threshold` | `70` | Minimum quality score (0-100). Skills below this threshold cause a non-zero exit |
| `--harness` | | Agent harness for smoke testing |
| `--format` | `text` | Output format: `text` or `github` (GitHub Actions annotations) |
| `--cloud` | | Run CI via pruf.dev with full matrix testing (requires `pruf login`) |

**Examples:**

```bash
# Basic CI run
pruf ci

# Strict threshold
pruf ci --threshold 90

# GitHub Actions output
pruf ci --format github

# Cloud matrix testing
pruf ci --cloud

# Scan a specific directory
pruf ci ./skills/
```

**Exit codes:**

- `0` -- All skills pass the threshold
- `1` -- One or more skills failed

---

### pruf mcp

Start the MCP (Model Context Protocol) server. The server communicates over stdio using JSON-RPC.

```
pruf mcp [OPTIONS]
```

**Options:**

| Flag | Short | Default | Description |
|------|-------|---------|-------------|
| `--port` | `-p` | `3333` | Port to listen on |

**Examples:**

```bash
# Start MCP server with default port
pruf mcp

# Start on a custom port
pruf mcp --port 4000
```

See [MCP Server](mcp-server.md) for full documentation.

---

### pruf login

Authenticate with pruf.dev. Stores credentials in `~/.pruf/credentials.json`.

```
pruf login [OPTIONS]
```

**Options:**

| Flag | Description |
|------|-------------|
| `--api-key` | Provide API key directly (otherwise prompted interactively) |

**Examples:**

```bash
# Interactive login
pruf login

# Login with API key
pruf login --api-key pk_live_abc123
```

---

### pruf logout

Remove stored pruf.dev credentials.

```
pruf logout
```

---

### pruf publish

Publish a skill to pruf.dev for matrix testing and inclusion in the registry.

```
pruf publish [OPTIONS] [PATH]
```

**Arguments:**

| Argument | Default | Description |
|----------|---------|-------------|
| `PATH` | `.` | Path to skill directory or SKILL.md file |

**Options:**

| Flag | Description |
|------|-------------|
| `--json` | Output as JSON |

**Examples:**

```bash
# Publish from current directory
pruf publish

# Publish a specific skill
pruf publish ./skills/review/SKILL.md
```

Requires authentication via `pruf login`.

---

### pruf search

Search for skills on the pruf.dev registry.

```
pruf search [OPTIONS] <QUERY>
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `QUERY` | Search query string |

**Options:**

| Flag | Short | Default | Description |
|------|-------|---------|-------------|
| `--limit` | `-l` | `10` | Maximum number of results |
| `--json` | | | Output as JSON |

**Examples:**

```bash
# Search for skills
pruf search "code review"

# Limit results
pruf search --limit 5 "deploy"
```

---

### pruf install

Install a skill from the pruf.dev registry. Copies the SKILL.md from the source git repo into your project.

```
pruf install [OPTIONS] <NAME>
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `NAME` | Skill name to install |

**Options:**

| Flag | Description |
|------|-------------|
| `--json` | Output as JSON |

**Examples:**

```bash
pruf install code-review
pruf install deploy-skill
```

Installed skills are tracked in `~/.pruf/installed.json` for version management.

---

### pruf update

Update installed skills to the latest version from the source repository.

```
pruf update [OPTIONS] [NAME]
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `NAME` | Skill name to update (omit to update all installed skills) |

**Options:**

| Flag | Description |
|------|-------------|
| `--json` | Output as JSON |

**Examples:**

```bash
# Update a specific skill
pruf update code-review

# Update all installed skills
pruf update
```

---

### pruf leaderboard

Display the skill leaderboard from pruf.dev, showing top-ranked skills and authors.

```
pruf leaderboard [OPTIONS]
```

**Options:**

| Flag | Short | Default | Description |
|------|-------|---------|-------------|
| `--limit` | `-l` | `20` | Maximum number of entries to show |
| `--json` | | | Output as JSON |

---

### pruf results

Fetch and display matrix testing results for a skill from pruf.dev.

```
pruf results [OPTIONS] <SKILL>
```

**Arguments:**

| Argument | Description |
|----------|-------------|
| `SKILL` | Skill name or ID |

**Options:**

| Flag | Description |
|------|-------------|
| `--json` | Output as JSON |

**Examples:**

```bash
pruf results code-review
pruf results --json code-review
```
