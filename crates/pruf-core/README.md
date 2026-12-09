# pruf-core

**Tell developers whether their Claude Agent Skill will load and fire, from your own tool.**

The engine behind [pruf](https://github.com/agentskillspro/pruf), the playground and the
AgentSkillsPro API, so every surface gives the same answer:

```rust
let skill = pruf_core::parse_skill(&std::fs::read_to_string("SKILL.md")?)?;

// Will Claude load it, and how well does the description work?
let lint = pruf_core::lint_skill(&skill, &pruf_core::LintConfig::default());
println!("valid: {}, quality: {}/100", lint.valid, lint.quality_score);

// Will it fire for this prompt? If not, why, and what description would?
let d = pruf_core::why_not(&skill, "review my pull request", &[]);
println!("{:?}: {}", d.failure_mode, d.explanation);
```

- Lint rules from the Agent Skills spec (E001–E007, W001–W009).
- `why_not` and `find_conflicts`: the prompt-matching checks `pruf why-not` and `pruf doctor` use.
- No network, no async runtime; compiles to WebAssembly.

Just want the command? `npx @agentskillspro/pruf` or `cargo install pruf`.
Docs: <https://pruf.agentskillspro.com/docs/> · MIT
