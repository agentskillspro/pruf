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

A pushed `vX.Y.Z` tag publishes everywhere: the GitHub Release (binaries,
sha256 files, `install.sh`, LICENSE), crates.io, npm, ghcr.io, the Homebrew
tap, the Scoop bucket, winget (a pull request to microsoft/winget-pkgs) and
the AUR (`pruf-bin`). A pre-release tag (`v0.2.0-rc.1`) makes a GitHub
pre-release and container image only. Re-running a release is safe.

1. Bump `version` in the root `Cargo.toml` and `inputs.version.default` in
   `action.yml` to the same version (release preflight fails if they differ).
2. Move the Unreleased notes under a new `## [X.Y.Z] - YYYY-MM-DD` heading
   in `CHANGELOG.md`; that section becomes the GitHub Release notes, followed
   by GitHub's generated list of pull requests and contributors. Without that
   section the release preflight fails and nothing is published.
3. Dry run: run the **Release** workflow by hand (Actions, Release, Run
   workflow, on `main`). It builds and smoke-tests every binary and npm
   package and renders and validates every package manifest (download the
   `package-manifests` artifact to read them), and publishes nothing. If you
   changed `packaging/`, also run `packaging/test-local.sh`, which installs
   the Homebrew formula and AUR package in containers.
4. Merge, then tag `vX.Y.Z` on `main` and push the tag.
5. Publish the release on the GitHub Marketplace. GitHub only offers this in
   the web UI: open the release on github.com, choose **Edit**, tick
   **Publish this Action to the GitHub Marketplace**, and on the first
   release pick the categories (primary: Continuous integration, secondary:
   Code quality). The listing is "pruf skill check"
   (github.com/marketplace/actions/pruf-skill-check).

### One-time setup

Repository secrets (Settings, Secrets and variables, Actions). A channel
whose secret is missing is skipped with a warning; the rest still publish.

| Secret | For | How to get it |
|---|---|---|
| `CARGO_REGISTRY_TOKEN` | crates.io | crates.io, Account Settings, API Tokens: scopes `publish-new` and `publish-update` (restrict to `pruf*` crates after the first release). |
| `NPM_TOKEN` | npm | Create the free `agentskillspro` organization on npmjs.com first. Then an automation (or granular, read-write on `@agentskillspro`) access token. |
| `PACKAGE_REPOS_TOKEN` | Homebrew tap, Scoop bucket | A fine-grained personal access token (owner: agentskillspro) with Contents: read and write on `agentskillspro/homebrew-tap` and `agentskillspro/scoop-bucket`. |
| `WINGET_TOKEN` | winget | A classic personal access token with `public_repo`, from the account that will fork microsoft/winget-pkgs and open the pull requests. Microsoft reviews each one; the first takes longest. |
| `AUR_SSH_PRIVATE_KEY` | AUR | An AUR account (aur.archlinux.org) with this key's public half added; the first push creates `pruf-bin`. |

After the first release:

- Make the `ghcr.io/agentskillspro/pruf` package public (Organization,
  Packages, pruf, Package settings) if GitHub created it private.
- Restore the README badges (see the comment at the top of `CHANGELOG.md`).
- An organization owner with two-factor authentication accepts the GitHub
  Marketplace Developer Agreement, which GitHub shows the first time you tick
  the Marketplace box.

## Finding something to work on

Open work is on the [AgentSkillsPro roadmap board](https://github.com/orgs/agentskillspro/projects/1).
Issues labelled `good first issue` are small and self-contained, `help wanted`
marks work maintainers would welcome, and `agent-ready` issues name the files
involved and say when the work is done. Comment on an issue before you start so
nobody duplicates it.

New to the project? See the [call for contributors](https://github.com/agentskillspro/.github/discussions/3)
and the [Open Source Mentorship Programme](https://github.com/agentskillspro/.github/discussions/2).
Every PR gets a maintainer review, and contributors are credited in the release
notes.

## Security

Never report a security problem in a public issue, pull request or discussion. Open this repository's **Security** tab and choose **Report a vulnerability** ([direct link](https://github.com/agentskillspro/pruf/security/advisories/new)). Only the maintainers can see the report. See [SECURITY.md](SECURITY.md) for scope.
