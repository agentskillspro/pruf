# pruf Documentation

**56% of AI agent skills never fire. Pruf tells you why -- and fixes it.**

Pruf is a command-line tool for validating, debugging, and improving AI agent skills. It works with `SKILL.md` files used by Claude Code, Cursor, Codex, Aider, Opencode, and Droid.

## What is pruf?

AI coding agents use skill files to extend their capabilities. A skill file tells the agent when to activate, what tools to use, and how to behave. But skill authors have no visibility into whether their skills actually work: Do they trigger on the right prompts? Do they conflict with other skills? Are they too expensive in tokens?

Pruf answers these questions. It parses your `SKILL.md` files, runs static analysis, traces execution against real prompts, diagnoses failures, compares versions, and even auto-improves skills using LLM-powered rewriting.

## Quick overview

| What you want to do | Command |
|---------------------|---------|
| Lint a skill for errors | `pruf check ./SKILL.md` |
| See if a skill triggers for a prompt | `pruf trace ./SKILL.md "do a code review"` |
| Understand why a skill didn't fire | `pruf why-not ./SKILL.md "look at my code"` |
| Compare two versions | `pruf compare ./v1/SKILL.md ./v2/SKILL.md` |
| Benchmark across prompts and models | `pruf bench ./SKILL.md --prompt "test"` |
| Auto-improve a skill | `pruf improve ./SKILL.md --apply` |
| Run in CI with quality gates | `pruf ci --threshold 80` |
| Search and install community skills | `pruf search "deploy" && pruf install deploy-skill` |

## Documentation sections

- **[Getting Started](getting-started.md)** -- Install pruf, lint your first skill, and run your first trace
- **[CLI Reference](cli-reference.md)** -- Complete documentation for every command, flag, and output format
- **[Skill Authoring](skill-authoring.md)** -- How to write effective SKILL.md files that actually trigger
- **[MCP Server](mcp-server.md)** -- Use pruf as an MCP tool server in your IDE
- **[CI/CD Integration](ci-integration.md)** -- Enforce skill quality in your build pipeline
- **[Cloud Features](cloud.md)** -- Matrix testing, the skill registry, and the leaderboard on pruf.dev
- **[Harnesses](harnesses.md)** -- How pruf adapts to different AI coding agents
- **[Architecture](architecture.md)** -- Crate layout, data flow, key types, and extension points

## License

Pruf is open source under the [MIT License](https://github.com/pruf-dev/pruf/blob/main/LICENSE).
