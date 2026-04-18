# Cloud Features

[pruf.dev](https://pruf.dev) extends the local CLI with matrix testing, a skill registry, a leaderboard, and git-based skill synchronization.

## What is pruf.dev cloud?

The pruf CLI works fully offline against a single harness. The cloud platform adds capabilities that require infrastructure:

- **Matrix testing** -- Test your skill across 6 agent harnesses and 9 models simultaneously
- **Skill registry** -- Search, install, and publish skills backed by git repositories
- **Leaderboard** -- Rankings of skills and authors by trigger rate, quality, and performance
- **Git sync** -- Register your GitHub repo and pruf automatically discovers and tests SKILL.md files on every push

## Authentication

### Login

```bash
pruf login
```

This opens an interactive flow to authenticate with pruf.dev. You can also pass an API key directly:

```bash
pruf login --api-key pk_live_abc123
```

Credentials are stored in `~/.pruf/credentials.json`.

### Logout

```bash
pruf logout
```

This removes stored credentials.

### API keys

You can generate API keys on your [pruf.dev account settings](https://pruf.dev/settings) page. API keys are required for CI/CD integration and can be scoped to specific operations.

## Publishing skills

### Publish from the CLI

```bash
pruf publish ./skills/review/SKILL.md
```

This uploads your skill metadata to pruf.dev and triggers matrix testing. The skill content itself stays in your git repository -- pruf.dev stores the git repo URL and path, not the file content.

### What happens after publishing

1. pruf.dev records the skill metadata, git repo URL, and file path
2. Matrix testing begins: the skill is tested against all 6 harnesses and 9 models
3. Results appear on your pruf.dev dashboard and via `pruf results`
4. If the skill is public, it appears in the registry and leaderboard

### Git sync (alternative to publish)

Instead of publishing individual skills, you can register your GitHub repository on pruf.dev. The platform then:

1. Watches your repo for changes (via GitHub webhook)
2. Auto-discovers all SKILL.md files
3. Runs matrix tests whenever a SKILL.md changes
4. Updates the registry and leaderboard automatically

This is the recommended approach for teams with many skills that change frequently.

## Searching and installing skills

### Search

```bash
pruf search "code review"
```

This queries the pruf.dev registry and returns matching skills with their quality scores and trigger rates.

```bash
pruf search --limit 5 "deploy"
```

### Install

```bash
pruf install code-review
```

This fetches the SKILL.md from the skill's source git repository (via the pruf.dev registry) and copies it into your project. The installed version is tracked in `~/.pruf/installed.json`.

### Update

```bash
# Update a specific skill
pruf update code-review

# Update all installed skills
pruf update
```

Pruf checks the source git repository for newer versions and updates the local SKILL.md file.

## Matrix testing

Matrix testing is the core cloud feature. It tests your skill across a grid of agent harnesses and models to measure compatibility and performance.

### The matrix

**Harnesses (6):**

| Harness | Description |
|---------|-------------|
| Claude Code | Anthropic's official CLI agent |
| Cursor | AI-powered IDE |
| Codex | OpenAI's coding CLI |
| Aider | Git-focused AI coding assistant |
| Opencode | Multi-model open source agent |
| Droid | Android/mobile focused agent |

**Models (9):**

The model set includes various sizes and providers to test compatibility across different capabilities. The exact set is updated as new models become available.

### What matrix testing measures

For each harness/model combination, the matrix tests:

- **Trigger rate** -- Percentage of test prompts that activate the skill
- **Quality score** -- Output quality rating
- **Latency** -- Time from prompt to output
- **Token cost** -- Tokens consumed by the skill

### Viewing results

```bash
pruf results code-review
```

This fetches and displays the full matrix results. Use `--json` for machine-readable output.

Results are also available on the pruf.dev web dashboard with an interactive compatibility matrix view.

### Triggering matrix tests from CI

```bash
pruf ci --cloud --threshold 80
```

This sends all skills in the directory to pruf.dev for matrix testing and waits for results. The command fails if any skill falls below the threshold on any harness/model combination.

## Leaderboard and rankings

The pruf.dev leaderboard ranks skills and authors based on matrix test results.

### Skill rankings

Skills are ranked by a composite score combining:

- Trigger rate across all harness/model combinations
- Quality score consistency
- Token efficiency
- Latency

### Author rankings

Authors are ranked by aggregate scores across all their published skills.

### Viewing the leaderboard

```bash
pruf leaderboard
pruf leaderboard --limit 50
```

The web dashboard at [pruf.dev/leaderboard](https://pruf.dev/leaderboard) provides a full interactive view with filtering and sorting.

## Pricing

| Tier | Features | Price |
|------|----------|-------|
| **Free (CLI)** | All local commands: check, trace, why-not, compare, bench, improve, ci | $0 |
| **Free (cloud)** | View leaderboard, browse skills, `pruf install`, curated public skills tested for free | $0 |
| **Pro** | Git sync, matrix testing (6x9), your public skills on leaderboard, author profile | Paid |
| **Enterprise** | Self-hosted, private skills, SSO, custom models, internal leaderboards | Paid |

See [pruf.dev/pricing](https://pruf.dev/pricing) for current pricing.

## API access

pruf.dev provides a REST API for programmatic access to all cloud features. Authenticate with your API key:

```bash
curl -H "Authorization: Bearer pk_live_abc123" https://api.pruf.dev/v1/skills/search?q=review
```

The CLI uses this same API internally. Full API documentation is available at [pruf.dev/api](https://pruf.dev/api).
