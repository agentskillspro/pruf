# AGENTS.md

Guidance for coding agents (and people) working in this repository. See also
[CONTRIBUTING.md](CONTRIBUTING.md).

## What this is

pruf lints Agent Skills (`SKILL.md`), explains why a skill does not fire for a
prompt, gates CI, and traces real agent runs. It is a Rust workspace (edition
2024, Rust 1.88+) with an npm wrapper and a GitHub Action.

## Commands (what CI runs)

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked          # unit, CLI, snapshot, MCP and fake-agent tests
cargo check --workspace --locked         # MSRV job uses Rust 1.88
wasm-pack build crates/pruf-wasm --release --target web   # only if you touch pruf-wasm
```

If you change CLI output, review snapshots with `cargo insta review` and
commit the updated files in `crates/pruf-cli/tests/snapshots/`.

Tests need no network and no real agent: agent-driven commands run against
the fake `claude` in `crates/pruf-cli/tests/fake-agent/`.
`crates/pruf-cli/tests/live_api.rs` is `#[ignore]`d and talks to a real API;
do not enable it in CI.

## Layout

- `crates/pruf-cli`: the `pruf` binary (`src/commands/*.rs`, one file per command).
- `crates/pruf-core`: parsing (`parser.rs`), lint rules (`lint.rs`, codes
  E001-E007 and W001-W010), diagnosis, scoring, rewrite.
- `crates/pruf-harness`: agent adapters (`src/adapters/`); Claude Code is the
  reference, the others are experimental.
- `crates/pruf-mcp`: the MCP server (`skill_audit`, `skill_diagnose`,
  `skill_trace`, `skill_compare`).
- `crates/pruf-wasm`: the browser playground. `crates/pruf-corpus`: internal
  prompt generator, not published.
- `packages/npm/`: npm wrapper and publish/smoke scripts. `packaging/`:
  Homebrew, Scoop, winget and AUR manifest rendering. `action.yml`: the Action.
- `skills/pruf/SKILL.md`: the skill `pruf init` installs.

## Conventions

- Every command takes `--json`; findings carry a concrete `fix`.
- Exit codes: `0` ok, `1` problems found, `2` error. Nothing prompts.
- Offline commands (`check`, `doctor`, `why-not`, `ci`) must never touch the
  network.
- New lint rule: follow "Adding a lint rule" in CONTRIBUTING.md (next free code,
  unit test in `lint.rs`, CHANGELOG line).
- Add a line under Unreleased in `CHANGELOG.md` for user-visible changes.

## Do not touch

- Versions (`Cargo.toml` workspace version, `action.yml` default) and
  `.github/workflows/release.yml`, unless the issue is about releasing.
- `.github/assets/` images and committed snapshots, except through
  `cargo insta review` for an intended output change.
- Report security problems privately: see [SECURITY.md](SECURITY.md).

## Picking work

Issues labelled [`agent-ready`](https://github.com/agentskillspro/pruf/issues?q=is%3Aissue+is%3Aopen+label%3Aagent-ready)
name the files involved and say when the work is done. The roadmap is the
[AgentSkillsPro board](https://github.com/orgs/agentskillspro/projects/1).
Comment on an issue before starting, and link it from your PR.
