---
name: pruf
description: Check, debug and fix Agent Skills (SKILL.md files) for Claude Code and Codex with the pruf CLI. Finds broken skills, skills that compete for the same prompts, and descriptions that don't match what users ask; gates skills in CI. Use when the user asks to validate, lint, review, debug or fix a skill, asks why a skill didn't fire or the wrong one did, or wants skill checks in CI.
# Pre-approved while this skill is active: pruf's offline, read-only commands
# and MCP tools. publish, login, trace and ci (which can upload) still ask.
allowed-tools: Bash(pruf doctor) Bash(pruf doctor *) Bash(pruf check) Bash(pruf check *) Bash(pruf lint) Bash(pruf lint *) Bash(pruf why-not) Bash(pruf why-not *) Bash(pruf --help) Bash(pruf ci --help) Bash(npx -y @agentskillspro/pruf doctor) Bash(npx -y @agentskillspro/pruf doctor *) Bash(npx -y @agentskillspro/pruf check) Bash(npx -y @agentskillspro/pruf check *) Bash(npx -y @agentskillspro/pruf lint) Bash(npx -y @agentskillspro/pruf lint *) Bash(npx -y @agentskillspro/pruf why-not) Bash(npx -y @agentskillspro/pruf why-not *) Bash(npx -y @agentskillspro/pruf --help) Bash(npx -y @agentskillspro/pruf ci --help) mcp__pruf__skill_audit mcp__pruf__skill_diagnose
---

# pruf

pruf diagnoses Agent Skills. Run it with your shell. If `pruf` isn't
installed, use `npx -y @agentskillspro/pruf` in its place.

## Ground rules

- Add `--json` to any command whose output you'll parse. Results go to
  stdout; with `--json`, an error is one object: `{"error":{"message","kind"}}`.
- Exit codes: `0` ok, `1` problems found (a failing skill, a failed gate),
  `2` error or bad usage. Exit 1 is a finding to act on, not a crash.
- `doctor`, `check`, `why-not` and `ci` are offline and never prompt.
- Show the user the command you ran and the lines that matter.
- Run one pruf command per shell call, without `;`, `&&` or pipes: the
  offline commands are pre-approved on their own, chained ones need approval.

## Find every problem

```sh
pruf doctor --json
```

It finds the skills agents load: `.claude/skills` and `.agents/skills` in the
project (and its parents up to the repo root), plus `~/.claude/skills`,
`~/.agents/skills` and `~/.codex/skills`. Each skill has a `status`
(pass, warn, fail), its errors and warnings, and `conflicts` lists pairs of
skills that compete for the same prompts.

## Fix lint findings

```sh
pruf check <skill-dir-or-.> --json
```

Every error and warning has a `code` and usually a `fix`: a concrete edit,
such as `Set name: release-notes and rename the directory to release-notes`.
Apply the fixes, then run the same command again until it exits 0. (Codex's
sandbox may treat `.agents/` as read-only; if an edit there is refused, show
the user the change and ask them to approve it.) Errors
(E...) break the Agent Skills spec; warnings (W...) are quality issues. Keep
each skill's purpose: fix the frontmatter, don't rewrite what the skill does.

## A skill doesn't fire for a prompt

```sh
pruf why-not <skill-dir> "<the user's exact prompt>" --all --json
```

Read the verdict and the reason. `missing_terms` lists the prompt's words that
the name and description don't use: add them to the description, usually in
its "Use when ..." clause. Do not delete what the description already covers:
other prompts depend on those words. Then rerun the command. `--all` shows
whether another installed skill claims the prompt instead.

This is a static check of the description. To see what Claude Code actually
does, `pruf trace <skill-dir> "<prompt>"` runs the real agent; it uses the
user's Claude account, so ask before running it.

## Two skills compete for the same prompts

Edit both descriptions so each names the task only it does, and says when to
use it rather than the other. Keep the words users say for each: a
description stripped of its main terms stops matching its own prompts. Then
run `pruf doctor` again, and `pruf why-not` with a typical prompt for each
skill to confirm both still match.

## Block broken skills in CI

```sh
pruf ci --help
```

The help ends with a copy-paste GitHub Actions job pinned to this pruf
release. Elsewhere, run `pruf ci . --format github` (or `--json`); exit 1
fails the build.

## Install this skill

- Claude Code: `.claude/skills/pruf/SKILL.md` (project) or `~/.claude/skills/pruf/SKILL.md`
- Codex: `.agents/skills/pruf/SKILL.md` (project) or `~/.agents/skills/pruf/SKILL.md`

pruf also runs as an MCP server: `claude mcp add pruf -- pruf mcp` or
`codex mcp add pruf -- pruf mcp`.
