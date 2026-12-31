# Changelog

All notable changes to pruf are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed
- The OpenCode adapter now sums token usage across steps and reads component
  counts when a step omits its total. A reported zero stays zero (#23).
- The GitHub Action no longer fails by default: it builds pruf with cargo
  from the action's own source (cached per OS and source hash) instead of
  running `@agentskillspro/pruf@0.1.0` from npm, which is not published. The
  npm route is still there as `install: npm`. The README's Install section
  now separates what works today from what needs the first release (#43).

### Changed
- `doctor` and `why-not --all` now share one measure, keyword overlap
  (stemmed key words, as `why-not` already used), instead of `doctor` using
  a TF-IDF cosine of the descriptions. `doctor` also reports two skills that
  both match one of either skill's example prompts (triggers or quoted
  examples), the same test `why-not --all` applies, and names that prompt.
  Output and JSON say the measure (`conflict_measure: "keyword_overlap"`).
  The cut-off defaults to 0.35 and is set with `--conflict-threshold` (#40).
- E005 (no frontmatter) and the invalid-YAML parse error still fail, but now
  say that Claude Code and Codex may still load the skill, and what goes
  wrong anyway. The README explains why pruf fails a skill with no
  frontmatter while skillsdbg's `check` only warns (#41).
- W005 (very long line) no longer fires on prose: a paragraph, list item or
  quote written on one line. It still fires on long code lines, table rows,
  headings and lines with a word over 80 characters (a URL or hash) (#42).

<!-- Release checklist: after the first crates.io/npm publish, restore the version badges in README.md:
[![crates.io](https://img.shields.io/crates/v/pruf.svg)](https://crates.io/crates/pruf)
[![npm](https://img.shields.io/npm/v/@agentskillspro/pruf.svg)](https://www.npmjs.com/package/@agentskillspro/pruf)
and, once the release is published on the GitHub Marketplace (CONTRIBUTING.md, Releasing),
[![Marketplace](https://img.shields.io/badge/marketplace-pruf%20skill%20check-blue?logo=github)](https://github.com/marketplace/actions/pruf-skill-check) -->

## [0.1.0] - 2026-12-11

First public release: find out why your Agent Skill doesn't fire, and fix
it. Works offline; an account is optional.

### Check your skills
- `pruf` (or `pruf doctor`) checks every skill Claude Code or Codex would
  load (`.claude/skills`, `.agents/skills`, their parent directories up to
  the repo root, `~/.claude/skills`, `~/.agents/skills`, `~/.codex/skills`),
  flags skills that compete for the same prompts, and suggests what to run
  next.
- `pruf check` lints a SKILL.md against the Agent Skills spec (frontmatter on
  line 1, `name` rules and directory match, description length and XML) plus
  pruf's quality checks, with a quality score and a concrete `fix` for every
  finding. 17 rules, E001-E007 and W001-W010.
- `pruf why-not <skill> "<prompt>"` explains why a skill isn't picked for a
  prompt: whether it fails a check or sets `disable-model-invocation`, which
  of the prompt's key words its name and description are missing, and a
  description that would match (adding words never lowers the score, so a
  fix never means deleting what the skill covers). `--all` finds the
  installed skill that claims the prompt instead.

### Test against your real agent
- `trace`, `bench`, `compare` and `improve` run the real skill directory in
  Claude Code in a scratch project: only the Skill tool, no MCP servers
  (`--strict-mcp-config`), project settings only. A denied or failed Skill
  call doesn't count as a fire, and an agent error is an error, not "didn't
  trigger". `bench` covers prompts, models, rival skills and negative
  prompts; `compare` gives an "inconclusive" verdict when runs fail.

### Gate in CI
- `pruf ci` fails the build on broken or low-quality skills, on an empty or
  partly unreadable scan, and when a requested `--harness` isn't installed.
  `--format github` annotates the pull request; `--summary` writes a job
  summary.
- GitHub Action "pruf skill check" (`uses: agentskillspro/pruf@v0`), pinned to
  the pruf release it shipped with.
- Container image `ghcr.io/agentskillspro/pruf` for CI without Node or Rust,
  and air-gapped machines.

### Use it from your agent
- Every command takes `--json`; errors with `--json` are one JSON object;
  exit codes are 0 ok, 1 problems found, 2 error; nothing prompts.
- `pruf init` installs pruf's skill for Claude Code and Codex, so they know
  when and how to run pruf; in Claude Code it pre-approves pruf's offline
  commands. Commands that take a skill also take its name.
- `pruf mcp` serves `skill_audit`, `skill_diagnose`, `skill_trace` and
  `skill_compare` over MCP; the first two are marked read-only so clients
  such as Codex run them without asking. Concurrent requests, cancellation.
- Tested by driving pruf with Codex and Claude Code on realistic tasks.

### AgentSkillsPro (optional account)
- No account: `search` (and `search --like <skill>` for marketplace skills
  that compete with yours), `leaderboard`, `results`, and installing free
  skills.
- With `pruf login` (device code, or `PRUF_API_KEY`): `publish` lints first,
  refuses files that look like secrets (`--dry-run` lists what goes up),
  publishes new versions from `--skill-version` or the SKILL.md `version`,
  and changes a listing's visibility, price, vertical or category;
  `ci --cloud` reports exactly like a local run, with measured trigger rates
  when the server runs agents; `submit` asks AgentSkillsPro to list a repo's
  skills; `logout` revokes the key `login` created.
- `install`/`update` verify checksums, limit bundle size and contents, update
  each skill where it was installed, and won't overwrite a skill pruf didn't
  install (or one you edited) without `--force`.
- Saved credentials are only sent to the server they were created for, and
  plain HTTP is refused except to localhost.

### Install
- `cargo install pruf`, `cargo binstall pruf`, `npx @agentskillspro/pruf`,
  `brew install agentskillspro/tap/pruf`, `scoop install agentskillspro/pruf`,
  `winget install AgentSkillsPro.pruf`, `pruf-bin` on the AUR, `install.sh`,
  and static binaries for Linux (x86_64, arm64), macOS (Intel, Apple
  Silicon) and Windows on the release page.

[Unreleased]: https://github.com/agentskillspro/pruf/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/agentskillspro/pruf/releases/tag/v0.1.0
