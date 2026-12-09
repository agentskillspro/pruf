//! Comparison of two skill versions, shared by `pruf compare` and the MCP
//! `skill_compare` tool so both produce the same numbers and verdict.
//!
//! Units:
//! - rates (`trigger_rate`, `trigger_rate_delta`) are fractions in `0.0..=1.0`
//!   (deltas in `-1.0..=1.0`); render them as percent / percentage points;
//! - quality is lint score points (0-100);
//! - tokens are counts, latency is milliseconds.
//!
//! Runtime metrics only use prompts where *both* versions ran successfully,
//! so a failed run never looks fast, cheap or "didn't trigger". Every
//! test prompt is assumed to be one the skill should fire on, so a higher
//! trigger rate is better.

use crate::types::{CompareMetrics, CompareResult, Recommendation, SideStats, SkillResult};

/// Weight of each metric in the recommendation. Behaviour (does it fire) and
/// lint quality matter more than size and speed.
pub const WEIGHT_QUALITY: i32 = 2;
pub const WEIGHT_TRIGGER_RATE: i32 = 2;
pub const WEIGHT_TOKENS: i32 = 1;
pub const WEIGHT_LATENCY: i32 = 1;

/// Below this share of successful runs (per version) the runtime half of the
/// comparison is not trustworthy and the verdict is inconclusive.
pub const MIN_SUCCESS_SHARE: f64 = 0.5;

/// Trigger-rate changes smaller than this (fraction) count as a tie.
const RATE_EPSILON: f64 = 1e-9;

/// One version's inputs to the comparison.
#[derive(Debug, Clone)]
pub struct CompareSide {
    /// Lint quality score (0-100).
    pub quality_score: u8,
    /// Static size of the SKILL.md in tokens.
    pub skill_tokens: usize,
    /// One result per test prompt, in prompt order. Empty when no prompts were run.
    pub results: Vec<SkillResult>,
}

/// Compare two versions. `v1.results` and `v2.results` must be in the same
/// prompt order; results are paired by index.
pub fn compare(v1: CompareSide, v2: CompareSide) -> CompareResult {
    let ran = !v1.results.is_empty() || !v2.results.is_empty();
    let paired: Vec<(&SkillResult, &SkillResult)> = v1
        .results
        .iter()
        .zip(&v2.results)
        .filter(|(a, b)| a.error.is_none() && b.error.is_none())
        .collect();

    let s1 = side_stats(&v1, paired.iter().map(|(a, _)| *a));
    let s2 = side_stats(&v2, paired.iter().map(|(_, b)| *b));

    let runtime_ok = ran && sufficient(&s1) && sufficient(&s2) && !paired.is_empty();
    let delta = |a: Option<f64>, b: Option<f64>| a.zip(b).map(|(a, b)| b - a);
    let delta_i = |a: Option<i64>, b: Option<i64>| a.zip(b).map(|(a, b)| b - a);

    let comparison = CompareMetrics {
        quality_score_delta: f64::from(v2.quality_score) - f64::from(v1.quality_score),
        skill_tokens_delta: v2.skill_tokens as i64 - v1.skill_tokens as i64,
        trigger_rate_delta: runtime_ok
            .then(|| delta(s1.trigger_rate, s2.trigger_rate))
            .flatten(),
        run_tokens_delta: runtime_ok
            .then(|| delta_i(s1.avg_tokens, s2.avg_tokens))
            .flatten(),
        latency_delta_ms: runtime_ok
            .then(|| delta_i(s1.avg_latency_ms, s2.avg_latency_ms))
            .flatten(),
    };

    let (recommendation, reasoning) = if ran && !runtime_ok {
        (
            Recommendation::Inconclusive,
            format!(
                "Not enough successful runs to compare behaviour (v1: {}/{} ok, v2: {}/{} ok, {} prompt(s) where both ran). Fix the failing runs and try again.",
                s1.successful_runs,
                s1.runs,
                s2.successful_runs,
                s2.runs,
                paired.len()
            ),
        )
    } else {
        recommend(&comparison)
    };

    CompareResult {
        v1_results: v1.results,
        v2_results: v2.results,
        v1: s1,
        v2: s2,
        comparison,
        recommendation,
        reasoning,
    }
}

fn sufficient(s: &SideStats) -> bool {
    s.runs > 0 && s.successful_runs as f64 / s.runs as f64 >= MIN_SUCCESS_SHARE
}

fn side_stats<'a>(side: &CompareSide, paired: impl Iterator<Item = &'a SkillResult>) -> SideStats {
    let runs = side.results.len();
    let successful_runs = side.results.iter().filter(|r| r.error.is_none()).count();
    let paired: Vec<&SkillResult> = paired.collect();
    let n = paired.len();
    let avg = |f: fn(&SkillResult) -> i64| -> Option<i64> {
        (n > 0).then(|| paired.iter().map(|r| f(r)).sum::<i64>() / n as i64)
    };
    SideStats {
        quality_score: side.quality_score,
        skill_tokens: side.skill_tokens,
        runs,
        successful_runs,
        failed_runs: runs - successful_runs,
        compared_runs: n,
        trigger_rate: (n > 0)
            .then(|| paired.iter().filter(|r| r.triggered).count() as f64 / n as f64),
        avg_tokens: avg(|r| r.tokens_used as i64),
        avg_latency_ms: avg(|r| r.latency_ms as i64),
    }
}

