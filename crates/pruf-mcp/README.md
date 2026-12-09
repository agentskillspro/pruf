# pruf-mcp

**Let Claude check its own skills while you work.**

An MCP server (stdio) that gives Claude four tools: audit a skill, explain why it didn't fire for a
prompt and suggest a better description, trace it through Claude Code, and compare two versions.

```sh
claude mcp add pruf -- npx -y @agentskillspro/pruf mcp
```

Ships inside the `pruf` CLI (`pruf mcp`); this crate is the server library and a standalone
`pruf-mcp` binary.

Docs: <https://pruf.agentskillspro.com/docs/mcp-server/> · MIT
