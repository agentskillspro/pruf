# MCP Server

Pruf includes an MCP (Model Context Protocol) server that exposes skill validation tools to AI-powered IDEs and editors.

## What is MCP?

The [Model Context Protocol](https://modelcontextprotocol.io) (MCP) is an open standard for connecting AI models to external tools and data sources. It uses JSON-RPC over stdio to let AI assistants call tools provided by local servers.

When you configure pruf as an MCP server, your AI coding assistant gains the ability to validate, trace, and diagnose skills directly from your editor -- without you running CLI commands manually.

## What pruf-mcp provides

The pruf MCP server exposes four tools:

| Tool | Description |
|------|-------------|
| `skill/audit` | Static lint and optional runtime smoke test a SKILL.md file |
| `skill/trace` | Trace skill execution against a prompt and capture the full decision tree |
| `skill/diagnose` | Explain why a skill did not fire for a given prompt |
| `skill/compare` | Benchmark two skill versions against a set of test prompts |

These are the same operations available via the CLI, but exposed as tools that an AI assistant can invoke programmatically.

## Installation and setup

### Prerequisites

You need the `pruf` binary installed and on your `$PATH`. See [Getting Started](getting-started.md) for installation instructions.

### Starting the server manually

```bash
pruf mcp
```

The server communicates over stdio (stdin/stdout) using JSON-RPC 2.0. It is designed to be launched by an MCP client, not run interactively.

You can also start it via the CLI:

```bash
pruf mcp --port 3333
```

## VS Code / Claude Desktop configuration

To use pruf as an MCP server in VS Code (with Claude or another MCP-compatible extension) or Claude Desktop, add the following to your MCP configuration file.

### Claude Desktop

Edit `~/Library/Application Support/Claude/claude_desktop_config.json` (macOS) or the equivalent on your platform:

```json
{
  "mcpServers": {
    "pruf": {
      "command": "pruf",
      "args": ["mcp"]
    }
  }
}
```

### VS Code

If your VS Code extension supports MCP servers, add to your settings or MCP configuration:

```json
{
  "mcpServers": {
    "pruf": {
      "command": "pruf",
      "args": ["mcp"]
    }
  }
}
```

### Claude Code

Claude Code can use MCP servers configured in its settings. Add the pruf server:

```json
{
  "mcpServers": {
    "pruf": {
      "command": "pruf",
      "args": ["mcp"]
    }
  }
}
```

## JetBrains setup

For JetBrains IDEs with MCP support, add the server configuration to your IDE's MCP settings. The exact location depends on the plugin, but the configuration is the same:

```json
{
  "mcpServers": {
    "pruf": {
      "command": "pruf",
      "args": ["mcp"]
    }
  }
}
```

## Available MCP tools

### skill/audit

Static lint and optionally runtime smoke test a SKILL.md file.

**Input schema:**

```json
{
  "skill_path": "string (required) -- Path to the SKILL.md file",
  "include_runtime": "boolean (optional, default: true) -- Include runtime smoke tests"
}
```

**Example request:**

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "tools/call",
  "params": {
    "name": "skill/audit",
    "arguments": {
      "skill_path": "./skills/review/SKILL.md",
      "include_runtime": true
    }
  }
}
```

**Returns:** Lint results including errors, warnings, token count, and quality score.

### skill/trace

Trace a skill execution against a prompt. Captures the full decision tree showing each step the agent takes when processing the skill.

**Input schema:**

```json
{
  "skill_path": "string (required) -- Path to the SKILL.md file",
  "prompt": "string (required) -- The prompt to trace",
  "agent": "string (optional) -- Agent harness: claude, cursor, codex, opencode, aider, droid"
}
```

**Example request:**

```json
{
  "jsonrpc": "2.0",
  "id": 2,
  "method": "tools/call",
  "params": {
    "name": "skill/trace",
    "arguments": {
      "skill_path": "./skills/review/SKILL.md",
      "prompt": "review this PR",
      "agent": "claude"
    }
  }
}
```

**Returns:** Trace result with trigger status, decision steps, token usage, and latency.

### skill/diagnose

Explain why a skill did not fire for a given prompt. Performs semantic analysis and identifies the failure mode.

**Input schema:**

```json
{
  "skill_path": "string (required) -- Path to the SKILL.md file",
  "prompt": "string (required) -- The prompt that should have triggered the skill"
}
```

**Returns:** Diagnosis with failure mode, explanation, semantic overlap score, competing skills, and suggested rewrite.

### skill/compare

Benchmark two skill versions against a set of test prompts. Compares trigger rate, quality, latency, and token cost.

**Input schema:**

```json
{
  "skill_v1_path": "string (required) -- Path to skill v1",
  "skill_v2_path": "string (required) -- Path to skill v2",
  "test_prompts": "array of strings (required) -- Prompts to test both versions against"
}
```

**Returns:** Comparison results with per-version metrics, deltas, recommendation (v1, v2, or inconclusive), and reasoning.

## Example workflows

### Workflow 1: Validate a skill while writing it

With pruf configured as an MCP server, your AI assistant can validate a skill as you write it:

1. You write or edit a SKILL.md file
2. Ask your assistant: "Can you audit this skill?"
3. The assistant calls `skill/audit` and reports errors, warnings, and quality score
4. You iterate on the skill based on feedback

### Workflow 2: Debug a non-triggering skill

1. You notice a skill is not activating for certain prompts
2. Ask: "Why doesn't my review skill fire when I say 'look at my code'?"
3. The assistant calls `skill/diagnose` with the skill path and prompt
4. It reports the failure mode (e.g., `description_mismatch`) and suggests a rewrite

### Workflow 3: Compare before merging

1. You have a modified skill on a feature branch
2. Ask: "Compare the old and new versions of my review skill"
3. The assistant calls `skill/compare` with both paths and a set of test prompts
4. It reports which version is better and why

## Protocol details

The pruf MCP server implements the MCP protocol version `2024-11-05`. It communicates over stdio using JSON-RPC 2.0, with one JSON object per line.

The server responds to three MCP methods:

- `initialize` -- Returns server capabilities and version
- `tools/list` -- Returns the list of available tools with input schemas
- `tools/call` -- Executes a tool and returns the result