/// Weighted vote over the measured deltas.
fn recommend(m: &CompareMetrics) -> (Recommendation, String) {
    let mut v1 = 0;
    let mut v2 = 0;
    let mut reasons = Vec::new();
    let mut vote = |delta: f64, higher_is_better: bool, weight: i32, what: String| {
        if delta == 0.0 {
            return;
        }
        if (delta > 0.0) == higher_is_better {
            v2 += weight;
        } else {
            v1 += weight;
        }
        reasons.push(what);
    };

    vote(
        m.quality_score_delta,
        true,
        WEIGHT_QUALITY,
        format!("quality {:+.0} points", m.quality_score_delta),
    );
    if let Some(d) = m.trigger_rate_delta.filter(|d| d.abs() > RATE_EPSILON) {
        vote(
            d,
            true,
            WEIGHT_TRIGGER_RATE,
            format!("trigger rate {:+.1} pp", d * 100.0),
        );
    }
    // Run tokens are what users pay for; fall back to the static size when
    // nothing ran.
    match m.run_tokens_delta {
        Some(d) => vote(
            d as f64,
            false,
            WEIGHT_TOKENS,
            format!("tokens per run {d:+}"),
        ),
        None => vote(
            m.skill_tokens_delta as f64,
            false,
            WEIGHT_TOKENS,
            format!("skill size {:+} tokens", m.skill_tokens_delta),
        ),
    }
    if let Some(d) = m.latency_delta_ms {
        vote(d as f64, false, WEIGHT_LATENCY, format!("latency {d:+} ms"));
    }

    let detail = if reasons.is_empty() {
        "no measured differences".to_string()
    } else {
        format!("v2 vs v1: {}", reasons.join(", "))
    };
    match v2.cmp(&v1) {
        std::cmp::Ordering::Greater => {
            (Recommendation::V2, format!("v2 scores better ({detail})."))
        }
        std::cmp::Ordering::Less => (Recommendation::V1, format!("v1 scores better ({detail}).")),
        std::cmp::Ordering::Equal => (
            Recommendation::Inconclusive,
            format!("No clear winner ({detail})."),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(triggered: bool, tokens: usize, latency: u64) -> SkillResult {
        SkillResult {
            prompt: "p".into(),
            triggered,
            quality_score: 0,
            tokens_used: tokens,
            latency_ms: latency,
            output: String::new(),
            error: None,
        }
    }

    fn failed() -> SkillResult {
        SkillResult {
            error: Some("agent exited 1".into()),
            ..ok(false, 0, 0)
        }
    }

    fn side(quality: u8, results: Vec<SkillResult>) -> CompareSide {
        CompareSide {
            quality_score: quality,
            skill_tokens: 100,
            results,
        }
    }

    #[test]
    fn rates_are_fractions() {
        let r = compare(
            side(80, vec![ok(false, 10, 10), ok(true, 10, 10)]),
            side(80, vec![ok(true, 10, 10), ok(true, 10, 10)]),
        );
        assert_eq!(r.v1.trigger_rate, Some(0.5));
        assert_eq!(r.v2.trigger_rate, Some(1.0));
        assert_eq!(r.comparison.trigger_rate_delta, Some(0.5));
        assert_eq!(r.recommendation, Recommendation::V2);
        assert!(r.reasoning.contains("+50.0 pp"), "{}", r.reasoning);
    }

    #[test]
    fn failed_runs_do_not_look_fast_or_cheap() {
        // v2's failure would have averaged latency/tokens down to look better.
        let r = compare(
            side(
                80,
                vec![
                    ok(true, 100, 1000),
                    ok(true, 100, 1000),
                    ok(true, 100, 1000),
                ],
            ),
            side(80, vec![ok(true, 100, 1000), ok(true, 100, 1000), failed()]),
        );
        assert_eq!(r.v2.failed_runs, 1);
        assert_eq!(r.v2.compared_runs, 2);
        assert_eq!(r.comparison.latency_delta_ms, Some(0));
        assert_eq!(r.comparison.run_tokens_delta, Some(0));
        assert_eq!(r.comparison.trigger_rate_delta, Some(0.0));
        assert_eq!(r.recommendation, Recommendation::Inconclusive);
    }

    #[test]
    fn mostly_failed_runs_are_inconclusive() {
        let r = compare(
            side(60, vec![ok(true, 1, 1), ok(true, 1, 1)]),
            side(90, vec![failed(), failed()]),
        );
        assert_eq!(r.recommendation, Recommendation::Inconclusive);
        assert_eq!(r.comparison.trigger_rate_delta, None);
        assert_eq!(r.comparison.latency_delta_ms, None);
        assert!(r.reasoning.contains("v2: 0/2 ok"), "{}", r.reasoning);
    }

    #[test]
    fn static_only_uses_quality_and_size() {
        let mut a = side(60, vec![]);
        a.skill_tokens = 500;
        let r = compare(a, side(70, vec![]));
        assert_eq!(r.comparison.trigger_rate_delta, None);
        assert_eq!(r.comparison.skill_tokens_delta, -400);
        assert_eq!(r.recommendation, Recommendation::V2);
    }

    #[test]
    fn quality_outweighs_latency() {
        let r = compare(
            side(90, vec![ok(true, 10, 100)]),
            side(80, vec![ok(true, 10, 50)]),
        );
        assert_eq!(r.recommendation, Recommendation::V1);
    }
}
