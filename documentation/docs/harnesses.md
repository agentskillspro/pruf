# Harnesses

A harness is pruf's adapter for a specific AI coding agent. Each harness knows how to execute a skill on its target agent and capture the results.

## What is a harness?

Different AI coding agents (Claude Code, Cursor, Codex, etc.) process SKILL.md files differently. They have different context window sizes, different tool-calling conventions, and different ways of deciding which skill to activate. A harness abstracts these differences so pruf can test skills uniformly across agents.

When you run `pruf trace`, pruf uses the selected harness to simulate how the target agent would process your skill. The harness handles:

- Parsing and loading the skill in the agent's expected format
- Simulating trigger matching as the agent would perform it
- Measuring token consumption with the agent's tokenizer
- Executing the skill and capturing output

## Supported harnesses

| Harness | Agent | CLI value | Notes |
|---------|-------|-----------|-------|
| Claude Code | Anthropic's official CLI agent | `claude`, `claude-code`, `claudecode` | Default harness |
| Codex | OpenAI's Codex CLI | `codex`, `codex-cli` | |
| Cursor | Cursor AI IDE | `cursor` | |
| Aider | Git-focused AI pair programmer | `aider` | |
| Opencode | Multi-model open source agent | `opencode` | |
| Droid | Android/mobile focused agent | `droid` | |

## Selecting a harness

Use the `--agent` flag (or `--harness` for `pruf bench` and `pruf ci`):

```bash
# Trace on Claude Code (default)
pruf trace ./SKILL.md "review this PR"

# Trace on Codex
pruf trace --agent codex ./SKILL.md "review this PR"

# Trace on Cursor
pruf trace --agent cursor ./SKILL.md "review this PR"

# Bench with a specific harness
pruf bench --harness aider ./SKILL.md

# CI with a harness for smoke testing
pruf ci --harness opencode ./skills/
```

## How each harness processes SKILL.md

### Claude Code

Claude Code reads SKILL.md files from a `skills/` directory or from `~/.claude/skills/`. It processes:

- **Frontmatter:** Extracts triggers, tools, and metadata
- **Trigger matching:** Uses the skill name, triggers list, and description for semantic matching
- **Context injection:** Injects the full SKILL.md content into the system prompt when triggered
- **Tool access:** Grants access to the tools listed in the frontmatter

Claude Code is the default harness and the most thoroughly tested.

### Cursor

Cursor reads skill files from its rules configuration. Key differences from Claude Code:

- **Rules-based activation:** Skills are treated as rules that are conditionally applied
- **Project-scoped:** Skills are scoped to the current project
- **Context handling:** May truncate long skills to fit its context window
- **Tool access:** Tool access is managed through Cursor's own tool system

### Codex

OpenAI's Codex CLI processes skills with its own conventions:

- **System prompt injection:** Skills are injected as part of the system prompt
- **Trigger matching:** Uses function-calling style matching
- **Model dependency:** Behavior varies significantly across model versions
- **Token counting:** Uses OpenAI's tokenizer (tiktoken), which differs from Anthropic's

### Aider

Aider is git-focused and handles skills differently:

- **Repository context:** Aider includes repository structure in its context
- **Edit format:** Skills that produce code changes use Aider's edit format
- **Chat mode:** Skills may behave differently in Aider's chat vs edit modes
- **Model flexibility:** Aider supports many model providers, affecting skill behavior

### Opencode

Opencode is a multi-model open source agent:

- **Provider agnostic:** Can use various model providers
- **Plugin system:** Skills may interact with Opencode's plugin system
- **Context management:** Has its own context window management strategy

### Droid

Droid is focused on Android and mobile development:

- **Domain specific:** Best suited for Android/mobile skills
- **Project detection:** Automatically detects Android project structure
- **Build integration:** Can interact with Gradle and Android build tools

## Harness-specific quirks

### Token counting differences

Different agents use different tokenizers. A skill that is 1,200 tokens on Claude Code might be 1,350 tokens on Codex. Pruf's harness-specific token counting accounts for this, but be aware that the same skill can have different token counts across harnesses.

### Trigger sensitivity

Some harnesses are more sensitive to trigger keywords than others:

- **Claude Code** -- Balanced trigger matching, good semantic understanding
- **Cursor** -- Rules-based, more sensitive to exact keyword matches
- **Codex** -- Function-calling style, requires more explicit trigger patterns
- **Aider** -- Git-context aware, may trigger differently based on repo state

### Context window sizes

Harnesses have different context window budgets for skills:

- A skill that fits comfortably on one harness may be truncated on another
- Use `pruf bench --models` to test across different context window sizes
- Keep skills under 2,000 tokens for maximum cross-harness compatibility

## Adding a new harness adapter (contributors)

To add support for a new agent, implement the `Harness` trait in the `pruf-harness` crate.

### The Harness trait

```rust
#[async_trait]
pub trait Harness {
    /// Get the harness type
    fn harness_type(&self) -> HarnessType;

    /// Check if the harness is available (binary exists, etc.)
    async fn is_available(&self) -> bool;

    /// Get the version of the harness
    async fn version(&self) -> Result<String>;

    /// Execute a skill with the given prompt
    async fn execute_skill(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult>;

    /// Execute a skill with tracing enabled
    async fn execute_with_trace(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult>;

    /// List available models (if harness supports multiple models)
    async fn list_models(&self) -> Result<Vec<String>>;
}
```

### Steps to add a harness

1. Add a new variant to `HarnessType` in `crates/pruf-harness/src/lib.rs`
2. Update `Display` and `FromStr` implementations for `HarnessType`
3. Create a new adapter module at `crates/pruf-harness/src/adapters/your_agent.rs`
4. Implement the `Harness` trait for your adapter
5. Re-export the adapter from `crates/pruf-harness/src/lib.rs`
6. Update the `create_harness` factory function
7. Add the new harness to the CLI's agent enum validation (in `crates/pruf-cli/`)
8. Write tests in `crates/pruf-harness/tests/`

### Adapter structure

Each adapter takes a `HarnessConfig` and implements the trait methods:

```rust
pub struct MyAgentHarness {
    config: HarnessConfig,
}

impl MyAgentHarness {
    pub fn new(config: HarnessConfig) -> Self {
        Self { config }
    }
}

#[async_trait]
impl Harness for MyAgentHarness {
    fn harness_type(&self) -> HarnessType {
        HarnessType::MyAgent
    }

    async fn is_available(&self) -> bool {
        // Check if the agent binary is installed
        which::which("my-agent").is_ok()
    }

    async fn execute_skill(&self, skill: &Skill, prompt: &str) -> Result<ExecutionResult> {
        // Implement skill execution for your agent
        todo!()
    }

    // ... other trait methods
}
```
