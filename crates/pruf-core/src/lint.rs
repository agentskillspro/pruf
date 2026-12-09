//! Skill linting

use crate::types::Skill;
use serde::{Deserialize, Serialize};

/// Configuration for the linter
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintConfig {
    /// Maximum allowed token count
    pub max_tokens: usize,

    /// Require a description
    pub require_description: bool,

    /// Require at least one trigger
    pub require_triggers: bool,

    /// Minimum description length
    pub min_description_length: usize,

    /// Maximum description length
    pub max_description_length: usize,

    /// Warn on missing author
    pub warn_missing_author: bool,

    /// Warn on missing version
    pub warn_missing_version: bool,
}

impl Default for LintConfig {
    fn default() -> Self {
        Self {
            max_tokens: 10000,
            require_description: true,
            require_triggers: false, // Many skills don't use explicit triggers
            min_description_length: 10,
            max_description_length: 500,
            warn_missing_author: true,
            warn_missing_version: false,
        }
    }
}

/// Result of linting a skill
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintResult {
    /// Whether the skill is valid (no errors)
    pub valid: bool,

    /// Lint errors (must fix)
    pub errors: Vec<LintError>,

    /// Lint warnings (should fix)
    pub warnings: Vec<LintWarning>,

    /// Token count
    pub token_count: usize,

    /// Quality score (0-100)
    pub quality_score: u8,
}

/// A lint error
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintError {
    /// Error code
    pub code: String,

    /// Error message
    pub message: String,

    /// Line number (if applicable)
    pub line: Option<usize>,
}

/// A lint warning
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintWarning {
    /// Warning code
    pub code: String,

    /// Warning message
    pub message: String,

    /// Line number (if applicable)
    pub line: Option<usize>,
}

/// Lint a skill against the configuration
pub fn lint_skill(skill: &Skill, config: &LintConfig) -> LintResult {
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    // Check token count
    if skill.token_count > config.max_tokens {
        errors.push(LintError {
            code: "E001".to_string(),
            message: format!(
                "Token count {} exceeds maximum {}",
                skill.token_count, config.max_tokens
            ),
            line: None,
        });
    }

    // Check description
    if config.require_description {
        match &skill.description {
            None => {
                errors.push(LintError {
                    code: "E002".to_string(),
                    message: "Missing description".to_string(),
                    line: None,
                });
            }
            Some(desc) => {
                if desc.len() < config.min_description_length {
                    errors.push(LintError {
                        code: "E003".to_string(),
                        message: format!(
                            "Description too short ({} chars, minimum {})",
                            desc.len(),
                            config.min_description_length
                        ),
                        line: None,
                    });
                }
                if desc.len() > config.max_description_length {
                    warnings.push(LintWarning {
                        code: "W001".to_string(),
                        message: format!(
                            "Description may be too long ({} chars, recommended max {})",
                            desc.len(),
                            config.max_description_length
                        ),
                        line: None,
                    });
                }
            }
        }
    }

    // Check triggers
    if config.require_triggers && skill.metadata.triggers.is_empty() {
        errors.push(LintError {
            code: "E004".to_string(),
            message: "No triggers defined".to_string(),
            line: None,
        });
    }

    // Check author
    if config.warn_missing_author && skill.author.is_none() {
        warnings.push(LintWarning {
            code: "W002".to_string(),
            message: "Missing author field".to_string(),
            line: None,
        });
    }

    // Check version
    if config.warn_missing_version && skill.version.is_none() {
        warnings.push(LintWarning {
            code: "W003".to_string(),
            message: "Missing version field".to_string(),
            line: None,
        });
    }

    // Check for common issues in content
    check_content_issues(&skill.content, &mut warnings);

    // Calculate quality score
    let quality_score = calculate_quality_score(skill, &errors, &warnings);

    LintResult {
        valid: errors.is_empty(),
        errors,
        warnings,
        token_count: skill.token_count,
        quality_score,
    }
}

/// Check for common content issues
fn check_content_issues(content: &str, warnings: &mut Vec<LintWarning>) {
    // Check for TODO/FIXME
    if content.contains("TODO") || content.contains("FIXME") {
        warnings.push(LintWarning {
            code: "W004".to_string(),
            message: "Contains TODO or FIXME comments".to_string(),
            line: None,
        });
    }

    // Check for very long lines
    for (i, line) in content.lines().enumerate() {
        if line.len() > 200 {
            warnings.push(LintWarning {
                code: "W005".to_string(),
                message: format!("Line {} is very long ({} chars)", i + 1, line.len()),
                line: Some(i + 1),
            });
            break; // Only warn once
        }
    }

    // Check for empty sections
    let lines: Vec<&str> = content.lines().collect();
    for i in 0..lines.len().saturating_sub(1) {
        if lines[i].starts_with('#') && lines.get(i + 1).is_some_and(|l| l.starts_with('#')) {
            warnings.push(LintWarning {
                code: "W006".to_string(),
                message: format!("Empty section at line {}", i + 1),
                line: Some(i + 1),
            });
        }
    }
}

