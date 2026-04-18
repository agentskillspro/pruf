# Architecture

This page describes pruf's internal architecture: crate layout, data flow, key types, and extension points.

## High-level architecture

```
                          User
                           |
                    +------+------+
                    |             |
                pruf CLI      pruf MCP
              (pruf-cli)    (pruf-mcp)
                    |             |
                    +------+------+
                           |
                      pruf-core
                  (parse, lint, trace,
                   score, rewrite)
                           |
              +------------+------------+
              |                         |
         pruf-harness              pruf-corpus
    (Claude Code, Codex,       (test corpus
     Cursor, Aider,             generation)
     Opencode, Droid)
```

Two entry points -- the CLI binary and the MCP server -- both call into `pruf-core` for all validation logic. `pruf-core` uses `pruf-harness` to execute skills on specific agents and `pruf-corpus` to generate test prompts for benchmarking.

## Crate breakdown

The project is a Cargo workspace with five crates:

### pruf-core

**Path:** `crates/pruf-core/`

The core library with zero internal dependencies. Contains all validation logic:

| Module | Purpose |
|--------|---------|
| `parser` | Parse SKILL.md files (YAML frontmatter + markdown body) into `Skill` structs |
| `lint` | Static analysis rules with configurable severity (errors and warnings) |
| `token` | Token counting using tiktoken-rs |
| `trace` | Execution tracing and decision tree construction |
| `scoring` | Semantic overlap scoring using TF-IDF similarity |
| `competition` | Skill arena for competitive benchmarking |
| `rewrite` | LLM-powered skill rewriting for auto-improvement |
| `types` | Core types: `Skill`, `TraceResult`, `DiagnoseResult`, `CompareResult`, etc. |
| `error` | Error types (`PrufError`) |

`pruf-core` can be used as a standalone library by other Rust projects. It depends on `serde`, `yaml-rust2`, `pulldown-cmark`, `tiktoken-rs`, `regex`, and other parsing/analysis crates.

### pruf-cli

**Path:** `crates/pruf-cli/`

The CLI binary. Depends on all other crates. Uses `clap` for argument parsing and `tokio` for async runtime.

| Module | Purpose |
|--------|---------|
| `main` | CLI entry point, command definitions (clap derive) |
| `commands/` | One module per command (check, trace, why_not, compare, bench, improve, ci, mcp, login, logout, publish, leaderboard, results, install, search, update) |
| `auth` | Credential storage and API authentication |

### pruf-mcp

**Path:** `crates/pruf-mcp/`

MCP server implementation. Communicates over stdio using JSON-RPC 2.0.

| Module | Purpose |
|--------|---------|
| `server` | JSON-RPC transport, request routing |
| `tools/audit` | `skill/audit` tool implementation |
| `tools/trace` | `skill/trace` tool implementation |
| `tools/diagnose` | `skill/diagnose` tool implementation |
| `tools/compare` | `skill/compare` tool implementation |

### pruf-harness

**Path:** `crates/pruf-harness/`

Agent harness adapters. Each adapter knows how to execute a skill on a specific AI coding agent.

| Module | Purpose |
|--------|---------|
| `traits` | The `Harness` trait and `ExecutionResult` type |
| `config` | `HarnessConfig` for adapter configuration |
| `adapters/claude_code` | Claude Code adapter |
| `adapters/codex` | Codex CLI adapter |
| `adapters/cursor` | Cursor adapter |
| `adapters/aider` | Aider adapter |
| `adapters/opencode` | Opencode adapter |
| `adapters/droid` | Droid adapter |
| `error` | Harness-specific errors |

### pruf-corpus

**Path:** `crates/pruf-corpus/`

Test corpus generation for benchmarking. Generates diverse prompts using LLM-based generation via Ollama Cloud.

Features:

- LLM-powered prompt generation from skill descriptions
- Corpus serialization to JSONL format on disk
- Diversity scoring to ensure prompt variety

## Data flow

### Check (lint) flow

```
SKILL.md file
    |
    v
parser::parse_skill()
    |  Extracts frontmatter (YAML) and markdown body
    |  Counts tokens via tiktoken-rs
    v
Skill struct
    |
    v
lint::lint_skill(skill, config)
    |  Runs configurable lint rules
    |  Checks: token count, description, triggers, author, content issues
    v
LintResult { valid, errors, warnings, token_count, quality_score }
```

### Trace flow

```
SKILL.md + prompt + harness
    |
    v
parser::parse_skill()
    |
    v
Skill struct
    |
    v
harness.execute_with_trace(skill, prompt)
    |  Step 1: Trigger matching (keywords + semantic)
    |  Step 2: Context injection
    |  Step 3: Token budget check
    |  Step 4: Execution
    v
TraceResult { triggered, trigger_reason, tokens_consumed, output, decision_trace, latency_ms }
```

### Why-not (diagnose) flow

