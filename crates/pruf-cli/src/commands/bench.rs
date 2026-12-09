//! Benchmark command - test a skill across prompts and models to find boundaries

use anstream::{print, println};
use anyhow::{Context, Result};
use pruf_core::{Skill, SkillArena};
use pruf_harness::{HarnessConfig, HarnessType};
use serde::Serialize;
use std::path::{Path, PathBuf};

use super::doctor::truncate;

/// A benchmark prompt and whether the skill should fire on it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PromptCase {
    text: String,
    should_fire: bool,
}

impl PromptCase {
    fn positive(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            should_fire: true,
        }
    }

    fn negative(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            should_fire: false,
        }
    }
}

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
    anyhow::ensure!(iterations > 0, "--iterations must be at least 1");
    let skill_path = crate::discover::skill_file(skill_path)?;
    // 1. Read and parse the SKILL.md file
    let content = std::fs::read_to_string(&skill_path)
        .with_context(|| format!("Failed to read skill file: {}", skill_path.display()))?;
    let skill = pruf_core::parse_skill(&content)
        .with_context(|| format!("Failed to parse skill: {}", skill_path.display()))?;

    // 2. Build the skill arena (competition set)
    let arena = build_arena(&skill_path, &skill, &skills_dir, &compete_with)?;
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
    if !has_competition && model_list.len() == 1 && prompts.len() == 1 && prompts[0].should_fire {
        return run_simple(
            &skill,
            &prompts[0].text,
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
            let reason = format!("harness '{harness_type}' not available");
            for case in &prompts {
                let cell = CellResult::skipped(model_label, case, iterations, &reason);
                if !json {
                    print_cell(&cell, has_competition);
                }
                matrix.push(cell);
            }
            continue;
        }

        for case in &prompts {
            let mut triggered_count = 0usize;
            let mut total_latency = 0u64;
            let mut total_tokens = 0usize;
            let mut errors = 0usize;
            let mut last_error = None;
            let mut chosen_skills: Vec<String> = Vec::new();

            for _ in 0..iterations {
                // Build the prompt: use arena (multi-skill) if available, otherwise single-skill
                let exec_prompt = match arena_ref {
                    Some(a) if !real_competition => a.build_arena_prompt(&case.text),
                    _ => case.text.clone(),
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
                    // A failed run says nothing about whether the skill fires.
                    Err(e) => {
                        errors += 1;
                        last_error = Some(format!("{e:#}"));
                    }
                }
            }

            let runs = iterations - errors;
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
            let avg = |total: f64| (runs > 0).then(|| total / runs as f64);
            let trigger_rate = avg(triggered_count as f64);

            let cell = CellResult {
                model: model_label.to_string(),
                prompt: case.text.clone(),
                should_fire: case.should_fire,
                outcome: Outcome::of(case.should_fire, trigger_rate),
                triggered: triggered_count,
                total: iterations,
                runs,
                trigger_rate,
                avg_latency_ms: avg(total_latency as f64),
                avg_tokens: avg(total_tokens as f64),
                errors,
                reason: last_error,
                chosen_skill: chosen,
            };

            if !json {
                print_cell(&cell, has_competition);
            }

            matrix.push(cell);
        }
    }

    let summary = Summary::of(&matrix);
    if json {
        let report = BenchReport {
            skill: skill.name.clone(),
            harness: harness_type.to_string(),
            matrix: &matrix,
            summary: &summary,
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        // Print summary grid if multiple models
        if model_list.len() > 1 {
            print_boundary_grid(&prompts, &model_list, &matrix);
        }

        println!();
        println!("\x1b[1mSummary:\x1b[0m");
        println!(
            "  \x1b[32m✓\x1b[0m Passed: {}/{}  \x1b[33m~\x1b[0m Partial: {}  \x1b[31m✗\x1b[0m Missed: {}  \x1b[31m✗\x1b[0m False positives: {}  \x1b[31m!\x1b[0m Errors: {}  \x1b[33m-\x1b[0m Skipped: {}",
            summary.passed,
            summary.cells,
            summary.partial,
            summary.false_negatives,
            summary.false_positives,
            summary.errors,
            summary.skipped,
        );

        let ok_cells = |p: &PromptCase| {
            matrix
                .iter()
                .filter(|c| c.prompt == p.text && c.should_fire == p.should_fire)
                .filter_map(|c| c.trigger_rate)
                .collect::<Vec<f64>>()
        };

        // Find boundary prompts (work on some models but not others)
        if model_list.len() > 1 {
            let boundary_prompts: Vec<&str> = prompts
                .iter()
                .filter(|p| p.should_fire)
                .filter(|p| {
                    let rates = ok_cells(p);
                    rates.iter().any(|r| *r > 0.0) && rates.contains(&0.0)
                })
                .map(|p| p.text.as_str())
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
        }

        // Prompts it should fire on but never did, wherever it was measured.
        let missed: Vec<&str> = prompts
            .iter()
            .filter(|p| p.should_fire)
            .filter(|p| {
                let rates = ok_cells(p);
                !rates.is_empty() && rates.iter().all(|r| *r == 0.0)
            })
            .map(|p| p.text.as_str())
            .collect();
        if model_list.len() > 1 && !missed.is_empty() {
            println!();
            println!(
                "\x1b[1mNever triggered\x1b[0m (failed on all models -- consider adding as triggers):"
            );
            for p in missed {
                println!("  - \"{}\"", p);
            }
        }

        let false_positives: Vec<&str> = prompts
            .iter()
            .filter(|p| !p.should_fire && ok_cells(p).iter().any(|r| *r > 0.0))
            .map(|p| p.text.as_str())
            .collect();
        if !false_positives.is_empty() {
            println!();
            println!(
                "\x1b[1mFired when it shouldn't\x1b[0m (narrow the description so it doesn't claim these):"
            );
            for p in false_positives {
                println!("  - \"{}\"", p);
            }
        }
    }

    if summary.measured == 0 {
        let mut reasons: Vec<&str> = matrix.iter().filter_map(|c| c.reason.as_deref()).collect();
        reasons.dedup();
        anyhow::bail!(
            "no runs completed, so nothing was measured: {}",
            if reasons.is_empty() {
                "no prompts to run".to_string()
            } else {
                reasons.join("; ")
            }
        );
    }

    Ok(())
}

