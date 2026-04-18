# Skill Authoring Guide

This guide explains how to write effective SKILL.md files that reliably trigger, perform well, and pass pruf validation.

## What is a SKILL.md file?

A SKILL.md file is a markdown document that defines an AI agent skill. It lives in your git repository and tells the agent:

- **When** to activate (triggers, description)
- **What** tools it needs (tools list)
- **How** to behave (instructions in the markdown body)

Different agents (Claude Code, Cursor, Codex, etc.) read SKILL.md files and use them to extend their capabilities. The file format is a convention shared across agents, though each agent processes the content slightly differently.

A typical skill lives in your project:

```
your-repo/
  src/
  skills/
    review/SKILL.md
    commit/SKILL.md
    deploy/SKILL.md
```

## File structure

A SKILL.md file has two parts: YAML frontmatter and a markdown body.

```markdown
---
name: code-review
author: Jane Doe
version: 1.0.0
description: Review code for bugs, style issues, and best practices
triggers:
  - review
  - code review
  - check my code
  - look at this PR
tools:
  - Read
  - Bash
  - Glob
tags:
  - review
  - quality
---

# Code Review

Review code changes for bugs, style issues, and best practices.

## When to Use

Use this skill when the user asks you to:
- Review a pull request or code changes
- Check code for bugs or issues
- Look at code quality

## How It Works

1. Identify the files to review (from git diff or user's request)
2. Read each file
3. Analyze for common issues
4. Provide structured feedback with line references

## Output Format

Provide feedback as a list of findings, each with:
- File path and line number
- Severity (error, warning, suggestion)
- Description of the issue
- Suggested fix
```

## Frontmatter specification

The YAML frontmatter block is delimited by `---` lines at the top of the file. All fields are optional except `name` (which can alternatively come from the first `# heading`).

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `name` | string | Yes (or use H1) | Unique identifier for the skill |
| `description` | string | Recommended | Short description of what the skill does. Used for trigger matching. |
| `author` | string | Recommended | Author name or handle |
| `version` | string | Optional | Semver version string (e.g., `1.0.0`) |
| `triggers` | list of strings | Recommended | Keywords and phrases that should activate the skill |
| `tools` | list of strings | Optional | Tools the skill requires (e.g., `Read`, `Write`, `Bash`, `Glob`) |
| `env_vars` | list of strings | Optional | Environment variables the skill depends on |
| `dependencies` | list of strings | Optional | Other skills this skill depends on |
| `tags` | list of strings | Optional | Categories for the skill registry |

### Name

The skill name is extracted from the `name` frontmatter field first. If not present, pruf uses the text of the first `# heading` in the markdown body. If neither exists, parsing fails with an error.

### Description

The description is critical for trigger matching. Agents use it to decide whether to activate the skill for a given prompt. If not provided in frontmatter, pruf extracts it from the first paragraph after the `# heading`.

Good descriptions are specific and use the same vocabulary your users would:

```yaml
# Good: uses varied vocabulary, covers multiple phrasings
description: "Examine, review, or look at code changes for bugs, style issues, and improvements"

# Bad: too narrow, misses common phrasings
description: "Code review tool"
```

### Triggers

Triggers are explicit keywords and phrases that should activate the skill. They complement the description for more precise matching.

```yaml
triggers:
  - review
  - code review
  - check my code
  - look at this PR
  - examine the changes
```

A single string value is also accepted:

```yaml
triggers: review
```

## Markdown body structure

The markdown body contains the instructions the agent follows when the skill is activated. There is no rigid structure required, but effective skills typically include:

1. **Title** (`# heading`) -- The skill name, matching the frontmatter
2. **Summary** -- One-line description right after the title
3. **When to Use** -- Conditions under which the skill should activate
4. **How It Works** -- Step-by-step instructions for the agent
5. **Output Format** -- Expected output structure
6. **Examples** -- Concrete examples of input and output

## How trigger matching works

When a user types a prompt, the agent decides which skills to activate. The process varies by agent, but generally:

1. The agent compares the prompt against each skill's triggers, description, and name
2. A semantic similarity score is computed between the prompt and the skill's text
3. If the score exceeds a threshold (typically 0.60), the skill is a candidate
4. If multiple skills are candidates, the agent picks the best match or runs multiple

Pruf uses TF-IDF similarity scoring to approximate this process. The `semantic_overlap_score` in `pruf why-not` output reflects this calculation.

### What affects trigger matching

