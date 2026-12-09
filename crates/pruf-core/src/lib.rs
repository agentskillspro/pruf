//! # pruf-core
//!
//! Core library for Pruf - SKILL.md parsing, linting, and tracing.
//!
//! This crate provides the foundational functionality for skill validation:
//! - SKILL.md parser (frontmatter + markdown)
//! - Static linter with configurable rules
//! - Token counting
//! - Quality scoring
//!
//! ## Example
//!
//! ```rust,ignore
//! use pruf_core::{parse_skill, lint_skill, LintConfig};
//!
//! let content = std::fs::read_to_string("SKILL.md")?;
//! let skill = parse_skill(&content)?;
//!
//! let config = LintConfig::default();
//! let results = lint_skill(&skill, &config);
//!
//! for error in results.errors {
//!     eprintln!("Error: {}", error);
//! }
//! ```

pub mod competition;
pub mod diagnose;
pub mod error;
pub mod lint;
pub mod parser;
pub mod rewrite;
pub mod scoring;
pub mod token;
pub mod trace;
pub mod types;

pub use competition::{SkillArena, SkillChoice};
pub use diagnose::{Competitor, Conflict, find_conflicts, why_not};
pub use error::PrufError;
pub use lint::{LintConfig, LintResult, lint_skill};
pub use parser::parse_skill;
pub use rewrite::{RewriteSuggestion, suggest_rewrite};
pub use scoring::{overlap_above_threshold, semantic_overlap, skill_overlap};
pub use token::count_tokens;
pub use types::{
    CompareMetrics, CompareResult, DecisionNode, DecisionOutcome, DiagnoseResult, FailureMode,
    Frontmatter, Recommendation, Skill, SkillMetadata, SkillResult, TraceResult,
};
