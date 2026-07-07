# @claudeskillspro/pruf

Does your Claude skill actually fire? Lint, trace, and diagnose `SKILL.md` — offline, no account.

```bash
npx @claudeskillspro/pruf check ./skills/review/SKILL.md
npx @claudeskillspro/pruf why-not ./skills/commit/SKILL.md "save my changes"
```

This package downloads the prebuilt `pruf` binary for your platform (via per-platform
`optionalDependencies`) and runs it. Alternatively install from source: `cargo install pruf-cli`.

Docs: https://pruf.claudeskillspro.com · Source: https://github.com/claudeskillspro/pruf · MIT.
