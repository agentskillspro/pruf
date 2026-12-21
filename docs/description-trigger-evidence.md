# Which descriptions help an agent choose the right skill?

Methods note for [#18](https://github.com/agentskillspro/pruf/issues/18), step 2.

In the [published evaluation](https://www.agentskillspro.com/methodology/), the harness supplies the skill as system context. A judge compares the reply with a baseline reply to the same prompt. A skill can score `activated = true` even if an agent would never choose it from a list. An agent could also choose the skill and produce an answer indistinguishable from the baseline.

## What can we measure?

| Question | Evidence available or needed |
| --- | --- |
| How common are long descriptions, “Use when” clauses, trigger keywords, exclusions and tool or file names? | Measure each published description once. Specify length in characters and define how to match each pattern. |
| Do those features match the intended prompts? | Compare the description with the generated `trigger`. The case author saw the skill, so overlap may reflect how the prompt was written. |
| Do replies differ when the skill is supplied? | Compare judge-rated `activated` and `lift` across feature groups. Use `eval_score` for the separate task. These are associations with the whole skill. |
| Does the agent invoke the target on relevant requests? | Needs observed target invocations on independently labelled relevant prompts. |
| Does it stay off for similar requests outside its scope? | Needs the same observations on matched near-misses. The baseline gives the agent no opportunity to choose the skill. |
| Would changing a clause help? | Compare both rates for paired description variants. Change one feature at a time. Hold the skill body, prompts, model, settings and competing skills fixed. |

## Joining the published data

Pin the snapshots and join on `skill_id`. [skills-corpus](https://huggingface.co/datasets/agentskillspro/skills-corpus/blob/1ac0b7067fd4196dcf651cea85e9c2dcd281e48f/README.md) has `description` in the licence-filtered `text` subset and `pruf_quality` in `metadata`. Its `slug` can collide. [skill-eval-cases](https://huggingface.co/datasets/agentskillspro/skill-eval-cases/blob/793a7c8c4b8f29aabec6613da6be19b2464b9ed4/README.md) provides one generated positive prompt per included skill. Some [skill-eval-runs](https://huggingface.co/datasets/agentskillspro/skill-eval-runs/blob/9d78aa82fdcd48b51a4835911427ac988a0cec9a/README.md) scores have no public case.

Check for duplicate keys in the skill and case tables before attaching them to runs. Report unmatched skills and runs. Keep `v1` and `extended` separate, check case `sample` against the run configuration and compare within model and batch. Count distinct skills and prompts alongside runs.

## Measuring invocation

For a skill limited to **writing CSV exports**, an illustrative [bench prompt file](https://github.com/agentskillspro/pruf/blob/82069b66fc9c44b71209e0ce6944a87883832dcd/crates/pruf-cli/src/commands/bench.rs#L439-L454) pairs two requests that share the same vocabulary. The leading `!` marks the expected negative and is stripped before the prompt reaches the agent.

```text
Export the orders to orders.csv with a header row.
! Explain what the header row in orders.csv means. Leave the file unchanged.
```

Label prompts before seeing results. Keep explicit requests naming the skill separate. For each variant, sum [Claude Code bench counts](https://github.com/agentskillspro/pruf/blob/82069b66fc9c44b71209e0ce6944a87883832dcd/crates/pruf-cli/src/commands/bench.rs#L153-L223) separately for each prompt class.

- **Relevant trigger rate** = relevant runs with a successful target invocation / completed relevant runs.
- **Near-miss false-trigger rate** = near-miss runs with a successful target invocation / completed near-miss runs.

Count the target once per run, even if [another skill fired first](https://github.com/agentskillspro/pruf/blob/82069b66fc9c44b71209e0ce6944a87883832dcd/crates/pruf-cli/src/commands/bench.rs#L835-L843). Report execution errors separately. With zero completed runs, leave the rate undefined.

A [denied or failed call](https://github.com/agentskillspro/pruf/blob/82069b66fc9c44b71209e0ce6944a87883832dcd/crates/pruf-harness/src/adapters/claude_code.rs#L107-L184) in a completed run shows an attempt. It contributes no successful invocation. To study choice given availability, keep [startup listing and attempt evidence](https://github.com/agentskillspro/pruf/blob/82069b66fc9c44b71209e0ce6944a87883832dcd/crates/pruf-harness/src/adapters/claude_code.rs#L288-L345) for each run. Separate unavailable or unknown cases. The aggregate rate alone cannot distinguish an overlooked description from a blocked call.

A description that raises both rates creates a trade-off. Show both changes before proposing a lint rule.
