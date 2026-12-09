---
name: git-commit
description: Write conventional git commit messages from staged changes. Use when the user asks to commit or save changes.
author: Pruf Team
version: 2.0.0
triggers:
  - commit
  - git commit
  - save changes
  - push code
  - stage changes
tools:
  - Bash
  - Read
tags:
  - git
  - vcs
  - workflow
---

# Git Commit Skill

Create well-structured git commits with conventional commit messages, smart staging, and pre-commit validation. This skill analyzes your changes, groups them logically, and generates meaningful commit messages that follow your project's conventions.

## Usage

### Basic commit

```
/commit
```

This will:
1. Analyze all staged and unstaged changes
2. Suggest a conventional commit message
3. Ask for confirmation before committing

### Commit with a message

```
/commit fix: resolve null pointer in user auth
```

### Commit specific files

```
/commit src/auth.rs src/middleware.rs
```

## Conventional Commits

The skill follows the [Conventional Commits](https://www.conventionalcommits.org/) specification by default. It auto-detects the commit type based on the nature of your changes:

| Prefix    | When Used                                  |
|-----------|--------------------------------------------|
| `feat`    | New feature or capability added            |
| `fix`     | Bug fix                                    |
| `docs`    | Documentation-only changes                 |
| `style`   | Formatting, whitespace, semicolons         |
| `refactor`| Code restructuring without behavior change |
| `perf`    | Performance improvement                    |
| `test`    | Adding or updating tests                   |
| `chore`   | Build process, dependencies, tooling       |
| `ci`      | CI/CD configuration changes                |

## Smart Staging

When you have mixed changes, the skill helps you create atomic commits. It groups related changes and suggests splitting them into separate commits when appropriate.

### Example: Mixed changes

```
$ git status
M  src/auth.rs        (bug fix)
M  src/auth_test.rs   (test for the fix)
M  README.md          (unrelated docs update)
A  src/cache.rs       (new feature)
A  src/cache_test.rs  (test for new feature)
```

The skill would suggest:

```
Suggested commits:
1. fix: resolve null pointer in user authentication
   - src/auth.rs
   - src/auth_test.rs

2. feat: add response caching layer
   - src/cache.rs
   - src/cache_test.rs

3. docs: update README with caching documentation
   - README.md
```

## Pre-Commit Validation

Before committing, the skill runs several checks:

- **No secrets**: Scans for API keys, passwords, and tokens in the diff
- **No large files**: Warns if any file exceeds 1MB
- **No merge conflicts**: Checks for unresolved conflict markers
- **Lint pass**: Runs the project's linter if configured
- **Test pass**: Optionally runs affected tests before committing

### Skipping checks

```
/commit --skip-checks
```

Use this sparingly. The checks exist to prevent common mistakes.

## Edge Cases

### Empty commits

If there are no staged or unstaged changes, the skill will inform you and exit without creating a commit.

### Detached HEAD

The skill warns you if you're in a detached HEAD state and suggests creating a branch first:

```
Warning: You are in a detached HEAD state.
Create a branch first with: git checkout -b <branch-name>
```

### Merge commits

During a merge, the skill defers to git's default merge commit message and will not override it unless you explicitly provide a message.

### Amending

```
/commit --amend
```

This amends the previous commit. The skill shows you what the previous commit contained and lets you review before amending.

### Signed commits

If your git config has `commit.gpgsign = true`, the skill respects that setting and will sign commits automatically. It does not bypass GPG signing.

## Configuration

Create a `.pruf/commit.toml` file to customize behavior:

```toml
[commit]
# Require conventional commit prefixes
conventional = true

# Maximum subject line length
max_subject_length = 72

# Require a body for commits touching more than N files
require_body_threshold = 5

# Run tests before committing
pre_commit_tests = false

# Scopes allowed for conventional commits
allowed_scopes = ["auth", "api", "ui", "db", "ci"]
```

## Examples

### Quick fix

```
/commit
```

Output:

```
Analyzing changes...

Staged changes:
  M src/parser.rs (+3, -1)

Suggested message:
  fix: handle empty input in parser without panicking

Proceed? [Y/n]
```

### Feature with scope

```
/commit feat(auth): add OAuth2 PKCE flow support
```

### Work-in-progress

```
/commit wip: checkpoint before refactoring auth module
```

Note: WIP commits should be squashed before merging to the main branch.

## Integration with Other Skills

- **/review**: Run a self-review before committing with `/review --staged`
- **/lint-fix**: Auto-fix formatting issues before committing with `/lint-fix --staged`

## Troubleshooting

### "Nothing to commit"

Make sure you have either staged changes (`git add`) or unstaged modifications. The skill cannot commit untracked files without staging them first.

### GPG signing fails

Check that your GPG key is available and not expired:

```bash
gpg --list-secret-keys --keyid-format=long
```

### Pre-commit hook fails

The skill runs git's native pre-commit hooks. If a hook fails, fix the issue it reports and try again. Use `--skip-checks` only to bypass the skill's own checks, not git hooks.
