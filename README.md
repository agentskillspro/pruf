# pruf

**Find out why your Claude skill doesn't fire, and fix it before your users notice.**

[![CI](https://github.com/agentskillspro/pruf/actions/workflows/ci.yml/badge.svg)](https://github.com/agentskillspro/pruf/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

Run it in any project. No account, no network:

```sh
cargo install --locked --git https://github.com/agentskillspro/pruf pruf
pruf
```

![pruf checking every skill in a project: a table of skills with pass, warn and fail status, two skills competing for the same prompts, and suggested next commands](https://raw.githubusercontent.com/agentskillspro/pruf/main/.github/assets/doctor.png)

pruf finds every skill Claude Code or Codex would load (`.claude/skills/` and
`.agents/skills/` in the project, plus `~/.claude/skills/`, `~/.agents/skills/`
and `~/.codex/skills/`). It reports:

- skills that break the Agent Skills spec, so agents may not load them;
- descriptions that don't say what prompts the skill is for;
- pairs of skills that compete for the same prompts.

It ends with the next command to run.

## Install

**Works today** (0.1.0 is not published yet, see
[#12](https://github.com/agentskillspro/pruf/issues/12)):

```sh
# Build from source (Rust 1.88+), current main
cargo install --locked --git https://github.com/agentskillspro/pruf pruf
# macOS, Linux: Homebrew builds a source snapshot of main from 10 Dec 2026
brew install agentskillspro/tap/pruf
```

The GitHub Action (below) also works today: it builds pruf from its own
source.

**After the first release** (none of these resolve yet):

```sh
npx @agentskillspro/pruf                    # run without installing (Node 18+)
scoop install agentskillspro/pruf           # Windows, after: scoop bucket add agentskillspro https://github.com/agentskillspro/scoop-bucket
winget install AgentSkillsPro.pruf          # Windows
cargo binstall pruf                         # prebuilt binary via cargo-binstall
cargo install pruf                          # build from crates.io
yay -S pruf-bin                             # Arch Linux (AUR)
curl -fsSL https://github.com/agentskillspro/pruf/releases/latest/download/install.sh | sh
docker run --rm -v "$PWD:/work" ghcr.io/agentskillspro/pruf
```

After the first release, prebuilt binaries for Linux (static, x86_64 and
arm64), macOS (Intel and Apple Silicon) and Windows will be on the
[releases page](https://github.com/agentskillspro/pruf/releases), each with a
sha256.

## What do you need?

### "My skill doesn't trigger"

```sh
pruf why-not .claude/skills/code-review "look over my work before I merge it"
```

![pruf why-not output: the code-review skill probably won't fire for "look over my work before I merge it": none of the prompt's 3 key words are in its description, the missing words, and a suggested description that keeps the current one](https://raw.githubusercontent.com/agentskillspro/pruf/main/.github/assets/why-not.png)

You get:

- a verdict;
- how much of the prompt's wording the description covers (a lexical score,
  not a model call);
- the reason it's unlikely to match, including a broken skill or
  `disable-model-invocation: true`;
- a rewritten description that would match.

Add `--all` to see which of your other skills claims the prompt instead. This
works offline, so it's instant and free. To see what Claude actually does with
the prompt, run `pruf trace` (below).

### "Are my skills fighting each other?"

`pruf` (or `pruf doctor`) lists pairs of skills that Claude may confuse:

- pairs whose names and descriptions share many key words: the share of one
  skill's key words the other also uses (keyword overlap, the same measure
  `why-not` uses), reported at 0.35 or more;
- pairs that both match one of either skill's example prompts (its
  `triggers`, or a quoted example in its description), exactly as
  `pruf why-not <skill> "<prompt>" --all` would report.

Keyword overlap measures wording, not meaning, so skills meant to work
together (say, one that writes a model card and one that reviews it) can be
listed too. Set the cut-off with `pruf doctor --conflict-threshold 0.5`
(0 to 1; higher lists fewer pairs). Conflicts never make `doctor` fail. If two
skills do compete, make each description name a distinct task, then run it
again.

### "Is it a valid skill?"

```sh
pruf check .claude/skills/my-skill
```

The errors come from the
[Agent Skills spec](https://agentskills.io/specification); the rest are pruf's
own quality checks, and each message says which is which:

- frontmatter on line 1 with a `name` and a `description`;
- the name is lowercase-hyphenated, at most 64 characters, and matches its directory;
- the description is at most 1,024 characters, has no XML, and says *when* to use the skill;
- the body is under about 5k tokens.

Claude Code and Codex are more forgiving than the spec: they may still load a
skill with no frontmatter (named after its folder) or with frontmatter that
isn't valid YAML. pruf still fails both, because agents that follow the spec
skip such a skill and no agent can rely on its description, and the message
says so. [skillsdbg](https://github.com/agentskillspro/skillsdbg)'s `check`
describes what Claude Code does with the file, so it rates missing frontmatter
as a warning (`no-frontmatter`); pruf gates CI on the spec, so it keeps it an
error (E005). Both treat invalid YAML as an error.

There are 17 rules in total; see [what each code means](https://pruf.agentskillspro.com/lint/).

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
      - uses: agentskillspro/pruf@main   # or a commit SHA; @v0 after the first release
        with:
          threshold: 80
```

Problems show up as annotations on the pull request's diff, the job summary
gets a table of every skill, and the job fails when a skill fails a check or
scores below the threshold. It also fails when it finds no skills at all, so a
wrong `path` can't pass silently (`allow-empty: true` turns that off). The
action builds pruf with cargo from its own source (GitHub-hosted runners have
cargo; the first run takes a few minutes, later runs reuse a cached binary),
so pinning the action pins the checks. `install: npm` runs the npm package
instead, once pruf is published there. Other CI systems:
`cargo install --locked --git https://github.com/agentskillspro/pruf pruf`, then
`pruf ci . --threshold 80`. See
[CI integration](https://pruf.agentskillspro.com/docs/ci-integration/).

### GitLab CI

To see findings in a merge request, run this job on the target branch and
the merge request branch. GitLab compares the two
[Code Quality reports](https://docs.gitlab.com/ci/testing/code_quality/).
Keep the artifact even if the quality gate fails.

```yaml
pruf:
  image: rust:1-bookworm
  before_script:
    - cargo install --locked --git https://github.com/agentskillspro/pruf pruf
  script:
    - pruf ci . --format gitlab > gl-code-quality-report.json
  artifacts:
    when: always
    reports:
      codequality: gl-code-quality-report.json
```

Run from the checkout root. Warnings appear as minor findings, lint errors
as major, scores below the threshold as critical, and parse errors as blocker.
A clean report is an empty array. The usual exit codes still apply.

### "Run it where there's no Node or Rust, or no internet"

```sh
docker run --rm -v "$PWD:/work" ghcr.io/agentskillspro/pruf ci . --threshold 80
```

After the first release: a small (about 30 MB) image with the static binary. Checking, `why-not` and CI never touch
the network, so it works air-gapped; `trace` and `bench` use whichever Claude
Code install and model endpoint you point them at.

### "Does it actually fire in Claude Code?"

```sh
pruf trace .claude/skills/code-review "review the diff on my branch"
pruf bench .claude/skills/git-commit --prompts prompts.txt --iterations 3
```

These need the `claude` CLI and use your Claude account, so the skill and the
prompt go to your model provider. pruf copies the skill directory as it is
(regular files only, up to 5 MB) into a scratch project and runs Claude Code
there with only the Skill tool, no MCP servers, project settings only and no
permission bypass. If Claude Code fails (not logged in, an error result), the
run fails instead of counting as "didn't fire". It then reports:

- whether Claude Code loaded the skill;
- whether Claude chose it, or another skill;
- the trigger rate across prompts and models.

`bench --compete-with` installs rival skills next to yours to see which one
wins. Other agents (`--agent cursor|codex|opencode|aider|droid`) are
experimental: pruf can see that they answered, but not whether they used the
skill.

### "Let my agent check and fix its own skills"

```sh
pruf init     # teach Claude Code and Codex to use pruf
```

That installs pruf's skill in `.claude/skills/pruf` and `.agents/skills/pruf`
(`--global` for every project). Ask your agent to check or fix your skills and
it runs pruf on its own; in Claude Code the skill pre-approves pruf's offline
commands, so it doesn't stop to ask. Without the skill, `pruf --help` tells an
agent what it needs. Every command takes `--json`,
findings carry a concrete `fix`, exit codes are `0` ok, `1` problems found,
`2` error, and nothing prompts. `why-not` lists the words a description is
missing, so an agent fixes it by adding them rather than by deleting what the
skill already covers.

As an MCP server:

```sh
claude mcp add pruf -- pruf mcp
codex mcp add pruf -- pruf mcp
```

This adds the `skill_audit`, `skill_diagnose`, `skill_trace` and
`skill_compare` tools. The first two are offline and marked read-only: Codex
runs them without asking, and Claude Code asks once (or add
`"mcp__pruf__skill_audit"` and `"mcp__pruf__skill_diagnose"` to
`permissions.allow` in `.claude/settings.json`). The last two run your agent
like `pruf trace` does, so they always ask. The skill `pruf init` installs is
[skills/pruf/SKILL.md](skills/pruf/SKILL.md).

Both agents protect their own skill folders (`.claude/`, `.agents/`), so they
ask before editing a skill there; approve the edit when they do.

### "Is someone else's skill going to steal my prompts?"

```sh
pruf search --like .claude/skills/my-skill
```

Lists skills on the AgentSkillsPro marketplace whose descriptions overlap
yours, so you can make yours name the task only it does. No account needed.

### "Share or install skills" (optional AgentSkillsPro account)

```sh
pruf search "code review"         # no account needed
pruf install code-review
pruf login                        # only for publishing, submitting and cloud CI
pruf publish .claude/skills/my-skill --dry-run   # see exactly which files go up
pruf publish .claude/skills/my-skill
pruf submit https://github.com/you/your-skills
```

Everything above works without an account. Logging in to
[AgentSkillsPro](https://www.agentskillspro.com) adds publishing skills,
submitting a GitHub repo for the marketplace to crawl, and running CI in the
cloud. `publish` refuses files that look like secrets (`.env`, private keys,
credential JSON), and your saved login is only ever sent to the server you
logged in to. See [Cloud](https://pruf.agentskillspro.com/docs/cloud/).

## Docs

- [Your first 60 seconds](https://pruf.agentskillspro.com/docs/getting-started/)
- [CLI reference](https://pruf.agentskillspro.com/docs/cli-reference/)
- [Lint codes](https://pruf.agentskillspro.com/lint/)
- [MCP server](https://pruf.agentskillspro.com/docs/mcp-server/)
- [Architecture](https://pruf.agentskillspro.com/docs/architecture/)
- [Playground](https://pruf.agentskillspro.com/playground/): lint a skill in your browser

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

pruf is part of [AgentSkillsPro](https://www.agentskillspro.com), alongside:

- [kungfu](https://kungfu.agentskillspro.com): skill security scanning;
- [serum](https://serum.agentskillspro.com): model behaviour testing;
- [promptel](https://promptel.agentskillspro.com): typed prompt files you can compile into skills.
- [blogus](https://blogus.agentskillspro.com): fail CI when a prompt or skill changes without review.

MIT licensed.
