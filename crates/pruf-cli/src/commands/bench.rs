//! Benchmark command - test a skill across prompts and models to find boundaries

use anstream::{print, println};
use anyhow::{Context, Result};
use pruf_core::SkillArena;
use pruf_harness::{HarnessConfig, HarnessType};
use serde::Serialize;
use std::path::PathBuf;

#[allow(clippy::too_many_arguments)]
pub async fn run(
    skill_path: PathBuf,
    prompt: Option<String>,
    prompts_file: Option<PathBuf>,
    iterations: usize,
    harness_name: String,
    models: Option<Vec<String>>,
    skills_dir: Option<PathBuf>,
    compete_with: Option<Vec<PathBuf>>,
    json: bool,
) -> Result<()> {
    let skill_path = crate::discover::skill_file(skill_path)?;
    // 1. Read and parse the SKILL.md file
    let content = std::fs::read_to_string(&skill_path)
        .with_context(|| format!("Failed to read skill file: {}", skill_path.display()))?;
    let skill = pruf_core::parse_skill(&content)
        .with_context(|| format!("Failed to parse skill: {}", skill_path.display()))?;

    // 2. Build the skill arena (competition set)
    let arena = build_arena(&skill_path, &skills_dir, &compete_with)?;
    let has_competition = arena.as_ref().is_some_and(|a| !a.competitors.is_empty());

    // 3. Build prompt list
    let prompts = build_prompt_list(&skill, prompt, prompts_file)?;

    // 4. Build model list (single model if none specified)
    let model_list: Vec<Option<String>> = match models {
        Some(ms) if !ms.is_empty() => ms.into_iter().map(Some).collect(),
        _ => vec![None], // default model
    };

    let harness_type: HarnessType = harness_name
        .parse()
        .with_context(|| format!("Unknown harness: {}", harness_name))?;

    // 5. Simple mode (no competition, single prompt+model)
    if !has_competition && model_list.len() == 1 && prompts.len() == 1 {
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

    // 6. Competition / Matrix mode
    let arena_ref = arena.as_ref();

    if !json {
        println!("\x1b[1mBenchmark: {}\x1b[0m", skill.name);
        if let Some(a) = arena_ref {
            println!(
                "Competition: {} competitors ({})",
                a.competitors.len(),
                a.competitors
                    .iter()
                    .map(|c| c.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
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
        let model_label = model_opt.as_deref().unwrap_or("default");

        let mut config = match model_opt {
            Some(m) => HarnessConfig::default().model(m.clone()),
            None => HarnessConfig::default(),
        };
        // Agents that report invocations get the rivals installed for real.
        let real_competition = harness_type.measures_invocation();
        if real_competition && let Some(a) = arena_ref {
            config.competitors = a.competitors.clone();
        }
        let harness = pruf_harness::create_harness(harness_type, config);
        crate::commands::warn_if_experimental(harness_type);

        if !harness.is_available().await {
            if !json {
                println!(
                    "  \x1b[33mSKIP\x1b[0m {} -- harness not available",
                    model_label
                );
            }
            continue;
        }

        for prompt_text in &prompts {
            let mut triggered_count = 0usize;
            let mut total_latency = 0u64;
            let mut total_tokens = 0usize;
            let mut errors = 0usize;
            let mut chosen_skills: Vec<String> = Vec::new();

            for _ in 0..iterations {
                // Build the prompt: use arena (multi-skill) if available, otherwise single-skill
                let exec_prompt = match arena_ref {
                    Some(a) if !real_competition => a.build_arena_prompt(prompt_text),
                    _ => prompt_text.clone(),
                };

                match harness.execute_skill(&skill, &exec_prompt).await {
                    Ok(result) => {
                        // In competition mode, check which skill was chosen
                        if let Some(a) = arena_ref {
                            let choice = if real_competition {
                                choice_from_invocations(&skill.name, &result.invoked_skills)
                            } else {
                                a.detect_chosen_skill(&result.output)
                            };
                            match &choice {
                                pruf_core::SkillChoice::Target => {
                                    triggered_count += 1;
                                    chosen_skills.push(skill.name.clone());
                                }
                                pruf_core::SkillChoice::Competitor(name) => {
                                    chosen_skills.push(name.clone());
                                }
                                pruf_core::SkillChoice::None => {
                                    chosen_skills.push("(none)".to_string());
                                }
                                pruf_core::SkillChoice::Ambiguous => {
                                    chosen_skills.push("(ambiguous)".to_string());
                                }
                            }
                        } else if result.triggered {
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
            let chosen = if !chosen_skills.is_empty() {
                // Most common choice
                let mut counts: std::collections::HashMap<&str, usize> =
                    std::collections::HashMap::new();
                for s in &chosen_skills {
                    *counts.entry(s.as_str()).or_insert(0) += 1;
                }
                counts
                    .into_iter()
                    .max_by_key(|(_, c)| *c)
                    .map(|(s, _)| s.to_string())
            } else {
                None
            };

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
                chosen_skill: chosen.clone(),
            };

            if !json {
                let (icon, suffix) = if has_competition {
                    match &cell.chosen_skill {
                        Some(name) if *name == skill.name => {
                            ("\x1b[32m✓\x1b[0m", format!(" → {}", name))
                        }
                        Some(name) => ("\x1b[31m✗\x1b[0m", format!(" → {}", name)),
                        None => ("\x1b[33m?\x1b[0m", String::new()),
                    }
                } else if cell.trigger_rate >= 1.0 {
                    ("\x1b[32m✓\x1b[0m", String::new())
                } else if cell.trigger_rate > 0.0 {
                    ("\x1b[33m~\x1b[0m", String::new())
                } else {
                    ("\x1b[31m✗\x1b[0m", String::new())
                };
                println!(
                    "  {} {:30} │ {:15} │ {:.1}s{}",
                    icon,
                    truncate(prompt_text, 30),
                    truncate(model_label, 15),
                    cell.avg_latency_ms / 1000.0,
                    suffix,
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
                println!(
                    "\x1b[1mBoundary prompts\x1b[0m (triggered on some models, failed on others):"
                );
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
fn print_boundary_grid(prompts: &[String], models: &[Option<String>], matrix: &[CellResult]) {
    println!();
    println!("\x1b[1mBoundary Grid:\x1b[0m");

    // Header
    print!("  {:32}", "Prompt");
    for m in models {
        let label = m.as_deref().unwrap_or("default");
        // Shorten model names for display
        let short = label.rsplit('/').next().unwrap_or(label);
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
    crate::commands::warn_if_experimental(harness_type);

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
                        if result.triggered {
                            "triggered"
                        } else {
                            "not triggered"
                        }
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
    sorted.sort_by(|a, b| a.total_cmp(b));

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
        println!(
            "  Latency (mean): {:.2}s",
            latencies.iter().sum::<f64>() / n as f64
        );
        println!("  Latency (p50):  {:.2}s", percentile(&sorted, 50.0));
        println!(
            "  Tokens (mean):  {:.0}",
            tokens.iter().sum::<usize>() as f64 / n as f64
        );
        println!(
            "  Trigger rate:   {}/{} ({:.0}%)",
            triggered_count,
            iterations,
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
    chosen_skill: Option<String>,
}

/// Build the skill arena from --skills-dir or --compete-with args
fn build_arena(
    target_path: &PathBuf,
    skills_dir: &Option<PathBuf>,
    compete_with: &Option<Vec<PathBuf>>,
) -> Result<Option<SkillArena>> {
    // Try --skills-dir first
    if let Some(dir) = skills_dir {
        let arena = SkillArena::from_directory(target_path, dir)
            .with_context(|| format!("Failed to load skills from {}", dir.display()))?;
        if !arena.competitors.is_empty() {
            return Ok(Some(arena));
        }
    }

    // Try --compete-with
    if let Some(paths) = compete_with {
        let target_content = std::fs::read_to_string(target_path)?;
        let target = pruf_core::parse_skill(&target_content)?;
        let mut competitors = Vec::new();
        for p in paths {
            let content = std::fs::read_to_string(p)
                .with_context(|| format!("Failed to read competitor: {}", p.display()))?;
            if let Ok(skill) = pruf_core::parse_skill(&content) {
                competitors.push(skill);
            }
        }
        if !competitors.is_empty() {
            return Ok(Some(SkillArena {
                target,
                competitors,
            }));
        }
    }

    // Try auto-discover from ~/.claude/skills/
    if skills_dir.is_none()
        && compete_with.is_none()
        && let Some(home) = crate::discover::home_dir()
    {
        let claude_skills = home.join(".claude").join("skills");
        if claude_skills.exists() {
            let arena = SkillArena::from_directory(target_path, &claude_skills).ok();
            if let Some(a) = arena
                && !a.competitors.is_empty()
            {
                return Ok(Some(a));
            }
        }
    }

    Ok(None)
}

#[derive(Serialize)]
struct BenchReport {
    skill: String,
    harness: String,
    matrix: Vec<CellResult>,
    summary: Option<serde_json::Value>,
}

/// Which skill won, from the skills the agent actually invoked.
fn choice_from_invocations(target: &str, invoked: &[String]) -> pruf_core::SkillChoice {
    if invoked.iter().any(|s| s == target) {
        pruf_core::SkillChoice::Target
    } else if let Some(first) = invoked.first() {
        pruf_core::SkillChoice::Competitor(first.clone())
    } else {
        pruf_core::SkillChoice::None
    }
}
