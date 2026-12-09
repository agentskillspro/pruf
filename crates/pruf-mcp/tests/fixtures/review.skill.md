---
name: code-review
description: Review pull requests for bugs, security issues and style problems. Use when the user asks to review a PR or a diff.
author: Test Author
version: 1.2.0
triggers:
  - review
  - code review
  - PR review
  - examine code
  - look at code
tools:
  - Read
  - Grep
  - Glob
tags:
  - review
  - quality
  - code
---

# Code Review Skill

Perform thorough code reviews with structured feedback. This skill analyzes code for correctness, style, performance, and security issues.

## Usage

Invoke this skill when you want a comprehensive review of code changes, a pull request, or a specific file.

```
/review src/main.rs
```

Or review staged changes:

```
/review --staged
```

## What Gets Checked

- **Correctness**: Logic errors, off-by-one mistakes, null/undefined handling
- **Style**: Naming conventions, formatting consistency, idiomatic patterns
- **Performance**: Unnecessary allocations, O(n^2) loops, missing caching opportunities
- **Security**: Input validation, injection risks, hardcoded secrets

## Examples

### Reviewing a single file

```
/review src/parser.rs
```

Output:

```
## Review: src/parser.rs

### Issues Found

1. **[HIGH]** Line 42: Unwrap on user input without validation
2. **[MEDIUM]** Line 87: Clone inside hot loop - consider borrowing
3. **[LOW]** Line 12: Variable `x` could have a more descriptive name

### Summary
3 issues found (1 high, 1 medium, 1 low)
```

### Reviewing a pull request

```
/review PR #123
```

This will fetch the diff and review all changed files.

## Notes

- Reviews are opinionated but configurable via `.pruf/review.toml`
- Use `--severity high` to only show high-severity issues
- The skill respects `.gitignore` and won't review generated files