fn print_cell(cell: &CellResult, has_competition: bool) {
    let latency = cell
        .avg_latency_ms
        .map_or_else(|| "-".to_string(), |ms| format!("{:.1}s", ms / 1000.0));
    let mut suffix = String::new();
    if has_competition && let Some(name) = &cell.chosen_skill {
        suffix.push_str(&format!(" → {name}"));
    }
    let icon = match cell.outcome {
        Outcome::Pass => "\x1b[32m✓\x1b[0m",
        Outcome::Partial => "\x1b[33m~\x1b[0m",
        Outcome::Missed => "\x1b[31m✗\x1b[0m",
        Outcome::FalsePositive => {
            suffix.push_str(" (fired; it shouldn't)");
            "\x1b[31m✗\x1b[0m"
        }
        Outcome::Error => "\x1b[31m!\x1b[0m",
        Outcome::Skipped => "\x1b[33m-\x1b[0m",
    };
    if !cell.should_fire && cell.outcome == Outcome::Pass {
        suffix.push_str(" (correctly not fired)");
    }
    if cell.errors > 0
        && let Some(reason) = &cell.reason
    {
        suffix.push_str(&format!(
            " \x1b[31m{} of {} runs failed: {reason}\x1b[0m",
            cell.errors, cell.total
        ));
    } else if cell.outcome == Outcome::Skipped
        && let Some(reason) = &cell.reason
    {
        suffix.push_str(&format!(" \x1b[33mskipped: {reason}\x1b[0m"));
    }
    println!(
        "  {} {:30} │ {:15} │ {}{}",
        icon,
        truncate(&cell.prompt, 30),
        truncate(&cell.model, 15),
        latency,
        suffix,
    );
}