- **Triggers list** -- Direct keyword matches are the strongest signal
- **Description** -- Semantic similarity between the description and the prompt
- **Skill name** -- Partial matches against the skill name
- **Body content** -- Some agents also consider the full body text (at lower weight)

## Common pitfalls

### 1. Vague description

```yaml
# Bad
description: "Helps with code"

# Good
description: "Review pull request changes for bugs, security issues, and style violations"
```

A vague description matches too many prompts weakly and none of them strongly. Be specific about what the skill does.

### 2. Missing triggers

Without explicit triggers, the skill relies entirely on description matching. Adding 3-5 trigger phrases dramatically improves reliability:

```yaml
triggers:
  - review my PR
  - check this code
  - code review
  - look at my changes
```

### 3. Overlapping triggers with other skills

If two skills have similar triggers, they compete and one may consistently lose. Use `pruf why-not --all` to detect collisions:

```bash
pruf why-not --all ./skills/review/SKILL.md "check my code"
```

### 4. Excessive token count

Every token in your SKILL.md consumes context window space. Skills over 5,000 tokens receive a quality penalty, and skills over 10,000 tokens fail validation by default. Keep instructions concise.

```bash
# Check token count
pruf check ./SKILL.md
```

### 5. Empty sections

Headings followed immediately by another heading (with no content) are flagged as W006. They waste tokens and confuse the agent.

### 6. TODO/FIXME in production skills

Pruf flags these as W004. Remove them before publishing.

## Testing your skill

### Lint first

```bash
pruf check ./SKILL.md
```

Fix all errors and as many warnings as possible before tracing.

### Trace with expected prompts

Test the prompts you expect users to type:

```bash
pruf trace ./SKILL.md "review this PR"
pruf trace ./SKILL.md "check my code for bugs"
pruf trace ./SKILL.md "look at the changes"
```

### Trace with edge-case prompts

Test prompts that are close but should not trigger:

```bash
pruf trace ./SKILL.md "write a code review template"
pruf trace ./SKILL.md "how do I review code"
```

### Diagnose failures

If a prompt that should trigger does not:

```bash
pruf why-not ./SKILL.md "look at my code"
```

### Compare iterations

After making changes, compare against the original:

```bash
pruf compare ./SKILL.md.bak ./SKILL.md
```

### Benchmark

Run a full benchmark across a prompt corpus:

```bash
pruf bench --prompts ./test-prompts.txt ./SKILL.md
```

## Examples: good vs bad skills

### Bad skill

```markdown
---
name: helper
---

# Helper

Help the user with stuff.

## Instructions

Do what the user asks.
```

Problems:

- Name is generic ("helper")
- No description, triggers, author, or tags
- Instructions are too vague to be actionable
- Would match almost any prompt weakly and none strongly

### Good skill

```markdown
---
name: rust-test-runner
author: Jane Doe
version: 1.0.0
description: Run Rust tests, parse failures, and suggest fixes for failing tests
triggers:
  - run tests
  - cargo test
  - test failure
  - fix failing test
  - why is this test failing
tools:
  - Bash
  - Read
  - Write
tags:
  - rust
  - testing
---

# Rust Test Runner

Run Rust tests, analyze failures, and suggest fixes.

## When to Use

Activate when the user wants to:
- Run their Rust test suite
- Understand why a test is failing
- Fix a broken test

## How It Works

1. Run `cargo test` and capture output
2. Parse test results to identify failures
3. For each failure:
   a. Read the test file and the code under test
   b. Analyze the assertion error
   c. Determine if the test or the code is wrong
4. Suggest a fix with a code diff

## Output Format

For each failing test, provide:
- Test name and file location
- The assertion that failed
- Root cause analysis
- Suggested fix (as a diff)
```

This skill has a clear name, specific description, relevant triggers, tool requirements, and actionable step-by-step instructions.

## Tips for maximizing trigger rate

1. **Use 4-6 trigger phrases** that cover common variations of how users ask for this functionality
2. **Mirror user language** in your description -- use the words they would type, not technical jargon
3. **Include negation in "When to Use"** -- tell the agent when NOT to use the skill to reduce false positives
4. **Keep token count under 2000** -- shorter skills leave more room for the agent's response
5. **Test with `pruf bench`** -- measure trigger rate across a diverse prompt corpus
6. **Run `pruf improve`** -- let the LLM suggest rewrites that improve trigger rate
7. **Check for collisions** -- use `pruf why-not --all` to find skills that compete for the same prompts
