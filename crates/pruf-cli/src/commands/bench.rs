//! Benchmark command - test a skill across prompts and models to find boundaries

use anyhow::{Context, Result};
use pruf_harness::{HarnessConfig, HarnessType};
use serde::Serialize;
use std::path::PathBuf;

pub async fn run(
    skill_path: PathBuf,
    prompt: Option<String>,
    prompts_file: Option<PathBuf>,
    iterations: usize,
    harness_name: String,
    models: Option<Vec<String>>,
    json: bool,
) -> Result<()> {
    // 1. Read and parse the SKILL.md file
    let content = std::fs::read_to_string(&skill_path)
        .with_context(|| format!("Failed to read skill file: {}", skill_path.display()))?;
    let skill = pruf_core::parse_skill(&content)
        .with_context(|| format!("Failed to parse skill: {}", skill_path.display()))?;

    // 2. Build prompt list
    let prompts = build_prompt_list(&skill, prompt, prompts_file)?;

    // 3. Build model list (single model if none specified)
    let model_list: Vec<Option<String>> = match models {
        Some(ms) if !ms.is_empty() => ms.into_iter().map(Some).collect(),
        _ => vec![None], // default model
    };

    let harness_type: HarnessType = harness_name
        .parse()
        .with_context(|| format!("Unknown harness: {}", harness_name))?;

    // 4. Single model mode -- simple stats like before
    if model_list.len() == 1 && prompts.len() == 1 {
        return run_simple(
            &skill,
            &prompts[0],
            iterations,
            harness_type,
            model_list[0].clone(),
            json,
        )
        .await;
    }

    // 5. Matrix mode: prompts x models
    if !json {
        println!("\x1b[1mBenchmark: {}\x1b[0m", skill.name);
        println!("Harness: {}", harness_type);
        println!(
            "Matrix: {} prompts x {} models x {} iterations",
            prompts.len(),
            model_list.len(),
            iterations
        );
        println!();
    }

    let mut matrix: Vec<CellResult> = Vec::new();

    for model_opt in &model_list {
        let model_label = model_opt
            .as_deref()
            .unwrap_or("default");

        let config = match model_opt {
            Some(m) => HarnessConfig::default().model(m.clone()),
            None => HarnessConfig::default(),
        };
        let harness = pruf_harness::create_harness(harness_type, config);

        if !harness.is_available().await {
            if !json {
                println!("  \x1b[33mSKIP\x1b[0m {} -- harness not available", model_label);
            }
            continue;
        }

        for prompt_text in &prompts {
            let mut triggered_count = 0usize;
            let mut total_latency = 0u64;
            let mut total_tokens = 0usize;
            let mut errors = 0usize;

            for _ in 0..iterations {
                match harness.execute_skill(&skill, prompt_text).await {
                    Ok(result) => {
                        if result.triggered {
                            triggered_count += 1;
                        }
                        total_latency += result.latency_ms;
                        total_tokens += result.tokens_used;
                    }
                    Err(_) => {
                        errors += 1;
                    }
                }
            }

            let successful = iterations - errors;
            let cell = CellResult {
                model: model_label.to_string(),
                prompt: prompt_text.clone(),
                triggered: triggered_count,
                total: iterations,
                trigger_rate: if iterations > 0 {
                    triggered_count as f64 / iterations as f64
                } else {
                    0.0
                },
                avg_latency_ms: if successful > 0 {
                    total_latency as f64 / successful as f64
                } else {
                    0.0
                },
                avg_tokens: if successful > 0 {
                    total_tokens as f64 / successful as f64
                } else {
                    0.0
                },
                errors,
            };

            if !json {
                let icon = if cell.trigger_rate >= 1.0 {
                    "\x1b[32m✓\x1b[0m"
                } else if cell.trigger_rate > 0.0 {
                    "\x1b[33m~\x1b[0m"
                } else if cell.errors == iterations {
                    "\x1b[31m!\x1b[0m"
                } else {
                    "\x1b[31m✗\x1b[0m"
                };
                println!(
                    "  {} {:30} │ {:30} │ {:.1}s │ {} tokens",
                    icon,
                    truncate(prompt_text, 30),
                    model_label,
                    cell.avg_latency_ms / 1000.0,
                    cell.avg_tokens as usize,
                );
            }

            matrix.push(cell);
        }
    }

    if json {
        let report = BenchReport {
            skill: skill.name.clone(),
            harness: harness_type.to_string(),
            matrix,
            summary: None, // filled below
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        // Print summary grid if multiple models
        if model_list.len() > 1 {
            print_boundary_grid(&prompts, &model_list, &matrix);
        }

        // Print summary stats
        let total_cells = matrix.len();
        let triggered_cells = matrix.iter().filter(|c| c.trigger_rate >= 1.0).count();
        let partial_cells = matrix
            .iter()
            .filter(|c| c.trigger_rate > 0.0 && c.trigger_rate < 1.0)
            .count();
        let failed_cells = matrix.iter().filter(|c| c.trigger_rate == 0.0).count();

        println!();
        println!("\x1b[1mSummary:\x1b[0m");
        println!(
            "  \x1b[32m✓\x1b[0m Triggered: {}/{}  \x1b[33m~\x1b[0m Partial: {}  \x1b[31m✗\x1b[0m Failed: {}",
            triggered_cells, total_cells, partial_cells, failed_cells
        );

        // Find boundary prompts (work on some models but not others)
        if model_list.len() > 1 {
            let boundary_prompts: Vec<&str> = prompts
                .iter()
                .filter(|p| {
                    let cells: Vec<&CellResult> =
                        matrix.iter().filter(|c| c.prompt == **p).collect();
                    let any_triggered = cells.iter().any(|c| c.trigger_rate > 0.0);
                    let any_failed = cells.iter().any(|c| c.trigger_rate == 0.0);
                    any_triggered && any_failed
                })
                .map(|p| p.as_str())
                .collect();

            if !boundary_prompts.is_empty() {
                println!();
                println!("\x1b[1mBoundary prompts\x1b[0m (triggered on some models, failed on others):");
                for p in boundary_prompts {
                    println!("  - \"{}\"", p);
                }
            }

            // Find ambiguous prompts (failed everywhere)
            let failed_prompts: Vec<&str> = prompts
                .iter()
                .filter(|p| {
                    matrix
                        .iter()
                        .filter(|c| c.prompt == **p)
                        .all(|c| c.trigger_rate == 0.0)
                })
                .map(|p| p.as_str())
                .collect();

            if !failed_prompts.is_empty() {
                println!();
                println!(
                    "\x1b[1mNever triggered\x1b[0m (failed on all models -- consider adding as triggers):"
                );
                for p in failed_prompts {
                    println!("  - \"{}\"", p);
                }
            }
        }
    }

    Ok(())
}

/// Build the prompt list from args
fn build_prompt_list(
    skill: &pruf_core::Skill,
    single_prompt: Option<String>,
    prompts_file: Option<PathBuf>,
) -> Result<Vec<String>> {
    // If a prompts file is provided, use it
    if let Some(path) = prompts_file {
        let content = std::fs::read_to_string(&path)
            .with_context(|| format!("Failed to read prompts file: {}", path.display()))?;
        let prompts: Vec<String> = content
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect();
        if prompts.is_empty() {
            anyhow::bail!("Prompts file is empty");
        }
        return Ok(prompts);
    }

    // If a single prompt is provided, use it
    if let Some(p) = single_prompt {
        return Ok(vec![p]);
    }

    // Auto-generate prompts from skill metadata
    let mut prompts = Vec::new();

    // Add all trigger phrases as explicit prompts
    for trigger in &skill.metadata.triggers {
        prompts.push(trigger.clone());
    }

    // Add some implicit/edge-case prompts based on the skill name
    prompts.push(format!("use the {} skill", skill.name));
    prompts.push(format!("I need help with {}", skill.name));
    prompts.push(format!("can you {} for me", skill.name));

    // Add a clearly unrelated prompt as a negative test
    prompts.push("what is the weather today".to_string());

    if prompts.is_empty() {
        prompts.push(format!("Use the {} skill", skill.name));
    }

    Ok(prompts)
}

/// Print a boundary grid: prompts (rows) x models (columns)
fn print_boundary_grid(
    prompts: &[String],
    models: &[Option<String>],
    matrix: &[CellResult],
) {
    println!();
    println!("\x1b[1mBoundary Grid:\x1b[0m");

    // Header
    print!("  {:32}", "Prompt");
    for m in models {
        let label = m.as_deref().unwrap_or("default");
        // Shorten model names for display
        let short = label
            .rsplit('/')
            .next()
            .unwrap_or(label);
        print!(" │ {:>12}", truncate(short, 12));
    }
    println!();

    // Separator
    print!("  {}", "─".repeat(32));
    for _ in models {
        print!("─┼─{}", "─".repeat(12));
    }
    println!();

    // Rows
    for prompt in prompts {
        print!("  {:32}", truncate(prompt, 32));
        for m in models {
            let label = m.as_deref().unwrap_or("default");
            let cell = matrix
                .iter()
                .find(|c| c.prompt == *prompt && c.model == label);

            match cell {
                Some(c) if c.trigger_rate >= 1.0 => print!(" │ \x1b[32m{:>12}\x1b[0m", "✓"),
                Some(c) if c.trigger_rate > 0.0 => {
                    print!(" │ \x1b[33m{:>11}%\x1b[0m", (c.trigger_rate * 100.0) as u32)
                }
                Some(c) if c.errors == c.total => print!(" │ \x1b[31m{:>12}\x1b[0m", "ERROR"),
                Some(_) => print!(" │ \x1b[31m{:>12}\x1b[0m", "✗"),
                None => print!(" │ {:>12}", "-"),
            }
        }
        println!();
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        format!("{}…", &s[..max - 1])
    }
}

// --- Simple single-model mode (backward compat) ---

async fn run_simple(
    skill: &pruf_core::Skill,
    prompt: &str,
    iterations: usize,
    harness_type: HarnessType,
    model: Option<String>,
    json: bool,
) -> Result<()> {
    let config = match model {
        Some(m) => HarnessConfig::default().model(m),
        None => HarnessConfig::default(),
    };
    let harness = pruf_harness::create_harness(harness_type, config);

    if !harness.is_available().await {
        anyhow::bail!("Harness '{}' is not available.", harness_type);
    }

    if !json {
        println!("Benchmarking: {}", skill.name);
        println!("Prompt: \"{}\"", prompt);
        println!("Iterations: {}", iterations);
        println!();
    }

    let mut latencies = Vec::with_capacity(iterations);
    let mut tokens = Vec::with_capacity(iterations);
    let mut triggered_count = 0usize;

    for i in 0..iterations {
        if !json {
            print!("  Run {}/{}...", i + 1, iterations);
        }
        match harness.execute_skill(skill, prompt).await {
            Ok(result) => {
                latencies.push(result.latency_ms as f64 / 1000.0);
                tokens.push(result.tokens_used);
                if result.triggered {
                    triggered_count += 1;
                }
                if !json {
                    println!(
                        " {:.2}s, {} tokens, {}",
                        result.latency_ms as f64 / 1000.0,
                        result.tokens_used,
                        if result.triggered { "triggered" } else { "not triggered" }
                    );
                }
            }
            Err(e) => {
                if !json {
                    println!(" ERROR: {}", e);
                }
            }
        }
    }

    if latencies.is_empty() {
        anyhow::bail!("All iterations failed");
    }

    let n = latencies.len();
    let mut sorted = latencies.clone();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "latency_mean": latencies.iter().sum::<f64>() / n as f64,
                "latency_p50": percentile(&sorted, 50.0),
                "latency_p95": percentile(&sorted, 95.0),
                "tokens_mean": tokens.iter().sum::<usize>() as f64 / n as f64,
                "trigger_rate": triggered_count as f64 / iterations as f64,
                "total_runs": iterations,
                "successful_runs": n,
            }))?
        );
    } else {
        println!();
        println!("  Latency (mean): {:.2}s", latencies.iter().sum::<f64>() / n as f64);
        println!("  Latency (p50):  {:.2}s", percentile(&sorted, 50.0));
        println!("  Tokens (mean):  {:.0}", tokens.iter().sum::<usize>() as f64 / n as f64);
        println!(
            "  Trigger rate:   {}/{} ({:.0}%)",
            triggered_count, iterations,
            triggered_count as f64 / iterations as f64 * 100.0
        );
    }

    Ok(())
}

fn percentile(sorted: &[f64], pct: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = (pct / 100.0) * (sorted.len() - 1) as f64;
    let lower = idx.floor() as usize;
    let upper = idx.ceil() as usize;
    if lower == upper {
        sorted[lower]
    } else {
        sorted[lower] * (1.0 - (idx - lower as f64)) + sorted[upper] * (idx - lower as f64)
    }
}

// --- Types ---

#[derive(Serialize)]
struct CellResult {
    model: String,
    prompt: String,
    triggered: usize,
    total: usize,
    trigger_rate: f64,
    avg_latency_ms: f64,
    avg_tokens: f64,
    errors: usize,
}

#[derive(Serialize)]
struct BenchReport {
    skill: String,
    harness: String,
    matrix: Vec<CellResult>,
    summary: Option<serde_json::Value>,
}