/// Build the prompt list from args
fn build_prompt_list(
    skill: &pruf_core::Skill,
    single_prompt: Option<String>,
    prompts_file: Option<PathBuf>,
) -> Result<Vec<PromptCase>> {
    // If a prompts file is provided, use it
    if let Some(path) = prompts_file {
        let content = std::fs::read_to_string(&path)
            .with_context(|| format!("Failed to read prompts file: {}", path.display()))?;
        let prompts = parse_prompts_file(&content);
        if prompts.is_empty() {
            anyhow::bail!("Prompts file is empty");
        }
        return Ok(prompts);
    }

    // If a single prompt is provided, use it
    if let Some(p) = single_prompt {
        return Ok(vec![PromptCase::positive(p)]);
    }

    // Auto-generate prompts from skill metadata
    let mut prompts = Vec::new();

    // Add all trigger phrases as explicit prompts
    for trigger in &skill.metadata.triggers {
        prompts.push(PromptCase::positive(trigger.clone()));
    }

    // Add some implicit/edge-case prompts based on the skill name
    prompts.push(PromptCase::positive(format!(
        "use the {} skill",
        skill.name
    )));
    prompts.push(PromptCase::positive(format!(
        "I need help with {}",
        skill.name
    )));
    prompts.push(PromptCase::positive(format!(
        "can you {} for me",
        skill.name
    )));

    // A clearly unrelated prompt as a negative control: it passes when the
    // skill stays quiet.
    prompts.push(PromptCase::negative("what is the weather today"));

    Ok(prompts)
}

/// One prompt per line; `#` starts a comment; `!` marks a prompt the skill
/// should NOT fire on.
fn parse_prompts_file(content: &str) -> Vec<PromptCase> {
    content
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| match l.strip_prefix('!') {
            Some(neg) => {
                let neg = neg.trim();
                (!neg.is_empty()).then(|| PromptCase::negative(neg))
            }
            None => Some(PromptCase::positive(l)),
        })
        .collect()
}

/// Print a boundary grid: prompts (rows) x models (columns)
fn print_boundary_grid(prompts: &[PromptCase], models: &[Option<String>], matrix: &[CellResult]) {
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
        let label = if prompt.should_fire {
            prompt.text.clone()
        } else {
            format!("!{}", prompt.text)
        };
        print!("  {:32}", truncate(&label, 32));
        for m in models {
            let model = m.as_deref().unwrap_or("default");
            let cell = matrix.iter().find(|c| {
                c.prompt == prompt.text && c.should_fire == prompt.should_fire && c.model == model
            });

            match cell.map(|c| (c.outcome, c.trigger_rate)) {
                Some((Outcome::Pass, _)) => print!(" │ \x1b[32m{:>12}\x1b[0m", "✓"),
                Some((Outcome::Partial, Some(r))) => {
                    print!(" │ \x1b[33m{:>11}%\x1b[0m", (r * 100.0) as u32)
                }
                Some((Outcome::FalsePositive, _)) => print!(" │ \x1b[31m{:>12}\x1b[0m", "FIRED"),
                Some((Outcome::Error, _)) => print!(" │ \x1b[31m{:>12}\x1b[0m", "ERROR"),
                Some((Outcome::Skipped, _)) => print!(" │ \x1b[33m{:>12}\x1b[0m", "SKIP"),
                Some(_) => print!(" │ \x1b[31m{:>12}\x1b[0m", "✗"),
                None => print!(" │ {:>12}", "-"),
            }
        }
        println!();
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
    let mut last_error = None;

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
                    println!(" ERROR: {e:#}");
                }
                last_error = Some(format!("{e:#}"));
            }
        }
    }

    if latencies.is_empty() {
        anyhow::bail!(
            "all {iterations} runs failed, so nothing was measured: {}",
            last_error.unwrap_or_default()
        );
    }

    // Rates are over the runs that completed: a failed run isn't a miss.
    let n = latencies.len();
    let errors = iterations - n;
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
                "trigger_rate": triggered_count as f64 / n as f64,
                "total_runs": iterations,
                "successful_runs": n,
                "errors": errors,
                "last_error": last_error,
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
            n,
            triggered_count as f64 / n as f64 * 100.0
        );
        if errors > 0 {
            println!("  Failed runs:    {errors} (not counted in the rate)");
        }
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

