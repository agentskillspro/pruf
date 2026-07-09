# @claudeskillspro/pruf

**Does your Claude skill actually fire?** pruf lints, traces, and diagnoses Agent Skill (`SKILL.md`) files so you can see *why a skill isn't triggering* and fix it — offline, no account required.

```bash
# Lint a skill definition
npx @claudeskillspro/pruf check ./skills/review/SKILL.md

# Diagnose why a skill didn't fire for a prompt
npx @claudeskillspro/pruf why-not ./skills/commit/SKILL.md "save my changes"

# Trace the full trigger-matching decision tree
npx @claudeskillspro/pruf trace ./skills/review/SKILL.md "review this PR"
```

This package downloads the prebuilt `pruf` binary for your platform (via per-platform `optionalDependencies`) and runs it — no Rust toolchain needed. Prefer the native install? Use `cargo install pruf-cli`.

## What it does

- **Static lint** — catch missing frontmatter, token-budget overruns, and structural issues in `SKILL.md`.
- **`why-not` diagnosis** — find the exact reason a skill didn't trigger, with a semantic-overlap score and a suggested description rewrite.
- **Execution tracing** — inspect trigger matching, context injection, and token usage step by step.
- **Version compare & bench** — measure trigger rate, quality, latency, and token cost across skill versions.
- **MCP server** — expose skill validation as tools for Claude Code, Cursor, and other MCP-aware IDEs.

Works with Claude Code, Cursor, Codex, Aider, Opencode, and Droid.

## Part of the ClaudeSkillPro confidence stack

| Question | Tool |
|---|---|
| Does the skill fire? | **pruf** (this package) |
| Is it safe? Can I self-host? | [kungfu](https://kungfu.claudeskillspro.com) |
| Which model should run it? | [serum](https://serum.claudeskillspro.com) |
| Does it produce good output? | [ClaudeSkillPro benchmarks](https://www.claudeskillspro.com/benchmarks) |

Docs: https://pruf.claudeskillspro.com · Source: https://github.com/claudeskillspro/pruf · MIT.
