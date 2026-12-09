# pruf-harness

**Find out whether Claude Code actually picks your skill, not just whether it looks right.**

Runs a skill through a real agent and reports whether the agent invoked it. For Claude Code it
installs the skill (and any rival skills) in a scratch project, runs `claude -p` with only the
Skill tool enabled, and reads Claude Code's event stream: was the skill loaded, and which skill did
Claude choose? Other agents (Cursor, Codex, OpenCode, Aider, Droid) are experimental: their
adapters can see that the agent answered, not whether it used the skill.

This is what `pruf trace`, `pruf bench` and `pruf ci --harness` use. Most people want the CLI:
`npx @agentskillspro/pruf` or `cargo install pruf`.

Docs: <https://pruf.agentskillspro.com/docs/harnesses/> · MIT
