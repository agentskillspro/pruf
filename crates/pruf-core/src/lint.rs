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
            warn_missing_author: false, // `author` isn't part of the Agent Skills spec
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

    // Frontmatter: Claude only loads a skill whose frontmatter has a name.
    if !skill.frontmatter.present {
        errors.push(LintError {
            code: "E005".to_string(),
            message: "No YAML frontmatter: Claude won't load this skill".to_string(),
            line: Some(1),
        });
    } else if !skill.frontmatter.name {
        errors.push(LintError {
            code: "E005".to_string(),
            message: "Frontmatter has no `name`: Claude won't load this skill".to_string(),
            line: Some(1),
        });
    } else {
        check_name(&skill.name, &mut errors, &mut warnings);
    }

    // Check description (only the frontmatter description is shown to Claude)
    if config.require_description {
        match skill
            .description
            .as_deref()
            .filter(|_| skill.frontmatter.description)
        {
            None => {
                errors.push(LintError {
                    code: "E002".to_string(),
                    message: "No `description` in frontmatter: Claude can't match prompts to it"
                        .to_string(),
                    line: None,
                });
            }
            Some(desc) => {
                let len = desc.chars().count();
                if len < config.min_description_length {
                    errors.push(LintError {
                        code: "E003".to_string(),
                        message: format!(
                            "Description too short ({} chars, minimum {})",
                            len, config.min_description_length
                        ),
                        line: None,
                    });
                }
                if len > MAX_DESCRIPTION_CHARS {
                    errors.push(LintError {
                        code: "E007".to_string(),
                        message: format!(
                            "Description is {len} chars; Claude allows at most {MAX_DESCRIPTION_CHARS}"
                        ),
                        line: None,
                    });
                } else if len > config.max_description_length {
                    warnings.push(LintWarning {
                        code: "W001".to_string(),
                        message: format!(
                            "Description may be too long ({} chars, recommended max {})",
                            len, config.max_description_length
                        ),
                        line: None,
                    });
                }
                if has_xml_tag(desc) {
                    errors.push(LintError {
                        code: "E007".to_string(),
                        message: "Description can't contain XML tags".to_string(),
                        line: None,
                    });
                }
                if !says_when_to_use(desc) {
                    warnings.push(LintWarning {
                        code: "W007".to_string(),
                        message: "Description doesn't say when to use it (add \"Use when ...\")"
                            .to_string(),
                        line: None,
                    });
                }
            }
        }
    }

    // Body size: Claude recommends keeping SKILL.md under ~5k tokens.
    if skill.token_count > RECOMMENDED_MAX_TOKENS && skill.token_count <= config.max_tokens {
        warnings.push(LintWarning {
            code: "W008".to_string(),
            message: format!(
                "SKILL.md body is {} tokens; keep it under {RECOMMENDED_MAX_TOKENS} and move detail into referenced files",
                skill.token_count
            ),
            line: None,
        });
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

/// Claude's hard limit on `description` length.
const MAX_DESCRIPTION_CHARS: usize = 1024;

/// Claude's hard limit on `name` length.
const MAX_NAME_CHARS: usize = 64;

/// Recommended upper bound for the SKILL.md body.
const RECOMMENDED_MAX_TOKENS: usize = 5000;

/// Validate `name` against the Agent Skills spec.
fn check_name(name: &str, errors: &mut Vec<LintError>, warnings: &mut Vec<LintWarning>) {
    let problem = if name.chars().count() > MAX_NAME_CHARS {
        Some(format!(
            "is {} chars (max {MAX_NAME_CHARS})",
            name.chars().count()
        ))
    } else if has_xml_tag(name) {
        Some("contains XML tags".to_string())
    } else if !name
        .chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        Some("must use only lowercase letters, numbers and hyphens".to_string())
    } else {
        None
    };
    if let Some(problem) = problem {
        errors.push(LintError {
            code: "E006".to_string(),
            message: format!("Name `{name}` {problem}"),
            line: None,
        });
    }

    let lower = name.to_lowercase();
    if let Some(word) = ["anthropic", "claude"].iter().find(|w| lower.contains(*w)) {
        warnings.push(LintWarning {
            code: "W009".to_string(),
            message: format!(
                "Name contains the reserved word `{word}`; the Claude API rejects it on upload"
            ),
            line: None,
        });
    }
}

fn has_xml_tag(s: &str) -> bool {
    let bytes = s.as_bytes();
    bytes.iter().enumerate().any(|(i, &b)| {
        b == b'<'
            && bytes
                .get(i + 1)
                .is_some_and(|c| c.is_ascii_alphabetic() || *c == b'/')
            && s[i..].contains('>')
    })
}