/// How a cell went, given whether the skill should have fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Outcome {
    /// Fired every time it should, or stayed quiet every time it should.
    Pass,
    /// Should fire; fired on some runs only.
    Partial,
    /// Should fire; never did (a false negative).
    Missed,
    /// Shouldn't fire; did.
    FalsePositive,
    /// Every run failed, so nothing was measured.
    Error,
    /// Not run (e.g. the harness isn't installed).
    Skipped,
}

impl Outcome {
    fn of(should_fire: bool, rate: Option<f64>) -> Self {
        match (should_fire, rate) {
            (_, None) => Outcome::Error,
            (true, Some(r)) if r >= 1.0 => Outcome::Pass,
            (true, Some(r)) if r > 0.0 => Outcome::Partial,
            (true, Some(_)) => Outcome::Missed,
            (false, Some(r)) if r > 0.0 => Outcome::FalsePositive,
            (false, Some(_)) => Outcome::Pass,
        }
    }
}

#[derive(Serialize)]
struct CellResult {
    model: String,
    prompt: String,
    /// Whether the skill should fire on this prompt.
    should_fire: bool,
    outcome: Outcome,
    triggered: usize,
    /// Runs attempted.
    total: usize,
    /// Runs that completed (failed runs aren't counted as misses).
    runs: usize,
    /// `triggered / runs`; null when no run completed.
    trigger_rate: Option<f64>,
    avg_latency_ms: Option<f64>,
    avg_tokens: Option<f64>,
    errors: usize,
    /// Why runs failed or the cell was skipped.
    reason: Option<String>,
    chosen_skill: Option<String>,
}

impl CellResult {
    fn skipped(model: &str, case: &PromptCase, iterations: usize, reason: &str) -> Self {
        Self {
            model: model.to_string(),
            prompt: case.text.clone(),
            should_fire: case.should_fire,
            outcome: Outcome::Skipped,
            triggered: 0,
            total: iterations,
            runs: 0,
            trigger_rate: None,
            avg_latency_ms: None,
            avg_tokens: None,
            errors: 0,
            reason: Some(reason.to_string()),
            chosen_skill: None,
        }
    }
}

#[derive(Debug, Default, Serialize)]
struct Summary {
    cells: usize,
    /// Cells with at least one completed run.
    measured: usize,
    passed: usize,
    partial: usize,
    false_negatives: usize,
    false_positives: usize,
    errors: usize,
    skipped: usize,
}

impl Summary {
    fn of(matrix: &[CellResult]) -> Self {
        let mut s = Summary {
            cells: matrix.len(),
            ..Default::default()
        };
        for c in matrix {
            if c.runs > 0 {
                s.measured += 1;
            }
            match c.outcome {
                Outcome::Pass => s.passed += 1,
                Outcome::Partial => s.partial += 1,
                Outcome::Missed => s.false_negatives += 1,
                Outcome::FalsePositive => s.false_positives += 1,
                Outcome::Error => s.errors += 1,
                Outcome::Skipped => s.skipped += 1,
            }
        }
        s
    }
}

