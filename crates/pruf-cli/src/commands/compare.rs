//! Compare command - compare two skill versions side-by-side

use anstream::println;
use anyhow::{Context, Result};
use pruf_core::{
    CompareResult, CompareSide, LintConfig, Recommendation, SkillResult, compare, lint_skill,
    parse_skill,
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

    // 4. Execute both skills against prompts if provided. A failed run is
    // recorded as an error, never as "didn't trigger".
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
            r1.push(run_one(harness.as_ref(), &skill_v1, prompt, lint_v1.quality_score).await);
            r2.push(run_one(harness.as_ref(), &skill_v2, prompt, lint_v2.quality_score).await);
        }
        (r1, r2)
    } else {
        (Vec::new(), Vec::new())
    };

    // 5. Compare with the engine shared with the MCP `skill_compare` tool.
    let compare_result = compare(
        CompareSide {
            quality_score: lint_v1.quality_score,
            skill_tokens: skill_v1.token_count,
            results: v1_results,
        },
        CompareSide {
            quality_score: lint_v2.quality_score,
            skill_tokens: skill_v2.token_count,
            results: v2_results,
        },
    );

    // 6. Output
    if json {
        println!("{}", serde_json::to_string_pretty(&compare_result)?);
    } else {
        print_table(&v1, &v2, &compare_result);
    }

    Ok(())
}

async fn run_one(
    harness: &(dyn pruf_harness::Harness + Send + Sync),
    skill: &pruf_core::Skill,
    prompt: &str,
    quality_score: u8,
) -> SkillResult {
    match harness.execute_skill(skill, prompt).await {
        Ok(res) => SkillResult {
            prompt: prompt.to_string(),
            triggered: res.triggered,
            quality_score,
            tokens_used: res.tokens_used,
            latency_ms: res.latency_ms,
            output: res.output,
            error: None,
        },
        Err(e) => SkillResult {
            prompt: prompt.to_string(),
            triggered: false,
            quality_score,
            tokens_used: 0,
            latency_ms: 0,
            output: String::new(),
            error: Some(format!("{e:#}")),
        },
    }
}

/// Width of each value column in the text table.
const COL: usize = 12;

fn print_table(v1_path: &Path, v2_path: &Path, r: &CompareResult) {
    // Skills are usually <name>/SKILL.md, so label columns by directory,
    // shortened to fit the column.
    let label = |p: &Path, fallback: &str| -> String {
        let name = p
            .parent()
            .and_then(|d| d.file_name())
            .and_then(|n| n.to_str())
            .unwrap_or(fallback);
        if name.chars().count() > COL {
            format!("{}\u{2026}", name.chars().take(COL - 1).collect::<String>())
        } else {
            name.to_string()
        }
    };
    let (mut v1_label, mut v2_label) = (label(v1_path, "v1"), label(v2_path, "v2"));
    if v1_label == v2_label {
        (v1_label, v2_label) = ("v1".into(), "v2".into());
    }
    let (a, b, m) = (&r.v1, &r.v2, &r.comparison);
    let na = || "N/A".to_string();

    println!();
    println!("Comparing {} vs {}", v1_path.display(), v2_path.display());
    println!();
    row("", &v1_label, &v2_label, "Delta");
    let rule = "\u{2500}".repeat(COL + 2);
    println!(
        "{}\u{253C}{rule}\u{253C}{rule}\u{253C}{rule}",
        "\u{2500}".repeat(15)
    );
    row(
        "Quality",
        &a.quality_score.to_string(),
        &b.quality_score.to_string(),
        &format!("{:+.0}", m.quality_score_delta),
    );
    row(
        "Skill tokens",
        &a.skill_tokens.to_string(),
        &b.skill_tokens.to_string(),
        &format!("{:+}", m.skill_tokens_delta),
    );
    let pct = |x: Option<f64>| x.map_or_else(na, |x| format!("{:.1}%", x * 100.0));
    row(
        "Trigger rate",
        &pct(a.trigger_rate),
        &pct(b.trigger_rate),
        &m.trigger_rate_delta
            .map_or_else(na, |d| format!("{:+.1} pp", d * 100.0)),
    );
    let num = |x: Option<i64>, unit: &str| x.map_or_else(na, |x| format!("{x}{unit}"));
    let signed = |x: Option<i64>, unit: &str| x.map_or_else(na, |x| format!("{x:+}{unit}"));
    row(
        "Tokens/run",
        &num(a.avg_tokens, ""),
        &num(b.avg_tokens, ""),
        &signed(m.run_tokens_delta, ""),
    );
    row(
        "Latency (mean)",
        &num(a.avg_latency_ms, "ms"),
        &num(b.avg_latency_ms, "ms"),
        &signed(m.latency_delta_ms, "ms"),
    );
    if a.runs > 0 || b.runs > 0 {
        row(
            "Failed runs",
            &format!("{}/{}", a.failed_runs, a.runs),
            &format!("{}/{}", b.failed_runs, b.runs),
            "",
        );
    }
    println!();

    let rec_str = match r.recommendation {
        Recommendation::V1 => "\x1b[32mRecommend: v1\x1b[0m",
        Recommendation::V2 => "\x1b[32mRecommend: v2\x1b[0m",
        Recommendation::Inconclusive => "\x1b[33mInconclusive\x1b[0m",
    };
    println!("{rec_str}");
    println!("{}", r.reasoning);

    let errors: Vec<_> = r
        .v1_results
        .iter()
        .map(|x| ("v1", x))
        .chain(r.v2_results.iter().map(|x| ("v2", x)))
        .filter_map(|(v, x)| x.error.as_ref().map(|e| (v, &x.prompt, e)))
        .collect();
    if !errors.is_empty() {
        println!();
        println!("Failed runs (left out of the metrics):");
        for (v, prompt, e) in errors {
            println!("  {v} \"{prompt}\": {}", e.lines().next().unwrap_or(""));
        }
    }
}

fn row(name: &str, a: &str, b: &str, d: &str) {
    println!("{name:>14} \u{2502} {a:>COL$} \u{2502} {b:>COL$} \u{2502} {d:>COL$}");
}
