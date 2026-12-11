//! Core types for Pruf

use serde::{Deserialize, Serialize};

/// Parsed skill from SKILL.md
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Skill {
    /// Skill name (from frontmatter or first heading)
    pub name: String,

    /// Skill description
    pub description: Option<String>,

    /// Skill author
    pub author: Option<String>,

    /// Skill version
    pub version: Option<String>,

    /// Full markdown content
    pub content: String,

    /// Parsed metadata from frontmatter
    pub metadata: SkillMetadata,

    /// Token count
    pub token_count: usize,

    /// What the frontmatter itself declared, as opposed to values inferred
    /// from the body. Claude only reads the frontmatter.
    #[serde(default)]
    pub frontmatter: Frontmatter,

    /// The SKILL.md this was parsed from, when it came from disk. Runtime
    /// tests install that file and its directory as-is.
    #[serde(skip)]
    pub source_path: Option<std::path::PathBuf>,
}

/// Which required fields the YAML frontmatter declared.
///
/// Defaults to "all present" so programmatically built skills aren't flagged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frontmatter {
    pub present: bool,
    pub name: bool,
    pub description: bool,
    /// Lines in the file before the first line of [`Skill::content`], so
    /// body-relative line numbers can be reported as file line numbers.
    #[serde(default)]
    pub body_line_offset: usize,
}

impl Default for Frontmatter {
    fn default() -> Self {
        Self {
            present: true,
            name: true,
            description: true,
            body_line_offset: 0,
        }
    }
}

/// Metadata extracted from SKILL.md frontmatter
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SkillMetadata {
    /// Skill triggers (keywords that should activate the skill)
    pub triggers: Vec<String>,

    /// Tools the skill requires
    pub tools: Vec<String>,

    /// Environment variables needed
    pub env_vars: Vec<String>,

    /// Dependencies on other skills
    pub dependencies: Vec<String>,

    /// Tags for categorization
    pub tags: Vec<String>,

    /// Custom metadata fields
    #[serde(flatten)]
    pub custom: std::collections::HashMap<String, serde_json::Value>,
}

/// Result of tracing a skill execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceResult {
    /// Whether the skill was triggered
    pub triggered: bool,

    /// Why the skill triggered (or didn't)
    pub trigger_reason: Option<String>,

    /// Context that was injected into the skill
    pub context_injected: Vec<String>,

    /// Number of tokens consumed
    pub tokens_consumed: usize,

    /// Skill output
    pub output: String,

    /// Skills that received output from this skill
    pub downstream_skills: Vec<String>,

    /// Execution latency in milliseconds
    pub latency_ms: u64,

    /// Full decision trace
    pub decision_trace: Vec<DecisionNode>,
}

/// A single decision node in the execution trace
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionNode {
    /// Step name
    pub step: String,

    /// Outcome of this step
    pub outcome: DecisionOutcome,

    /// Reason for the outcome
    pub reason: String,

    /// Additional metadata
    pub metadata: std::collections::HashMap<String, serde_json::Value>,
}

/// Outcome of a decision step
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DecisionOutcome {
    Pass,
    Fail,
    Skip,
}

/// Diagnosis of why a skill didn't fire
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnoseResult {
    /// The failure mode detected
    pub failure_mode: FailureMode,

    /// Human-readable explanation
    pub explanation: String,

    /// Share of the prompt's key words that the skill's name and description
    /// use (0.0 - 1.0). A heuristic, not a measurement of the agent.
    pub semantic_overlap_score: f64,

    /// Prompt words the name and description already use.
    #[serde(default)]
    pub matched_terms: Vec<String>,

    /// Prompt words the name and description don't use: what to add.
    #[serde(default)]
    pub missing_terms: Vec<String>,

    /// Skills that competed for the trigger
    pub competing_skills: Vec<String>,

    /// Suggested rewrite for the skill description
    pub suggested_rewrite: Option<String>,
}

/// Why a skill didn't fire
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum FailureMode {
    /// Skill description doesn't match the prompt
    DescriptionMismatch,

    /// Another skill took priority
    TriggerCollision,

    /// Skill exceeded token budget
    TokenBudgetExceeded,

    /// No static reason found: the description matches the prompt, so if the
    /// skill still didn't fire the agent chose not to use it
    AgentChoseNotTo,

    /// SKILL.md has syntax errors
    SyntaxError,

    /// The skill fails lint checks, so it may not load or match at all
    InvalidSkill,

    /// `disable-model-invocation: true`: only the user can invoke it
    ModelInvocationDisabled,

    /// Unknown failure mode
    Unknown,
}

/// Result of comparing two skill versions. Built by [`crate::compare::compare`];
/// see that module for units and the recommendation policy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareResult {
    /// Results for version 1, one per prompt
    pub v1_results: Vec<SkillResult>,

    /// Results for version 2, one per prompt
    pub v2_results: Vec<SkillResult>,

    /// Summary for version 1
    #[serde(default)]
    pub v1: SideStats,

    /// Summary for version 2
    #[serde(default)]
    pub v2: SideStats,

    /// Comparison metrics (v2 minus v1)
    pub comparison: CompareMetrics,

    /// Recommendation
    pub recommendation: Recommendation,

    /// Reasoning for the recommendation
    pub reasoning: String,
}

/// Result of a single skill execution
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillResult {
    /// Prompt used
    pub prompt: String,

    /// Whether the skill triggered (meaningless when `error` is set)
    pub triggered: bool,

    /// Quality score (0-100)
    pub quality_score: u8,

    /// Tokens used
    pub tokens_used: usize,

    /// Latency in milliseconds
    pub latency_ms: u64,

    /// Output produced
    pub output: String,

    /// Why the run failed. Failed runs are left out of every runtime metric.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// One version's side of a comparison.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SideStats {
    /// Lint quality score (0-100)
    pub quality_score: u8,

    /// Static SKILL.md size in tokens
    pub skill_tokens: usize,

    /// Prompts run
    pub runs: usize,

    /// Runs that completed
    pub successful_runs: usize,

    /// Runs that errored
    pub failed_runs: usize,

    /// Runs used for the runtime metrics: prompts where both versions succeeded
    pub compared_runs: usize,

    /// Share of compared runs where the skill fired, 0.0-1.0
    pub trigger_rate: Option<f64>,

    /// Mean tokens per compared run
    pub avg_tokens: Option<i64>,

    /// Mean latency per compared run (ms)
    pub avg_latency_ms: Option<i64>,
}

/// Comparison metrics between two skill versions (v2 minus v1). Runtime
/// deltas are `None` when no prompts ran or too many runs failed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareMetrics {
    /// Change in trigger rate as a fraction (-1.0..=1.0); x100 for percentage points
    pub trigger_rate_delta: Option<f64>,

    /// Change in lint quality score (points)
    pub quality_score_delta: f64,

    /// Change in static SKILL.md size (tokens)
    pub skill_tokens_delta: i64,

    /// Change in mean tokens per run
    pub run_tokens_delta: Option<i64>,

    /// Change in mean latency per run (ms)
    pub latency_delta_ms: Option<i64>,
}

/// Recommendation from comparison
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Recommendation {
    V1,
    V2,
    Inconclusive,
}
