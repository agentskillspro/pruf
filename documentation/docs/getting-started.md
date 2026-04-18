# Getting Started

This guide walks you through installing pruf, linting your first skill, and running your first execution trace.

## Prerequisites

You need one of:

- **Rust toolchain** (1.85+ recommended) -- install via [rustup.rs](https://rustup.rs)
- **Pre-built binary** -- download from [GitHub Releases](https://github.com/pruf-dev/pruf/releases)

No account or API key is required for local usage. All core commands work offline.

## Installation

### Option 1: Install from crates.io

```bash
cargo install pruf-cli
```

This installs the `pruf` binary into your Cargo bin directory (usually `~/.cargo/bin/`).

### Option 2: Build from source

```bash
git clone https://github.com/pruf-dev/pruf
cd pruf
cargo build --release
```

The binary is at `./target/release/pruf`. Copy it somewhere on your `$PATH` or run it directly.

### Option 3: Pre-built binary

Download the binary for your platform from [GitHub Releases](https://github.com/pruf-dev/pruf/releases), extract it, and place it on your `$PATH`.

### Verify installation

```bash
pruf --version
```

## Your first skill lint

Pruf validates `SKILL.md` files. If you have an existing skill, point pruf at it:

```bash
pruf check ./skills/review/SKILL.md
```

If you have a directory of skills, pruf will discover and lint all of them:

```bash
pruf check ./skills/
```

### Understanding the output

```
PASS code-review (./skills/review/SKILL.md)
  Tokens: 1250 | Quality: 92/100

FAIL git-commit (./skills/commit/SKILL.md)
  Tokens: 3500 | Quality: 45/100
  ERROR [E001]: Token count 3500 exceeds maximum 10000
  WARN  [W002]: Missing author field
```

Each skill gets a **PASS** or **FAIL** verdict. The output includes:

- **Token count** -- How many tokens the skill consumes from the agent's context window. Lower is better.
- **Quality score** -- A 0-100 score based on structure, metadata completeness, and content quality.
- **Errors** (E-codes) -- Must be fixed. These cause the skill to fail validation.
- **Warnings** (W-codes) -- Should be fixed. These reduce quality but do not fail validation.

### Error and warning codes

| Code | Type | Description |
|------|------|-------------|
| E001 | Error | Token count exceeds the maximum limit |
| E002 | Error | Missing description |
| E003 | Error | Description is too short (below minimum length) |
| E004 | Error | No triggers defined (when triggers are required) |
| W001 | Warning | Description may be too long |
| W002 | Warning | Missing author field |
| W003 | Warning | Missing version field |
| W004 | Warning | Contains TODO or FIXME comments |
| W005 | Warning | Very long line (over 200 characters) |
| W006 | Warning | Empty section (heading followed immediately by another heading) |

## Your first trace

Tracing shows you what happens when an agent processes your skill against a specific prompt. This is how you verify that a skill actually triggers.

```bash
pruf trace ./skills/review/SKILL.md "review this PR"
```

### Understanding trace output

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

The trace walks through the agent's decision process:

1. **trigger_match** -- Did the prompt match the skill's triggers or description?
2. **context_injection** -- What context was injected for the skill to use?
3. **token_budget** -- Did the skill fit within the agent's token budget?
4. **execution** -- Was the skill actually executed, and how long did it take?

Each step shows **PASS**, **FAIL**, or **SKIP** with a reason. If a step fails, subsequent steps may be skipped.

### Choosing a harness

By default, pruf uses the Claude Code harness. You can test against other agents:

```bash
pruf trace --agent codex ./skills/review/SKILL.md "review this PR"
pruf trace --agent cursor ./skills/review/SKILL.md "review this PR"
pruf trace --agent aider ./skills/review/SKILL.md "review this PR"
```

### Choosing a model

You can specify which model the harness should use:

```bash
pruf trace --model ollama-cloud/gemma3:4b ./skills/review/SKILL.md "review this PR"
```

## Understanding results

Three metrics matter most when evaluating a skill:

### Quality score (0-100)

A composite score reflecting structural quality. It accounts for:

- Presence and length of description (+5 for moderate length)
- Having an author field (+5)
- Having triggers defined (+5)
- Penalty for errors (-20 each) and warnings (-5 each)
- Penalty for high token count (-10 if over 5000 tokens)

A score above 80 is good. Above 90 is excellent.

### Token count

The number of tokens the skill consumes from the agent's context window. Every token your skill uses is a token the agent cannot use for its response. The default maximum is 10,000 tokens, but well-written skills typically use 500-2000.

### Trigger rate

The percentage of relevant prompts that successfully trigger the skill. This is measured by `pruf bench` across a corpus of test prompts. A trigger rate below 60% means the skill is missing most of its intended use cases.

## Next steps

- **[CLI Reference](cli-reference.md)** -- See all commands and flags
- **[Skill Authoring](skill-authoring.md)** -- Learn how to write skills that actually trigger
- **[CI/CD Integration](ci-integration.md)** -- Add pruf to your build pipeline
- **[Cloud Features](cloud.md)** -- Test against 6 harnesses and 9 models on pruf.dev
