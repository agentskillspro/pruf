Let me do a thorough competitive sweep before you commit resources.Here's the full competitive landscape. There's more here than I initially found.

## Five Direct Competitors

**1. SkillCheck** (getskillcheck.com) — by Olga Safonova

The closest to what you're building. Free tier validates against the Agent Skills open standard. Pro adds anti-slop detection, WCAG accessibility, security scanning, eval kit generation, trigger collision detection, and GitHub Actions CI/CD integration. It also has an MCP server mode and a browser-based WASM validator where nothing leaves your machine. It scans public repos regularly — currently tracking 12 repos including Microsoft, Anthropic, and Composio.

**Weakness**: Static analysis only. No runtime execution. No actual agent invocation.

**2. skillgrade** (mgechev/skillgrade) — by Minko Gechev (Google, Angular team)

This is the most serious competitor. It tests that AI agents correctly discover and use your skills by actually running agents in Docker containers. It does real runtime evaluation: you pick a preset — `--smoke` for fast feedback, `--reliable` for development, `--regression` before shipping — and it runs the agent, then grades outcomes with both deterministic and LLM-rubric graders. It supports Gemini, Claude, and Codex as agent backends, has CI/CD integration, and was preceded by Skill Eval (TypeScript framework, now deprecated in favor of the simpler CLI).

**Weakness**: Node.js + Docker dependency, no Rust performance story, no cross-platform compatibility testing between different agent runtimes simultaneously, no trigger debugging (just pass/fail on whether the skill was invoked).

**3. skill-validator** (agent-ecosystem/skill-validator)

A Go CLI that validates and scores Agent Skill packages — checks that links resolve, flags bad files, reports token counts, analyzes content quality, detects cross-language contamination, and offers LLM-as-judge scoring. Has pre-commit hooks for every major agent platform (Claude, Codex, Cursor, Gemini, Windsurf, etc.).

**Weakness**: Linter only. No runtime testing.

**4. Anthropic's own skill-creator skill**

Built into Claude Code. It runs evals, grades assertions, aggregates benchmarks, and presents results for human review — including variance analysis and iteration tracking. It auto-generates test prompts and runs them.

**Weakness**: Locked inside Claude Code. Not a standalone tool. Can't test cross-platform. Can't run in CI/CD.

**5. OpenAI's Eval Skills guide**

Not a tool, but a methodology. OpenAI published a detailed guide for testing Codex skills with CSV-based test cases covering explicit invocation, implicit invocation, and negative triggers. Developers are building their own harnesses around this.

**Weakness**: Documentation, not product. No tooling shipped.

## One Critical Finding You Should Know

Vercel ran rigorous evals and found something devastating for the skills ecosystem: in 56% of eval cases, the skill was never invoked — the agent had access but chose not to use it, producing zero improvement over baseline. Even worse, on some metrics, having an unused skill actually performed worse than baseline (58% vs 63% on tests), suggesting skills can introduce noise.

This is your killer data point. More than half of skills don't even fire. Nobody has a tool that diagnoses *why*.

## The Actual Gap Map

| Capability | SkillCheck | skillgrade | skill-validator | Your tool? |
|---|---|---|---|---|
| Static SKILL.md linting | Yes (strong) | No | Yes | Yes |
| Trigger collision detection | Pro tier | No | No | Yes |
| Runtime agent execution | No | Yes (Docker) | No | Yes |
| Trigger trace ("why did/didn't it fire") | No | No | No | **Unique** |
| Cross-agent compat testing | No | Partial (multi-model) | No | **Unique** |
| Token budget analysis | No | No | Yes | Yes |
| CI/CD integration | Pro tier | Yes | Yes (pre-commit) | Yes |
| Skill-vs-baseline benchmarking | No | Yes | No | Yes |
| Skill-to-skill handoff tracing | No | No | No | **Unique** |

## My Honest Assessment

The space is **more crowded than 30 days ago** but still has clear white space. The competitive picture breaks into three tiers:

**Linters** (SkillCheck, skill-validator): Solved. Mature. You'd be late if you only built this.

**Eval runners** (skillgrade): Exists but early. Minko has Google credibility and the best practices repo. This is your closest real competitor.

**Runtime debugger / trigger tracer**: Nobody has built this yet. The Vercel 56%-never-invoked finding proves the market need. If your tool can answer "why didn't this skill fire?" with a trace, you have a product that none of the five above can match.

The commercial play is to ship the linter as table stakes (open source, match SkillCheck), then differentiate on the runtime tracing and cross-platform compat testing as the paid tier — the thing skillgrade and SkillCheck can't do. Your Rust story gives you the performance edge for CI/CD where skillgrade's Node+Docker is heavy.

Want to proceed with the launch plan, or do you want to dig deeper into any of these competitors first?
