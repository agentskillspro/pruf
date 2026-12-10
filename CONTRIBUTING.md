# Contributing

Thanks for helping make skills fire more reliably.

## Setup

```sh
git clone https://github.com/agentskillspro/pruf
cd pruf
cargo test --workspace
```

Rust 1.88 or newer. No other tools are needed for the test suite: agent-driven
commands are tested against a fake `claude` in `crates/pruf-cli/tests/fake-agent/`.

## Before opening a pull request

```sh
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

If you change CLI output, review and accept the snapshots with
[`cargo insta review`](https://insta.rs/docs/cli/).

## Adding a lint rule

1. Add the check in `crates/pruf-core/src/lint.rs` with the next free code
   (errors stop a skill loading or firing; warnings are advice).
2. Add a unit test next to the others in that file.
3. Document it in the micro site's `src/data/lint-codes.json`
   ([pruf-agentskillspro-com](https://github.com/agentskillspro/pruf-agentskillspro-com)).
4. Add a line to `CHANGELOG.md` under Unreleased.

## Releasing

1. Bump `version` in the root `Cargo.toml` and `inputs.version.default` in
   `action.yml` to the same version (release preflight fails if they differ).
2. Move the Unreleased notes under the new version in `CHANGELOG.md`, merge,
   then tag `vX.Y.Z`. The release workflow builds binaries, publishes to
   crates.io and npm, creates the GitHub Release, and moves the `vX` tag once
   the published packages pass their smoke tests.
3. Publish the release on the GitHub Marketplace. GitHub only offers this in
   the web UI: open the release on github.com, choose **Edit**, tick
   **Publish this Action to the GitHub Marketplace**, and on the first
   release pick the categories (primary: Continuous integration, secondary:
   Code quality). The listing is "pruf Agent Skills check"
   (github.com/marketplace/actions/pruf-agent-skills-check). Each release is
   published this way.

   The first time, an organization owner with two-factor authentication must
   accept the GitHub Marketplace Developer Agreement, which GitHub shows when
   you tick the box.
