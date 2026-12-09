# Security

Please report vulnerabilities privately through GitHub's
[private vulnerability reporting](https://github.com/claudeskillspro/pruf/security/advisories/new).
Don't open a public issue.

## What pruf touches

- `doctor`, `check`, `lint`, `why-not` and `ci` read local files only and make
  no network requests.
- `trace`, `bench`, `compare`, `improve` and `ci --harness` run an agent CLI
  you have installed (for example `claude`). With Claude Code, pruf enables
  only the Skill tool, in a temporary directory.
- Cloud commands talk to `https://api.claudeskillspro.com` (override with
  `PRUF_API_URL`). Credentials are stored in `~/.pruf/credentials.json` with
  owner-only permissions.
