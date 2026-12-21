//! # pruf-core
//!
//! Tell developers whether their Claude Agent Skill will load and fire: the
//! engine behind the `pruf` CLI, its WebAssembly playground and the
//! AgentSkillsPro API.
//!
//! ```no_run
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let skill = pruf_core::parse_skill(&std::fs::read_to_string("SKILL.md")?)?;
//!
//! // Will Claude load it, and how well does the description work?
//! let lint = pruf_core::lint_skill(&skill, &pruf_core::LintConfig::default());
//! println!("valid: {}, quality: {}/100", lint.valid, lint.quality_score);
//!
//! // Will it fire for this prompt? If not, why, and what description would?
//! let d = pruf_core::why_not(&skill, "review my pull request", &[]);
//! println!("{:?}: {}", d.failure_mode, d.explanation);
//! # Ok(())
//! # }
//! ```

pub mod compare;
pub mod competition;
pub mod diagnose;
pub mod error;
pub mod lint;
pub mod load;
pub mod parser;
pub mod rewrite;
pub mod scoring;
pub mod token;
pub mod trace;
pub mod types;

pub use compare::{CompareSide, compare};
pub use competition::{SkillArena, SkillChoice};
pub use diagnose::{Competitor, Conflict, find_conflicts, why_not};
pub use error::PrufError;
pub use lint::{LintConfig, LintResult, lint_skill, lint_skill_at};
pub use load::load_skill;
pub use parser::parse_skill;
pub use rewrite::{RewriteSuggestion, apply_suggestion, suggest_rewrite};
pub use scoring::{
    Coverage, keyword_overlap, overlap_above_threshold, prompt_coverage, semantic_overlap,
    skill_overlap, skill_text,
};
pub use token::count_tokens;
pub use types::{
    CompareMetrics, CompareResult, DecisionNode, DecisionOutcome, DiagnoseResult, FailureMode,
    Frontmatter, Recommendation, SideStats, Skill, SkillMetadata, SkillResult, TraceResult,
};
