---
name: pruf
author: Pruf Team
version: 0.1.0
triggers:
  - pruf
  - validate skill
  - debug skill
  - skill not working
  - why didn't skill fire
  - skill validation
tools:
  - Read
  - Write
  - Bash
  - Glob
tags:
  - debugging
  - validation
  - skills
  - testing
---

# /pruf

Validate and debug AI agent skills.

## Usage

- `/pruf` - Audit all SKILL.md files in current directory
- `/pruf check <skill>` - Static lint a specific skill
- `/pruf trace <skill> "<prompt>"` - Trace skill execution
- `/pruf why-not <skill> "<prompt>"` - Diagnose why skill didn't fire
- `/pruf compare <v1> <v2>` - Benchmark two skill versions
- `/pruf improve <skill>` - Auto-improve skill based on trace data

## When to Use

Use this skill when you:
- Want to validate a SKILL.md file before deploying
- Need to understand why a skill isn't triggering
- Want to compare two versions of a skill
- Need to debug skill-to-skill handoffs
- Want to auto-fix skills that never trigger

## Examples

### Check all skills in a directory

```
/pruf
```

This will find and lint all SKILL.md files, reporting any errors or warnings.

### Diagnose why a skill didn't fire

```
/pruf why-not ./skills/review.skill.md "can you look at my code"
```

This will analyze why the skill didn't trigger for the given prompt and suggest fixes.

### Compare skill versions

```
/pruf compare ./v1/SKILL.md ./v2/SKILL.md
```

This will run both skills through test prompts and compare trigger rates, quality scores, and latency.

### Trace skill execution

```
/pruf trace ./skills/commit.skill.md "commit my changes"
```

This will show the full decision trace: trigger matching, context injection, token usage, and output.

## Output Format

### Check Results

```
PASS code-review (./skills/review/SKILL.md)
  Tokens: 1250 | Quality: 92/100

FAIL git-commit (./skills/commit/SKILL.md)
  Tokens: 3500 | Quality: 45/100
  ERROR [E001]: Token count 3500 exceeds maximum 3000
  WARN  [W002]: Missing author field
```

### Why-Not Results

```
Diagnosis for ./skills/review.skill.md

Failure Mode: description_mismatch
Explanation: The skill description focuses on "code review" but the prompt
             asks to "look at code" without using the word "review".

Semantic Overlap Score: 0.42 (threshold: 0.60)

Suggested Rewrite:
  - Current: "Review code for best practices and bugs"
  + Suggested: "Examine, look at, or review code for issues and improvements"
```

### Compare Results

```
Comparing v1 vs v2

             │    v1    │    v2    │  Delta
─────────────┼──────────┼──────────┼─────────
Trigger Rate │   78%    │   91%    │  +13%
Quality      │   85     │   89     │  +4
Latency p50  │  1.2s    │  1.4s    │  +0.2s
Token Cost   │  1250    │  1180    │  -70

Recommendation: v2
Reasoning: v2 has significantly better trigger rate (+13%) with minimal
           latency increase. Quality also improved.
```

## How It Works

1. **Parsing**: Pruf parses SKILL.md files to extract metadata, triggers, and content
2. **Linting**: Static analysis checks for common issues (missing fields, token limits, etc.)
3. **Tracing**: During execution, Pruf captures the full decision trace
4. **Diagnosis**: When skills don't fire, Pruf analyzes why and suggests fixes
5. **Comparison**: Pruf runs test prompts against both versions and compares metrics

## Requirements

- Pruf CLI installed (`cargo install pruf`)
- Or Pruf MCP server configured

## Related

- [Pruf Documentation](https://pruf.dev/docs)
- [Pruf API](https://pruf.dev/api)
- [Submit your skill to the leaderboard](https://pruf.dev/submit)
