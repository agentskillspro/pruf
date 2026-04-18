//! Corpus types

use serde::{Deserialize, Serialize};

/// A generated test corpus for a skill
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Corpus {
    /// Skill name
    pub skill_name: String,

    /// Explicit trigger prompts (direct invocations like "/skill" or "use skill")
    pub explicit_triggers: Vec<Prompt>,

    /// Implicit trigger prompts (contextual use cases)
    pub implicit_triggers: Vec<Prompt>,

    /// Negative prompts (should NOT trigger the skill)
    pub negative_triggers: Vec<Prompt>,

    /// Edge case prompts (boundary conditions)
    pub edge_cases: Vec<Prompt>,

    /// Boundary prompts (ambiguous between target and competitor skills)
    #[serde(default)]
    pub boundary_prompts: Vec<Prompt>,
}

impl Corpus {
    /// Get all prompts as an iterator
    pub fn all_prompts(&self) -> impl Iterator<Item = &Prompt> {
        self.explicit_triggers
            .iter()
            .chain(self.implicit_triggers.iter())
            .chain(self.negative_triggers.iter())
            .chain(self.edge_cases.iter())
            .chain(self.boundary_prompts.iter())
    }

    /// Get total count of prompts
    pub fn total_count(&self) -> usize {
        self.explicit_triggers.len()
            + self.implicit_triggers.len()
            + self.negative_triggers.len()
            + self.edge_cases.len()
            + self.boundary_prompts.len()
    }
}

/// A single test prompt
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Prompt {
    /// The prompt text
    pub text: String,

    /// Category of the prompt
    pub category: PromptCategory,

    /// Whether this prompt should trigger the skill
    pub expected_trigger: bool,

    /// Model that generated this prompt
    pub generated_by: String,

    /// Any metadata about the prompt
    pub metadata: Option<serde_json::Value>,
}

/// Category of a test prompt
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum PromptCategory {
    /// Direct invocation (e.g., "/skill" or "use the X skill")
    Explicit,

    /// Contextual use (situation where skill should help)
    Implicit,

    /// Should NOT trigger (similar but different intent)
    Negative,

    /// Boundary condition or unusual input
    EdgeCase,

    /// Ambiguous between target and a competitor skill
    Boundary,
}

impl std::fmt::Display for PromptCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PromptCategory::Explicit => write!(f, "explicit"),
            PromptCategory::Implicit => write!(f, "implicit"),
            PromptCategory::Negative => write!(f, "negative"),
            PromptCategory::EdgeCase => write!(f, "edge_case"),
            PromptCategory::Boundary => write!(f, "boundary"),
        }
    }
}