/// Whether a description tells Claude when to reach for the skill.
fn says_when_to_use(desc: &str) -> bool {
    let d = desc.to_lowercase();
    [
        "when",
        "use for",
        "use it for",
        "use this for",
        "use to",
        "use on",
        "use with",
        "if the user",
        "if you",
        "for tasks",
        "trigger",
        "invoke",
        "asks",
    ]
    .iter()
    .any(|cue| d.contains(cue))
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

/// Quality score: how likely the skill is to load and fire reliably.
///
/// Starts at 100; errors cost 20, warnings 5. A thin description (<50 chars)
/// costs 10 and a missing "when to use" clause a further 10, because those
/// are what Claude matches prompts against.
fn calculate_quality_score(skill: &Skill, errors: &[LintError], warnings: &[LintWarning]) -> u8 {
    let mut score: i32 = 100;

    score -= (errors.len() * 20) as i32;
    score -= (warnings.len() * 5) as i32;

    if let Some(desc) = skill
        .description
        .as_deref()
        .filter(|_| skill.frontmatter.description)
    {
        if desc.chars().count() < 50 {
            score -= 10;
        }
        if !says_when_to_use(desc) {
            score -= 10;
        }
    }

    if skill.token_count > RECOMMENDED_MAX_TOKENS {
        score -= 10;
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
name: test-skill
description: Validate test fixtures. Use when the user asks to check fixture files.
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
            frontmatter: Default::default(),
            source_path: None,
        }
    }

    #[test]
    fn test_lint_empty_content() {
        let skill = make_skill(
            "test",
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
            "test",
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
            "test",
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
            "test",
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
            "test",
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
            "test",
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
            "test",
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
            "test",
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
            "test",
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
            "test",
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
            "test",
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
            "good-skill",
            Some(
                "Write release notes from merged pull requests. Use when the user asks for a changelog.",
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
        // Detailed description with a "when" clause and no errors/warnings => full score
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
            "test",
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
            "test",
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
            "test",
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

    fn lint(content: &str) -> LintResult {
        lint_skill(&parse_skill(content).unwrap(), &LintConfig::default())
    }

    fn codes(r: &LintResult) -> Vec<&str> {
        r.errors
            .iter()
            .map(|e| e.code.as_str())
            .chain(r.warnings.iter().map(|w| w.code.as_str()))
            .collect()
    }

    #[test]
    fn no_frontmatter_is_e005() {
        let r = lint("# Bad Skill\n\nDoes stuff.\n");
        assert!(!r.valid);
        assert!(codes(&r).contains(&"E005"));
        assert!(codes(&r).contains(&"E002"), "body text isn't a description");
    }

    #[test]
    fn frontmatter_without_name_is_e005() {
        let r = lint("---\ndescription: Format code. Use when asked to format.\n---\n# X\n");
        assert!(codes(&r).contains(&"E005"));
    }

    #[test]
    fn invalid_name_is_e006() {
        let r =
            lint("---\nname: My Skill\ndescription: Format code. Use when asked to format.\n---\n");
        assert!(codes(&r).contains(&"E006"));
        let long = "a".repeat(65);
        let r = lint(&format!(
            "---\nname: {long}\ndescription: Format code. Use when asked to format.\n---\n"
        ));
        assert!(codes(&r).contains(&"E006"));
    }

    #[test]
    fn reserved_word_in_name_is_w009() {
        let r = lint(
            "---\nname: claude-helper\ndescription: Format code. Use when asked to format.\n---\n",
        );
        assert!(r.valid);
        assert!(codes(&r).contains(&"W009"));
    }

    #[test]
    fn overlong_or_xml_description_is_e007() {
        let long = "word ".repeat(220);
        let r = lint(&format!("---\nname: x\ndescription: {long}\n---\n"));
        assert!(codes(&r).contains(&"E007"));
        let r = lint("---\nname: x\ndescription: Use when <b>bold</b> is needed\n---\n");
        assert!(codes(&r).contains(&"E007"));
        let r = lint("---\nname: x\ndescription: Use when a < b and c > d in comparisons\n---\n");
        assert!(!codes(&r).contains(&"E007"));
    }

    #[test]
    fn missing_when_clause_is_w007_and_costs_quality() {
        let without =
            lint("---\nname: x\ndescription: Formats Python source files with black.\n---\n");
        let with = lint(
            "---\nname: x\ndescription: Formats Python source files with black. Use when the user asks to format Python.\n---\n",
        );
        assert!(codes(&without).contains(&"W007"));
        assert!(!codes(&with).contains(&"W007"));
        assert!(with.quality_score > without.quality_score);
        assert_eq!(with.quality_score, 100);
    }
}
