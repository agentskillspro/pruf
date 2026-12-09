# pruf

**Find out why your Claude skill doesn't fire, and fix it before your users notice.**

[![crates.io](https://img.shields.io/crates/v/pruf.svg)](https://crates.io/crates/pruf)
[![npm](https://img.shields.io/npm/v/@claudeskillspro/pruf.svg)](https://www.npmjs.com/package/@claudeskillspro/pruf)
[![CI](https://github.com/claudeskillspro/pruf/actions/workflows/ci.yml/badge.svg)](https://github.com/claudeskillspro/pruf/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

Run it in any project. No install, no account, no network:

```sh
npx @claudeskillspro/pruf
```

![pruf checking every skill in a project: a table of skills with pass, warn and fail status, two skills competing for the same prompts, and suggested next commands](https://raw.githubusercontent.com/claudeskillspro/pruf/main/.github/assets/doctor.png)

pruf finds every skill Claude Code would load (`.claude/skills/` and
`~/.claude/skills/`). It reports:

- skills that won't load at all;
- descriptions Claude can't match prompts against;
- pairs of skills that compete for the same prompts.

It ends with the next command to run.

## Install

```sh
npx @claudeskillspro/pruf                 # run without installing
cargo install pruf                        # from crates.io
curl -fsSL https://github.com/claudeskillspro/pruf/releases/latest/download/install.sh | sh
```

Prebuilt binaries for Linux (static), macOS and Windows are on the
[releases page](https://github.com/claudeskillspro/pruf/releases).

## What do you need?

### "My skill doesn't trigger"

```sh
pruf why-not .claude/skills/code-review "save my changes"
```

![pruf why-not output: the code-review skill probably won't fire for "save my changes", overlap 0.00 against a 0.60 threshold, with a suggested description](https://raw.githubusercontent.com/claudeskillspro/pruf/main/.github/assets/why-not.png)

You get:

- a verdict;
- how closely the prompt matches the skill's description;
- the reason it won't fire;
- a rewritten description that would match.

Add `--all` to see which of your other skills claims the prompt instead. This
works offline: it scores the text Claude matches against, so it's instant and
free.

### "Are my skills fighting each other?"

`pruf` (or `pruf doctor`) lists pairs of skills whose descriptions overlap
enough that Claude may load the wrong one. Make each description name a
distinct task, then run it again.

### "Will Claude even load it?"

```sh
pruf check .claude/skills/my-skill
```

Every rule comes from the
[Agent Skills spec](https://platform.claude.com/docs/en/agents-and-tools/agent-skills/overview):

- frontmatter is present with a `name` and a `description`;
- the name is lowercase-hyphenated and at most 64 characters;
- the description is at most 1,024 characters, has no XML, and says *when* to use the skill;
- the body is under about 5k tokens.

There are 16 rules in total; see [what each code means](https://pruf.claudeskillspro.com/lint/).

### "Stop broken skills reaching main"

```yaml
# .github/workflows/skills.yml
name: Skills
on: [pull_request]
jobs:
  pruf:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: npx -y @claudeskillspro/pruf ci . --format github --threshold 80
```

Failing skills show up as annotations on the pull request, and the job exits
non-zero. See [CI integration](https://pruf.claudeskillspro.com/docs/ci-integration/).

### "Does it actually fire in Claude Code?"

```sh
pruf trace .claude/skills/code-review "review the diff on my branch"
pruf bench .claude/skills/git-commit --prompts prompts.txt --iterations 3
```

These need the `claude` CLI and use your Claude account. pruf installs the
skill in a scratch project and runs Claude Code with only the Skill tool
enabled, so nothing can touch your files. It then reports:

- whether Claude Code loaded the skill;
- whether Claude chose it, or another skill;
- the trigger rate across prompts and models.

`bench --compete-with` installs rival skills next to yours to see which one
wins. Other agents (`--agent cursor|codex|opencode|aider|droid`) are
experimental: pruf can see that they answered, but not whether they used the
skill.

### "Let Claude check its own skills"

```sh
claude mcp add pruf -- npx -y @claudeskillspro/pruf mcp
```

This gives Claude the `skill_audit`, `skill_diagnose`, `skill_trace` and
`skill_compare` tools. There's also a [skill](skill/SKILL.md) you can drop
into `.claude/skills/pruf/`.

### "Share or install skills" (optional ClaudeSkillsPro account)

```sh
pruf search "code review"         # no account needed
pruf install code-review
pruf login                        # only for publishing and cloud CI
pruf publish .claude/skills/my-skill
```

Everything above works without an account. Logging in to
[ClaudeSkillsPro](https://www.claudeskillspro.com) adds publishing, trigger-rate
results and leaderboards, and running CI in the cloud. See
[Cloud](https://pruf.claudeskillspro.com/docs/cloud/).

## Docs

- [Your first 60 seconds](https://pruf.claudeskillspro.com/docs/getting-started/)
- [CLI reference](https://pruf.claudeskillspro.com/docs/cli-reference/)
- [Lint codes](https://pruf.claudeskillspro.com/lint/)
- [MCP server](https://pruf.claudeskillspro.com/docs/mcp-server/)
- [Architecture](https://pruf.claudeskillspro.com/docs/architecture/)
- [Playground](https://pruf.claudeskillspro.com/playground/): lint a skill in your browser

## Development

```sh
cargo test --workspace          # unit, CLI, snapshot, MCP and fake-agent tests
cargo clippy --workspace --all-targets -- -D warnings
```

Rust 1.88+. The workspace has these crates:

- `pruf`: the CLI
- `pruf-core`: parsing, lint rules and diagnosis
- `pruf-harness`: agent adapters
- `pruf-mcp`: the MCP server
- `pruf-wasm`: the playground

See [CONTRIBUTING.md](CONTRIBUTING.md).

pruf is part of [ClaudeSkillsPro](https://www.claudeskillspro.com), alongside:

- [kungfu](https://kungfu.claudeskillspro.com): skill security scanning;
- [serum](https://serum.claudeskillspro.com): model behaviour testing.

MIT licensed.
