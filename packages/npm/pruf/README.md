# @claudeskillspro/pruf

**Find out why your Claude skill doesn't fire, and fix it.**

```sh
npx @claudeskillspro/pruf
```

Running it in a project checks every skill Claude Code would load
(`.claude/skills/` and `~/.claude/skills/`). It reports skills that won't
load, descriptions Claude can't match, and skills that compete for the same
prompts, then tells you what to run next. It works offline, with no account.

```sh
npx @claudeskillspro/pruf why-not .claude/skills/my-skill "the prompt that should use it"
npx @claudeskillspro/pruf ci . --format github      # in GitHub Actions
claude mcp add pruf -- npx -y @claudeskillspro/pruf mcp
```

This package installs a prebuilt native binary for your platform: Linux
(x64, arm64), macOS (x64, arm64) or Windows (x64). You can also install with
`cargo install pruf` or from the
[releases page](https://github.com/claudeskillspro/pruf/releases).

Docs: <https://pruf.claudeskillspro.com/docs/> · Source: <https://github.com/claudeskillspro/pruf> · MIT
