# Contributing

Thanks for helping make skills fire more reliably.

## Setup

```sh
git clone https://github.com/claudeskillspro/pruf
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
   ([pruf-claudeskillspro-com](https://github.com/claudeskillspro/pruf-claudeskillspro-com)).
4. Add a line to `CHANGELOG.md` under Unreleased.

## Releasing

Bump `version` in the root `Cargo.toml`, move the Unreleased notes under the
new version in `CHANGELOG.md`, merge, then tag `vX.Y.Z`. The release workflow
builds binaries and publishes to crates.io and npm.
