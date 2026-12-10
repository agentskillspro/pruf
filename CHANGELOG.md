# Changelog

All notable changes to pruf are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

<!-- Release checklist: after the first crates.io/npm publish, restore the version badges in README.md:
[![crates.io](https://img.shields.io/crates/v/pruf.svg)](https://crates.io/crates/pruf)
[![npm](https://img.shields.io/npm/v/@agentskillspro/pruf.svg)](https://www.npmjs.com/package/@agentskillspro/pruf)
and, once the release is published on the GitHub Marketplace (CONTRIBUTING.md, Releasing step 3),
[![Marketplace](https://img.shields.io/badge/marketplace-pruf%20Agent%20Skills%20check-blue?logo=github)](https://github.com/marketplace/actions/pruf-agent-skills-check) -->

### Added
- GitHub Action: `uses: agentskillspro/pruf@v0` annotates the pull request
  and writes a job summary table of every skill.
- `pruf ci --summary <file>` appends a markdown summary (used for
  `$GITHUB_STEP_SUMMARY`).
- Container image `ghcr.io/agentskillspro/pruf` (static binary, non-root),
  for CI systems without Node or Rust and for air-gapped machines.
- `pruf search --like <skill>`: marketplace skills that compete with yours.
- `pruf submit <github-repo>`: ask AgentSkillsPro to crawl a repo and list
  the skills that pass pruf (needs an account).
- W010: a skill's `name` doesn't match its directory (Agent Skills spec).
- `ci --allow-empty`, `ci --skip-unavailable-harness`; Action input `allow-empty`.
- `publish --dry-run` (file list and sizes, no network), `--replace`,
  `--include-sensitive-files`; `install --force`, `update --force`.
- `bench` negative prompts (`!prompt` in a prompts file) with false
  positives reported separately.
- Agents can drive pruf by default: `--json` on every command (including
  `check`, `lint` and `ci`), JSON error objects (`{"error":{"message","kind"}}`),
  a "For scripts and agents" section in `--help`, a pinned GitHub Actions job
  in `ci --help`, and a `fix` on every lint finding.
- Codex skills: `.agents/skills` (project and parent directories),
  `~/.agents/skills` and `~/.codex/skills` are discovered alongside
  `.claude/skills`.
- MCP tool annotations: `skill_audit` and `skill_diagnose` are read-only, so
  clients such as `codex exec` run them without an approval prompt.
- doctor doesn't report the same skill installed for two agents as a conflict.
- `pruf init` installs pruf's skill for Claude Code (`.claude/skills/pruf`)
  and Codex (`.agents/skills/pruf`), per project or `--global`. The skill
  (`skills/pruf/SKILL.md`, embedded in the binary) is written for agents and
  pre-approves pruf's offline commands in Claude Code via `allowed-tools`.
- Commands that take a skill path also accept an installed skill's name.

### Changed
- `why-not` scores how many of the prompt's key words the skill's name and
  description use, and lists the missing ones. Adding words never lowers the
  score, so fixing a description never means deleting what it covers (the old
  cosine score rewarded trimming). pruf's custom `triggers` field no longer
  counts. `skill_audit` over MCP is static only (use `skill_trace`).
- `why-not` reports against pruf's match threshold instead of claiming when
  Claude fires, and gives its own verdict for a skill that
  fails pruf's checks or sets `disable-model-invocation: true`.
- Lint messages say which rules are the Agent Skills spec and which are pruf
  policy. E006 also rejects leading, trailing and doubled hyphens.
- Frontmatter must start on line 1 with exact `---` delimiter lines; lint line
  numbers are file lines.
- `ci` fails when it finds no skills, can't read part of the tree, or the
  requested `--harness` isn't available. Unknown `--format` values are rejected.
- Runtime tests (`trace`, `ci --harness`, `bench`, `compare`, `improve`, MCP
  `skill_trace`/`skill_compare`) install the real skill directory, run Claude
  Code with `--strict-mcp-config`, and fail when the agent errors instead of
  reporting "not triggered". A denied or failed Skill call doesn't count as a fire.
- `compare` (CLI and MCP) share one engine; failed runs are excluded from the
  metrics and too few successful runs give an "inconclusive" verdict.
- The MCP server handles requests concurrently and supports cancellation.
- The GitHub Action defaults to the pruf release it shipped with, and is named
  "pruf Agent Skills check" so it can be listed on the GitHub Marketplace.

### Fixed
- `improve --apply` writes valid YAML (quoted scalars), re-checks the result
  and replaces the file atomically.
- `update` updates each skill where it was installed, not in the current project.
- `bench` no longer panics on long non-ASCII prompts and fails when nothing
  was measured.
- `ci --summary` includes runtime results.

### Security
- Presigned upload/download URLs no longer appear in error messages.
- Cloud CI refuses symlinks that leave the project and only uploads skills.
- GitHub annotation properties are escaped.
- Bundle downloads and unpacking are size-, entry- and type-limited; installs
  are staged with rollback and refuse to overwrite skills pruf didn't install.
- Saved credentials are only sent to the endpoint they were created for;
  plain HTTP is refused except to localhost.
- `publish` refuses likely secret files and never changes an existing
  listing's privacy, price or version implicitly.
- aider and opencode no longer run with auto-approval flags.

## [0.1.0]

First public release.

### Added
- `pruf` with no arguments (or `pruf doctor`): health-checks every skill
  Claude Code would load from `.claude/skills/` and `~/.claude/skills/`,
  flags skills that compete for the same prompts, and suggests next steps.
- Lint rules from the Agent Skills spec: E005 missing frontmatter or `name`,
  E006 invalid `name`, E007 description over 1,024 chars or containing XML,
  W007 description doesn't say when to use the skill, W008 body over 5k
  tokens, W009 reserved word in `name`.
- `why-not` verdicts, `--all` to find the installed skill that claims a
  prompt, and accepting a skill directory as well as its `SKILL.md`.
- `trace`, `bench`, `compare` and `improve` measure real skill invocation in
  Claude Code (skill installed in a scratch project, only the Skill tool
  enabled). `bench --compete-with` installs rival skills for real.
- MCP server tools `skill_audit`, `skill_diagnose`, `skill_trace`,
  `skill_compare`.
- Static Linux binaries, `install.sh`, and `npx @agentskillspro/pruf`.
- Optional AgentSkillsPro commands on the `/v1` API: `search`,
  `leaderboard` and `results` need no account; `install`/`update` put skills
  in `~/.claude/skills` (or `--project`) after verifying their sha256;
  `login` uses a device code (or `--api-key` / `PRUF_API_KEY`); `publish`
  lints first and uploads a bundle; `ci --cloud` uploads skill contents and
  reports like a local run, including measured agent trigger rates when
  the server runs agents. An interrupted `publish` of your own skill resumes.
  `logout` revokes the key `login` created, but never a key you supplied.
- Same lint results whichever line endings a SKILL.md uses.

### Changed
- The crate is published as `pruf` (`cargo install pruf`).
- W002 (missing `author`) is opt-in; `author` isn't part of the spec.
- `check --format json` prints one JSON array.
- Output has no colour when piped or when `NO_COLOR` is set.

### Fixed
- `check .` now finds skills in `.claude/skills/` (hidden directories were
  skipped).
- `check` on a missing path is an error instead of "no skills found".
- One unparsable `SKILL.md` no longer aborts a directory scan.
- The MCP server no longer writes logs to stdout, replies to notifications,
  or advertises tool names the Claude API rejects.

[Unreleased]: https://github.com/agentskillspro/pruf/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/agentskillspro/pruf/releases/tag/v0.1.0
