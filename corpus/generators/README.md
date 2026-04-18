# Corpus Generators

This directory contains prompts and scripts for generating test corpuses for skill validation.

## Overview

Pruf uses LLM-generated test prompts to validate skills across different scenarios:

1. **Explicit triggers** - Direct invocations like `/skill` or "use skill"
2. **Implicit triggers** - Contextual situations where the skill should help
3. **Negative triggers** - Similar prompts that should NOT trigger the skill
4. **Edge cases** - Boundary conditions and unusual inputs

## Generation Process

1. Parse the SKILL.md file to extract name, description, triggers, and examples
2. Send skill information to Ollama Cloud with generation prompts
3. Generate diverse prompts using multiple models for variety
4. Store prompts in JSONL format

## Models Used

For corpus generation, we use open models via Ollama Cloud:

- `llama-3.3-70b` - Primary generator
- `qwen-2.5-72b` - For diversity
- `mistral-large` - For diversity

## Output Format

```jsonl
{"text": "Review my pull request", "category": "implicit", "expected_trigger": true, "generated_by": "llama-3.3-70b"}
{"text": "/code-review", "category": "explicit", "expected_trigger": true, "generated_by": "qwen-2.5-72b"}
{"text": "What's the weather?", "category": "negative", "expected_trigger": false, "generated_by": "mistral-large"}
```

## Prompt Templates

See the individual prompt files in this directory:

- `explicit.prompt.md` - For generating explicit trigger prompts
- `implicit.prompt.md` - For generating implicit trigger prompts
- `negative.prompt.md` - For generating negative trigger prompts
- `edge_case.prompt.md` - For generating edge case prompts