/// Competitors from a directory, found the same way the CLI finds skills
/// everywhere else. The target itself is left out.
fn arena_from_dir(target_path: &Path, target: &Skill, dir: &Path) -> Result<SkillArena> {
    let target_canonical = target_path
        .canonicalize()
        .unwrap_or_else(|_| target_path.to_path_buf());
    let mut competitors = Vec::new();
    for p in crate::discover::skill_files(dir)? {
        if p.canonicalize().unwrap_or_else(|_| p.clone()) == target_canonical {
            continue;
        }
        match std::fs::read_to_string(&p)
            .map_err(anyhow::Error::from)
            .and_then(|c| pruf_core::parse_skill(&c).map_err(anyhow::Error::from))
        {
            Ok(s) => competitors.push(s),
            Err(e) => anstream::eprintln!(
                "\x1b[33mwarning:\x1b[0m skipping competitor {}: {e}",
                p.display()
            ),
        }
    }
    Ok(SkillArena {
        target: target.clone(),
        competitors,
    })
}

/// Build the skill arena from --skills-dir or --compete-with args
fn build_arena(
    target_path: &Path,
    target: &Skill,
    skills_dir: &Option<PathBuf>,
    compete_with: &Option<Vec<PathBuf>>,
) -> Result<Option<SkillArena>> {
    // Try --skills-dir first
    if let Some(dir) = skills_dir {
        let arena = arena_from_dir(target_path, target, dir)
            .with_context(|| format!("Failed to load skills from {}", dir.display()))?;
        if !arena.competitors.is_empty() {
            return Ok(Some(arena));
        }
    }

    // Try --compete-with: every file named explicitly must load.
    if let Some(paths) = compete_with {
        let mut competitors = Vec::new();
        for p in paths {
            let p = crate::discover::skill_file(p.clone())?;
            let content = std::fs::read_to_string(&p)
                .with_context(|| format!("Failed to read competitor: {}", p.display()))?;
            let skill = pruf_core::parse_skill(&content)
                .with_context(|| format!("Failed to parse competitor: {}", p.display()))?;
            competitors.push(skill);
        }
        if !competitors.is_empty() {
            return Ok(Some(SkillArena {
                target: target.clone(),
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
        if claude_skills.is_dir()
            && let Ok(a) = arena_from_dir(target_path, target, &claude_skills)
            && !a.competitors.is_empty()
        {
            return Ok(Some(a));
        }
    }

    Ok(None)
}

#[derive(Serialize)]
struct BenchReport<'a> {
    skill: String,
    harness: String,
    matrix: &'a [CellResult],
    summary: &'a Summary,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_is_safe_on_multibyte_text() {
        let s = "résumé für 日本語のプロンプト 🎉🎉🎉 with a very long tail of text";
        for max in 1..40 {
            let t = truncate(s, max);
            assert!(t.chars().count() <= max, "{t}");
        }
    }

    #[test]
    fn negative_control_passes_when_quiet_and_fails_when_fired() {
        assert_eq!(Outcome::of(false, Some(0.0)), Outcome::Pass);
        assert_eq!(Outcome::of(false, Some(0.5)), Outcome::FalsePositive);
        assert_eq!(Outcome::of(true, Some(0.0)), Outcome::Missed);
        assert_eq!(Outcome::of(true, Some(0.5)), Outcome::Partial);
        assert_eq!(Outcome::of(true, Some(1.0)), Outcome::Pass);
        assert_eq!(Outcome::of(true, None), Outcome::Error);
    }

    #[test]
    fn prompts_file_marks_negatives_with_bang() {
        let p = parse_prompts_file("# comment\nreview my PR\n! what's the weather\n!\n\n");
        assert_eq!(
            p,
            vec![
                PromptCase::positive("review my PR"),
                PromptCase::negative("what's the weather"),
            ]
        );
    }

    #[test]
    fn default_prompts_include_one_negative_control() {
        let skill = pruf_core::parse_skill("---\nname: demo\ndescription: d\n---\nbody").unwrap();
        let p = build_prompt_list(&skill, None, None).unwrap();
        assert_eq!(p.iter().filter(|c| !c.should_fire).count(), 1);
        assert!(
            p.iter()
                .any(|c| !c.should_fire && c.text.contains("weather"))
        );
    }
}