/// Calculate quality score based on various factors
fn calculate_quality_score(skill: &Skill, errors: &[LintError], warnings: &[LintWarning]) -> u8 {
    let mut score: i32 = 100;

    // Deduct for errors
    score -= (errors.len() * 20) as i32;

    // Deduct for warnings
    score -= (warnings.len() * 5) as i32;

    // Bonus for having triggers
    if !skill.metadata.triggers.is_empty() {
        score += 5;
    }

    // Bonus for having author
    if skill.author.is_some() {
        score += 5;
    }

    // Deduct if too many tokens (approaching limit)
    if skill.token_count > 5000 {
        score -= 10;
    }

    // Bonus for moderate description length
    if let Some(desc) = &skill.description
        && (50..=200).contains(&desc.len())
    {
        score += 5;
    }

    score.clamp(0, 100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_skill;

    #[test]
    fn test_lint_valid_skill() {
        let content = r#"---
author: Test Author
---

# Test Skill

This is a valid skill with a reasonable description."#;

        let skill = parse_skill(content).unwrap();
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.valid);
        assert!(result.errors.is_empty());
    }

    #[test]
    fn test_lint_missing_description() {
        let content = "# Test Skill";

        let skill = parse_skill(content).unwrap();
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E002"));
    }

    fn make_skill(
        name: &str,
        description: Option<&str>,
        author: Option<&str>,
        version: Option<&str>,
        triggers: Vec<&str>,
        content: &str,
        token_count: usize,
    ) -> Skill {
        use crate::types::SkillMetadata;
        Skill {
            name: name.to_string(),
            description: description.map(|s| s.to_string()),
            author: author.map(|s| s.to_string()),
            version: version.map(|s| s.to_string()),
            content: content.to_string(),
            metadata: SkillMetadata {
                triggers: triggers.into_iter().map(|s| s.to_string()).collect(),
                ..Default::default()
            },
            token_count,
        }
    }

    #[test]
    fn test_lint_empty_content() {
        let skill = make_skill(
            "Test",
            Some("A valid description for this skill"),
            None,
            None,
            vec![],
            "",
            0,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);
        // Empty content itself doesn't produce an error, but token_count=0 is fine
        // The skill is valid if description is present and tokens are within limit
        assert!(result.valid);
    }

    #[test]
    fn test_lint_token_count_exceeding_limit() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            None,
            None,
            vec![],
            "content",
            15000,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E001"));
        assert!(result.errors.iter().any(|e| e.message.contains("15000")));
    }

    #[test]
    fn test_lint_missing_author_warning() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            None,
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig {
            warn_missing_author: true,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W002"));
    }

    #[test]
    fn test_lint_missing_version_warning() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig {
            warn_missing_version: true,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W003"));
    }

    #[test]
    fn test_lint_no_version_warning_when_disabled() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig {
            warn_missing_version: false,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.warnings.iter().any(|w| w.code == "W003"));
    }

    #[test]
    fn test_lint_missing_triggers_error_when_required() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            None,
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig {
            require_triggers: true,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E004"));
    }

    #[test]
    fn test_lint_triggers_present_no_error() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            None,
            None,
            vec!["build", "test"],
            "content",
            100,
        );
        let config = LintConfig {
            require_triggers: true,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.errors.iter().any(|e| e.code == "E004"));
    }

    #[test]
    fn test_lint_very_short_description_error() {
        let skill = make_skill("Test", Some("Short"), None, None, vec![], "content", 100);
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E003"));
    }

    #[test]
    fn test_lint_todo_in_content_warning() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "Some content with TODO items",
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W004"));
    }

    #[test]
    fn test_lint_fixme_in_content_warning() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "Some content with FIXME items",
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W004"));
    }

    #[test]
    fn test_lint_long_line_warning() {
        let long_line = "x".repeat(250);
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            &long_line,
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W005"));
    }

    #[test]
    fn test_lint_empty_section_warning() {
        let content = "# Heading One\n## Heading Two";
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            content,
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W006"));
    }

    #[test]
    fn test_lint_quality_score_valid_skill() {
        let skill = make_skill(
            "Good Skill",
            Some(
                "A well-written description that is of moderate length for bonus points in scoring",
            ),
            Some("Author Name"),
            Some("1.0.0"),
            vec!["build", "test"],
            "Some good content here.",
            500,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.valid);
        assert!(result.quality_score > 0);
        // With author (+5), triggers (+5), moderate description (+5), no errors/warnings => high score
        assert!(
            result.quality_score >= 100,
            "Expected >= 100, got {}",
            result.quality_score
        );
    }

    #[test]
    fn test_lint_quality_score_decreases_with_errors() {
        let skill = make_skill("Test", None, None, None, vec![], "content", 100);
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        // Missing description is an error, missing author is a warning
        assert!(result.quality_score < 100);
    }

    #[test]
    fn test_lint_custom_max_tokens() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            None,
            None,
            vec![],
            "content",
            500,
        );
        let config = LintConfig {
            max_tokens: 100,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.valid);
        assert!(result.errors.iter().any(|e| e.code == "E001"));
    }

    #[test]
    fn test_lint_custom_high_max_tokens() {
        let skill = make_skill(
            "Test",
            Some("A valid description for the skill"),
            Some("Author"),
            None,
            vec![],
            "content",
            50000,
        );
        let config = LintConfig {
            max_tokens: 100000,
            ..LintConfig::default()
        };
        let result = lint_skill(&skill, &config);

        assert!(!result.errors.iter().any(|e| e.code == "E001"));
    }

    #[test]
    fn test_lint_long_description_warning() {
        let long_desc = "a".repeat(600);
        let skill = make_skill(
            "Test",
            Some(&long_desc),
            Some("Author"),
            None,
            vec![],
            "content",
            100,
        );
        let config = LintConfig::default();
        let result = lint_skill(&skill, &config);

        assert!(result.warnings.iter().any(|w| w.code == "W001"));
    }
}
