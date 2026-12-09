---
name: pruf
description: Check Claude Agent Skills (SKILL.md files) for problems that stop them loading or firing, explain why a skill didn't trigger for a prompt, and suggest a better description. Use when the user asks to validate, lint, debug or fix a skill, or asks why a skill didn't fire.
---

# pruf

pruf is a CLI that diagnoses Agent Skills. Run it with Bash. If `pruf` isn't
installed, use `npx -y @claudeskillspro/pruf` in its place.

## Check every skill in the project

```sh
pruf
```

This lists each skill with PASS, WARN or FAIL, its quality score and its top
issue. It also lists skills whose descriptions overlap so much that they
compete for the same prompts, and ends with suggested next commands. Fix the
FAIL rows first: those skills won't load.

## Explain why a skill didn't fire

```sh
pruf why-not .claude/skills/<skill> "<the user's prompt>" --all
```

Read the verdict line and the "Why" section. If the overlap is low, rewrite
the skill's `description` so it names the task and says when to use it. Base
the rewrite on the suggested description pruf prints, then run the command
again to confirm the overlap clears 0.60. `--all` also shows other installed
skills that match the prompt better.

## Check one skill's details

```sh
pruf check .claude/skills/<skill>
```

| Code | Meaning | Fix |
|------|---------|-----|
| E005 | No frontmatter, or no `name` | Add `---` frontmatter with `name` and `description` |
| E002 | No `description` | Add one: what the skill does, and when to use it |
| E006 | Invalid `name` | Lowercase letters, numbers and hyphens, max 64 chars |
| E007 | Description over 1024 chars or contains XML tags | Shorten it, remove tags |
| W007 | Description doesn't say when to use it | Add "Use when the user asks to ..." |
| W008 | Body over 5k tokens | Move detail into referenced files |

## Test against Claude Code itself

```sh
pruf trace .claude/skills/<skill> "<prompt>"
```

This runs Claude Code with only the Skill tool enabled and reports whether
the skill was loaded and whether Claude chose it. It needs the `claude` CLI
installed and uses the user's Claude account, so ask before running it.

Always show the user the command you ran and the relevant lines of output.
