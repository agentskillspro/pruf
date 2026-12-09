//! Execution tracing

use crate::types::{DecisionNode, DecisionOutcome, TraceResult};
use std::time::Instant;

/// Builder for constructing trace results
pub struct TraceBuilder {
    start_time: Instant,
    decision_trace: Vec<DecisionNode>,
    context_injected: Vec<String>,
    triggered: bool,
    trigger_reason: Option<String>,
    output: String,
    downstream_skills: Vec<String>,
    tokens_consumed: usize,
}

impl TraceBuilder {
    /// Create a new trace builder
    pub fn new() -> Self {
        Self {
            start_time: Instant::now(),
            decision_trace: Vec::new(),
            context_injected: Vec::new(),
            triggered: false,
            trigger_reason: None,
            output: String::new(),
            downstream_skills: Vec::new(),
            tokens_consumed: 0,
        }
    }

    /// Add a decision node to the trace
    pub fn add_decision(
        &mut self,
        step: impl Into<String>,
        outcome: DecisionOutcome,
        reason: impl Into<String>,
    ) {
        self.decision_trace.push(DecisionNode {
            step: step.into(),
            outcome,
            reason: reason.into(),
            metadata: std::collections::HashMap::new(),
        });
    }

    /// Add a decision node with metadata
    pub fn add_decision_with_metadata(
        &mut self,
        step: impl Into<String>,
        outcome: DecisionOutcome,
        reason: impl Into<String>,
        metadata: std::collections::HashMap<String, serde_json::Value>,
    ) {
        self.decision_trace.push(DecisionNode {
            step: step.into(),
            outcome,
            reason: reason.into(),
            metadata,
        });
    }

    /// Record that the skill was triggered
    pub fn set_triggered(&mut self, reason: impl Into<String>) {
        self.triggered = true;
        self.trigger_reason = Some(reason.into());
    }

    /// Record that the skill was not triggered
    pub fn set_not_triggered(&mut self, reason: impl Into<String>) {
        self.triggered = false;
        self.trigger_reason = Some(reason.into());
    }

    /// Add context that was injected
    pub fn add_context(&mut self, context: impl Into<String>) {
        self.context_injected.push(context.into());
    }

    /// Set the output
    pub fn set_output(&mut self, output: impl Into<String>) {
        self.output = output.into();
    }

    /// Add a downstream skill
    pub fn add_downstream_skill(&mut self, skill: impl Into<String>) {
        self.downstream_skills.push(skill.into());
    }

    /// Set tokens consumed
    pub fn set_tokens_consumed(&mut self, tokens: usize) {
        self.tokens_consumed = tokens;
    }

    /// Build the final trace result
    pub fn build(self) -> TraceResult {
        TraceResult {
            triggered: self.triggered,
            trigger_reason: self.trigger_reason,
            context_injected: self.context_injected,
            tokens_consumed: self.tokens_consumed,
            output: self.output,
            downstream_skills: self.downstream_skills,
            latency_ms: self.start_time.elapsed().as_millis() as u64,
            decision_trace: self.decision_trace,
        }
    }
}

impl Default for TraceBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_trace_builder() {
        let mut builder = TraceBuilder::new();

        builder.add_decision(
            "parse_skill",
            DecisionOutcome::Pass,
            "Skill parsed successfully",
        );
        builder.add_decision(
            "match_trigger",
            DecisionOutcome::Pass,
            "Prompt matches trigger 'review'",
        );
        builder.set_triggered("Trigger matched");
        builder.add_context("User prompt: Please review this code");
        builder.set_output("Code review completed");
        builder.set_tokens_consumed(150);

        let trace = builder.build();

