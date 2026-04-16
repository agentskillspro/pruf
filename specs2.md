That's the right instinct. Let me check what's happening at the MCP + auto-improvement intersection before we design this.This changes the picture significantly. Here's what the landscape actually looks like when you zoom out to include the auto-improvement layer.

## Three New Competitors You Need to Know About

**OpenSpace** (HKUDS) — agents that learn, adapt, and evolve from real-world experience, with a cloud skill community where agents share solutions. MCP server mode, skill evolution, quality monitoring. Academic project from HKU, MIT licensed, growing fast.

**SkillForge MCP** — an MCP server with a closed loop: agent detects improvement signal → triages (reuse/improve/create) → drafts skill → validation gate → saves → next task uses improved skill. Python, pip installable. Lightweight but real.

**Hermes Agent's learning loop** — after completing complex tasks (5+ tool calls), Hermes autonomously creates skills capturing procedures, pitfalls, and verification steps. This is what Garry Tan just moved to. It's baked into the agent, not a standalone tool.

And Microsoft's skills repo has a **Ralph Loop** — an iterative code generation and improvement system with `--ralph --max-iterations 5 --threshold 85` that runs skills through repeated improvement cycles in CI.

## The Real Competitive Map (Updated)

So the space actually breaks into four layers, not three:

**Layer 1 — Static Linting**: SkillCheck, skill-validator. Solved.

**Layer 2 — Runtime Eval**: skillgrade, Anthropic's skill-creator, Microsoft's test harness. Getting crowded.

**Layer 3 — Auto-improvement loops**: SkillForge MCP, OpenSpace, Hermes's built-in loop. Emerging but fragmented and all Python.

**Layer 4 — Observability + diagnosis**: Nobody. This is still empty.

Here's the key insight: everyone building Layer 3 (auto-improve) is flying blind. SkillForge detects "improvement signals" but has no tracing to explain what went wrong. OpenSpace does "skill evolution" but can't tell you why the previous version failed. Hermes creates skills from experience but doesn't benchmark them against each other.

## Your Edge: The Observability Layer That Makes Auto-Improvement Actually Work

Think of it this way. The existing tools are:

- **SkillCheck** = ESLint (static analysis)
- **skillgrade** = Jest (test runner)
- **SkillForge/OpenSpace** = Dependabot (auto-fix)

What's missing is **Datadog for skills** — the runtime observability platform that every other layer plugs into.

## The Product Architecture

Build it as three things that compose:

**1. MCP Server (the core)** — exposes tools that any agent can call:

`skill/trace` — instrument a skill execution, capture the full decision trace (why triggered, what context was injected, what tokens consumed, what output produced, what downstream skills received)

`skill/diagnose` — given a prompt that *should* have triggered a skill but didn't, explain why (description mismatch, trigger collision with another skill, token budget exceeded, agent chose not to invoke)

`skill/compare` — run the same prompt against skill v1 and v2, return a structured diff of behavior, quality scores, token cost, and latency

`skill/audit` — static lint + runtime smoke test in one call, returns a structured report

**2. Claude Code Skill (the entry point)** — `/pruf` that invokes the MCP server. This is how you get zero-friction adoption. Someone types `/pruf` and gets a full diagnostic of their skill directory. This also means the agent can self-invoke it during its own workflow.

**3. Rust CLI (the CI/CD binary)** — `pruf check`, `pruf trace`, `pruf bench` for pipelines. This is where your Rust advantage is real — skillgrade requires Node + Docker, yours is a single static binary.

## The Auto-Improvement Loop That Nobody Else Has

Here's where you leapfrog SkillForge and OpenSpace. The MCP server doesn't just observe — it enables a **closed-loop improvement cycle** that the agent drives:

```
Agent executes skill
    → pruf/trace captures execution telemetry
    → pruf/diagnose identifies failure mode
    → Agent reads diagnosis
    → Agent rewrites SKILL.md
    → pruf/compare benchmarks old vs new
    → If improved: commit. If not: rollback.
```

The difference from SkillForge: SkillForge's loop is detect → draft → validate → save. Yours is **trace → diagnose → rewrite → benchmark → decide**. SkillForge doesn't know *why* something failed. Your tool does, because it has the execution trace. That trace is the moat.

The difference from OpenSpace: OpenSpace's evolution is community-driven (share skills across agents in a cloud). Yours is *local-first and deterministic* — the agent improves its own skills based on observed behavior, not crowd-sourced patterns.

## The Vercel Killer Feature

Remember that Vercel finding: 56% of skills never fire? Build a `pruf/why-not` command that takes a prompt and a skill, and returns a structured explanation: "This skill didn't fire because the description says 'Use when migrating Angular CLI projects' but the prompt was about 'updating build config' — the semantic overlap score was 0.31, below the 0.6 threshold. Suggested rewrite: ..."

That single feature is the pitch. Run `pruf/why-not` on your entire skill directory and discover that half your skills are dead weight. Then let the agent fix them automatically using the diagnosis.

## Naming

Given your aesthetic: **Pruf** (Old Norse for proof/trial). Short, Nordic, memorable, fits alongside neul/skelf/grite/brat/kvorum. The CLI is `pruf`, the MCP server is `pruf-mcp`, the skill is `/pruf`.

## Why This Wins Against Everyone

| | SkillCheck | skillgrade | SkillForge | OpenSpace | **Pruf** |
|---|---|---|---|---|---|
| Static lint | Yes | No | No | No | Yes |
| Runtime eval | No | Yes | No | Partial | Yes |
| Execution trace | No | No | No | No | **Yes** |
| "Why didn't it fire?" | No | No | No | No | **Yes** |
| Auto-improve loop | No | No | Yes (blind) | Yes (crowd) | **Yes (traced)** |
| MCP server | Pro only | No | Yes | Yes | **Yes** |
| CI/CD binary | GitHub Action | Yes (Node+Docker) | No | No | **Yes (Rust, single binary)** |
| Cross-agent compat | No | Multi-model | No | Multi-agent | **Yes** |
| Language | SKILL.md rules | Node/TS | Python | Python | **Rust** |

The tagline: **"The agent that makes your agents' skills actually work."**

Want me to draft the repo structure and README?
