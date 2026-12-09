//! Trace command - trace skill execution through a harness

use anstream::println;
use anyhow::{Context, Result};
use pruf_core::DecisionOutcome;
use pruf_harness::{HarnessConfig, HarnessType};
use std::path::PathBuf;

pub async fn run(
    skill_path: PathBuf,
    prompt: String,
    agent: String,
    model: Option<String>,
    json: bool,
) -> Result<()> {
    let skill_path = crate::discover::skill_file(skill_path)?;
    // 1. Read and parse the SKILL.md file
    let content = std::fs::read_to_string(&skill_path)
        .with_context(|| format!("Failed to read skill file: {}", skill_path.display()))?;
    let skill = pruf_core::parse_skill(&content)
        .with_context(|| format!("Failed to parse skill: {}", skill_path.display()))?;

    // 2. Create the harness with optional model
    let harness_type: HarnessType = agent
        .parse()
        .with_context(|| format!("Unknown harness/agent: {}", agent))?;
    let mut config = HarnessConfig::default();
    if let Some(m) = model {
        config = config.model(m);
    }
    let harness = pruf_harness::create_harness(harness_type, config);
    crate::commands::warn_if_experimental(harness_type);

    // 3. Check harness availability
    if !harness.is_available().await {
        anyhow::bail!(
            "Harness '{}' is not available. Make sure the binary is installed and in your PATH.",
            harness_type
        );
    }

    // 4. Execute with trace
    let result = harness
        .execute_with_trace(&skill, &prompt)
        .await
        .with_context(|| "Skill execution failed")?;

    // 5. Format output
    if json {
        print_json(&result)?;
    } else if let Some(ref trace) = result.trace {
        print_trace(&skill.name, &prompt, trace);
    } else {
        print_basic_result(&skill.name, &prompt, &result);
    }

    Ok(())
}

fn print_json(result: &pruf_harness::ExecutionResult) -> Result<()> {
    // Build a serializable structure since ExecutionResult doesn't derive Serialize
    let json_value = if let Some(ref trace) = result.trace {
        serde_json::to_value(trace)?
    } else {
        serde_json::json!({
            "triggered": result.triggered,
            "tokens_used": result.tokens_used,
            "latency_ms": result.latency_ms,
            "output": result.output,
        })
    };
    println!("{}", serde_json::to_string_pretty(&json_value)?);
    Ok(())
}

fn print_trace(skill_name: &str, prompt: &str, trace: &pruf_core::TraceResult) {
    println!("\nTrace: {} + \"{}\"", skill_name, prompt);

    let nodes = &trace.decision_trace;
    let last_idx = nodes.len().saturating_sub(1);

    for (i, node) in nodes.iter().enumerate() {
        let is_last = i == last_idx;
        let connector = if is_last {
            "\u{2514}\u{2500}"
        } else {
            "\u{251C}\u{2500}"
        };

        let (status_label, color_code) = match node.outcome {
            DecisionOutcome::Pass => ("PASS", "\x1b[32m"),
            DecisionOutcome::Fail => ("FAIL", "\x1b[31m"),
            DecisionOutcome::Skip => ("SKIP", "\x1b[33m"),
        };

        println!(
            "{} {}[{}]\x1b[0m {}: {}",
            connector, color_code, status_label, node.step, node.reason
        );
    }

    println!();
    println!("Triggered: {}", if trace.triggered { "yes" } else { "no" });
    println!("Latency: {:.1}s", trace.latency_ms as f64 / 1000.0);
    println!("Tokens: {}", trace.tokens_consumed);

    if let Some(ref reason) = trace.trigger_reason {
        println!("Trigger reason: {}", reason);
    }

    if !trace.context_injected.is_empty() {
        println!("Run:");
        for ctx in &trace.context_injected {
            println!("  - {}", ctx);
        }
    }

    if !trace.downstream_skills.is_empty() {
        println!("Downstream skills:");
        for ds in &trace.downstream_skills {
            println!("  - {}", ds);
        }
    }
}

fn print_basic_result(skill_name: &str, prompt: &str, result: &pruf_harness::ExecutionResult) {
    println!("\nTrace: {} + \"{}\"", skill_name, prompt);
    println!("(No detailed trace available from harness)");
    println!();
    println!("Triggered: {}", if result.triggered { "yes" } else { "no" });
    println!("Latency: {:.1}s", result.latency_ms as f64 / 1000.0);
    println!("Tokens: {}", result.tokens_used);

    if !result.output.is_empty() {
        println!("\nOutput:");
        println!("{}", result.output);
    }
}
