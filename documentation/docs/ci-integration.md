# CI/CD Integration

Pruf can run in your CI pipeline to enforce skill quality standards. Failed skills block the build, just like failed tests.

## Why use pruf in CI?

Skills degrade silently. A refactored description, a new competing skill, or a token count increase can break a skill without any visible error. Running `pruf ci` in your pipeline catches these regressions before they reach production.

Common things pruf catches in CI:

- Token count exceeding the budget
- Missing or too-short descriptions
- Empty sections that waste tokens
- Quality score drops below your threshold
- TODO/FIXME comments left in production skills

## The `pruf ci` command

```bash
pruf ci [OPTIONS] [PATH]
```

`pruf ci` scans a directory for SKILL.md files, lints each one, and exits with a non-zero code if any skill falls below the quality threshold.

### Options

| Flag | Default | Description |
|------|---------|-------------|
| `--threshold` | `70` | Minimum quality score (0-100) |
| `--harness` | | Agent harness for smoke testing (e.g., `claude`, `codex`) |
| `--format` | `text` | Output format: `text` or `github` |
| `--cloud` | | Trigger full matrix testing on pruf.dev |

### Exit codes

| Code | Meaning |
|------|---------|
| `0` | All skills passed the quality threshold |
| `1` | One or more skills failed |

## GitHub Actions

### Basic workflow

Create `.github/workflows/pruf.yml`:

```yaml
name: Skill Validation

on:
  push:
    branches: [main]
    paths:
      - 'skills/**'
  pull_request:
    branches: [main]
    paths:
      - 'skills/**'

jobs:
  validate:
    name: Validate Skills
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Install Rust
        uses: dtolnay/rust-toolchain@stable

      - name: Cache cargo
        uses: Swatinem/rust-cache@v2

      - name: Install pruf
        run: cargo install pruf-cli

      - name: Validate skills
        run: pruf ci --threshold 80 --format github ./skills/
```

### With GitHub Actions annotations

When you use `--format github`, pruf outputs GitHub Actions workflow commands that create inline annotations on the PR:

```bash
pruf ci --format github ./skills/
```

Output:

```
::notice file=skills/review/SKILL.md::PASS code-review (quality: 92)
::error file=skills/commit/SKILL.md::FAIL git-commit (quality: 45, below threshold 80)
```

These annotations appear directly on the changed files in the pull request, making it easy to see which skills need attention.

### With cloud matrix testing

To run full matrix testing (6 harnesses x 9 models) on every PR:

```yaml
name: Skill Matrix Testing

on:
  pull_request:
    branches: [main]
    paths:
      - 'skills/**'

jobs:
  matrix-test:
    name: Matrix Test
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Install Rust
        uses: dtolnay/rust-toolchain@stable

      - name: Cache cargo
        uses: Swatinem/rust-cache@v2

      - name: Install pruf
        run: cargo install pruf-cli

      - name: Login to pruf.dev
        run: pruf login --api-key ${{ secrets.PRUF_API_KEY }}

      - name: Run matrix tests
        run: pruf ci --cloud --threshold 80 --format github ./skills/
```

Store your pruf.dev API key as a GitHub Actions secret named `PRUF_API_KEY`.

## GitLab CI

```yaml
validate-skills:
  stage: test
  image: rust:latest
  cache:
    key: pruf-cargo
    paths:
      - .cargo/registry
      - target
  script:
    - cargo install pruf-cli
    - pruf ci --threshold 80 ./skills/
  rules:
    - changes:
        - skills/**/*
```

### With cloud matrix testing on GitLab:

```yaml
matrix-test-skills:
  stage: test
  image: rust:latest
  cache:
    key: pruf-cargo
    paths:
      - .cargo/registry
      - target
  script:
    - cargo install pruf-cli
    - pruf login --api-key $PRUF_API_KEY
    - pruf ci --cloud --threshold 80 ./skills/
  rules:
    - changes:
        - skills/**/*
```

Add `PRUF_API_KEY` as a CI/CD variable in your GitLab project settings.

## Threshold configuration

The `--threshold` flag sets the minimum quality score a skill must achieve to pass. The quality score is calculated from:

- Presence and quality of metadata (description, author, triggers)
- Token count efficiency
- Structural quality (no empty sections, no TODOs)
- Number of lint errors and warnings

**Recommended thresholds:**

| Context | Threshold | Rationale |
|---------|-----------|-----------|
| Development | `60` | Catch obvious issues without blocking iteration |
| Staging / PR | `80` | Enforce good quality before merging |
| Production | `90` | Strict quality gate for released skills |

Example with a strict threshold:

```bash
pruf ci --threshold 90 ./skills/
```

## Cloud CI with `--cloud`

When you pass `--cloud`, pruf sends your skills to pruf.dev for matrix testing across all supported harnesses and models:

- **6 harnesses:** Claude Code, Cursor, Codex, Aider, Opencode, Droid
- **9 models:** Various model sizes and providers

This gives you a comprehensive compatibility matrix showing how your skill performs across the entire ecosystem. Results are available via `pruf results <skill-name>` or on the pruf.dev dashboard.

Cloud CI requires authentication (`pruf login`) and a Pro or Enterprise plan.

## Badge integration

You can add a pruf badge to your README to show skill validation status:

```markdown
[![Pruf Skills](https://img.shields.io/badge/pruf-validated-green)](https://pruf.dev)
```

If you use pruf.dev cloud, dynamic badges showing matrix test results will be available at:

```
https://pruf.dev/badge/<your-skill-name>
```
