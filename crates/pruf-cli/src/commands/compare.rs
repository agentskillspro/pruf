//! Compare command - compare two skill versions side-by-side

use anstream::println;
use anyhow::{Context, Result};
use pruf_core::{
    CompareMetrics, CompareResult, LintConfig, Recommendation, SkillResult, lint_skill, parse_skill,
};
use pruf_harness::{HarnessConfig, HarnessType};
use std::path::{Path, PathBuf};

pub async fn run(
    v1: PathBuf,
    v2: PathBuf,
    prompts: Option<PathBuf>,
    agent: String,
    json: bool,
) -> Result<()> {
    let v1 = crate::discover::skill_file(v1)?;
    let v2 = crate::discover::skill_file(v2)?;
    // 1. Read and parse both skills
    let content_v1 = std::fs::read_to_string(&v1)
        .with_context(|| format!("Failed to read skill v1: {}", v1.display()))?;
    let skill_v1 = parse_skill(&content_v1)
        .with_context(|| format!("Failed to parse skill v1: {}", v1.display()))?;

    let content_v2 = std::fs::read_to_string(&v2)
        .with_context(|| format!("Failed to read skill v2: {}", v2.display()))?;
    let skill_v2 = parse_skill(&content_v2)
        .with_context(|| format!("Failed to parse skill v2: {}", v2.display()))?;

    // 2. Lint both skills to get quality scores
    let lint_config = LintConfig::default();
    let lint_v1 = lint_skill(&skill_v1, &lint_config);
    let lint_v2 = lint_skill(&skill_v2, &lint_config);

    // 3. Load prompts if provided
    let test_prompts = if let Some(ref prompts_path) = prompts {
        let prompts_content = std::fs::read_to_string(prompts_path)
            .with_context(|| format!("Failed to read prompts file: {}", prompts_path.display()))?;
        prompts_content
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };

    // 4. Execute both skills against prompts if provided
    let (v1_results, v2_results) = if !test_prompts.is_empty() {
        let harness_type: HarnessType = agent
            .parse()
            .with_context(|| format!("Unknown agent: {agent}"))?;
        let harness = pruf_harness::create_harness(harness_type, HarnessConfig::default());
        crate::commands::warn_if_experimental(harness_type);

        if !harness.is_available().await {
            anyhow::bail!(
                "The {agent} CLI is not available. Install it and make sure it's on your PATH."
            );
        }

        let mut r1 = Vec::new();
        let mut r2 = Vec::new();

        for prompt in &test_prompts {
            let exec_v1 = harness.execute_skill(&skill_v1, prompt).await;
            let result_v1 = match exec_v1 {
                Ok(res) => SkillResult {
                    prompt: prompt.clone(),
                    triggered: res.triggered,
                    quality_score: lint_v1.quality_score,
                    tokens_used: res.tokens_used,
                    latency_ms: res.latency_ms,
                    output: res.output,
                },
                Err(e) => SkillResult {
                    prompt: prompt.clone(),
                    triggered: false,
                    quality_score: lint_v1.quality_score,
                    tokens_used: 0,
                    latency_ms: 0,
                    output: format!("Error: {}", e),
                },
            };

            let exec_v2 = harness.execute_skill(&skill_v2, prompt).await;
            let result_v2 = match exec_v2 {
                Ok(res) => SkillResult {
                    prompt: prompt.clone(),
                    triggered: res.triggered,
                    quality_score: lint_v2.quality_score,
                    tokens_used: res.tokens_used,
                    latency_ms: res.latency_ms,
                    output: res.output,
                },
                Err(e) => SkillResult {
                    prompt: prompt.clone(),
                    triggered: false,
                    quality_score: lint_v2.quality_score,
                    tokens_used: 0,
                    latency_ms: 0,
                    output: format!("Error: {}", e),
                },
            };

            r1.push(result_v1);
            r2.push(result_v2);
        }

        (r1, r2)
    } else {
        // No prompts: create single results with lint-only data
        let r1 = vec![SkillResult {
            prompt: String::new(),
            triggered: false,
            quality_score: lint_v1.quality_score,
            tokens_used: skill_v1.token_count,
            latency_ms: 0,
            output: String::new(),
        }];
        let r2 = vec![SkillResult {
            prompt: String::new(),
            triggered: false,
            quality_score: lint_v2.quality_score,
            tokens_used: skill_v2.token_count,
            latency_ms: 0,
            output: String::new(),
        }];
        (r1, r2)
    };

    // 5. Compute comparison metrics
    let has_prompts = !test_prompts.is_empty();

    let trigger_rate_v1 = if has_prompts {
        v1_results.iter().filter(|r| r.triggered).count() as f64 / v1_results.len() as f64 * 100.0
    } else {
        0.0
    };
    let trigger_rate_v2 = if has_prompts {
        v2_results.iter().filter(|r| r.triggered).count() as f64 / v2_results.len() as f64 * 100.0
    } else {
        0.0
    };

    let avg_quality_v1 = v1_results
        .iter()
        .map(|r| r.quality_score as f64)
        .sum::<f64>()
        / v1_results.len() as f64;
    let avg_quality_v2 = v2_results
        .iter()
        .map(|r| r.quality_score as f64)
        .sum::<f64>()
        / v2_results.len() as f64;

    let avg_tokens_v1 =
        v1_results.iter().map(|r| r.tokens_used as i64).sum::<i64>() / v1_results.len() as i64;
    let avg_tokens_v2 =
        v2_results.iter().map(|r| r.tokens_used as i64).sum::<i64>() / v2_results.len() as i64;

    let avg_latency_v1 =
        v1_results.iter().map(|r| r.latency_ms as i64).sum::<i64>() / v1_results.len() as i64;
    let avg_latency_v2 =
        v2_results.iter().map(|r| r.latency_ms as i64).sum::<i64>() / v2_results.len() as i64;

    let comparison = CompareMetrics {
        trigger_rate_delta: trigger_rate_v2 - trigger_rate_v1,
        quality_score_delta: avg_quality_v2 - avg_quality_v1,
        token_cost_delta: avg_tokens_v2 - avg_tokens_v1,
        latency_delta_ms: avg_latency_v2 - avg_latency_v1,
    };

    // 6. Determine recommendation
    let mut v2_wins = 0i32;
    let mut v1_wins = 0i32;

    if comparison.quality_score_delta > 0.0 {
        v2_wins += 2;
    } else if comparison.quality_score_delta < 0.0 {
        v1_wins += 2;
    }
    if comparison.token_cost_delta < 0 {
        v2_wins += 1;
    } else if comparison.token_cost_delta > 0 {
        v1_wins += 1;
    }
    if has_prompts {
        if comparison.trigger_rate_delta > 0.0 {
            v2_wins += 2;
        } else if comparison.trigger_rate_delta < 0.0 {
            v1_wins += 2;
        }
        if comparison.latency_delta_ms < 0 {
            v2_wins += 1;
        } else if comparison.latency_delta_ms > 0 {
            v1_wins += 1;
        }
    }

    let (recommendation, reasoning) = if v2_wins > v1_wins {
        (
            Recommendation::V2,
            "v2 scores better across the compared metrics.".to_string(),
        )
    } else if v1_wins > v2_wins {
        (
            Recommendation::V1,
            "v1 scores better across the compared metrics.".to_string(),
        )
    } else {
        (
            Recommendation::Inconclusive,
            "Both versions perform similarly across the compared metrics.".to_string(),
        )
    };

    let compare_result = CompareResult {
        v1_results,
        v2_results,
        comparison,
        recommendation,
        reasoning,
    };

    // 7. Output
    if json {
        println!("{}", serde_json::to_string_pretty(&compare_result)?);
    } else {
        print_table(
            &v1,
            &v2,
            avg_quality_v1,
            avg_quality_v2,
            avg_tokens_v1,
            avg_tokens_v2,
            if has_prompts {
                Some(trigger_rate_v1)
            } else {
                None
            },
            if has_prompts {
                Some(trigger_rate_v2)
            } else {
                None
            },
            if has_prompts {
                Some(avg_latency_v1)
            } else {
                None
            },
            if has_prompts {
                Some(avg_latency_v2)
            } else {
                None
            },
            &compare_result.recommendation,
            &compare_result.reasoning,
        );
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn print_table(
    v1_path: &Path,
    v2_path: &Path,
    quality_v1: f64,
    quality_v2: f64,
    tokens_v1: i64,
    tokens_v2: i64,
    trigger_v1: Option<f64>,
    trigger_v2: Option<f64>,
    latency_v1: Option<i64>,
    latency_v2: Option<i64>,
    recommendation: &Recommendation,
    reasoning: &str,
) {
    let v1_label = v1_path.file_name().and_then(|n| n.to_str()).unwrap_or("v1");
    let v2_label = v2_path.file_name().and_then(|n| n.to_str()).unwrap_or("v2");

    println!();
    println!("Comparing {} vs {}", v1_path.display(), v2_path.display());
    println!();

    // Header
    println!(
        "{:>14} \u{2502} {:>8} \u{2502} {:>8} \u{2502} {:>8}",
        "", v1_label, v2_label, "Delta"
    );
    println!(
        "\u{2500}{}\u{2500}\u{253C}\u{2500}{}\u{2500}\u{253C}\u{2500}{}\u{2500}\u{253C}\u{2500}{}",
        "\u{2500}".repeat(14),
        "\u{2500}".repeat(8),
        "\u{2500}".repeat(8),
        "\u{2500}".repeat(8)
    );

    // Quality
    let quality_delta = quality_v2 - quality_v1;
    println!(
        "{:>14} \u{2502} {:>8.0} \u{2502} {:>8.0} \u{2502} {:>+8.0}",
        "Quality", quality_v1, quality_v2, quality_delta
    );

    // Tokens
    let token_delta = tokens_v2 - tokens_v1;
    println!(
        "{:>14} \u{2502} {:>8} \u{2502} {:>8} \u{2502} {:>+8}",
        "Tokens", tokens_v1, tokens_v2, token_delta
    );

    // Trigger Rate
    match (trigger_v1, trigger_v2) {
        (Some(t1), Some(t2)) => {
            let delta = t2 - t1;
            println!(
                "{:>14} \u{2502} {:>7.1}% \u{2502} {:>7.1}% \u{2502} {:>+7.1}%",
                "Trigger Rate", t1, t2, delta
            );
        }
        _ => {
            println!(
                "{:>14} \u{2502} {:>8} \u{2502} {:>8} \u{2502} {:>8}",
                "Trigger Rate", "N/A", "N/A", "N/A"
            );
        }
    }

    // Latency
    match (latency_v1, latency_v2) {
        (Some(l1), Some(l2)) => {
            let delta = l2 - l1;
            println!(
                "{:>14} \u{2502} {:>6}ms \u{2502} {:>6}ms \u{2502} {:>+6}ms",
                "Latency (p50)", l1, l2, delta
            );
        }
        _ => {
            println!(
                "{:>14} \u{2502} {:>8} \u{2502} {:>8} \u{2502} {:>8}",
                "Latency (p50)", "N/A", "N/A", "N/A"
            );
        }
    }

    println!();

    // Recommendation
    let rec_str = match recommendation {
        Recommendation::V1 => "\x1b[32mRecommend: v1\x1b[0m",
        Recommendation::V2 => "\x1b[32mRecommend: v2\x1b[0m",
        Recommendation::Inconclusive => "\x1b[33mInconclusive\x1b[0m",
    };
    println!("{}", rec_str);
    println!("{}", reasoning);
}