        assert!(trace.triggered);
        assert_eq!(trace.decision_trace.len(), 2);
        assert_eq!(trace.tokens_consumed, 150);
    }

    #[test]
    fn test_trace_builder_multiple_decisions() {
        let mut builder = TraceBuilder::new();

        builder.add_decision("step_1", DecisionOutcome::Pass, "Step 1 passed");
        builder.add_decision("step_2", DecisionOutcome::Pass, "Step 2 passed");
        builder.add_decision("step_3", DecisionOutcome::Fail, "Step 3 failed");
        builder.add_decision("step_4", DecisionOutcome::Skip, "Step 4 skipped");
        builder.add_decision("step_5", DecisionOutcome::Pass, "Step 5 passed");

        let trace = builder.build();

        assert_eq!(trace.decision_trace.len(), 5);
        assert_eq!(trace.decision_trace[0].step, "step_1");
        assert_eq!(trace.decision_trace[2].outcome, DecisionOutcome::Fail);
        assert_eq!(trace.decision_trace[3].outcome, DecisionOutcome::Skip);
        assert_eq!(trace.decision_trace[4].outcome, DecisionOutcome::Pass);
    }

    #[test]
    fn test_trace_builder_mixed_outcomes() {
        let mut builder = TraceBuilder::new();

        builder.add_decision("parse", DecisionOutcome::Pass, "Parsed OK");
        builder.add_decision("validate", DecisionOutcome::Fail, "Validation failed");
        builder.add_decision("fallback", DecisionOutcome::Skip, "Skipped fallback");

        builder.set_not_triggered("Validation failed");

        let trace = builder.build();

        assert!(!trace.triggered);
        assert_eq!(trace.trigger_reason, Some("Validation failed".to_string()));
        assert_eq!(trace.decision_trace.len(), 3);

        let outcomes: Vec<DecisionOutcome> =
            trace.decision_trace.iter().map(|d| d.outcome).collect();
        assert_eq!(
            outcomes,
            vec![
                DecisionOutcome::Pass,
                DecisionOutcome::Fail,
                DecisionOutcome::Skip
            ]
        );
    }

    #[test]
    fn test_trace_builder_latency_non_negative() {
        let builder = TraceBuilder::new();
        let trace = builder.build();

        // Latency should be a non-negative value (elapsed time)
        // Since build() happens right after new(), it should be very small
        assert!(
            trace.latency_ms < 1000,
            "Latency should be small, got {}ms",
            trace.latency_ms
        );
    }

    #[test]
    fn test_trace_builder_downstream_skills() {
        let mut builder = TraceBuilder::new();

        builder.add_downstream_skill("skill-a");
        builder.add_downstream_skill("skill-b");
        builder.set_triggered("Matched");
        builder.set_output("Done");

        let trace = builder.build();

        assert_eq!(trace.downstream_skills, vec!["skill-a", "skill-b"]);
    }

    #[test]
    fn test_trace_builder_multiple_contexts() {
        let mut builder = TraceBuilder::new();

        builder.add_context("Context line 1");
        builder.add_context("Context line 2");
        builder.add_context("Context line 3");

        let trace = builder.build();

        assert_eq!(trace.context_injected.len(), 3);
        assert_eq!(trace.context_injected[0], "Context line 1");
    }

    #[test]
    fn test_trace_builder_default() {
        let builder = TraceBuilder::default();
        let trace = builder.build();

        assert!(!trace.triggered);
        assert!(trace.trigger_reason.is_none());
        assert!(trace.context_injected.is_empty());
        assert_eq!(trace.tokens_consumed, 0);
        assert!(trace.output.is_empty());
        assert!(trace.downstream_skills.is_empty());
        assert!(trace.decision_trace.is_empty());
    }

    #[test]
    fn test_trace_builder_with_metadata() {
        let mut builder = TraceBuilder::new();

        let mut meta = std::collections::HashMap::new();
        meta.insert("score".to_string(), serde_json::json!(0.95));
        meta.insert("model".to_string(), serde_json::json!("gpt-4"));

        builder.add_decision_with_metadata(
            "scoring",
            DecisionOutcome::Pass,
            "High confidence match",
            meta,
        );

        let trace = builder.build();

        assert_eq!(trace.decision_trace.len(), 1);
        let node = &trace.decision_trace[0];
        assert_eq!(node.step, "scoring");
        assert_eq!(
            node.metadata.get("score").unwrap(),
            &serde_json::json!(0.95)
        );
        assert_eq!(
            node.metadata.get("model").unwrap(),
            &serde_json::json!("gpt-4")
        );
    }
}
