# pruf-core

Parse, lint, score and diagnose `SKILL.md` files: frontmatter parsing, the E001–E004 / W001–W006 lint rules, quality scoring, token counting and trigger-overlap diagnosis. It needs no network access and has no async runtime.

This crate is part of [pruf](https://github.com/claudeskillspro/pruf). It finds out why a Claude Agent Skill doesn't fire, and fixes it. Most people want the CLI:

```sh
cargo install pruf        # or: npx @claudeskillspro/pruf
```

Docs: <https://pruf.claudeskillspro.com/docs/>. License: MIT.