```
SKILL.md + prompt
    |
    v
parser::parse_skill()
    |
    v
scoring::semantic_overlap(skill, prompt)
    |  Computes TF-IDF similarity score
    v
DiagnoseResult { failure_mode, explanation, semantic_overlap_score, competing_skills, suggested_rewrite }
```

### Compare flow

```
SKILL v1 + SKILL v2 + test prompts
    |
    v
Parse both skills
    |
    v
For each prompt:
    harness.execute_skill(v1, prompt)
    harness.execute_skill(v2, prompt)
    |
    v
Aggregate results
    |
    v
CompareResult { v1_results, v2_results, comparison: CompareMetrics, recommendation, reasoning }
```

## Key types

### Skill

The parsed representation of a SKILL.md file:

```rust
pub struct Skill {
    pub name: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub version: Option<String>,
    pub content: String,           // Full markdown body
    pub metadata: SkillMetadata,   // Parsed frontmatter
    pub token_count: usize,        // Token count of markdown body
}
```

### SkillMetadata

Structured metadata from the YAML frontmatter:

```rust
pub struct SkillMetadata {
    pub triggers: Vec<String>,
    pub tools: Vec<String>,
    pub env_vars: Vec<String>,
    pub dependencies: Vec<String>,
    pub tags: Vec<String>,
    pub custom: HashMap<String, serde_json::Value>,
}
```

### TraceResult

The result of tracing a skill execution:

```rust
pub struct TraceResult {
    pub triggered: bool,
    pub trigger_reason: Option<String>,
    pub context_injected: Vec<String>,
    pub tokens_consumed: usize,
    pub output: String,
    pub downstream_skills: Vec<String>,
    pub latency_ms: u64,
    pub decision_trace: Vec<DecisionNode>,
}
```

### DecisionNode

A single step in the execution trace:

```rust
pub struct DecisionNode {
    pub step: String,
    pub outcome: DecisionOutcome,  // Pass, Fail, or Skip
    pub reason: String,
    pub metadata: HashMap<String, serde_json::Value>,
}
```

### LintResult

The result of static analysis:

```rust
pub struct LintResult {
    pub valid: bool,
    pub errors: Vec<LintError>,
    pub warnings: Vec<LintWarning>,
    pub token_count: usize,
    pub quality_score: u8,
}
```

### Harness trait

The interface all agent adapters implement:

```rust
#[async_trait]
pub trait Harness {
    fn harness_type(&self) -> HarnessType;
    async fn is_available(&self) -> bool;
    async fn version(&self) -> Result<String>;
    async fn execute_skill(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult>;
    async fn execute_with_trace(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult>;
    async fn list_models(&self) -> Result<Vec<String>>;
}
```

## Extension points

### Adding lint rules

Add new checks to `lint::lint_skill()` in `crates/pruf-core/src/lint.rs`. Each rule produces either a `LintError` (with an E-code) or a `LintWarning` (with a W-code). Update `calculate_quality_score()` if the rule should affect scoring.

### Adding a harness

Implement the `Harness` trait. See [Harnesses - Adding a new harness adapter](harnesses.md#adding-a-new-harness-adapter-contributors) for step-by-step instructions.

### Adding an MCP tool

1. Create a new module in `crates/pruf-mcp/src/tools/`
2. Implement a `handle` function that takes `serde_json::Value` arguments
3. Register the tool in `server.rs` in both `handle_tools_list` and `handle_tools_call`

### Adding a CLI command

1. Add a new variant to the `Commands` enum in `crates/pruf-cli/src/main.rs`
2. Create a new module in `crates/pruf-cli/src/commands/`
3. Wire up the command in the `match` block in `main()`

## Build system

The project uses a standard Cargo workspace. The root `Cargo.toml` defines shared dependencies and workspace members.

### Key dependencies

| Crate | Version | Purpose |
|-------|---------|---------|
| tokio | 1.40 | Async runtime |
| clap | 4.5 | CLI argument parsing (derive macros) |
| serde | 1.0 | Serialization/deserialization |
| yaml-rust2 | 0.9 | YAML parsing for frontmatter |
| pulldown-cmark | 0.12 | Markdown parsing |
| tiktoken-rs | 0.6 | Token counting |
| reqwest | 0.12 | HTTP client (for cloud features) |
| async-trait | 0.1 | Async trait support |
| regex | 1.11 | Pattern matching |
| thiserror | 2.0 | Error type derivation |

### Building

```bash
# Build all crates
cargo build --workspace

# Build in release mode
cargo build --workspace --release

# Build a specific crate
cargo build -p pruf-core
```

### Testing

```bash
# Run all tests
cargo test --workspace

# Run tests for a specific crate
cargo test -p pruf-core

# Run a specific test
cargo test -p pruf-core test_parse_skill_with_frontmatter
```

### Linting and formatting

```bash
cargo clippy --workspace -- -D warnings
cargo fmt --all -- --check
```
